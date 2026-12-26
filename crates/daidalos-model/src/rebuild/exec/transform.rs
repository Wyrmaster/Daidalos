//! Mirror, move (and copy) and scale.

use std::sync::Arc;

use daidalos_kernel::{BooleanOp, Plane, Rotation, Shape};

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};
use super::super::model::ToolRecord;
use super::feature::{boolean_of, combine_into};
use crate::document::{BodyId, MirrorStep, MoveStep, Operation, ScaleStep, StepId};

/// The tool of an earlier feature step: the solid and what was done with it.
pub fn feature_tool(cx: &Exec, step: StepId) -> StepResult<(Arc<Shape>, Operation)> {
  match &cx.output_of(step)?.tool {
    Some(ToolRecord { shape, operation }) => Ok((Arc::clone(shape), operation.clone())),
    None => Err(StepError::failed(format!(
      "{} is not an extrude, revolve, sweep or loft, so it cannot be repeated",
      cx.step_name(step)
    ))),
  }
}

/// Applies copies of a feature's tool with the feature's own operation (all copies at once).
pub fn apply_copies(cx: &mut Exec, operation: &Operation, copies: Vec<Shape>) -> StepResult<()> {
  let Some((target, boolean)) = boolean_of(operation) else {
    return Err(StepError::failed(
      "a feature that makes a new body cannot be repeated; repeat the body instead",
    ));
  };
  if copies.is_empty() {
    return Ok(());
  }
  let tool = if copies.len() == 1 {
    copies.into_iter().next().ok_or_else(|| StepError::failed("no copy"))?
  } else {
    cx.kernel.fuse_all(&copies)?
  };
  combine_into(cx, target, &tool, boolean)
}

fn mirror_bodies(cx: &mut Exec, bodies: &[BodyId], plane: &Plane) -> StepResult<()> {
  for body in bodies {
    cx.check_cancel()?;
    let shape = cx.body_shape(*body)?;
    let mirrored = cx.kernel.mirror(&shape, plane.origin, plane.normal)?;
    let joined = cx.kernel.combine(&shape, &mirrored, BooleanOp::Join)?;
    cx.set_body(*body, joined);
  }
  Ok(())
}

fn mirror_features(cx: &mut Exec, features: &[StepId], plane: &Plane) -> StepResult<()> {
  for feature in features {
    cx.check_cancel()?;
    let (tool, operation) = feature_tool(cx, *feature)?;
    let mirrored = cx.kernel.mirror(&tool, plane.origin, plane.normal)?;
    apply_copies(cx, &operation, vec![mirrored])?;
  }
  Ok(())
}

pub fn mirror(cx: &mut Exec, step: &MirrorStep) -> StepResult<()> {
  if step.bodies.is_empty() && step.features.is_empty() {
    return Err(StepError::failed("choose bodies or features to mirror"));
  }
  let plane = cx.plane(&step.plane).map_err(|error| error.context("mirror plane"))?;
  mirror_bodies(cx, &step.bodies, &plane)?;
  mirror_features(cx, &step.features, &plane)
}

fn rotation(cx: &Exec, step: &MoveStep) -> StepResult<Option<Rotation>> {
  let Some(spec) = &step.rotation else {
    return Ok(None);
  };
  let axis = cx.axis(&spec.axis).map_err(|error| error.context("rotation axis"))?;
  let angle = cx.eval.angle(&spec.angle).map_err(|error| error.context("angle"))?;
  Ok(Some(Rotation {
    origin: axis.origin,
    axis: axis.direction,
    angle,
  }))
}

pub fn move_bodies(cx: &mut Exec, step: &MoveStep) -> StepResult<()> {
  if step.bodies.is_empty() {
    return Err(StepError::failed("choose at least one body"));
  }
  let translation = cx
    .eval
    .point(&step.translation)
    .map_err(|error| error.context("translation"))?;
  let rotation = rotation(cx, step)?;
  for body in &step.bodies {
    cx.check_cancel()?;
    let shape = cx.body_shape(*body)?;
    let moved = cx.kernel.move_shape(&shape, translation, rotation)?;
    let target = if step.copy { cx.new_body_id()? } else { *body };
    cx.set_body(target, moved);
  }
  Ok(())
}

pub fn scale(cx: &mut Exec, step: &ScaleStep) -> StepResult<()> {
  if step.bodies.is_empty() {
    return Err(StepError::failed("choose at least one body"));
  }
  let factor = cx.eval.number(&step.factor).map_err(|error| error.context("factor"))?;
  for body in &step.bodies {
    cx.check_cancel()?;
    let shape = cx.body_shape(*body)?;
    let scaled = cx.kernel.scale(&shape, [0.0; 3], factor)?;
    cx.set_body(*body, scaled);
  }
  Ok(())
}
