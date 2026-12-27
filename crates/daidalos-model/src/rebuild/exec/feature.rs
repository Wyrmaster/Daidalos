//! Extrude, revolve, sweep and loft: build a tool solid from profiles and apply it with an [`Operation`].

use std::sync::Arc;

use daidalos_kernel::{BodyOperation, BooleanOp, ExtrudeParams, Plane, RevolveParams, Shape, THROUGH_ALL_DISTANCE};
use daidalos_kernel::{Extent as KernelExtent, LoftMode as KernelLoft, SweepFrame as KernelFrame};

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};
use super::super::model::ToolRecord;
use super::super::vector::{dot, sub};
use super::profile::{path_curves, profile_face, profile_plane};
use crate::document::{
  BodyId, Extent, ExtentTarget, ExtrudeStep, LoftMode, LoftStep, Operation, ProfileRef, RevolveStep, SweepFrame,
  SweepStep,
};

/// The target and boolean of an operation; `None` for a new body.
pub fn boolean_of(operation: &Operation) -> Option<(BodyId, BooleanOp)> {
  match operation {
    Operation::NewBody => None,
    Operation::Join { target } => Some((*target, BooleanOp::Join)),
    Operation::Cut { target } => Some((*target, BooleanOp::Cut)),
    Operation::Intersect { target } => Some((*target, BooleanOp::Intersect)),
  }
}

/// Combines `tool` into the current shape of `target`.
pub fn combine_into(cx: &mut Exec, target: BodyId, tool: &Shape, operation: BooleanOp) -> StepResult<()> {
  let shape = cx.body_shape(target)?;
  let result = cx.kernel.combine(&shape, tool, operation)?;
  cx.set_body(target, result);
  Ok(())
}

/// Applies a tool solid: as a new body, or joined, cut or intersected with the target. The tool is kept for patterns.
pub fn finish(cx: &mut Exec, tool: Shape, operation: &Operation) -> StepResult<()> {
  let tool = Arc::new(tool);
  match boolean_of(operation) {
    None => {
      let id = cx.new_body_id()?;
      cx.bodies.insert(id, Arc::clone(&tool));
    }
    Some((target, boolean)) => combine_into(cx, target, &tool, boolean)?,
  }
  cx.tool = Some(ToolRecord {
    shape: tool,
    operation: operation.clone(),
  });
  Ok(())
}

/// One solid from several: the shape itself, or all of them fused.
fn fuse(cx: &Exec, mut tools: Vec<Shape>) -> StepResult<Shape> {
  match tools.len() {
    1 => Ok(tools.remove(0)),
    _ => Ok(cx.kernel.fuse_all(&tools)?),
  }
}

fn faces(cx: &Exec, profiles: &[ProfileRef]) -> StepResult<Vec<Shape>> {
  if profiles.is_empty() {
    return Err(StepError::failed("choose at least one profile"));
  }
  profiles
    .iter()
    .map(|profile| {
      cx.check_cancel()?;
      profile_face(cx, profile)
    })
    .collect()
}

pub fn extrude(cx: &mut Exec, step: &ExtrudeStep) -> StepResult<()> {
  let mut tools = Vec::new();
  for profile in &step.profiles {
    cx.check_cancel()?;
    let face = profile_face(cx, profile)?;
    let plane = profile_plane(cx, profile)?;
    let params = ExtrudeParams {
      extent: reversed(extent(cx, &step.extent, &plane, &face)?, step.reverse, step.symmetric),
      symmetric: step.symmetric,
    };
    tools.push(cx.kernel.extrude(&face, &params, BodyOperation::NewBody, None)?);
  }
  if tools.is_empty() {
    return Err(StepError::failed("choose at least one profile"));
  }
  let tool = fuse(cx, tools)?;
  finish(cx, tool, &step.operation)
}

/// A distance goes against the profile normal when the step is reversed. So does "through all", unless it is symmetric: a
/// symmetric through-all reaches the same distance to both sides, so reversing it changes nothing and its reach stays whole.
fn reversed(extent: KernelExtent, reverse: bool, symmetric: bool) -> KernelExtent {
  match extent {
    KernelExtent::Distance(distance) if reverse => KernelExtent::Distance(-distance),
    KernelExtent::ThroughAll if reverse && !symmetric => KernelExtent::Distance(-THROUGH_ALL_DISTANCE),
    other => other,
  }
}

