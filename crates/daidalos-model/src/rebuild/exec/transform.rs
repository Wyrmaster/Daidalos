//! Mirror, move (and copy) and scale.

use std::collections::BTreeSet;
use std::sync::Arc;

use daidalos_kernel::{BooleanOp, Plane, Rotation, Shape};

use crate::mesh::MeshData;

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};
use super::super::model::ToolRecord;
use super::feature::{boolean_of, combine_into};
use crate::document::{BodyId, MirrorStep, MoveStep, Operation, ScaleCentre, ScaleStep, StepId};

/// The bodies of a step without repeats, in the order of their first mention: a body listed twice is processed once.
pub fn unique_bodies(bodies: &[BodyId]) -> Vec<BodyId> {
  let mut seen = BTreeSet::new();
  bodies.iter().copied().filter(|body| seen.insert(*body)).collect()
}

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
  mirror_bodies(cx, &unique_bodies(&step.bodies), &plane)?;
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

fn mesh_failed(error: impl std::fmt::Display) -> StepError {
  StepError::failed(error.to_string())
}

fn mesh_of(cx: &Exec, body: BodyId) -> StepResult<Arc<MeshData>> {
  cx.meshes.get(&body).cloned().ok_or_else(|| {
    StepError::failed(format!(
      "{} does not exist at this point of the timeline",
      cx.body_name(body)
    ))
  })
}

fn move_mesh(
  cx: &mut Exec,
  body: BodyId,
  translation: [f64; 3],
  rotation: Option<Rotation>,
  copy: bool,
) -> StepResult<()> {
  if copy {
    return Err(StepError::failed("a mesh body cannot be copied"));
  }
  let mesh = mesh_of(cx, body)?;
  let turned = match rotation {
    Some(turn) => mesh.rotated(turn.origin, turn.axis, turn.angle).map_err(mesh_failed)?,
    None => (*mesh).clone(),
  };
  let moved = turned.translated(translation).map_err(mesh_failed)?;
  cx.meshes.insert(body, Arc::new(moved));
  Ok(())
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
  for body in &unique_bodies(&step.bodies) {
    cx.check_cancel()?;
    if cx.meshes.contains_key(body) {
      move_mesh(cx, *body, translation, rotation, step.copy)?;
    } else {
      move_solid(cx, *body, translation, rotation, step.copy)?;
    }
  }
  Ok(())
}

fn move_solid(
  cx: &mut Exec,
  body: BodyId,
  translation: [f64; 3],
  rotation: Option<Rotation>,
  copy: bool,
) -> StepResult<()> {
  let shape = cx.body_shape(body)?;
  let moved = cx.kernel.move_shape(&shape, translation, rotation)?;
  let target = if copy { cx.new_body_id()? } else { body };
  cx.set_body(target, moved);
  Ok(())
}

/// The factors the dialog allows: a thousandth up to a thousand times.
const SCALE_RANGE: std::ops::RangeInclusive<f64> = 1e-3..=1e3;

/// A scale factor; a step loaded from a file is held to the range of the dialog.
fn scale_factor(cx: &Exec, expression: &crate::document::Expression, name: &str) -> StepResult<f64> {
  let value = cx.eval.number(expression).map_err(|error| error.context(name))?;
  if SCALE_RANGE.contains(&value) {
    Ok(value)
  } else {
    Err(StepError::failed(format!(
      "the {name} must be between 0.001 and 1000, not {value}"
    )))
  }
}

/// The factors of a scale: one per axis, or the single factor three times.
fn scale_factors(cx: &Exec, step: &ScaleStep) -> StepResult<[f64; 3]> {
  match &step.factors {
    Some([x, y, z]) => Ok([
      scale_factor(cx, x, "x factor")?,
      scale_factor(cx, y, "y factor")?,
      scale_factor(cx, z, "z factor")?,
    ]),
    None => Ok([scale_factor(cx, &step.factor, "factor")?; 3]),
  }
}

/// The common centre of the bounding boxes of the bodies (solids and meshes).
fn common_centre(cx: &Exec, bodies: &[BodyId]) -> StepResult<[f64; 3]> {
  let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
  for body in bodies {
    let bounds = if cx.meshes.contains_key(body) {
      mesh_of(cx, *body)?.bounds()
    } else {
      cx.kernel.bounding_box(cx.body_shape(*body)?.as_ref())?
    };
    for axis in 0..3 {
      min[axis] = min[axis].min(bounds.min[axis]);
      max[axis] = max[axis].max(bounds.max[axis]);
    }
  }
  Ok(std::array::from_fn(|axis| (min[axis] + max[axis]) / 2.0))
}

/// The point that stays where it is.
fn scale_centre(cx: &Exec, step: &ScaleStep) -> StepResult<[f64; 3]> {
  match &step.centre {
    ScaleCentre::Origin => Ok([0.0; 3]),
    ScaleCentre::BodyCentre => common_centre(cx, &step.bodies),
    ScaleCentre::Point { point } => cx.eval.point(point).map_err(|error| error.context("scale about")),
    ScaleCentre::Face { face } => {
      let body = face.body.or_else(|| step.bodies.first().copied());
      let body = body.ok_or_else(|| StepError::failed("choose at least one body"))?;
      let (shape, indices) = cx.resolve_faces(std::slice::from_ref(face), body)?;
      Ok(cx.kernel.face_info(&shape, indices[0])?.centroid)
    }
  }
}

fn scale_body(cx: &mut Exec, body: BodyId, centre: [f64; 3], factors: [f64; 3]) -> StepResult<()> {
  if cx.meshes.contains_key(&body) {
    let scaled = mesh_of(cx, body)?.scaled_about(centre, factors).map_err(mesh_failed)?;
    cx.meshes.insert(body, Arc::new(scaled));
    return Ok(());
  }
  let shape = cx.body_shape(body)?;
  let scaled = if factors[0] == factors[1] && factors[1] == factors[2] {
    cx.kernel.scale(&shape, centre, factors[0])?
  } else {
    cx.kernel.scale_axes(&shape, centre, factors)?
  };
  cx.set_body(body, scaled);
  Ok(())
}

pub fn scale(cx: &mut Exec, step: &ScaleStep) -> StepResult<()> {
  if step.bodies.is_empty() {
    return Err(StepError::failed("choose at least one body"));
  }
  let factors = scale_factors(cx, step)?;
  let centre = scale_centre(cx, step)?;
  for body in &unique_bodies(&step.bodies) {
    cx.check_cancel()?;
    scale_body(cx, *body, centre, factors)?;
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn unique_bodies_keeps_the_first_mention_in_order() {
    let ids = [BodyId(3), BodyId(1), BodyId(3), BodyId(2), BodyId(1)];
    assert_eq!(unique_bodies(&ids), vec![BodyId(3), BodyId(1), BodyId(2)]);
    assert!(unique_bodies(&[]).is_empty());
  }
}
