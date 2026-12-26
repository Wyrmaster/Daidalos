//! Fillet, chamfer, shell, hole and draft: features that change one body.

use daidalos_kernel::{DraftParams, HoleDepth as KernelDepth, HoleKind as KernelHole, HoleParams, Plane, Shape};

use super::super::context::Exec;
use super::super::datum::lift;
use super::super::error::{StepError, StepResult};
use super::super::vector::neg;
use crate::document::{DraftStep, EdgeDressUp, Expression, HoleDepth, HoleKind, HoleStep, ShellStep};

fn dress_edges(cx: &mut Exec, step: &EdgeDressUp, chamfer: bool) -> StepResult<()> {
  if step.edges.is_empty() {
    return Err(StepError::failed("choose at least one edge"));
  }
  let size = cx.eval.length(&step.size).map_err(|error| error.context("size"))?;
  let (shape, edges) = cx.resolve_edges(&step.edges, step.body)?;
  let result = if chamfer {
    cx.kernel.chamfer(&shape, &edges, size)?
  } else {
    cx.kernel.fillet(&shape, &edges, size)?
  };
  cx.set_body(step.body, result);
  Ok(())
}

pub fn fillet(cx: &mut Exec, step: &EdgeDressUp) -> StepResult<()> {
  dress_edges(cx, step, false)
}

pub fn chamfer(cx: &mut Exec, step: &EdgeDressUp) -> StepResult<()> {
  dress_edges(cx, step, true)
}

pub fn shell(cx: &mut Exec, step: &ShellStep) -> StepResult<()> {
  let thickness = cx
    .eval
    .length(&step.thickness)
    .map_err(|error| error.context("thickness"))?;
  let (shape, faces) = cx.resolve_faces(&step.open_faces, step.body)?;
  let result = cx.kernel.shell(&shape, &faces, thickness)?;
  cx.set_body(step.body, result);
  Ok(())
}

fn head(cx: &Exec, head: &HoleKind) -> StepResult<KernelHole> {
  match head {
    HoleKind::Simple => Ok(KernelHole::Simple),
    HoleKind::Counterbore {
      head_diameter,
      head_depth,
    } => Ok(KernelHole::Counterbore {
      head_diameter: cx.eval.length(head_diameter)?,
      head_depth: cx.eval.length(head_depth)?,
    }),
    HoleKind::Countersink { head_diameter, angle } => Ok(KernelHole::Countersink {
      head_diameter: cx.eval.length(head_diameter)?,
      angle: cx.eval.angle(angle)?,
    }),
  }
}

fn depth(cx: &Exec, depth: &HoleDepth) -> StepResult<KernelDepth> {
  match depth {
    HoleDepth::Through => Ok(KernelDepth::Through),
    HoleDepth::Distance { depth } => Ok(KernelDepth::Distance(cx.eval.length(depth)?)),
  }
}

/// The hole settings every centre shares (the position is filled in per centre).
fn template(cx: &Exec, step: &HoleStep, plane: &Plane) -> StepResult<HoleParams> {
  Ok(HoleParams {
    position: plane.origin,
    direction: neg(plane.normal),
    diameter: cx
      .eval
      .length(&step.diameter)
      .map_err(|error| error.context("diameter"))?,
    kind: head(cx, &step.head).map_err(|error| error.context("hole head"))?,
    depth: depth(cx, &step.depth).map_err(|error| error.context("hole depth"))?,
  })
}

fn drill(
  cx: &Exec,
  shape: &Shape,
  plane: &Plane,
  template: &HoleParams,
  center: &[Expression; 2],
) -> StepResult<Shape> {
  cx.check_cancel()?;
  let position = lift(plane, cx.eval.length(&center[0])?, cx.eval.length(&center[1])?);
  Ok(cx.kernel.hole(shape, &HoleParams { position, ..*template })?)
}

/// Holes go into the body, against the normal of the face; centres are measured from the centroid of the face along
/// its x direction and y direction (`normal x x`).
pub fn hole(cx: &mut Exec, step: &HoleStep) -> StepResult<()> {
  if step.centers.is_empty() {
    return Err(StepError::failed("a hole needs at least one centre"));
  }
  let (shape, faces) = cx.resolve_faces(std::slice::from_ref(&step.face), step.body)?;
  let plane = cx.kernel.face_plane(&shape, faces[0])?;
  let template = template(cx, step, &plane)?;
  let mut current: Option<Shape> = None;
  for center in &step.centers {
    let next = drill(cx, current.as_ref().unwrap_or(&shape), &plane, &template, center)?;
    current = Some(next);
  }
  if let Some(result) = current {
    cx.set_body(step.body, result);
  }
  Ok(())
}

pub fn draft(cx: &mut Exec, step: &DraftStep) -> StepResult<()> {
  if step.faces.is_empty() {
    return Err(StepError::failed("choose at least one face"));
  }
  let pull = cx.axis(&step.pull).map_err(|error| error.context("pull direction"))?;
  let neutral = cx
    .plane(&step.neutral_plane)
    .map_err(|error| error.context("neutral plane"))?;
  let angle = cx.eval.angle(&step.angle).map_err(|error| error.context("angle"))?;
  let (shape, faces) = cx.resolve_faces(&step.faces, step.body)?;
  let params = DraftParams {
    faces,
    pull_direction: pull.direction,
    angle,
    neutral_plane: neutral,
  };
  let result = cx.kernel.draft(&shape, &params)?;
  cx.set_body(step.body, result);
  Ok(())
}
