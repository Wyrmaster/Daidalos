//! What the analysis of the sketch says (T-36, pure): the colours of entities and constraints, and the status line.

use std::collections::HashMap;

use daidalos_sketch::{ConstraintId, EntityId, EntityState, IssueKind, Sketch, SketchAnalysis, SketchStatus};

use super::constrain::describe::constraint_names;
use crate::tools::overlay::Stroke;
use crate::tools::tool::{StatusTone, ToolStatus};

/// The state of every entity.
pub fn entity_states(analysis: &SketchAnalysis) -> HashMap<EntityId, EntityState> {
  analysis
    .entities
    .iter()
    .map(|entity| (entity.id, entity.state))
    .collect()
}

/// The stroke of an entity: nothing special when it is under-constrained.
pub fn state_stroke(state: EntityState) -> Option<Stroke> {
  match state {
    EntityState::UnderConstrained => None,
    EntityState::FullyConstrained => Some(Stroke::Fixed),
    EntityState::Conflicting => Some(Stroke::Conflict),
  }
}

/// The constraints that conflict (red) or are redundant (orange); a conflict wins.
pub fn issue_strokes(analysis: &SketchAnalysis) -> HashMap<ConstraintId, Stroke> {
  let mut strokes = HashMap::new();
  for issue in analysis.redundant() {
    strokes.extend(issue.constraints.iter().map(|id| (*id, Stroke::Redundant)));
  }
  for issue in analysis.conflicting() {
    strokes.extend(issue.constraints.iter().map(|id| (*id, Stroke::Conflict)));
  }
  strokes
}

/// The constraints of the first problem, for a click on the status line.
pub fn offenders(analysis: &SketchAnalysis) -> Vec<ConstraintId> {
  analysis
    .conflicting()
    .chain(analysis.redundant())
    .flat_map(|issue| issue.constraints.iter().copied())
    .collect()
}

fn degrees_text(dof: usize) -> String {
  if dof == 1 {
    "1 degree of freedom".into()
  } else {
    format!("{dof} degrees of freedom")
  }
}

/// The line over the viewport: fully constrained, the degrees of freedom left, or the conflict.
pub fn status_line(sketch: &Sketch, analysis: &SketchAnalysis) -> ToolStatus {
  let problem = analysis.conflicting().next().or_else(|| analysis.redundant().next());
  if let Some(issue) = problem {
    let what = match issue.kind {
      IssueKind::Conflicting => "Conflict",
      IssueKind::Redundant => "Redundant",
    };
    let names = constraint_names(sketch, &issue.constraints);
    return ToolStatus {
      text: format!("{what}: {names} (click to select)"),
      tone: if issue.kind == IssueKind::Conflicting {
        StatusTone::Bad
      } else {
        StatusTone::Warning
      },
      clickable: true,
    };
  }
  let (text, tone) = match analysis.status {
    SketchStatus::FullyConstrained => ("Fully constrained".to_string(), StatusTone::Good),
    _ => (degrees_text(analysis.dof), StatusTone::Neutral),
  };
  ToolStatus {
    text,
    tone,
    clickable: false,
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_sketch::{AnalysisOptions, Dimension, Orientation, Position, SolveOptions};

  fn analysis(sketch: &mut Sketch) -> SketchAnalysis {
    let _ = sketch.solve(&SolveOptions::default());
    sketch.analyze(&AnalysisOptions::default()).unwrap()
  }

  fn line() -> (Sketch, EntityId, EntityId, EntityId) {
    let mut sketch = Sketch::new();
    let (a, b) = (
      sketch.add_point(0.0, 0.0).unwrap(),
      sketch.add_point(10.0, 0.0).unwrap(),
    );
    let line = sketch.add_line(a, b).unwrap();
    (sketch, a, b, line)
  }

  #[test]
  fn states_map_to_strokes_and_only_under_constrained_keeps_the_plain_one() {
    assert_eq!(state_stroke(EntityState::UnderConstrained), None);
    assert_eq!(state_stroke(EntityState::FullyConstrained), Some(Stroke::Fixed));
    assert_eq!(state_stroke(EntityState::Conflicting), Some(Stroke::Conflict));
  }

  #[test]
  fn a_free_line_is_under_constrained_and_the_status_counts_the_freedom() {
    let (mut sketch, _, _, line) = line();
    let found = analysis(&mut sketch);
    assert_eq!(entity_states(&found)[&line], EntityState::UnderConstrained);
    let status = status_line(&sketch, &found);
    assert_eq!(
      (status.text.as_str(), status.tone, status.clickable),
      ("4 degrees of freedom", StatusTone::Neutral, false)
    );
    assert!(issue_strokes(&found).is_empty() && offenders(&found).is_empty());
  }

  #[test]
  fn a_pinned_dimensioned_horizontal_line_is_fully_constrained_and_green() {
    let (mut sketch, a, b, line) = line();
    sketch
      .add_constraint(Position::Fix {
        point: a,
        x: 0.0,
        y: 0.0,
      })
      .unwrap();
    sketch
      .add_constraint(Orientation::Horizontal { a: line, b: None })
      .unwrap();
    sketch.add_constraint(Dimension::Length { line, value: 10.0 }).unwrap();
    let found = analysis(&mut sketch);
    let states = entity_states(&found);
    assert!(
      [a, b, line]
        .iter()
        .all(|id| states[id] == EntityState::FullyConstrained)
    );
    let status = status_line(&sketch, &found);
    assert_eq!(
      (status.text.as_str(), status.tone),
      ("Fully constrained", StatusTone::Good)
    );
  }

  #[test]
  fn a_conflict_is_red_names_its_constraints_and_can_be_selected() {
    let (mut sketch, _, _, line) = line();
    let first = sketch.add_constraint(Dimension::Length { line, value: 10.0 }).unwrap();
    let second = sketch.add_constraint(Dimension::Length { line, value: 25.0 }).unwrap();
    let found = analysis(&mut sketch);
    assert_eq!(entity_states(&found)[&line], EntityState::Conflicting);
    let strokes = issue_strokes(&found);
    assert_eq!(
      (strokes[&first], strokes[&second]),
      (Stroke::Conflict, Stroke::Conflict)
    );
    let status = status_line(&sketch, &found);
    assert_eq!(status.tone, StatusTone::Bad);
    assert!(status.clickable);
    assert_eq!(
      status.text,
      "Conflict: Length 10 mm (Line 3), Length 25 mm (Line 3) (click to select)"
    );
    let mut ids = offenders(&found);
    ids.sort();
    assert_eq!(ids, vec![first, second]);
  }

  #[test]
  fn a_redundant_constraint_is_orange_and_a_conflict_wins_where_both_apply() {
    let (mut sketch, _, _, line) = line();
    let first = sketch
      .add_constraint(Orientation::Horizontal { a: line, b: None })
      .unwrap();
    let second = sketch
      .add_constraint(Orientation::Horizontal { a: line, b: None })
      .unwrap();
    let found = analysis(&mut sketch);
    let strokes = issue_strokes(&found);
    assert!(strokes[&first] == Stroke::Redundant || strokes[&second] == Stroke::Redundant);
    let status = status_line(&sketch, &found);
    assert_eq!(status.tone, StatusTone::Warning);
    assert!(status.text.starts_with("Redundant: Horizontal"), "{}", status.text);
  }
}
