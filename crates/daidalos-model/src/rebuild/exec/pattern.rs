//! Patterns: copies of bodies (fused back into the body) or of the tool of earlier features.

use daidalos_kernel::{CircularPattern, RectangularPattern, Shape};

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};
use super::super::params::Count;
use super::path::sample;
use super::profile::path_curves;
use super::transform::{apply_copies, feature_tool};
use crate::document::unique_bodies;
use crate::document::{AxisRef, Expression, PathRef, PatternKind, PatternStep};

/// A pattern with every number evaluated.
enum Pattern {
  Rectangular(RectangularPattern),
  Circular(CircularPattern),
  Offsets(Vec<[f64; 3]>),
}

impl Pattern {
  /// Copies of `shape`; the first sits where the shape is.
  fn copies(&self, cx: &Exec, shape: &Shape) -> StepResult<Vec<Shape>> {
    Ok(match self {
      Self::Rectangular(pattern) => cx.kernel.rectangular_pattern(shape, pattern)?,
      Self::Circular(pattern) => cx.kernel.circular_pattern(shape, pattern)?,
      Self::Offsets(offsets) => offsets
        .iter()
        .map(|&offset| cx.kernel.move_shape(shape, offset, None))
        .collect::<Result<Vec<_>, _>>()?,
    })
  }
}

fn counted(cx: &mut Exec, count: Count, what: &str) -> usize {
  if count.clamped {
    cx.warn(format!("{what} was limited to {}", count.value));
  }
  count.value
}

/// The direction, count and spacing of one row of a rectangular pattern.
struct Row<'a> {
  direction: &'a AxisRef,
  count: &'a Expression,
  spacing: &'a Expression,
}

fn evaluate(cx: &mut Exec, kind: &PatternKind) -> StepResult<Pattern> {
  match kind {
    PatternKind::Rectangular {
      direction_a,
      count_a,
      spacing_a,
      direction_b,
      count_b,
      spacing_b,
    } => {
      let first = Row {
        direction: direction_a,
        count: count_a,
        spacing: spacing_a,
      };
      let second = direction_b.as_ref().map(|direction| Row {
        direction,
        count: count_b,
        spacing: spacing_b,
      });
      rectangular(cx, &first, second.as_ref())
    }
    PatternKind::Circular { axis, count, angle } => circular(cx, axis, count, angle),
    PatternKind::AlongPath { path, count, distance } => along_path(cx, path, count, distance.as_ref()),
  }
}

fn rectangular(cx: &mut Exec, first: &Row, second: Option<&Row>) -> StepResult<Pattern> {
  let a = cx.axis(first.direction).map_err(|error| error.context("direction"))?;
  let count_a = cx.eval.count(first.count)?;
  let mut pattern = RectangularPattern {
    direction_a: a.direction,
    count_a: counted(cx, count_a, "the first count"),
    spacing_a: cx.eval.length(first.spacing)?,
    direction_b: a.direction,
    count_b: 1,
    spacing_b: 0.0,
  };
  if let Some(row) = second {
    let b = cx
      .axis(row.direction)
      .map_err(|error| error.context("second direction"))?;
    let count_b = cx.eval.count(row.count)?;
    pattern.direction_b = b.direction;
    pattern.count_b = counted(cx, count_b, "the second count");
    pattern.spacing_b = cx.eval.length(row.spacing)?;
  }
  Ok(Pattern::Rectangular(pattern))
}

fn circular(cx: &mut Exec, axis: &AxisRef, count: &Expression, angle: &Expression) -> StepResult<Pattern> {
  let axis = cx.axis(axis).map_err(|error| error.context("axis"))?;
  let count = cx.eval.count(count)?;
  Ok(Pattern::Circular(CircularPattern {
    axis_origin: axis.origin,
    axis_direction: axis.direction,
    count: counted(cx, count, "the count"),
    angle: cx.eval.angle(angle)?,
  }))
}

fn along_path(cx: &mut Exec, path: &PathRef, count: &Expression, distance: Option<&Expression>) -> StepResult<Pattern> {
  let (plane, curves) = path_curves(cx, path)?;
  let count = cx.eval.count(count)?;
  let span = distance.map(|distance| cx.eval.length(distance)).transpose()?;
  let points = sample(&plane, &curves, counted(cx, count, "the count"), span)?;
  let first = points.first().copied().unwrap_or([0.0; 3]);
  Ok(Pattern::Offsets(
    points
      .into_iter()
      .map(|point| [0, 1, 2].map(|axis| point[axis] - first[axis]))
      .collect(),
  ))
}

fn repeat_bodies(cx: &mut Exec, step: &PatternStep, pattern: &Pattern) -> StepResult<()> {
  for body in &unique_bodies(&step.bodies) {
    cx.check_cancel()?;
    let shape = cx.body_shape(*body)?;
    let copies = pattern.copies(cx, &shape)?;
    let fused = cx.kernel.fuse_all(&copies)?;
    cx.set_body(*body, fused);
  }
  Ok(())
}

fn repeat_features(cx: &mut Exec, step: &PatternStep, pattern: &Pattern) -> StepResult<()> {
  for feature in &step.features {
    cx.check_cancel()?;
    let (tool, operation) = feature_tool(cx, *feature)?;
    let mut copies = pattern.copies(cx, &tool)?;
    let repeats = copies.split_off(1.min(copies.len()));
    apply_copies(cx, &operation, repeats)?;
  }
  Ok(())
}

pub fn run(cx: &mut Exec, step: &PatternStep) -> StepResult<()> {
  if step.bodies.is_empty() && step.features.is_empty() {
    return Err(StepError::failed("choose bodies or features to repeat"));
  }
  let pattern = evaluate(cx, &step.pattern).map_err(|error| error.context("pattern"))?;
  repeat_bodies(cx, step, &pattern)?;
  repeat_features(cx, step, &pattern)
}
