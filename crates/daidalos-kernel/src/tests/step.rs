//! STEP import and export.

use std::fs;
use std::path::PathBuf;

use super::support::cuboid;
use super::{assert_close, assert_near, failure};
use crate::{Kernel, MAX_STEP_FILE_BYTES, Shape};

/// A path in the temp directory that is removed when dropped.
struct TempPath(PathBuf);

impl TempPath {
  fn new(name: &str) -> Self {
    Self(std::env::temp_dir().join(format!("daidalos-test-{}-{name}", std::process::id())))
  }
}

impl Drop for TempPath {
  fn drop(&mut self) {
    // The file may not exist, depending on the test.
    let _ = fs::remove_file(&self.0);
  }
}

fn assert_same_solid(kernel: &Kernel, a: &Shape, b: &Shape) {
  assert_near(kernel.volume(a).unwrap(), kernel.volume(b).unwrap());
  let (first, second) = (kernel.bounding_box(a).unwrap(), kernel.bounding_box(b).unwrap());
  assert_close(first.min, second.min);
  assert_close(first.max, second.max);
}

#[test]
fn step_round_trip_through_bytes_keeps_volume_and_bounds() {
  let kernel = Kernel::lock();
  let shape = kernel.make_cylinder(3.0, 7.0).unwrap();
  let shape = kernel.move_shape(&shape, [1.0, 2.0, 3.0], None).unwrap();
  let bytes = kernel.write_step_bytes(&[&shape]).unwrap();
  assert!(bytes.starts_with(b"ISO-10303-21"));
  assert!(String::from_utf8_lossy(&bytes).contains("MILLI"));
  let read = kernel.read_step_bytes_unsandboxed(&bytes).unwrap();
  assert_eq!(read.len(), 1);
  assert_same_solid(&kernel, &shape, &read[0]);
}

#[test]
fn step_round_trip_through_a_file_splits_the_solids() {
  let kernel = Kernel::lock();
  let first = cuboid(&kernel, 2.0, 3.0, 4.0);
  let second = kernel
    .move_shape(&cuboid(&kernel, 1.0, 1.0, 1.0), [10.0, 0.0, 0.0], None)
    .unwrap();
  let file = TempPath::new("two-solids.step");
  kernel.write_step(&[&first, &second], &file.0).unwrap();
  let read = kernel.read_step_unsandboxed(&file.0).unwrap();
  assert_eq!(read.len(), 2);
  let mut volumes: Vec<f64> = read.iter().map(|shape| kernel.volume(shape).unwrap()).collect();
  volumes.sort_by(f64::total_cmp);
  assert_near(volumes[0], 1.0);
  assert_near(volumes[1], 24.0);
}

#[test]
fn writing_needs_shapes_and_a_writable_path() {
  let kernel = Kernel::lock();
  let file = TempPath::new("none.step");
  assert!(failure(kernel.write_step(&[], &file.0)).contains("between 1 and"));
  let shape = cuboid(&kernel, 1.0, 1.0, 1.0);
  let missing = std::env::temp_dir().join("daidalos-no-such-dir").join("x.step");
  assert!(failure(kernel.write_step(&[&shape], &missing)).contains("could not be written"));
}

#[test]
fn garbage_empty_and_truncated_files_are_errors() {
  let kernel = Kernel::lock();
  assert!(failure(kernel.read_step_bytes_unsandboxed(b"")).contains("empty"));
  assert!(failure(kernel.read_step_bytes_unsandboxed(b"hello world, this is not a model")).contains("not a STEP file"));
  assert!(failure(kernel.read_step_bytes_unsandboxed(&[0xFF; 4096])).contains("not a STEP file"));
  assert!(
    kernel
      .read_step_bytes_unsandboxed(b"ISO-10303-21;\nHEADER;\nthis is not valid\n")
      .is_err()
  );
  let shape = cuboid(&kernel, 2.0, 3.0, 4.0);
  let bytes = kernel.write_step_bytes(&[&shape]).unwrap();
  for cut in [bytes.len() / 4, bytes.len() / 2, bytes.len() - 40] {
    assert!(
      kernel.read_step_bytes_unsandboxed(&bytes[..cut]).is_err(),
      "cut at {cut}"
    );
  }
}

#[test]
fn files_are_checked_before_reading() {
  let kernel = Kernel::lock();
  let missing = TempPath::new("missing.step");
  assert!(failure(kernel.read_step_unsandboxed(&missing.0)).contains("cannot read"));
  assert!(failure(kernel.read_step_unsandboxed(&std::env::temp_dir())).contains("not a file"));
  let empty = TempPath::new("empty.step");
  fs::write(&empty.0, b"").unwrap();
  assert!(failure(kernel.read_step_unsandboxed(&empty.0)).contains("empty"));
  let huge = TempPath::new("huge.step");
  fs::File::create(&huge.0)
    .unwrap()
    .set_len(MAX_STEP_FILE_BYTES + 1)
    .unwrap();
  assert!(failure(kernel.read_step_unsandboxed(&huge.0)).contains("larger than the limit"));
}

#[test]
fn a_step_file_without_solids_is_an_error() {
  let kernel = Kernel::lock();
  let sheet = kernel
    .build_profile(&crate::Plane::XY, &super::profile::rectangle(0.0, 0.0, 2.0, 2.0), &[])
    .unwrap();
  let bytes = kernel.write_step_bytes(&[&sheet]).unwrap();
  assert!(failure(kernel.read_step_bytes_unsandboxed(&bytes)).contains("no solids"));
}

#[test]
fn paths_with_a_nul_character_are_rejected() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 1.0, 1.0, 1.0);
  let path = std::path::Path::new("model\0.step");
  assert!(failure(kernel.write_step(&[&shape], path)).contains("NUL"));
  assert!(kernel.read_step_unsandboxed(path).is_err());
}
