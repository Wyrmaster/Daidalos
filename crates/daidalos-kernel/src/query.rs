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

  /// Axis-aligned bounding box of a shape.
  pub fn bounding_box(&self, shape: &Shape) -> KernelResult<BoundingBox> {
    Ok(ffi::shape_bounds(shape.as_ffi())?.into())
  }
}
