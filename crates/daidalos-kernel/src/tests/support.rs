//! Helpers shared by the construction, query and file tests.

use std::f64::consts::PI;

use crate::{BodyOperation, Kernel, Plane, ProfileCurve, RevolveParams, Shape};

use super::profile::{line, rectangle};

/// Distance between two points.
fn gap(a: [f64; 3], b: [f64; 3]) -> f64 {
  a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f64>().sqrt()
}

/// Index of the edge whose centroid is closest to `point`.
pub(super) fn edge_near(kernel: &Kernel, shape: &Shape, point: [f64; 3]) -> usize {
  (0..kernel.edge_count(shape).unwrap())
    .min_by(|&a, &b| {
      let a = gap(kernel.edge_info(shape, a).unwrap().centroid, point);
      let b = gap(kernel.edge_info(shape, b).unwrap().centroid, point);
      a.total_cmp(&b)
    })
    .unwrap()
}

/// Index of the face whose centroid is closest to `point`.
pub(super) fn face_near(kernel: &Kernel, shape: &Shape, point: [f64; 3]) -> usize {
  (0..kernel.face_count(shape).unwrap())
    .min_by(|&a, &b| {
      let a = gap(kernel.face_info(shape, a).unwrap().centroid, point);
      let b = gap(kernel.face_info(shape, b).unwrap().centroid, point);
      a.total_cmp(&b)
    })
    .unwrap()
}

/// The XY plane lifted to height `z`.
pub(super) fn plane_at(z: f64) -> Plane {
  Plane {
    origin: [0.0, 0.0, z],
    ..Plane::XY
  }
}

/// Wire of a centred square with the given side length at height `z`.
pub(super) fn square_wire(kernel: &Kernel, side: f64, z: f64) -> Shape {
  let half = side / 2.0;
  kernel
    .build_wire(&plane_at(z), &rectangle(-half, -half, half, half))
    .unwrap()
}

/// Face of a centred square with the given side length at height `z`.
pub(super) fn square_face(kernel: &Kernel, side: f64, z: f64) -> Shape {
  let half = side / 2.0;
  kernel
    .build_profile(&plane_at(z), &rectangle(-half, -half, half, half), &[])
    .unwrap()
}

/// A box from the origin to (dx, dy, dz).
pub(super) fn cuboid(kernel: &Kernel, dx: f64, dy: f64, dz: f64) -> Shape {
  kernel.make_box(dx, dy, dz).unwrap()
}

/// Curves of a circle, for profiles.
pub(super) fn circle_curves(radius: f64) -> Vec<ProfileCurve> {
  vec![ProfileCurve::Circle {
    center: [0.0, 0.0],
    radius,
  }]
}

/// A sphere of the given radius around the origin.
pub(super) fn sphere(kernel: &Kernel, radius: f64) -> Shape {
  let arc = ProfileCurve::Arc {
    center: [0.0, 0.0],
    radius,
    start_angle: -PI / 2.0,
    end_angle: PI / 2.0,
  };
  let closing = line([0.0, radius], [0.0, -radius]);
  let profile = kernel.build_profile(&Plane::XZ, &[arc, closing], &[]).unwrap();
  let params = RevolveParams {
    axis_origin: [0.0; 3],
    axis_direction: [0.0, 0.0, 1.0],
    angle: 2.0 * PI,
  };
  kernel.revolve(&profile, &params, BodyOperation::NewBody, None).unwrap()
}
