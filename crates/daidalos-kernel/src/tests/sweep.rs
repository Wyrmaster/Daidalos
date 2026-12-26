//! Sweep and loft, with analytic volumes.

use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

use super::profile::{circle, line};
use super::support::{circle_curves, plane_at, square_face, square_wire};
use super::{assert_close, assert_near, failure};
use crate::{BodyOperation, Kernel, LoftMode, Plane, ProfileCurve, Shape, SweepFrame};

fn sweep(kernel: &Kernel, profile: &Shape, path: &Shape, frame: SweepFrame) -> crate::KernelResult<Shape> {
  kernel.sweep(profile, path, frame, BodyOperation::NewBody, None)
}

fn loft(kernel: &Kernel, profiles: &[&Shape], mode: LoftMode) -> crate::KernelResult<Shape> {
  kernel.loft(profiles, mode, BodyOperation::NewBody, None)
}

/// Straight path of the given length along +Z, on the XZ plane (x along X, y along Z).
fn straight_path(kernel: &Kernel, length: f64) -> Shape {
  kernel
    .build_wire(&Plane::XZ, &[line([0.0, 0.0], [0.0, length])])
    .unwrap()
}

/// Quarter circle from the origin, starting upwards, bending towards +X with the given radius.
fn quarter_arc(kernel: &Kernel, radius: f64) -> Shape {
  let curve = ProfileCurve::ArcThroughPoints {
    start: [0.0, 0.0],
    mid: [radius * (1.0 - FRAC_1_SQRT_2), radius * FRAC_1_SQRT_2],
    end: [radius, radius],
  };
  kernel.build_wire(&Plane::XZ, &[curve]).unwrap()
}

fn frustum_volume(height: f64, bottom: f64, top: f64) -> f64 {
  height / 3.0 * (bottom * bottom + bottom * top + top * top)
}

#[test]
fn circle_swept_along_a_line_is_a_cylinder() {
  let kernel = Kernel::lock();
  let profile = kernel.build_profile(&plane_at(0.0), &circle_curves(2.0), &[]).unwrap();
  for frame in [SweepFrame::CorrectedFrenet, SweepFrame::Fixed] {
    let solid = sweep(&kernel, &profile, &straight_path(&kernel, 5.0), frame).unwrap();
    assert_near(kernel.volume(&solid).unwrap(), PI * 4.0 * 5.0);
    let bounds = kernel.bounding_box(&solid).unwrap();
    assert_close(bounds.min, [-2.0, -2.0, 0.0]);
    assert_close(bounds.max, [2.0, 2.0, 5.0]);
  }
}

#[test]
fn circle_swept_along_a_quarter_arc_is_a_torus_segment() {
  let kernel = Kernel::lock();
  let profile = kernel.build_profile(&plane_at(0.0), &circle_curves(1.0), &[]).unwrap();
  let expected = PI * 1.0 * (5.0 * FRAC_PI_2);
  for frame in [SweepFrame::Frenet, SweepFrame::CorrectedFrenet] {
    let solid = sweep(&kernel, &profile, &quarter_arc(&kernel, 5.0), frame).unwrap();
    assert_near(kernel.volume(&solid).unwrap(), expected);
  }
}

#[test]
fn sweep_of_a_face_with_a_hole_is_a_tube() {
  let kernel = Kernel::lock();
  let hole = kernel.build_wire(&plane_at(0.0), &circle(0.0, 0.0, 1.0)).unwrap();
  let outer = kernel.build_wire(&plane_at(0.0), &circle(0.0, 0.0, 2.0)).unwrap();
  let face = kernel.build_face(&plane_at(0.0), &outer, &[hole]).unwrap();
  let solid = sweep(
    &kernel,
    &face,
    &straight_path(&kernel, 4.0),
    SweepFrame::CorrectedFrenet,
  )
  .unwrap();
  assert_near(kernel.volume(&solid).unwrap(), PI * 3.0 * 4.0);
}

#[test]
fn sweep_can_join_to_a_target() {
  let kernel = Kernel::lock();
  let base = kernel.make_cylinder(3.0, 1.0).unwrap();
  let profile = kernel.build_profile(&plane_at(1.0), &circle_curves(1.0), &[]).unwrap();
  let path = kernel
    .build_wire(
      &Plane {
        origin: [0.0, 0.0, 1.0],
        ..Plane::XZ
      },
      &[line([0.0, 0.0], [0.0, 2.0])],
    )
    .unwrap();
  let solid = kernel
    .sweep(&profile, &path, SweepFrame::Fixed, BodyOperation::Join, Some(&base))
    .unwrap();
  assert_near(kernel.volume(&solid).unwrap(), PI * 9.0 + PI * 2.0);
}

