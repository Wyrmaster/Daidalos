//! Construction planes and axes, and imported solids.

use daidalos_kernel::{Axis, Plane, Shape};

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};
use super::super::model::Datum;
use crate::document::{
  AxisDefinition, AxisRef, ConstructionAxisStep, ConstructionPlaneStep, Expression, ImportedStep, PlaneDefinition,
  PlaneRef,
};

fn offset(cx: &Exec, base: &PlaneRef, distance: &Expression) -> StepResult<Plane> {
  Ok(cx.plane(base)?.offset(cx.eval.length(distance)?)?)
}

fn angled(cx: &Exec, base: &PlaneRef, axis: &AxisRef, angle: &Expression) -> StepResult<Plane> {
  let axis = cx.axis(axis)?;
  Ok(cx.plane(base)?.rotated_about(&axis, cx.eval.angle(angle)?)?)
}

fn through_points(cx: &Exec, points: &[[Expression; 3]; 3]) -> StepResult<Plane> {
  let [a, b, c] = [
    cx.eval.point(&points[0])?,
    cx.eval.point(&points[1])?,
    cx.eval.point(&points[2])?,
  ];
  Ok(Plane::through_points(a, b, c)?)
}

fn definition(cx: &Exec, definition: &PlaneDefinition) -> StepResult<Plane> {
  match definition {
    PlaneDefinition::Offset { base, distance } => offset(cx, base, distance),
    PlaneDefinition::Angled { base, axis, angle } => angled(cx, base, axis, angle),
    PlaneDefinition::ThroughPoints { points } => through_points(cx, points),
  }
}

pub fn plane(cx: &mut Exec, step: &ConstructionPlaneStep) -> StepResult<()> {
  cx.datum = Datum::Plane(definition(cx, &step.definition)?);
  Ok(())
}

pub fn axis(cx: &mut Exec, step: &ConstructionAxisStep) -> StepResult<()> {
  let axis = match &step.definition {
    AxisDefinition::ThroughPoints { points } => {
      Axis::through_points(cx.eval.point(&points[0])?, cx.eval.point(&points[1])?)?
    }
    AxisDefinition::Edge { edge } => cx.axis(&crate::document::AxisRef::Edge { edge: edge.clone() })?,
  };
  cx.datum = Datum::Axis(axis);
  Ok(())
}

/// The solid in an embedded STEP file (several solids are fused). The file comes from the project, which may be
/// hostile, so the engine has read it in the STEP worker process before taking the kernel lock
/// (`rebuild/imports.rs`); only the worker's clean reply is converted here.
fn read_solid(cx: &mut Exec, asset: &str) -> StepResult<Shape> {
  let reply = cx
    .prefetched
    .take()
    .ok_or_else(|| StepError::failed(format!("'{asset}' was not read")))??;
  let mut solids = cx.kernel.shapes_from_reply(&reply)?;
  match solids.len() {
    0 => Err(StepError::failed(format!("'{asset}' holds no solid"))),
    1 => Ok(solids.remove(0)),
    _ => Ok(cx.kernel.fuse_all(&solids)?),
  }
}

pub fn imported(cx: &mut Exec, step: &ImportedStep) -> StepResult<()> {
  let shape = read_solid(cx, &step.asset)?;
  cx.set_body(step.body, shape);
  Ok(())
}
