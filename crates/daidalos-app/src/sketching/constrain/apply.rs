//! Adding constraints to the working sketch (pure): solve, analyse, and refuse when the new constraints contradict the
//! sketch (a conflict) or repeat what it already says (redundant). A refusal names the constraints and leaves the sketch as
//! it was.

use daidalos_sketch::{
  AnalysisOptions, Constraint, ConstraintId, EntityId, EntityKind, IssueKind, Sketch, SketchAnalysis, SolveOptions,
  SolveStatus,
};

use super::describe::{constraint_names, entity_name};
use crate::sketching::geom::distance;

/// Why constraints were refused: the text for the user and the constraints of the sketch that are involved (they are shown
/// as selected).
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
  pub message: String,
  pub offenders: Vec<ConstraintId>,
}

impl From<String> for Refusal {
  fn from(message: String) -> Self {
    Self {
      message,
      offenders: Vec::new(),
    }
  }
}

/// What the sketch looks like after a change: the solved status and the analysis.
pub fn analyse(sketch: &Sketch) -> Option<SketchAnalysis> {
  sketch.analyze(&AnalysisOptions::default()).ok()
}

/// The refusal for the new constraints, from the analysis: the issues that name one of them.
fn issue_message(sketch: &Sketch, analysis: &SketchAnalysis, added: &[ConstraintId]) -> Option<Refusal> {
  let issue = analysis
    .issues
    .iter()
    .find(|issue| issue.constraints.iter().any(|id| added.contains(id)))?;
  let names = constraint_names(sketch, &issue.constraints);
  let message = match issue.kind {
    IssueKind::Conflicting => format!("Conflict: {names} cannot all hold. Remove one of them or change a dimension."),
    IssueKind::Redundant => format!("Redundant: {names} already follow from each other, so nothing was added."),
  };
  Some(Refusal {
    message,
    offenders: issue
      .constraints
      .iter()
      .copied()
      .filter(|id| !added.contains(id))
      .collect(),
  })
}

fn add_all(sketch: &mut Sketch, constraints: &[Constraint]) -> Result<Vec<ConstraintId>, Refusal> {
  constraints
    .iter()
    .map(|constraint| {
      sketch
        .add_constraint(*constraint)
        .map_err(|error| Refusal::from(error.to_string()))
    })
    .collect()
}

/// A line shorter than this (mm) is a point.
pub const COLLAPSED: f64 = 1e-4;

/// The lines that are collapsed to a point in `sketch` and were not in `before`: constraints like parallel and
/// perpendicular on the same pair are met by a line that is a point, which is no use to anyone.
fn collapsed(before: &Sketch, sketch: &Sketch) -> Vec<EntityId> {
  let length = |sketch: &Sketch, ends: (EntityId, EntityId)| {
    sketch
      .point(ends.0)
      .ok()
      .zip(sketch.point(ends.1).ok())
      .map_or(f64::INFINITY, |(a, b)| distance(a, b))
  };
  sketch
    .entities()
    .filter_map(|(id, entity)| match entity.kind {
      EntityKind::Line { a, b } => Some((id, (a, b))),
      _ => None,
    })
    .filter(|(_, ends)| length(sketch, *ends) < COLLAPSED && length(before, *ends) >= COLLAPSED)
    .map(|(id, _)| id)
    .collect()
}

/// The reason the sketch is not fine after adding `added`: a conflict or redundancy that names them, or a solver that did not
/// converge.
fn problem(sketch: &mut Sketch, added: &[ConstraintId]) -> Result<(), Refusal> {
  let report = sketch
    .solve(&SolveOptions::default())
    .map_err(|error| Refusal::from(error.to_string()))?;
  if let Some(analysis) = analyse(sketch)
    && let Some(refusal) = issue_message(sketch, &analysis, added)
  {
    return Err(refusal);
  }
  if report.status == SolveStatus::Converged {
    Ok(())
  } else {
    Err(String::from("The constraints of the sketch cannot all be met.").into())
  }
}

/// Adds the constraints and solves. On a problem the sketch is as it was and the message says what is wrong; on success the
/// ids of the new constraints are returned.
pub fn apply(sketch: &mut Sketch, constraints: &[Constraint]) -> Result<Vec<ConstraintId>, Refusal> {
  let backup = sketch.clone();
  let outcome = add_all(sketch, constraints).and_then(|added| {
    problem(sketch, &added)?;
    match collapsed(&backup, sketch).first() {
      None => Ok(added),
      Some(line) => Err(Refusal::from(format!(
        "Conflict: {} would collapse {} to a point.",
        constraint_names(sketch, &added),
        entity_name(sketch, *line)
      ))),
    }
  });
  if outcome.is_err() {
    *sketch = backup;
  }
  outcome
}

/// Changes the value of a dimension and solves; the same refusal as `apply`, and the sketch is as it was on a problem.
pub fn revalue(sketch: &mut Sketch, id: ConstraintId, value: f64) -> Result<(), Refusal> {
  let backup = sketch.clone();
  let outcome = sketch
    .set_dimension_value(id, value)
    .map_err(|error| Refusal::from(error.to_string()))
    .and_then(|()| problem(sketch, &[id]));
  if outcome.is_err() {
    *sketch = backup;
  }
  outcome
}
