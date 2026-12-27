//! Tests of the STEP sandbox with the real worker program. The damaged file crashes OpenCascade, so it is only ever
//! read through the worker; the test process must survive every case.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use daidalos_kernel::{BooleanOp, Kernel, Shape, WorkerConfig, sandboxed_step_reply, sandboxed_step_reply_cancellable};

/// A config for the real worker, with a short timeout so a failing test does not hang.
fn config() -> WorkerConfig {
  WorkerConfig {
    program: Some(env!("CARGO_BIN_EXE_daidalos-stepworker").into()),
    timeout: Duration::from_secs(30),
    ..WorkerConfig::default()
  }
}

/// The real worker with a test hook (see the worker's `hooks.rs`).
fn hooked(hook: &str) -> WorkerConfig {
  let mut config = config();
  config.env.push(("DAIDALOS_STEPWORKER_TEST".into(), hook.into()));
  config
}

/// A program other than the worker, to play a worker that misbehaves.
fn shell(script: &str) -> WorkerConfig {
  WorkerConfig {
    program: Some("/bin/sh".into()),
    args: vec!["-c".into(), script.into()],
    timeout: Duration::from_secs(30),
    ..WorkerConfig::default()
  }
}

/// True when the point lies over a corner of the 60 x 30 plate (not over the hole).
fn is_corner(point: [f64; 3]) -> bool {
  [0.0, 60.0].iter().any(|x| (point[0] - x).abs() < 1e-6) && [0.0, 30.0].iter().any(|y| (point[1] - y).abs() < 1e-6)
}

/// A bracket-like solid: a plate with a through hole and filleted vertical edges.
fn bracket(kernel: &Kernel) -> Shape {
  let plate = kernel.make_box(60.0, 30.0, 8.0).unwrap();
  let hole = kernel.make_cylinder(4.0, 20.0).unwrap();
  let hole = kernel.move_shape(&hole, [15.0, 15.0, -2.0], None).unwrap();
  let plate = kernel.combine(&plate, &hole, BooleanOp::Cut).unwrap();
  let vertical: Vec<usize> = kernel
    .edge_infos(&plate)
    .unwrap()
    .iter()
    .enumerate()
    .filter(|(_, info)| (info.length - 8.0).abs() < 0.1 && is_corner(info.midpoint))
    .map(|(index, _)| index)
    .collect();
  assert_eq!(vertical.len(), 4);
  kernel.fillet(&plate, &vertical, 2.0).unwrap()
}

fn step_of(shapes: &[&Shape]) -> Vec<u8> {
  Kernel::lock().write_step_bytes(shapes).unwrap()
}

/// A valid STEP file whose third `DIRECTION` has its opening quote replaced by a non-ASCII byte: OpenCascade 7.9.3
/// crashes with SIGSEGV on it (null handle in `StepToGeom::MakeDirection`). Never read it in the test process.
fn crashing_step() -> Vec<u8> {
  let shape = {
    let kernel = Kernel::lock();
    kernel.make_box(10.0, 20.0, 30.0).unwrap()
  };
  let mut bytes = step_of(&[&shape]);
  let at = bytes
    .windows(11)
    .enumerate()
    .filter(|(_, window)| *window == b"DIRECTION('")
    .map(|(position, _)| position)
    .nth(2)
    .expect("three DIRECTION entities")
    + 10;
  bytes[at] = 0xE9;
  bytes
}

fn error_of(bytes: &[u8], config: &WorkerConfig) -> String {
  let kernel = Kernel::lock();
  kernel.read_step_sandboxed(bytes, config).unwrap_err().to_string()
}

fn assert_same(kernel: &Kernel, original: &Shape, read: &Shape) {
  let (a, b) = (kernel.volume(original).unwrap(), kernel.volume(read).unwrap());
  assert!((a - b).abs() <= 1e-9 * a.abs().max(1.0), "volume {a} vs {b}");
  let (first, second) = (
    kernel.bounding_box(original).unwrap(),
    kernel.bounding_box(read).unwrap(),
  );
  for axis in 0..3 {
    assert!(
      (first.min[axis] - second.min[axis]).abs() < 1e-6,
      "min {first:?} vs {second:?}"
    );
    assert!(
      (first.max[axis] - second.max[axis]).abs() < 1e-6,
      "max {first:?} vs {second:?}"
    );
  }
}

#[test]
fn the_crashing_file_is_refused_and_the_test_process_survives() {
  let message = error_of(&crashing_step(), &config());
  assert!(message.contains("crashed the reader"), "{message}");
  assert!(message.contains("signal 11"), "{message}");
  assert!(message.contains("file refused"), "{message}");
}

#[test]
fn a_box_round_trips_with_equal_volume_and_bounds() {
  let kernel = Kernel::lock();
  let shape = kernel.make_box(10.0, 20.0, 30.0).unwrap();
  let shape = kernel.move_shape(&shape, [1.5, -2.5, 3.5], None).unwrap();
  let bytes = kernel.write_step_bytes(&[&shape]).unwrap();
  let read = kernel.read_step_sandboxed(&bytes, &config()).unwrap();
  assert_eq!(read.len(), 1);
  assert_same(&kernel, &shape, &read[0]);
}