fn extent(cx: &Exec, extent: &Extent, plane: &Plane, face: &Shape) -> StepResult<KernelExtent> {
  match extent {
    Extent::Distance { distance } => Ok(KernelExtent::Distance(
      cx.eval.length(distance).map_err(|error| error.context("distance"))?,
    )),
    Extent::ThroughAll => Ok(KernelExtent::ThroughAll),
    Extent::ToObject { target } => object_distance(cx, target, plane, face).map(KernelExtent::Distance),
  }
}

/// The signed distance along the sketch normal from the profile to the object the extrusion ends at.
fn object_distance(cx: &Exec, target: &ExtentTarget, plane: &Plane, face: &Shape) -> StepResult<f64> {
  match target {
    ExtentTarget::Plane { plane: target } => plane_distance(plane, &cx.plane(target)?),
    ExtentTarget::Face { face: target } => {
      let (shape, index) = cx.locate_face(target)?;
      match cx.kernel.face_plane(&shape, index) {
        Ok(target) => plane_distance(plane, &target),
        Err(_) => shape_distance(cx, plane, face, &shape),
      }
    }
    ExtentTarget::Body { body } => {
      let shape = cx.body_shape(*body)?;
      shape_distance(cx, plane, face, &shape)
    }
  }
}

fn plane_distance(from: &Plane, to: &Plane) -> StepResult<f64> {
  if dot(from.normal, to.normal).abs() < 1.0 - 1e-6 {
    return Err(StepError::failed(
      "the target plane is not parallel to the plane of the sketch",
    ));
  }
  let distance = dot(sub(to.origin, from.origin), from.normal);
  if distance.abs() < 1e-9 {
    return Err(StepError::failed("the target lies in the plane of the sketch"));
  }
  Ok(distance)
}

fn shape_distance(cx: &Exec, plane: &Plane, face: &Shape, target: &Shape) -> StepResult<f64> {
  let found = cx.kernel.distance(face, target)?;
  if found.distance <= 1e-9 {
    return Err(StepError::failed("the profile already touches the target"));
  }
  let forward = dot(sub(found.point_b, found.point_a), plane.normal) >= 0.0;
  Ok(if forward { found.distance } else { -found.distance })
}

pub fn revolve(cx: &mut Exec, step: &RevolveStep) -> StepResult<()> {
  let axis = cx.axis(&step.axis).map_err(|error| error.context("axis"))?;
  let params = RevolveParams {
    axis_origin: axis.origin,
    axis_direction: axis.direction,
    angle: cx.eval.angle(&step.angle).map_err(|error| error.context("angle"))?,
  };
  let mut tools = Vec::new();
  for face in faces(cx, &step.profiles)? {
    cx.check_cancel()?;
    tools.push(cx.kernel.revolve(&face, &params, BodyOperation::NewBody, None)?);
  }
  let tool = fuse(cx, tools)?;
  finish(cx, tool, &step.operation)
}

pub fn sweep(cx: &mut Exec, step: &SweepStep) -> StepResult<()> {
  let face = profile_face(cx, &step.profile)?;
  let (plane, curves) = path_curves(cx, &step.path)?;
  let path = cx
    .kernel
    .build_wire(&plane, &curves)
    .map_err(|error| StepError::from(error).context("path"))?;
  let frame = match step.frame {
    SweepFrame::Frenet => KernelFrame::Frenet,
    SweepFrame::CorrectedFrenet => KernelFrame::CorrectedFrenet,
    SweepFrame::Fixed => KernelFrame::Fixed,
  };
  let tool = cx.kernel.sweep(&face, &path, frame, BodyOperation::NewBody, None)?;
  finish(cx, tool, &step.operation)
}

pub fn loft(cx: &mut Exec, step: &LoftStep) -> StepResult<()> {
  if step.profiles.len() < 2 {
    return Err(StepError::failed("a loft needs at least two profiles"));
  }
  let faces = faces(cx, &step.profiles)?;
  let references: Vec<&Shape> = faces.iter().collect();
  let mode = match step.mode {
    LoftMode::Smooth => KernelLoft::Smooth,
    LoftMode::Ruled => KernelLoft::Ruled,
  };
  let tool = cx.kernel.loft(&references, mode, BodyOperation::NewBody, None)?;
  finish(cx, tool, &step.operation)
}
