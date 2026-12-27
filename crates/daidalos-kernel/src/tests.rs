use std::f64::consts::PI;
use std::thread;

use super::*;

mod datum;
mod dressup;
mod features;
mod mesh;
mod profile;
mod sandbox;
mod step;
mod support;
mod sweep;
mod topology;
mod transform;

const EPSILON: f64 = 1e-9;

/// Asserts `actual` equals `expected` within a relative tolerance of 1e-6.
fn assert_near(actual: f64, expected: f64) {
  assert!(
    (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0),
    "{actual} != {expected}"
  );
}

/// The message of a failed result (the test fails when it succeeded).
fn failure<T>(result: KernelResult<T>) -> String {
  match result {
    Ok(_) => panic!("the operation must fail"),
    Err(error) => error.message().to_owned(),
  }
}

#[test]
fn crate_name_is_set() {
  assert_eq!(CRATE_NAME, "daidalos-kernel");
}

#[test]
fn box_volume_is_product_of_sides() {
  let kernel = Kernel::lock();
  let shape = kernel.make_box(2.0, 3.0, 4.5).unwrap();
  assert!((kernel.volume(&shape).unwrap() - 27.0).abs() < EPSILON);
}

#[test]
fn cylinder_volume_is_pi_r_squared_h() {
  let kernel = Kernel::lock();
  let shape = kernel.make_cylinder(2.5, 7.0).unwrap();
  let expected = PI * 2.5 * 2.5 * 7.0;
  assert!((kernel.volume(&shape).unwrap() - expected).abs() < 1e-6 * expected);
}

fn assert_close(actual: [f64; 3], expected: [f64; 3]) {
  for (actual, expected) in actual.into_iter().zip(expected) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
  }
}

#[test]
fn bounding_box_matches_box_sides() {
  let kernel = Kernel::lock();
  let shape = kernel.make_box(2.0, 3.0, 4.0).unwrap();
  let bounds = kernel.bounding_box(&shape).unwrap();
  assert_close(bounds.min, [0.0; 3]);
  assert_close(bounds.max, [2.0, 3.0, 4.0]);
  assert_close(bounds.size(), [2.0, 3.0, 4.0]);
}

#[test]
fn bounding_box_of_cylinder_spans_diameter() {
  let kernel = Kernel::lock();
  let bounds = kernel.bounding_box(&kernel.make_cylinder(1.5, 4.0).unwrap()).unwrap();
  assert_close(bounds.size(), [3.0, 3.0, 4.0]);
}

#[test]
fn invalid_sizes_return_errors_with_a_message() {
  let kernel = Kernel::lock();
  for result in [
    kernel.make_box(-1.0, 1.0, 1.0),
    kernel.make_box(1.0, 0.0, 1.0),
    kernel.make_box(1.0, 1.0, f64::NAN),
    kernel.make_cylinder(0.0, 1.0),
    kernel.make_cylinder(1.0, -2.0),
  ] {
    let error = result.expect_err("invalid size must be rejected");
    assert!(!error.message().is_empty());
  }
  let message = kernel.make_box(-1.0, 1.0, 1.0).err().unwrap().to_string();
  assert!(message.contains("box width"), "{message}");
}

#[test]
fn kernel_stays_usable_after_an_error() {
  let kernel = Kernel::lock();
  assert!(kernel.make_box(0.0, 0.0, 0.0).is_err());
  assert!(kernel.make_box(1.0, 1.0, 1.0).is_ok());
}

#[test]
fn shapes_can_cross_threads() {
  let shape = Kernel::lock().make_box(1.0, 2.0, 3.0).unwrap();
  let volume = thread::spawn(move || Kernel::lock().volume(&shape).unwrap())
    .join()
    .unwrap();
  assert!((volume - 6.0).abs() < EPSILON);
}

#[test]
fn concurrent_threads_are_serialised_by_the_lock() {
  let handles: Vec<_> = (1..=8)
    .map(|side| {
      thread::spawn(move || {
        let side = f64::from(side);
        (0..20).all(|_| {
          let kernel = Kernel::lock();
          let shape = kernel.make_box(side, side, side).unwrap();
          (kernel.volume(&shape).unwrap() - side.powi(3)).abs() < EPSILON
        })
      })
    })
    .collect();
  for handle in handles {
    assert!(handle.join().unwrap());
  }
}

#[test]
fn a_panic_while_holding_the_lock_does_not_block_others() {
  let result = thread::spawn(|| {
    let _kernel = Kernel::lock();
    panic!("simulated failure");
  })
  .join();
  assert!(result.is_err());
  assert!(Kernel::lock().make_box(1.0, 1.0, 1.0).is_ok());
}

#[test]
fn sizes_outside_the_limits_are_rejected() {
  let kernel = Kernel::lock();
  for size in [
    f64::INFINITY,
    f64::NEG_INFINITY,
    1e300,
    1e-12,
    MIN_SIZE / 2.0,
    MAX_SIZE * 2.0,
  ] {
    let error = kernel.make_box(size, 1.0, 1.0).expect_err("size must be rejected");
    assert!(error.message().contains("between"), "{error}");
    assert!(kernel.make_cylinder(1.0, size).is_err());
  }
}

#[test]
fn sizes_on_the_limits_are_accepted() {
  let kernel = Kernel::lock();
  assert!(kernel.make_box(MIN_SIZE, MIN_SIZE, MIN_SIZE).is_ok());
  assert!(kernel.make_box(MAX_SIZE, 1.0, 1.0).is_ok());
}

#[test]
fn dropping_shapes_on_other_threads_while_building_is_safe() {
  let shapes: Vec<Shape> = {
    let kernel = Kernel::lock();
    (1..=200)
      .map(|side| kernel.make_box(f64::from(side), 1.0, 1.0).unwrap())
      .collect()
  };
  let dropper = thread::spawn(move || drop(shapes));
  for _ in 0..200 {
    let kernel = Kernel::lock();
    let shape = kernel.make_cylinder(1.0, 2.0).unwrap();
    assert!(kernel.volume(&shape).unwrap() > 0.0);
  }
  dropper.join().unwrap();
}

fn hook_message(kind: i32) -> String {
  unsafe extern "C" {
    fn daidalos_test_hook(kind: i32) -> *const std::ffi::c_char;
  }
  let _kernel = Kernel::lock();
  // SAFETY: the hook returns a valid NUL-terminated string that lives until the next call on this thread.
  unsafe { std::ffi::CStr::from_ptr(daidalos_test_hook(kind)) }
    .to_string_lossy()
    .into_owned()
}

#[test]
fn occt_exceptions_are_translated() {
  let message = hook_message(0);
  assert!(message.contains("Standard_DomainError"), "{message}");
  assert!(message.contains("deliberate OCCT failure"), "{message}");
}

#[test]
fn std_exceptions_keep_their_message() {
  assert_eq!(hook_message(1), "deliberate std failure");
}

#[test]
fn unknown_exceptions_are_translated() {
  assert_eq!(hook_message(2), "unknown C++ exception");
}
