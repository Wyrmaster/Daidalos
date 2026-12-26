//! Extrude, revolve and combine.

use std::f64::consts::PI;

use super::profile::{circle, line, rectangle};
use super::{assert_close, assert_near, failure};
use crate::{
  BodyOperation, BooleanOp, Extent, ExtrudeParams, Kernel, Plane, ProfileCurve, RevolveParams, Shape,
  THROUGH_ALL_DISTANCE,
};

fn distance(value: f64) -> ExtrudeParams {
  ExtrudeParams {
    extent: Extent::Distance(value),
    symmetric: false,
  }
}

fn profile(kernel: &Kernel, curves: &[ProfileCurve]) -> Shape {
  kernel.build_profile(&Plane::XY, curves, &[]).unwrap()
}

fn extrude_new(kernel: &Kernel, curves: &[ProfileCurve], params: &ExtrudeParams) -> Shape {
  kernel
    .extrude(&profile(kernel, curves), params, BodyOperation::NewBody, None)
    .unwrap()
}

fn volume(kernel: &Kernel, shape: &Shape) -> f64 {
  kernel.volume(shape).unwrap()
}

#[test]
fn extruded_rectangle_volume_and_bounds() {
  let kernel = Kernel::lock();
  let solid = extrude_new(&kernel, &rectangle(1.0, 1.0, 4.0, 3.0), &distance(5.0));
  assert_near(volume(&kernel, &solid), 30.0);
  let bounds = kernel.bounding_box(&solid).unwrap();
  assert_close(bounds.min, [1.0, 1.0, 0.0]);
  assert_close(bounds.max, [4.0, 3.0, 5.0]);
}

#[test]
fn negative_distance_extrudes_against_the_normal() {
  let kernel = Kernel::lock();
  let solid = extrude_new(&kernel, &rectangle(0.0, 0.0, 3.0, 2.0), &distance(-5.0));
  assert_near(volume(&kernel, &solid), 30.0);
  let bounds = kernel.bounding_box(&solid).unwrap();
  assert_close(bounds.min, [0.0, 0.0, -5.0]);
  assert_close(bounds.max, [3.0, 2.0, 0.0]);
}

#[test]
fn symmetric_extrusion_splits_the_distance() {
  let kernel = Kernel::lock();
  let params = ExtrudeParams {
    extent: Extent::Distance(10.0),
    symmetric: true,
  };
  let solid = extrude_new(&kernel, &rectangle(0.0, 0.0, 2.0, 2.0), &params);
  assert_near(volume(&kernel, &solid), 40.0);
  let bounds = kernel.bounding_box(&solid).unwrap();
  assert_close(bounds.min, [0.0, 0.0, -5.0]);
  assert_close(bounds.max, [2.0, 2.0, 5.0]);
}

#[test]
fn extruded_circle_volume_is_pi_r_squared_h() {
  let kernel = Kernel::lock();
  let solid = extrude_new(&kernel, &circle(0.0, 0.0, 2.0), &distance(3.0));
  assert_near(volume(&kernel, &solid), PI * 4.0 * 3.0);
}

#[test]
fn extrusion_follows_the_plane_normal() {
  let kernel = Kernel::lock();
  let profile = kernel
    .build_profile(&Plane::YZ, &rectangle(0.0, 0.0, 2.0, 3.0), &[])
    .unwrap();
  let solid = kernel
    .extrude(&profile, &distance(4.0), BodyOperation::NewBody, None)
    .unwrap();
  let bounds = kernel.bounding_box(&solid).unwrap();
  assert_close(bounds.min, [0.0, 0.0, 0.0]);
  assert_close(bounds.max, [4.0, 2.0, 3.0]);
}

#[test]
fn extruded_profile_with_hole_loses_the_hole_volume() {
  let kernel = Kernel::lock();
  let face = kernel
    .build_profile(&Plane::XY, &rectangle(0.0, 0.0, 10.0, 10.0), &[circle(5.0, 5.0, 2.0)])
    .unwrap();
  let solid = kernel
    .extrude(&face, &distance(2.0), BodyOperation::NewBody, None)
    .unwrap();
  assert_near(volume(&kernel, &solid), (100.0 - 4.0 * PI) * 2.0);
}

#[test]
fn extrude_cut_drills_a_hole() {
  let kernel = Kernel::lock();
  let body = kernel.make_box(10.0, 10.0, 10.0).unwrap();
  let drill = profile(&kernel, &circle(5.0, 5.0, 2.0));
  let through = ExtrudeParams {
    extent: Extent::ThroughAll,
    symmetric: true,
  };
  let result = kernel
    .extrude(&drill, &through, BodyOperation::Cut, Some(&body))
    .unwrap();
  assert_near(volume(&kernel, &result), 1000.0 - PI * 4.0 * 10.0);
}

