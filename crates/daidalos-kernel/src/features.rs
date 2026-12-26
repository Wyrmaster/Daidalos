//! Solid features: extrude, revolve and boolean combination of bodies.

use crate::bridge::ffi;
use crate::error::{KernelError, KernelResult};
use crate::lock::Kernel;
use crate::shape::Shape;

/// Distance used for "through all" extrusions in mm. Large compared with any body the kernel accepts in practice.
pub const THROUGH_ALL_DISTANCE: f64 = 1e6;

/// A boolean operation of two bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOp {
  /// Union of target and tool.
  Join,
  /// Target minus tool. A tool that does not touch the target leaves the target unchanged.
  Cut,
  /// The common part. Fails when the bodies do not overlap.
  Intersect,
}

/// What a feature does with the body it creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyOperation {
  /// The result is the new body on its own; the target is ignored.
  NewBody,
  /// Join the new body to the target.
  Join,
  /// Cut the new body out of the target.
  Cut,
  /// Keep only the common part of the new body and the target.
  Intersect,
}

impl BodyOperation {
  fn boolean(self) -> Option<BooleanOp> {
    match self {
      Self::NewBody => None,
      Self::Join => Some(BooleanOp::Join),
      Self::Cut => Some(BooleanOp::Cut),
      Self::Intersect => Some(BooleanOp::Intersect),
    }
  }
}

impl BooleanOp {
  fn to_ffi(self) -> ffi::BooleanKind {
    match self {
      Self::Join => ffi::BooleanKind::Fuse,
      Self::Cut => ffi::BooleanKind::Cut,
      Self::Intersect => ffi::BooleanKind::Common,
    }
  }
}

/// How far an extrusion reaches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Extent {
  /// Distance in mm along the profile normal; negative goes against the normal.
  Distance(f64),
  /// A very long extrusion ([`THROUGH_ALL_DISTANCE`]) along the normal, to cut or join through whole bodies.
  ThroughAll,
}

/// Parameters of an extrusion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtrudeParams {
  pub extent: Extent,
  /// Extrude half the distance to each side of the profile plane. For [`Extent::ThroughAll`] it reaches
  /// [`THROUGH_ALL_DISTANCE`] to both sides.
  pub symmetric: bool,
}

/// Parameters of a revolve: axis through `axis_origin` along `axis_direction`, `angle` in radians (0 < angle <= 2 pi).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RevolveParams {
  pub axis_origin: [f64; 3],
  pub axis_direction: [f64; 3],
  pub angle: f64,
}

impl ExtrudeParams {
  fn distance(&self) -> f64 {
    let sides = if self.symmetric { 2.0 } else { 1.0 };
    match self.extent {
      Extent::Distance(distance) => distance,
      Extent::ThroughAll => THROUGH_ALL_DISTANCE * sides,
    }
  }
}

/// Combines a freshly built tool body with the optional target according to `operation`.
pub(crate) fn apply(tool: Shape, operation: BodyOperation, target: Option<&Shape>) -> KernelResult<Shape> {
  let Some(op) = operation.boolean() else {
    return Ok(tool);
  };
  let target = target.ok_or_else(|| KernelError::new("this operation needs a target body"))?;
  Ok(Shape::from_ffi(ffi::combine_shapes(
    target.as_ffi(),
    tool.as_ffi(),
    op.to_ffi(),
  )?))
}

impl Kernel {
  /// Extrudes a planar face along its normal and combines the result with `target` as `operation` says.
  ///
  /// `NewBody` returns the extrusion alone and ignores `target`; the other operations fail without a target.
  /// A zero or non-finite distance is an error. Cut with a tool that misses the target returns the target
  /// unchanged; intersect without overlap is an error.
  pub fn extrude(
    &self,
    profile: &Shape,
    params: &ExtrudeParams,
    operation: BodyOperation,
    target: Option<&Shape>,
  ) -> KernelResult<Shape> {
    let tool = Shape::from_ffi(ffi::extrude_face(
      profile.as_ffi(),
      params.distance(),
      params.symmetric,
    )?);
    apply(tool, operation, target)
  }

  /// Revolves a planar face about an axis and combines the result with `target`, like [`Kernel::extrude`]. The axis
  /// must lie in the plane of the profile and the profile must stay on one side of it (touching is fine); otherwise
  /// the revolve is rejected with an error.
  pub fn revolve(
    &self,
    profile: &Shape,
    params: &RevolveParams,
    operation: BodyOperation,
    target: Option<&Shape>,
  ) -> KernelResult<Shape> {
    let axis = ffi::AxisSpec {
      origin: params.axis_origin,
      direction: params.axis_direction,
    };
    let tool = Shape::from_ffi(ffi::revolve_face(profile.as_ffi(), &axis, params.angle)?);
    apply(tool, operation, target)
  }

  /// Union, difference or common part of two bodies. Both inputs stay untouched (whether the tool is kept in the
  /// model is the caller's business). A result without any solid is an error.
  pub fn combine(&self, target: &Shape, tool: &Shape, operation: BooleanOp) -> KernelResult<Shape> {
    Ok(Shape::from_ffi(ffi::combine_shapes(
      target.as_ffi(),
      tool.as_ffi(),
      operation.to_ffi(),
    )?))
  }
}
