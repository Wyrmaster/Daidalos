//! Primitive solids.

use crate::bridge::ffi;
use crate::error::KernelResult;
use crate::lock::Kernel;
use crate::shape::Shape;

/// Smallest accepted primitive dimension in mm. Must match `kMinSize` in `bridge.cpp`.
pub const MIN_SIZE: f64 = 1e-6;
/// Largest accepted primitive dimension in mm. Must match `kMaxSize` in `bridge.cpp`.
pub const MAX_SIZE: f64 = 1e9;

impl Kernel {
  /// An axis-aligned box with one corner at the origin. Sides must be within [`MIN_SIZE`]..=[`MAX_SIZE`].
  pub fn make_box(&self, dx: f64, dy: f64, dz: f64) -> KernelResult<Shape> {
    Ok(Shape::from_ffi(ffi::make_box(dx, dy, dz)?))
  }

  /// A cylinder around the Z axis, with its base circle in the XY plane. Radius and height must be within
  /// [`MIN_SIZE`]..=[`MAX_SIZE`].
  pub fn make_cylinder(&self, radius: f64, height: f64) -> KernelResult<Shape> {
    Ok(Shape::from_ffi(ffi::make_cylinder(radius, height)?))
  }
}
