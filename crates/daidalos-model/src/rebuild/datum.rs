//! Planes and axes a step works from: origin, construction, face, edge and sketch line.

use daidalos_kernel::{Axis, Plane};
use daidalos_sketch::{EntityKind, Sketch};

use super::context::Exec;
use super::error::{StepError, StepResult};
use super::model::Datum;
use super::vector::{cross, distance};
use crate::document::{AxisRef, EdgeRef, OriginAxis, OriginPlane, PlaneRef, StepId};

/// The point (x, y) of a plane in space; y runs along `normal x x_dir`, as in the kernel.
pub fn lift(plane: &Plane, x: f64, y: f64) -> [f64; 3] {
  let y_dir = cross(plane.normal, plane.x_dir);
  [0, 1, 2].map(|axis| plane.origin[axis] + x * plane.x_dir[axis] + y * y_dir[axis])
}

impl Exec<'_> {
  /// The plane a [`PlaneRef`] stands for.
  pub fn plane(&self, plane: &PlaneRef) -> StepResult<Plane> {
    match plane {
      PlaneRef::Origin { plane } => Ok(origin_plane(*plane)),
      PlaneRef::Construction { step } => match &self.output_of(*step)?.datum {
        Datum::Plane(plane) => Ok(*plane),
        _ => Err(self.no_result(*step, "construction plane")),
      },
      PlaneRef::Face { face } => {
        let (shape, index) = self.locate_face(face)?;
        Ok(self.kernel.face_plane(&shape, index)?)
      }
    }
  }

  /// The axis an [`AxisRef`] stands for.
  pub fn axis(&self, axis: &AxisRef) -> StepResult<Axis> {
    match axis {
      AxisRef::Origin { axis } => Ok(origin_axis(*axis)),
      AxisRef::Construction { step } => match &self.output_of(*step)?.datum {
        Datum::Axis(axis) => Ok(*axis),
        _ => Err(self.no_result(*step, "construction axis")),
      },
      AxisRef::Edge { edge } => self.edge_axis(edge),
      AxisRef::SketchLine { sketch, entity } => self.sketch_line_axis(*sketch, *entity),
    }
  }

  fn no_result(&self, step: StepId, what: &str) -> StepError {
    StepError::failed(format!("{} is suppressed or is not a {what}", self.step_name(step)))
  }

  fn edge_axis(&self, edge: &EdgeRef) -> StepResult<Axis> {
    let (shape, index) = self.locate_edge(edge)?;
    let info = self.kernel.edge_info(&shape, index)?;
    if info.length <= 0.0 || distance(info.start, info.end) < info.length * (1.0 - 1e-6) {
      return Err(StepError::failed("the edge is not straight, so it cannot give an axis"));
    }
    Ok(Axis::through_points(info.start, info.end)?)
  }

  fn sketch_line_axis(&self, step: StepId, entity: usize) -> StepResult<Axis> {
    let output = self.sketch_of(step)?;
    let (a, b) = line_ends(&output.sketch, entity)
      .ok_or_else(|| StepError::failed(format!("entity {entity} of {} is not a line", self.step_name(step))))?;
    let (a, b) = (output.sketch.point(a)?, output.sketch.point(b)?);
    Ok(Axis::through_points(
      lift(&output.plane, a.0, a.1),
      lift(&output.plane, b.0, b.1),
    )?)
  }
}

fn line_ends(sketch: &Sketch, entity: usize) -> Option<(daidalos_sketch::EntityId, daidalos_sketch::EntityId)> {
  sketch.entities().find_map(|(id, candidate)| match candidate.kind {
    EntityKind::Line { a, b } if id.index() == entity => Some((a, b)),
    _ => None,
  })
}

fn origin_plane(plane: OriginPlane) -> Plane {
  match plane {
    OriginPlane::Xy => Plane::XY,
    OriginPlane::Xz => Plane::XZ,
    OriginPlane::Yz => Plane::YZ,
  }
}

fn origin_axis(axis: OriginAxis) -> Axis {
  match axis {
    OriginAxis::X => Axis::X,
    OriginAxis::Y => Axis::Y,
    OriginAxis::Z => Axis::Z,
  }
}