#[test]
fn extrude_join_and_intersect() {
  let kernel = Kernel::lock();
  let body = kernel.make_box(10.0, 10.0, 10.0).unwrap();
  let pad = profile(&kernel, &rectangle(0.0, 0.0, 10.0, 10.0));
  let joined = kernel
    .extrude(&pad, &distance(-3.0), BodyOperation::Join, Some(&body))
    .unwrap();
  assert_near(volume(&kernel, &joined), 1300.0);
  let common = kernel
    .extrude(&pad, &distance(4.0), BodyOperation::Intersect, Some(&body))
    .unwrap();
  assert_near(volume(&kernel, &common), 400.0);
}

#[test]
fn new_body_ignores_the_target_and_other_operations_need_one() {
  let kernel = Kernel::lock();
  let body = kernel.make_box(10.0, 10.0, 10.0).unwrap();
  let pad = profile(&kernel, &rectangle(0.0, 0.0, 1.0, 1.0));
  let solid = kernel
    .extrude(&pad, &distance(2.0), BodyOperation::NewBody, Some(&body))
    .unwrap();
  assert_near(volume(&kernel, &solid), 2.0);
  for operation in [BodyOperation::Join, BodyOperation::Cut, BodyOperation::Intersect] {
    let message = failure(kernel.extrude(&pad, &distance(2.0), operation, None));
    assert!(message.contains("target"), "{message}");
  }
}

#[test]
fn cut_that_misses_the_target_leaves_it_unchanged() {
  let kernel = Kernel::lock();
  let body = kernel.make_box(10.0, 10.0, 10.0).unwrap();
  let far = profile(&kernel, &rectangle(50.0, 50.0, 51.0, 51.0));
  let result = kernel
    .extrude(&far, &distance(2.0), BodyOperation::Cut, Some(&body))
    .unwrap();
  assert_near(volume(&kernel, &result), 1000.0);
}

#[test]
fn intersect_without_overlap_is_an_error() {
  let kernel = Kernel::lock();
  let body = kernel.make_box(10.0, 10.0, 10.0).unwrap();
  let far = profile(&kernel, &rectangle(50.0, 50.0, 51.0, 51.0));
  let message = failure(kernel.extrude(&far, &distance(2.0), BodyOperation::Intersect, Some(&body)));
  assert!(message.contains("do not overlap"), "{message}");
}

#[test]
fn cut_that_removes_everything_is_an_error() {
  let kernel = Kernel::lock();
  let body = kernel.make_box(2.0, 2.0, 2.0).unwrap();
  let big = profile(&kernel, &rectangle(-5.0, -5.0, 5.0, 5.0));
  let message = failure(kernel.extrude(&big, &distance(10.0), BodyOperation::Cut, Some(&body)));
  assert!(message.contains("no solid"), "{message}");
}

#[test]
fn invalid_extrusions_are_rejected() {
  let kernel = Kernel::lock();
  let pad = profile(&kernel, &rectangle(0.0, 0.0, 1.0, 1.0));
  for value in [0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e-12, 1e10] {
    let message = failure(kernel.extrude(&pad, &distance(value), BodyOperation::NewBody, None));
    assert!(message.contains("distance"), "{value}: {message}");
  }
  let not_a_face = kernel.make_box(1.0, 1.0, 1.0).unwrap();
  let message = failure(kernel.extrude(&not_a_face, &distance(1.0), BodyOperation::NewBody, None));
  assert!(message.contains("face"), "{message}");
}

#[test]
fn spline_profile_extrudes_to_a_positive_volume() {
  let kernel = Kernel::lock();
  let curves = [
    ProfileCurve::FitSpline {
      points: vec![[0.0, 0.0], [1.0, 1.0], [2.0, 1.0], [3.0, 0.0]],
      closed: false,
    },
    line([3.0, 0.0], [0.0, 0.0]),
  ];
  let solid = extrude_new(&kernel, &curves, &distance(2.0));
  let area = kernel.area(&profile(&kernel, &curves)).unwrap();
  assert!(area > 1.0);
  assert_near(volume(&kernel, &solid), area * 2.0);
}

/// Rectangle x 1..3, y 0..2 on the XZ plane (so z 0..2 in 3D), to be revolved about the Z axis.
fn ring_profile(kernel: &Kernel, inner: f64) -> Shape {
  kernel
    .build_profile(&Plane::XZ, &rectangle(inner, 0.0, 3.0, 2.0), &[])
    .unwrap()
}

fn z_axis(angle: f64) -> RevolveParams {
  RevolveParams {
    axis_origin: [0.0; 3],
    axis_direction: [0.0, 0.0, 1.0],
    angle,
  }
}

#[test]
fn revolved_rectangle_is_a_cylinder_or_a_tube() {
  let kernel = Kernel::lock();
  let cylinder = kernel
    .revolve(
      &ring_profile(&kernel, 0.0),
      &z_axis(2.0 * PI),
      BodyOperation::NewBody,
      None,
    )
    .unwrap();
  assert_near(volume(&kernel, &cylinder), PI * 9.0 * 2.0);
  let tube = kernel
    .revolve(
      &ring_profile(&kernel, 1.0),
      &z_axis(2.0 * PI),
      BodyOperation::NewBody,
      None,
    )
    .unwrap();
  assert_near(volume(&kernel, &tube), PI * (9.0 - 1.0) * 2.0);
}

