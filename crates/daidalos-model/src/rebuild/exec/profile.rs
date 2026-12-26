//! From the profiles of a sketch to kernel faces, and from sketch entities to kernel curves.

use std::f64::consts::TAU;

use daidalos_kernel::{Plane, ProfileCurve as KernelCurve, Shape};
use daidalos_sketch::{EntityId, EntityKind, Profile, ProfileCurve, ProfileLoop, ProfileShape, Sketch};

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};
use super::super::model::SketchOutput;
use crate::document::{PathRef, ProfileRef};

fn curve(curve: &ProfileCurve) -> KernelCurve {
  match curve.shape {
    ProfileShape::Line { start, end } => KernelCurve::Line {
      start: [start.0, start.1],
      end: [end.0, end.1],
    },
    ProfileShape::Arc {
      center,
      radius,
      start_angle,
      sweep,
    } => arc(center, radius, start_angle, sweep),
  }
}

fn arc(center: (f64, f64), radius: f64, start_angle: f64, sweep: f64) -> KernelCurve {
  let center = [center.0, center.1];
  if sweep.abs() >= TAU - 1e-9 {
    KernelCurve::Circle { center, radius }
  } else if sweep > 0.0 {
    KernelCurve::Arc {
      center,
      radius,
      start_angle,
      end_angle: start_angle + sweep,
    }
  } else {
    KernelCurve::Arc {
      center,
      radius,
      start_angle: start_angle + sweep,
      end_angle: start_angle,
    }
  }
}

fn curves(outline: &ProfileLoop) -> Vec<KernelCurve> {
  outline.curves.iter().map(curve).collect()
}

fn find(output: &SketchOutput, id: u64) -> Option<&Profile> {
  output.profiles.iter().find(|profile| profile.id.value() == id)
}

/// The kernel face of a profile of a sketch step.
pub fn profile_face(cx: &Exec, reference: &ProfileRef) -> StepResult<Shape> {
  let output = cx.sketch_of(reference.sketch)?;
  let profile = find(&output, reference.profile).ok_or_else(|| {
    StepError::failed(format!(
      "profile {} does not exist in sketch {} any more (it has {} profiles)",
      reference.profile,
      cx.step_name(reference.sketch),
      output.profiles.len()
    ))
  })?;
  let holes: Vec<Vec<KernelCurve>> = profile.holes.iter().map(curves).collect();
  Ok(
    cx.kernel
      .build_profile(&output.plane, &curves(&profile.outer), &holes)?,
  )
}

/// The plane of the sketch a profile belongs to.
pub fn profile_plane(cx: &Exec, reference: &ProfileRef) -> StepResult<Plane> {
  Ok(cx.sketch_of(reference.sketch)?.plane)
}

fn angle_of(center: (f64, f64), point: (f64, f64)) -> f64 {
  (point.1 - center.1).atan2(point.0 - center.0)
}

fn line_curve(sketch: &Sketch, a: EntityId, b: EntityId) -> StepResult<KernelCurve> {
  Ok(KernelCurve::Line {
    start: point_array(sketch, a)?,
    end: point_array(sketch, b)?,
  })
}

fn arc_curve(sketch: &Sketch, id: EntityId, center: EntityId, ends: [EntityId; 2]) -> StepResult<KernelCurve> {
  let c = sketch.point(center)?;
  let start_angle = angle_of(c, sketch.point(ends[0])?);
  let mut end_angle = angle_of(c, sketch.point(ends[1])?);
  if end_angle <= start_angle {
    end_angle += TAU;
  }
  Ok(KernelCurve::Arc {
    center: [c.0, c.1],
    radius: sketch.radius(id)?,
    start_angle,
    end_angle,
  })
}

/// The kernel curve of a sketch entity (line, circle or arc).
fn entity_curve(sketch: &Sketch, index: usize) -> StepResult<KernelCurve> {
  let (id, entity) = sketch
    .entities()
    .find(|(id, _)| id.index() == index)
    .ok_or_else(|| StepError::failed(format!("entity {index} does not exist in the sketch")))?;
  match entity.kind {
    EntityKind::Line { a, b } => line_curve(sketch, a, b),
    EntityKind::Circle { center, .. } => Ok(KernelCurve::Circle {
      center: point_array(sketch, center)?,
      radius: sketch.radius(id)?,
    }),
    EntityKind::Arc { center, start, end, .. } => arc_curve(sketch, id, center, [start, end]),
    _ => Err(StepError::failed(format!(
      "entity {index} is not a line, circle or arc, so it cannot be part of a path"
    ))),
  }
}

fn point_array(sketch: &Sketch, id: EntityId) -> StepResult<[f64; 2]> {
  let (x, y) = sketch.point(id)?;
  Ok([x, y])
}

/// The curves of a path in the plane of its sketch.
pub fn path_curves(cx: &Exec, path: &PathRef) -> StepResult<(Plane, Vec<KernelCurve>)> {
  let output = cx.sketch_of(path.sketch)?;
  if path.entities.is_empty() {
    return Err(StepError::failed("a path needs at least one curve"));
  }
  let curves = path
    .entities
    .iter()
    .map(|&index| entity_curve(&output.sketch, index))
    .collect::<StepResult<Vec<_>>>()?;
  Ok((output.plane, curves))
}