#[test]
fn a_bracket_with_a_hole_and_fillets_round_trips() {
  let kernel = Kernel::lock();
  let shape = bracket(&kernel);
  let bytes = kernel.write_step_bytes(&[&shape]).unwrap();
  let read = kernel.read_step_sandboxed(&bytes, &config()).unwrap();
  assert_eq!(read.len(), 1);
  assert_same(&kernel, &shape, &read[0]);
  assert_eq!(
    kernel.face_infos(&shape).unwrap().len(),
    kernel.face_infos(&read[0]).unwrap().len()
  );
}

#[test]
fn several_solids_stay_separate_and_in_order() {
  let kernel = Kernel::lock();
  let first = kernel.make_box(2.0, 3.0, 4.0).unwrap();
  let second = kernel.make_cylinder(1.0, 5.0).unwrap();
  let second = kernel.move_shape(&second, [10.0, 0.0, 0.0], None).unwrap();
  let bytes = kernel.write_step_bytes(&[&first, &second]).unwrap();
  let read = kernel.read_step_sandboxed(&bytes, &config()).unwrap();
  assert_eq!(read.len(), 2);
  assert_same(&kernel, &first, &read[0]);
  assert_same(&kernel, &second, &read[1]);
}

#[test]
fn the_worker_runs_while_another_thread_holds_the_kernel_lock() {
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 2.0, 3.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let held = Kernel::lock();
  let reply = std::thread::scope(|scope| scope.spawn(|| sandboxed_step_reply(&bytes, &config())).join().unwrap());
  assert!(reply.is_ok());
  drop(held);
}

#[test]
fn empty_garbage_and_truncated_input_are_errors() {
  assert!(error_of(b"", &config()).contains("empty"));
  assert!(error_of(b"hello, this is not a model", &config()).contains("not a STEP file"));
  assert!(error_of(&[0xFF; 5000], &config()).contains("not a STEP file"));
  let bytes = {
    let kernel = Kernel::lock();
    let shape = bracket(&kernel);
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  for cut in [100, bytes.len() / 3, bytes.len() / 2, bytes.len() - 20] {
    let result = Kernel::lock().read_step_sandboxed(&bytes[..cut], &config());
    assert!(result.is_err(), "cut at {cut}");
  }
  let header_only = b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
  assert!(Kernel::lock().read_step_sandboxed(header_only, &config()).is_err());
}

#[test]
fn a_slow_worker_is_killed_at_the_timeout() {
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let config = WorkerConfig {
    timeout: Duration::from_millis(400),
    ..hooked("sleep:30")
  };
  let started = Instant::now();
  let message = error_of(&bytes, &config);
  assert!(started.elapsed() < Duration::from_secs(10));
  assert!(message.contains("took longer"), "{message}");
}

#[test]
fn the_memory_limit_stops_a_greedy_worker() {
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let config = WorkerConfig {
    memory_limit_bytes: 1024 * 1024 * 1024,
    ..hooked("alloc:3000")
  };
  let message = error_of(&bytes, &config);
  assert!(message.contains("out of memory"), "{message}");
  let fine = WorkerConfig {
    memory_limit_bytes: 1024 * 1024 * 1024,
    ..hooked("alloc:50")
  };
  assert!(Kernel::lock().read_step_sandboxed(&bytes, &fine).is_ok());
}

#[test]
fn a_reply_over_the_cap_kills_the_worker() {
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let config = WorkerConfig {
    max_output_bytes: 1024 * 1024,
    ..hooked("flood:50")
  };
  let message = error_of(&bytes, &config);
  assert!(message.contains("produced more than"), "{message}");
}

#[test]
fn a_reply_that_is_no_model_is_an_error() {
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  assert!(Kernel::lock().read_step_sandboxed(&bytes, &hooked("garbage")).is_err());
  let not_step = shell("cat > /dev/null; printf 'hello'");
  assert!(error_of(&bytes, &not_step).contains("not a STEP file"));
  let empty = shell("cat > /dev/null");
  assert!(error_of(&bytes, &empty).contains("not a STEP file"));
}

#[test]
fn a_killed_or_aborting_worker_is_reported() {
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let killed = error_of(&bytes, &shell("kill -9 $$"));
  assert!(killed.contains("stopped"), "{killed}");
  let aborted = error_of(&bytes, &hooked("abort"));
  assert!(aborted.contains("signal 6"), "{aborted}");
}

#[test]
fn a_failing_worker_message_is_passed_on_sanitised_and_cut() {
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let loud = shell("cat > /dev/null; printf 'bad\\033[31m\\nthing %.0s' $(seq 1 400) >&2; exit 1");
  let message = error_of(&bytes, &loud);
  assert!(message.starts_with("bad [31m thing"), "{message}");
  assert!(message.chars().count() <= 310, "{}", message.len());
  assert!(!message.chars().any(char::is_control));
  let silent = shell("cat > /dev/null; exit 3");
  assert!(error_of(&bytes, &silent).contains("exit code 3"));
}

#[test]
fn a_missing_worker_gives_a_clear_error() {
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let config = WorkerConfig {
    program: Some("/nonexistent/daidalos-stepworker".into()),
    ..config()
  };
  let message = error_of(&bytes, &config);
  assert!(message.contains("cannot start the STEP worker"), "{message}");
  assert!(message.contains("/nonexistent/daidalos-stepworker"), "{message}");
}

#[test]
fn a_worker_that_ignores_its_input_does_not_deadlock_the_writer() {
  let big = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
    let mut bytes = kernel.write_step_bytes(&[&shape]).unwrap();
    bytes.resize(20 * 1024 * 1024, b' ');
    bytes
  };
  let message = error_of(&big, &shell("exit 2"));
  assert!(message.contains("exit code 2"), "{message}");
}