#[test]
fn sweep_rejects_wrong_inputs() {
  let kernel = Kernel::lock();
  let profile = kernel.build_profile(&plane_at(0.0), &circle_curves(1.0), &[]).unwrap();
  let path = straight_path(&kernel, 3.0);
  assert!(failure(sweep(&kernel, &path, &path, SweepFrame::Fixed)).contains("face"));
  assert!(failure(sweep(&kernel, &profile, &profile, SweepFrame::Fixed)).contains("wire"));
  let result = kernel.sweep(&profile, &path, SweepFrame::Fixed, BodyOperation::Cut, None);
  assert!(failure(result).contains("target"));
}

#[test]
fn ruled_loft_of_two_squares_is_a_frustum() {
  let kernel = Kernel::lock();
  let bottom = square_wire(&kernel, 10.0, 0.0);
  let top = square_wire(&kernel, 4.0, 6.0);
  let solid = loft(&kernel, &[&bottom, &top], LoftMode::Ruled).unwrap();
  assert_near(kernel.volume(&solid).unwrap(), frustum_volume(6.0, 10.0, 4.0));
  assert_eq!(kernel.face_count(&solid).unwrap(), 6);
}

#[test]
fn smooth_loft_of_two_squares_is_the_same_frustum() {
  let kernel = Kernel::lock();
  let bottom = square_face(&kernel, 10.0, 0.0);
  let top = square_face(&kernel, 4.0, 6.0);
  let solid = loft(&kernel, &[&bottom, &top], LoftMode::Smooth).unwrap();
  assert_near(kernel.volume(&solid).unwrap(), frustum_volume(6.0, 10.0, 4.0));
}

#[test]
fn ruled_loft_through_three_profiles_adds_the_two_frustums() {
  let kernel = Kernel::lock();
  let first = square_wire(&kernel, 10.0, 0.0);
  let second = square_wire(&kernel, 6.0, 4.0);
  let third = square_wire(&kernel, 6.0, 9.0);
  let solid = loft(&kernel, &[&first, &second, &third], LoftMode::Ruled).unwrap();
  assert_near(
    kernel.volume(&solid).unwrap(),
    frustum_volume(4.0, 10.0, 6.0) + 36.0 * 5.0,
  );
}

#[test]
fn smooth_loft_through_three_profiles_is_a_valid_solid() {
  let kernel = Kernel::lock();
  let first = square_wire(&kernel, 10.0, 0.0);
  let second = square_wire(&kernel, 6.0, 4.0);
  let third = square_wire(&kernel, 8.0, 9.0);
  let solid = loft(&kernel, &[&first, &second, &third], LoftMode::Smooth).unwrap();
  let volume = kernel.volume(&solid).unwrap();
  assert!(volume > 36.0 * 9.0 && volume < 100.0 * 9.0, "{volume}");
}

#[test]
fn loft_needs_two_closed_profiles() {
  let kernel = Kernel::lock();
  let only = square_wire(&kernel, 10.0, 0.0);
  assert!(failure(loft(&kernel, &[&only], LoftMode::Ruled)).contains("at least two"));
  assert!(failure(loft(&kernel, &[], LoftMode::Smooth)).contains("at least two"));
  let open = kernel
    .build_wire(
      &plane_at(5.0),
      &[line([0.0, 0.0], [4.0, 0.0]), line([4.0, 0.0], [4.0, 4.0])],
    )
    .unwrap();
  assert!(failure(loft(&kernel, &[&only, &open], LoftMode::Ruled)).contains("closed"));
  let solid = kernel.make_box(1.0, 1.0, 1.0).unwrap();
  assert!(failure(loft(&kernel, &[&only, &solid], LoftMode::Ruled)).contains("wire or a face"));
}

#[test]
fn loft_rejects_profiles_with_holes() {
  let kernel = Kernel::lock();
  let outer = kernel.build_wire(&plane_at(5.0), &circle(0.0, 0.0, 3.0)).unwrap();
  let hole = kernel.build_wire(&plane_at(5.0), &circle(0.0, 0.0, 1.0)).unwrap();
  let ring = kernel.build_face(&plane_at(5.0), &outer, &[hole]).unwrap();
  let base = square_face(&kernel, 10.0, 0.0);
  assert!(failure(loft(&kernel, &[&base, &ring], LoftMode::Ruled)).contains("holes"));
}
