//! Sweep and loft.

use crate::bridge::ffi;
use crate::error::KernelResult;
use crate::features::{BodyOperation, apply};
use crate::lock::Kernel;
use crate::shape::Shape;

/// How a sweep orients the profile along the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepFrame {
  /// Frenet trihedron: follows the curvature of the path (undefined on straight segments of a mixed path).
  Frenet,
  /// Corrected Frenet trihedron: like Frenet, but without twisting at inflection points. The usual choice.
  CorrectedFrenet,
  /// The profile keeps its orientation along the whole path (every section is parallel to the profile).
  Fixed,
}

/// Whether a loft passes smoothly through its profiles or joins them with straight lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoftMode {
  /// A smooth surface through all profiles.
  Smooth,
  /// Straight (ruled) surfaces between neighbouring profiles.
  Ruled,
}

impl SweepFrame {
  fn to_ffi(self) -> ffi::SweepFrame {
    match self {
      Self::Frenet => ffi::SweepFrame::Frenet,
      Self::CorrectedFrenet => ffi::SweepFrame::CorrectedFrenet,
      Self::Fixed => ffi::SweepFrame::Fixed,
    }
  }
}

impl Kernel {
  /// Sweeps a planar face (holes allowed) along a path wire and combines the solid with `target` as `operation` says,
  /// like [`Kernel::extrude`]. The profile moves with the path relative to where the path starts, so it normally lies
  /// at the start of the path, perpendicular to it. Fails for paths with kinks (not tangent-continuous) in Frenet
  /// modes and for paths that are too tightly curved for the profile.
  pub fn sweep(
    &self,
    profile: &Shape,
    path: &Shape,
    frame: SweepFrame,
    operation: BodyOperation,
    target: Option<&Shape>,
  ) -> KernelResult<Shape> {
    let tool = Shape::from_ffi(ffi::sweep_profile(profile.as_ffi(), path.as_ffi(), frame.to_ffi())?);
    apply(tool, operation, target)
  }

  /// Lofts a solid through two or more closed profiles (wires, or faces without holes), in the given order, and
  /// combines it with `target` as `operation` says. The profiles should have the same number of edges for a clean
  /// result. At most 1000 profiles.
  pub fn loft(
    &self,
    profiles: &[&Shape],
    mode: LoftMode,
    operation: BodyOperation,
    target: Option<&Shape>,
  ) -> KernelResult<Shape> {
    let mut list = ffi::new_shape_list()?;
    for profile in profiles {
      ffi::shape_list_add(list.pin_mut(), profile.as_ffi())?;
    }
    let tool = Shape::from_ffi(ffi::loft_profiles(&list, mode == LoftMode::Ruled)?);
    apply(tool, operation, target)
  }
}
