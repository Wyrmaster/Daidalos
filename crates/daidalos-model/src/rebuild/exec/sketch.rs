//! Sketch steps: build the sketch from its stored data, apply the dimensions driven by expressions, solve it and find
//! its profiles.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use daidalos_sketch::{Constraint, ConstraintId, Dimension, ProfileOptions, Sketch, SolveOptions, SolveStatus};

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};
use super::super::model::{Datum, SketchOutput};
use crate::document::{DimensionBinding, SketchStep};

pub fn run(cx: &mut Exec, step: &SketchStep) -> StepResult<()> {
  let plane = cx.plane(&step.plane).map_err(|error| error.context("sketch plane"))?;
  for edge in &step.projected_edges {
    cx.locate_edge(edge).map_err(|error| error.context("projected edge"))?;
  }
  let mut sketch = Sketch::from_data(&step.sketch)?;
  apply_bindings(cx, &mut sketch, &step.bindings)?;
  let report = sketch.solve(&SolveOptions::default())?;
  if report.status != SolveStatus::Converged {
    return Err(StepError::failed(format!(
      "the sketch constraints cannot be solved ({:?}, residual {:.3e})",
      report.status, report.residual
    )));
  }
  let profiles = sketch.profiles(&ProfileOptions::default())?;
  cx.datum = Datum::Sketch(Arc::new(SketchOutput {
    plane,
    sketch,
    profiles,
  }));
  Ok(())
}

/// The dimension constraints by index, with whether they hold an angle.
fn dimensions(sketch: &Sketch, bindings: &[DimensionBinding]) -> HashMap<usize, (ConstraintId, bool)> {
  let wanted: HashSet<usize> = bindings.iter().map(|binding| binding.constraint).collect();
  sketch
    .constraints()
    .filter(|(id, _)| wanted.contains(&id.index()))
    .filter_map(|(id, constraint)| match constraint {
      Constraint::Dimension(dimension) => Some((id.index(), (id, matches!(dimension, Dimension::Angle { .. })))),
      _ => None,
    })
    .collect()
}

fn apply_bindings(cx: &Exec, sketch: &mut Sketch, bindings: &[DimensionBinding]) -> StepResult<()> {
  if bindings.is_empty() {
    return Ok(());
  }
  let dimensions = dimensions(sketch, bindings);
  for binding in bindings {
    let &(id, is_angle) = dimensions
      .get(&binding.constraint)
      .ok_or_else(|| StepError::failed(format!("constraint {} is not a dimension", binding.constraint)))?;
    let value = if is_angle {
      cx.eval.angle(&binding.expression)?
    } else {
      cx.eval.length(&binding.expression)?
    };
    sketch.set_dimension_value(id, value)?;
  }
  Ok(())
}
