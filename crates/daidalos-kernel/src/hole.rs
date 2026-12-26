//! Holes: a tool solid is generated at a position and direction and cut from the target.

use crate::bridge::ffi;
use crate::error::{KernelError, KernelResult};
use crate::features::{BooleanOp, THROUGH_ALL_DISTANCE};
use crate::lock::Kernel;
use crate::shape::Shape;

/// Smallest volume (mm3) a hole must remove from the target.
const MIN_REMOVED_VOLUME: f64 = 1e-9;

/// The shape of the hole head (the part at the surface).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoleKind {
  /// A plain cylindrical hole.
  Simple,
  /// A wider, flat-bottomed cylinder of `head_diameter` and `head_depth` on top of the hole.
  Counterbore { head_diameter: f64, head_depth: f64 },
  /// A cone of `head_diameter` at the surface narrowing to the hole diameter, with the full `angle` (radians)
  /// between opposite sides of the cone (90 degrees for metric countersunk screws).
  Countersink { head_diameter: f64, angle: f64 },
}

/// How deep a hole reaches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoleDepth {
  /// Depth in mm, measured from the surface (the counterbore or countersink is part of it).
  Distance(f64),
  /// Through everything along the direction ([`THROUGH_ALL_DISTANCE`]).
  Through,
}

/// Parameters of a hole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleParams {
  /// Centre of the hole on the surface of the body. The cutting tool starts 0.1 mm in front of this point (against
  /// `direction`) so that it does not end on the surface; a position slightly above the surface still cuts, a
  /// position more than 0.1 mm above it does not.
  pub position: [f64; 3],
  /// Direction the hole is drilled, into the material (the opposite of the face normal).
  pub direction: [f64; 3],
  /// Diameter of the shaft in mm.
  pub diameter: f64,
  pub kind: HoleKind,
  pub depth: HoleDepth,
}

impl HoleParams {
  fn to_ffi(self) -> ffi::HoleSpec {
    let (kind, head_diameter, head_depth, head_angle) = match self.kind {
      HoleKind::Simple => (ffi::HoleKind::Simple, 0.0, 0.0, 0.0),
      HoleKind::Counterbore {
        head_diameter,
        head_depth,
      } => (ffi::HoleKind::Counterbore, head_diameter, head_depth, 0.0),
      HoleKind::Countersink { head_diameter, angle } => (ffi::HoleKind::Countersink, head_diameter, 0.0, angle),
    };
    ffi::HoleSpec {
      kind,
      position: self.position,
      direction: self.direction,
      diameter: self.diameter,
      head_diameter,
      head_depth,
      head_angle,
      depth: match self.depth {
        HoleDepth::Distance(distance) => distance,
        HoleDepth::Through => THROUGH_ALL_DISTANCE,
      },
    }
  }
}

impl Kernel {
  /// Cuts a hole into `target`. Fails when the parameters are inconsistent (for example a counterbore narrower than
  /// the shaft) or when the hole does not touch the body at all.
  pub fn hole(&self, target: &Shape, params: &HoleParams) -> KernelResult<Shape> {
    let tool = Shape::from_ffi(ffi::make_hole_tool(&params.to_ffi())?);
    let before = self.volume(target)?;
    let result = self.combine(target, &tool, BooleanOp::Cut)?;
    if before - self.volume(&result)? < MIN_REMOVED_VOLUME {
      return Err(KernelError::new(
        "the hole does not remove any material; check its position and direction",
      ));
    }
    Ok(result)
  }
}