#[test]
fn partial_revolve_takes_its_share_of_the_turn() {
  let kernel = Kernel::lock();
  let half = kernel
    .revolve(&ring_profile(&kernel, 1.0), &z_axis(PI), BodyOperation::NewBody, None)
    .unwrap();
  assert_near(volume(&kernel, &half), PI * 8.0);
}

#[test]
fn revolve_cut_makes_a_groove() {
  let kernel = Kernel::lock();
  let body = kernel.make_cylinder(3.0, 2.0).unwrap();
  let result = kernel
    .revolve(
      &ring_profile(&kernel, 2.0),
      &z_axis(2.0 * PI),
      BodyOperation::Cut,
      Some(&body),
    )
    .unwrap();
  assert_near(volume(&kernel, &result), PI * 4.0 * 2.0);
}

#[test]
fn invalid_revolves_are_rejected() {
  let kernel = Kernel::lock();
  let ring = ring_profile(&kernel, 1.0);
  for angle in [0.0, -1.0, f64::NAN, 7.0] {
    let message = failure(kernel.revolve(&ring, &z_axis(angle), BodyOperation::NewBody, None));
    assert!(message.contains("angle"), "{angle}: {message}");
  }
  let no_axis = RevolveParams {
    axis_direction: [0.0; 3],
    ..z_axis(1.0)
  };
  assert!(kernel.revolve(&ring, &no_axis, BodyOperation::NewBody, None).is_err());
}

#[test]
fn combine_computes_union_difference_and_common_part() {
  let kernel = Kernel::lock();
  let a = kernel.make_box(2.0, 2.0, 2.0).unwrap();
  let b = kernel
    .move_shape(&kernel.make_box(2.0, 2.0, 2.0).unwrap(), [1.0, 0.0, 0.0], None)
    .unwrap();
  assert_near(volume(&kernel, &kernel.combine(&a, &b, BooleanOp::Join).unwrap()), 12.0);
  assert_near(volume(&kernel, &kernel.combine(&a, &b, BooleanOp::Cut).unwrap()), 4.0);
  assert_near(
    volume(&kernel, &kernel.combine(&a, &b, BooleanOp::Intersect).unwrap()),
    4.0,
  );
  assert_near(volume(&kernel, &a), 8.0);
}

#[test]
fn joining_separate_bodies_keeps_both() {
  let kernel = Kernel::lock();
  let a = kernel.make_box(1.0, 1.0, 1.0).unwrap();
  let b = kernel.move_shape(&a, [5.0, 0.0, 0.0], None).unwrap();
  assert_near(volume(&kernel, &kernel.combine(&a, &b, BooleanOp::Join).unwrap()), 2.0);
}

#[test]
fn through_all_reaches_the_through_all_distance() {
  let kernel = Kernel::lock();
  let params = ExtrudeParams {
    extent: Extent::ThroughAll,
    symmetric: false,
  };
  let solid = extrude_new(&kernel, &rectangle(0.0, 0.0, 1.0, 1.0), &params);
  assert_near(volume(&kernel, &solid), THROUGH_ALL_DISTANCE);
}

#[test]
fn revolve_axis_outside_the_profile_plane_is_rejected() {
  let kernel = Kernel::lock();
  let ring = ring_profile(&kernel, 1.0);
  let perpendicular = RevolveParams {
    axis_direction: [0.0, 1.0, 0.0],
    ..z_axis(1.0)
  };
  let message = failure(kernel.revolve(&ring, &perpendicular, BodyOperation::NewBody, None));
  assert!(message.contains("must lie in the plane"), "{message}");
  let lifted = RevolveParams {
    axis_origin: [0.0, 5.0, 0.0],
    ..z_axis(1.0)
  };
  let message = failure(kernel.revolve(&ring, &lifted, BodyOperation::NewBody, None));
  assert!(message.contains("must lie in the plane"), "{message}");
}

#[test]
fn profile_crossing_the_axis_is_rejected_on_both_sides() {
  let kernel = Kernel::lock();
  let crossing = kernel
    .build_profile(&Plane::XZ, &rectangle(-1.0, 0.0, 2.0, 2.0), &[])
    .unwrap();
  for direction in [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]] {
    let axis = RevolveParams {
      axis_direction: direction,
      ..z_axis(PI)
    };
    let message = failure(kernel.revolve(&crossing, &axis, BodyOperation::NewBody, None));
    assert!(message.contains("crosses the revolve axis"), "{message}");
  }
  let mirrored = RevolveParams {
    axis_direction: [0.0, 0.0, -1.0],
    ..z_axis(PI)
  };
  let left = kernel
    .build_profile(&Plane::XZ, &rectangle(-3.0, 0.0, -1.0, 2.0), &[])
    .unwrap();
  assert!(kernel.revolve(&left, &mirrored, BodyOperation::NewBody, None).is_ok());
}
