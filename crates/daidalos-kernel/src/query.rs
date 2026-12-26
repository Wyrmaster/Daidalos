//! Measurements of shapes.

use crate::bridge::ffi;
use crate::error::KernelResult;
use crate::lock::Kernel;
use crate::shape::{BoundingBox, Shape};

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
}
