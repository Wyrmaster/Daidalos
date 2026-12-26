//! Features that modify an existing solid: fillet, chamfer, shell and draft. Edges and faces are given by index (see
//! the `topology` module).

use crate::bridge::ffi;
use crate::error::KernelResult;
use crate::lock::Kernel;
use crate::profile::Plane;
use crate::shape::Shape;
use crate::topology::to_indices;

/// Parameters of a draft.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftParams {
  /// Indices of the faces to tilt.
  pub faces: Vec<usize>,
  /// Direction the body is pulled out of its mould.
  pub pull_direction: [f64; 3],
  /// Draft angle in radians (1e-6 to 1.5, sign allowed). A positive angle leans the faces so that the body narrows
  /// along the pull direction.
  pub angle: f64,
  /// Plane whose intersections with the faces stay where they are.
  pub neutral_plane: Plane,
}

impl Kernel {
  /// Rounds the edges with a constant radius (mm). Fails with a message when the radius is too large for the
  /// selected edges.
  pub fn fillet(&self, shape: &Shape, edges: &[usize], radius: f64) -> KernelResult<Shape> {
    Ok(Shape::from_ffi(ffi::fillet_edges(
      shape.as_ffi(),
      &to_indices(edges)?,
      radius,
    )?))
  }

  /// Bevels the edges symmetrically with the given distance (mm) on both faces.
  pub fn chamfer(&self, shape: &Shape, edges: &[usize], distance: f64) -> KernelResult<Shape> {
    Ok(Shape::from_ffi(ffi::chamfer_edges(
      shape.as_ffi(),
      &to_indices(edges)?,
      distance,
    )?))
  }

  /// Hollows a solid inwards with the given wall thickness (mm). The listed faces are removed (left open); with no
  /// faces the result has a closed cavity. Fails when the thickness is too large for the body.
  pub fn shell(&self, shape: &Shape, open_faces: &[usize], thickness: f64) -> KernelResult<Shape> {
    Ok(Shape::from_ffi(ffi::shell_solid(
      shape.as_ffi(),
      &to_indices(open_faces)?,
      thickness,
    )?))
  }

  /// Tilts faces by a draft angle about the neutral plane.
  pub fn draft(&self, shape: &Shape, params: &DraftParams) -> KernelResult<Shape> {
    Ok(Shape::from_ffi(ffi::draft_faces(
      shape.as_ffi(),
      &to_indices(&params.faces)?,
      params.pull_direction,
      params.angle,
      params.neutral_plane.origin,
      params.neutral_plane.normal,
    )?))
  }
}
