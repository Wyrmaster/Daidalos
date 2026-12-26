//! Construction planes and axes.

use std::f64::consts::FRAC_PI_2;

use super::{assert_close, failure};
use crate::{Axis, Plane};

#[test]
fn offset_moves_the_plane_along_its_normal() {
  let plane = Plane::XY.offset(5.0).unwrap();
  assert_close(plane.origin, [0.0, 0.0, 5.0]);
  assert_close(plane.normal, [0.0, 0.0, 1.0]);
  let plane = Plane::XZ.offset(2.0).unwrap();
  assert_close(plane.origin, [0.0, -2.0, 0.0]);
  assert_close(Plane::XY.offset(-1.5).unwrap().origin, [0.0, 0.0, -1.5]);
}

#[test]
fn offset_rejects_bad_distances() {
  assert!(failure(Plane::XY.offset(f64::NAN)).contains("finite"));
  assert!(failure(Plane::XY.offset(1e12)).contains("1e9"));
}

#[test]
fn plane_turned_about_an_axis_in_it() {
  let plane = Plane::XY.rotated_about(&Axis::X, FRAC_PI_2).unwrap();
  assert_close(plane.normal, [0.0, -1.0, 0.0]);
  assert_close(plane.x_dir, [1.0, 0.0, 0.0]);
  assert_close(plane.origin, [0.0; 3]);
  let axis = Axis {
    origin: [0.0, 0.0, 1.0],
    direction: [0.0, 0.0, 2.0],
  };
  let moved = Plane::XY.offset(3.0).unwrap().rotated_about(&axis, FRAC_PI_2).unwrap();
  assert_close(moved.origin, [0.0, 0.0, 3.0]);
  assert_close(moved.x_dir, [0.0, 1.0, 0.0]);
}

#[test]
fn rotation_about_an_axis_off_the_plane_moves_the_origin() {
  let axis = Axis {
    origin: [1.0, 0.0, 0.0],
    direction: [0.0, 0.0, 1.0],
  };
  let plane = Plane::XY.rotated_about(&axis, FRAC_PI_2).unwrap();
  assert_close(plane.origin, [1.0, -1.0, 0.0]);
}

#[test]
fn rotation_rejects_a_zero_axis_and_a_bad_angle() {
  let zero = Axis {
    origin: [0.0; 3],
    direction: [0.0; 3],
  };
  assert!(failure(Plane::XY.rotated_about(&zero, 1.0)).contains("zero"));
  assert!(failure(Plane::XY.rotated_about(&Axis::X, f64::INFINITY)).contains("finite"));
}

#[test]
fn plane_through_three_points() {
  let plane = Plane::through_points([0.0; 3], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0]).unwrap();
  assert_close(plane.origin, [0.0; 3]);
  assert_close(plane.x_dir, [1.0, 0.0, 0.0]);
  assert_close(plane.normal, [0.0, 0.0, 1.0]);
  let tilted = Plane::through_points([1.0, 1.0, 1.0], [1.0, 3.0, 1.0], [1.0, 1.0, 4.0]).unwrap();
  assert_close(tilted.normal, [1.0, 0.0, 0.0]);
}

#[test]
fn collinear_or_coincident_points_give_no_plane() {
  assert!(failure(Plane::through_points([0.0; 3], [1.0, 1.0, 1.0], [2.0, 2.0, 2.0])).contains("one line"));
  assert!(failure(Plane::through_points([0.0; 3], [0.0; 3], [1.0, 0.0, 0.0])).contains("one line"));
  assert!(failure(Plane::through_points([f64::NAN, 0.0, 0.0], [1.0; 3], [0.0, 1.0, 0.0])).contains("finite"));
}

#[test]
fn axis_through_two_points() {
  let axis = Axis::through_points([1.0, 2.0, 3.0], [1.0, 2.0, 8.0]).unwrap();
  assert_close(axis.origin, [1.0, 2.0, 3.0]);
  assert_close(axis.direction, [0.0, 0.0, 1.0]);
  assert!(failure(Axis::through_points([1.0; 3], [1.0; 3])).contains("coincide"));
  assert!(failure(Axis::through_points([f64::NAN; 3], [1.0; 3])).contains("finite"));
}
