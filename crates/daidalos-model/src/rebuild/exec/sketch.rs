//! Sketch steps: build the sketch from its stored data, apply the dimensions driven by expressions, solve it and find
//! its profiles.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use daidalos_kernel::Plane;
use daidalos_sketch::{
  Constraint, ConstraintId, Dimension, ProfileOptions, ProjectedCurve, Sketch, SolveOptions, SolveStatus,
};

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};
use super::super::model::{Datum, Projection, SketchOutput};
use super::project::Projector;
use crate::document::{DimensionBinding, SketchStep};

pub fn run(cx: &mut Exec, step: &SketchStep) -> StepResult<()> {
  let plane = cx.plane(&step.plane).map_err(|error| error.context("sketch plane"))?;
  let projected = project_edges(cx, plane, step)?;
  let mut sketch = Sketch::from_data(&step.sketch)?;
  apply_bindings(cx, &mut sketch, &step.bindings)?;
  let report = sketch.solve(&SolveOptions::default())?;
  if report.status != SolveStatus::Converged {
    return Err(StepError::failed(format!(
      "the sketch constraints cannot be solved ({:?}, residual {:.3e})",
      report.status, report.residual
    )));
  }
  let projections = add_projections(&mut sketch, projected)?;
  let profiles = sketch.profiles(&ProfileOptions::default())?;
  cx.datum = Datum::Sketch(Arc::new(SketchOutput {
    plane,
    sketch,
    profiles,
    projections,
  }));
  Ok(())
}

/// The curves of every projected edge, by the position of the edge in the step.
fn project_edges(cx: &Exec, plane: Plane, step: &SketchStep) -> StepResult<Vec<Vec<ProjectedCurve>>> {
  let mut projector = Projector::new(cx, plane);
  let located = cx.locate_edges(&step.projected_edges);
  located
    .into_iter()
    .enumerate()
    .map(|(number, found)| projector.project(number, found))
    .collect()
}

/// Adds the projected curves to the solved sketch (they are reference geometry: nothing constrains them, the solver
/// never saw them) and remembers which entities belong to which edge.
fn add_projections(sketch: &mut Sketch, projected: Vec<Vec<ProjectedCurve>>) -> StepResult<Vec<Projection>> {
  let mut projections = Vec::new();
  for (source, curves) in projected.into_iter().enumerate() {
    let entities = sketch.add_projected(&curves)?;
    projections.push(Projection {
      source,
      curves,
      entities,
    });
  }
  Ok(projections)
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
