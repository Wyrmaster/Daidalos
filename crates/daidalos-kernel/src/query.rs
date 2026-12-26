//! Measurements of shapes.

use crate::bridge::ffi;
use crate::error::KernelResult;
use crate::lock::Kernel;
use crate::shape::{BoundingBox, Shape};

/// The shortest distance between two shapes and the closest point on each of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Distance {
  /// Distance in mm; 0 when the shapes touch or their surfaces intersect.
  pub distance: f64,
  /// Closest point on the first shape.
  pub point_a: [f64; 3],
  /// Closest point on the second shape.
  pub point_b: [f64; 3],
}

impl From<ffi::DistanceData> for Distance {
  fn from(data: ffi::DistanceData) -> Self {
    Self {
      distance: data.distance,
      point_a: data.point_a,
      point_b: data.point_b,
    }
  }
}

impl Kernel {
  /// Volume of a solid. A [`Shape`] is never null (construction rejects empty results), so this only fails when
  /// OpenCascade itself raises an error.
  pub fn volume(&self, shape: &Shape) -> KernelResult<f64> {
    Ok(ffi::shape_volume(shape.as_ffi())?)
  }

  /// Surface area of a shape (the area of a face, or the total area of the faces of a solid).
  pub fn area(&self, shape: &Shape) -> KernelResult<f64> {
    Ok(ffi::shape_area(shape.as_ffi())?)
  }

  /// Axis-aligned bounding box of a shape.
  pub fn bounding_box(&self, shape: &Shape) -> KernelResult<BoundingBox> {
    Ok(ffi::shape_bounds(shape.as_ffi())?.into())
  }

  /// Shortest distance between the surfaces of two shapes, with the two closest points. A body that lies completely
  /// inside another one is not detected: the distance is measured between the surfaces.
  pub fn distance(&self, first: &Shape, second: &Shape) -> KernelResult<Distance> {
    Ok(ffi::shape_distance(first.as_ffi(), second.as_ffi())?.into())
  }

  /// Shortest distance from a point to the surface of a shape. `point_a` of the result is the closest point on the
  /// shape, `point_b` is the given point.
  pub fn point_distance(&self, shape: &Shape, point: [f64; 3]) -> KernelResult<Distance> {
    Ok(ffi::point_distance(shape.as_ffi(), point)?.into())
  }
}