#[test]
fn concurrent_reads_all_succeed() {
  let (shape_bytes, volume) = {
    let kernel = Kernel::lock();
    let shape = bracket(&kernel);
    (
      kernel.write_step_bytes(&[&shape]).unwrap(),
      kernel.volume(&shape).unwrap(),
    )
  };
  let replies: Vec<_> = std::thread::scope(|scope| {
    let handles: Vec<_> = (0..4)
      .map(|_| scope.spawn(|| sandboxed_step_reply(&shape_bytes, &config())))
      .collect();
    handles.into_iter().map(|handle| handle.join().unwrap()).collect()
  });
  let kernel = Kernel::lock();
  for reply in replies {
    let read = kernel.shapes_from_reply(&reply.unwrap()).unwrap();
    assert!((kernel.volume(&read[0]).unwrap() - volume).abs() < 1e-6);
  }
}

/// A private folder for a test, in which the sandbox makes its run folders; removed at the end.
struct Root(std::path::PathBuf);

impl Root {
  fn new(name: &str) -> Self {
    let path = std::env::temp_dir().join(format!("daidalos-sandbox-test-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    Self(path)
  }

  fn leftovers(&self) -> Vec<std::ffi::OsString> {
    std::fs::read_dir(&self.0)
      .unwrap()
      .map(|entry| entry.unwrap().file_name())
      .collect()
  }
}

impl Drop for Root {
  fn drop(&mut self) {
    // A failed test may leave files; nothing to do when the folder is gone.
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

fn small_step() -> Vec<u8> {
  let kernel = Kernel::lock();
  let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
  kernel.write_step_bytes(&[&shape]).unwrap()
}

#[test]
fn no_temporary_file_is_left_behind_by_any_outcome() {
  let root = Root::new("leftovers");
  let with_root = |config: WorkerConfig| WorkerConfig {
    temp_root: Some(root.0.clone()),
    ..config
  };
  let good = small_step();
  assert!(Kernel::lock().read_step_sandboxed(&good, &with_root(config())).is_ok());
  let crashed = error_of(&crashing_step(), &with_root(config()));
  assert!(crashed.contains("crashed the reader"), "{crashed}");
  let slow = WorkerConfig {
    timeout: Duration::from_millis(1500),
    ..hooked("sleep:30")
  };
  assert!(error_of(&good, &with_root(slow)).contains("took longer"));
  assert!(error_of(&good, &with_root(hooked("abort"))).contains("signal 6"));
  assert_eq!(root.leftovers(), Vec::<std::ffi::OsString>::new());
}

#[test]
fn the_worker_gets_a_private_temp_folder() {
  let root = Root::new("private");
  let config = WorkerConfig {
    temp_root: Some(root.0.clone()),
    ..shell("cat > /dev/null; printf '%s' \"$TMPDIR\" >&2; stat -c %a \"$TMPDIR\" >&2; exit 1")
  };
  let message = error_of(&small_step(), &config);
  assert!(message.contains(&*root.0.to_string_lossy()), "{message}");
  assert!(message.contains("daidalos-step-run-"), "{message}");
  assert!(message.ends_with("700"), "{message}");
}

#[test]
fn a_cancel_kills_the_worker_quickly() {
  let cancel = AtomicBool::new(false);
  let started = Instant::now();
  let result = std::thread::scope(|scope| {
    scope.spawn(|| {
      std::thread::sleep(Duration::from_millis(300));
      cancel.store(true, Ordering::Relaxed);
    });
    sandboxed_step_reply_cancellable(&small_step(), &hooked("sleep:30"), &cancel)
  });
  assert!(started.elapsed() < Duration::from_secs(10));
  assert!(result.unwrap_err().to_string().contains("cancelled"));
}

#[test]
fn a_relative_worker_path_is_refused_and_a_planted_file_is_not_run() {
  let root = Root::new("planted");
  let planted = root.0.join("daidalos-stepworker");
  std::fs::write(&planted, "#!/bin/sh\ntouch executed\n").unwrap();
  let relative = WorkerConfig {
    program: Some("daidalos-stepworker".into()),
    ..config()
  };
  assert!(error_of(&small_step(), &relative).contains("not absolute"));
  assert!(!root.0.join("executed").exists());
}
