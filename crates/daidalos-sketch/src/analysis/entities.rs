//! Turns the per-cluster outcomes into the sketch-wide analysis: totals, entity states and user-facing issues.

use std::collections::BTreeSet;

use super::cluster::{ClusterOutcome, RawIssue, ids};
use super::{
  ClusterAnalysis, ConstraintIssue, EntityAnalysis, EntityState, FREE_THRESHOLD, IssueKind, SketchAnalysis,
  SketchStatus,
};
use crate::entity::{EntityId, EntityKind};
use crate::sketch::Sketch;

/// The parameter indices an entity is made of: its own coordinates or radius and those of the points it uses.
pub(crate) fn entity_params(sketch: &Sketch, kind: &EntityKind) -> Vec<usize> {
  let mut params = Vec::new();
  if let EntityKind::Point { x } = kind {
    params.extend([*x, *x + 1]);
  }
  for point in kind.references() {
    if let Ok(x) = sketch.point_var(point) {
      params.extend([x, x + 1]);
    }
  }
  if let EntityKind::Circle { radius, .. } | EntityKind::Arc { radius, .. } = kind {
    params.push(*radius);
  }
  if let EntityKind::Ellipse { minor, .. } = kind {
    params.push(*minor);
  }
  params.sort_unstable();
  params.dedup();
  params
}

/// Number of parameters of all live entities (points count twice, radii once).
fn live_parameter_count(sketch: &Sketch) -> usize {
  sketch
    .entities()
    .map(|(_, entity)| match entity.kind {
      EntityKind::Point { .. } => 2,
      EntityKind::Circle { .. } | EntityKind::Arc { .. } | EntityKind::Ellipse { .. } => 1,
      _ => 0,
    })
    .sum()
}

pub(super) fn assemble(sketch: &Sketch, outcomes: Vec<ClusterOutcome>, loose: Vec<RawIssue>) -> SketchAnalysis {
  let mut free = vec![1.0; sketch.params().len()];
  for outcome in &outcomes {
    for (&var, &deficiency) in outcome.vars.iter().zip(&outcome.deficiency) {
      free[var] = deficiency;
    }
  }
  let rank: usize = outcomes.iter().map(|outcome| outcome.rank).sum();
  let dof = live_parameter_count(sketch).saturating_sub(rank);
  let issues = user_issues(sketch, &outcomes, &loose);
  let conflicted = conflicted_entities(sketch, &issues);
  let entities = sketch
    .entities()
    .map(|(id, entity)| entity_analysis(id, &entity_params(sketch, &entity.kind), &free, &conflicted))
    .collect();
  SketchAnalysis {
    status: status_of(dof, &issues),
    dof,
    clusters: outcomes
      .iter()
      .map(|outcome| cluster_analysis(sketch, outcome))
      .collect(),
    entities,
    issues,
  }
}

fn status_of(dof: usize, issues: &[ConstraintIssue]) -> SketchStatus {
  if issues.iter().any(|issue| issue.kind == IssueKind::Conflicting) {
    SketchStatus::Conflicting
  } else if !issues.is_empty() {
    SketchStatus::OverConstrained
  } else if dof == 0 {
    SketchStatus::FullyConstrained
  } else {
    SketchStatus::UnderConstrained
  }
}

fn is_internal(sketch: &Sketch, index: usize) -> bool {
  sketch.is_internal(crate::ConstraintId(index)).unwrap_or(false)
}

fn cluster_analysis(sketch: &Sketch, outcome: &ClusterOutcome) -> ClusterAnalysis {
  ClusterAnalysis {
    variables: outcome.vars.len(),
    rank: outcome.rank,
    dof: outcome.vars.len() - outcome.rank,
    constraints: ids(
      outcome
        .constraints
        .iter()
        .copied()
        .filter(|&index| !is_internal(sketch, index)),
    ),
  }
}

/// Issues without internal constraints, conflicts first, without duplicates.
fn user_issues(sketch: &Sketch, outcomes: &[ClusterOutcome], loose: &[RawIssue]) -> Vec<ConstraintIssue> {
  let mut seen: BTreeSet<(bool, Vec<usize>)> = BTreeSet::new();
  let mut issues = Vec::new();
  for raw in outcomes.iter().flat_map(|outcome| &outcome.issues).chain(loose) {
    let constraints = visible(sketch, raw);
    let key = (raw.kind == IssueKind::Redundant, constraints.clone());
    if !constraints.is_empty() && seen.insert(key) {
      issues.push(ConstraintIssue {
        kind: raw.kind,
        constraints: ids(constraints),
      });
    }
  }
  issues.sort_by_key(|issue| issue.kind == IssueKind::Redundant);
  issues
}

fn visible(sketch: &Sketch, issue: &RawIssue) -> Vec<usize> {
  issue
    .constraints
    .iter()
    .copied()
    .filter(|&index| !is_internal(sketch, index))
    .collect()
}

fn conflicted_entities(sketch: &Sketch, issues: &[ConstraintIssue]) -> BTreeSet<EntityId> {
  issues
    .iter()
    .filter(|issue| issue.kind == IssueKind::Conflicting)
    .flat_map(|issue| &issue.constraints)
    .filter_map(|&id| sketch.constraint(id).ok())
    .flat_map(|constraint| constraint.entities())
    .collect()
}

fn entity_analysis(id: EntityId, params: &[usize], free: &[f64], conflicted: &BTreeSet<EntityId>) -> EntityAnalysis {
  let freedom: f64 = params.iter().map(|&param| free[param]).sum();
  let determined = params.iter().all(|&param| free[param] < FREE_THRESHOLD);
  let state = if conflicted.contains(&id) {
    EntityState::Conflicting
  } else if determined {
    EntityState::FullyConstrained
  } else {
    EntityState::UnderConstrained
  };
  EntityAnalysis {
    id,
    state,
    dof: freedom.round() as usize,
  }
}
