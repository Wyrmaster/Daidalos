//! Analysis of one cluster: rank, free parts of the unknowns, and the dependent rows.

use std::collections::BTreeSet;

use super::row_space::{Inserted, RowSpace};
use super::{AnalysisOptions, IssueKind};
use crate::cluster::Cluster;
use crate::constraint::ConstraintId;
use crate::sketch::{JacobianRow, Sketch};

/// A group of constraints (by index) before the internal ones are filtered out.
#[derive(Debug)]
pub(super) struct RawIssue {
  pub kind: IssueKind,
  pub constraints: BTreeSet<usize>,
}

/// What the analysis found in one cluster.
#[derive(Debug)]
pub(super) struct ClusterOutcome {
  pub vars: Vec<usize>,
  pub rank: usize,
  /// Free part per unknown, parallel to `vars`.
  pub deficiency: Vec<f64>,
  /// All constraints of the cluster, internal ones included.
  pub constraints: BTreeSet<usize>,
  pub issues: Vec<RawIssue>,
}

/// A row that is a combination of earlier rows.
struct DependentRow {
  owner: usize,
  residual: f64,
  support: Vec<usize>,
}

/// Analyses every cluster with the rows of the Jacobian that belong to it.
///
/// Rows without any partial derivative belong to no cluster; a violated one is returned as a conflict of its own
/// (a constraint nothing can change but that is not satisfied).
pub(super) fn analyze_all(
  sketch: &Sketch,
  clusters: &[Cluster],
  options: &AnalysisOptions,
) -> (Vec<ClusterOutcome>, Vec<RawIssue>) {
  let mut cluster_of = vec![usize::MAX; sketch.params().len()];
  for (index, cluster) in clusters.iter().enumerate() {
    for &var in &cluster.vars {
      cluster_of[var] = index;
    }
  }
  let mut groups: Vec<Vec<JacobianRow>> = clusters.iter().map(|_| Vec::new()).collect();
  let mut loose = Vec::new();
  for row in sketch.jacobian() {
    match row.entries.first() {
      Some(&(var, _)) => groups[cluster_of[var]].push(row),
      None if row.residual.abs() > options.residual_tolerance => loose.push(RawIssue {
        kind: IssueKind::Conflicting,
        constraints: BTreeSet::from([row.constraint.index()]),
      }),
      None => {}
    }
  }
  let outcomes = clusters
    .iter()
    .zip(groups)
    .map(|(cluster, rows)| analyze(sketch, cluster, rows, options))
    .collect();
  (outcomes, loose)
}

fn analyze(
  sketch: &Sketch,
  cluster: &Cluster,
  mut rows: Vec<JacobianRow>,
  options: &AnalysisOptions,
) -> ClusterOutcome {
  // Internal rows first: they are structure, so a user constraint is the one that gets blamed for a dependency.
  rows.sort_by_key(|row| !sketch.is_internal(row.constraint).unwrap_or(false));
  let mut space = RowSpace::new();
  let mut dependent = Vec::new();
  let mut violated = BTreeSet::new();
  for row in &rows {
    match space.insert(&dense(cluster, row), row.constraint.index(), options.rank_tolerance) {
      Inserted::Independent => {
        if row.residual.abs() > options.residual_tolerance {
          violated.insert(row.constraint.index());
        }
      }
      Inserted::Dependent { support } => dependent.push(DependentRow {
        owner: row.constraint.index(),
        residual: row.residual,
        support,
      }),
    }
  }
  let mut issues = dependency_issues(&dependent, options, &|owner| {
    sketch.is_internal(ConstraintId(owner)).unwrap_or(false)
  });
  add_unsatisfied(&mut issues, violated);
  ClusterOutcome {
    vars: cluster.vars.clone(),
    rank: space.rank(),
    deficiency: (0..cluster.vars.len()).map(|index| space.deficiency(index)).collect(),
    constraints: rows.iter().map(|row| row.constraint.index()).collect(),
    issues,
  }
}

fn dense(cluster: &Cluster, row: &JacobianRow) -> Vec<f64> {
  let mut values = vec![0.0; cluster.vars.len()];
  for &(var, partial) in &row.entries {
    if let Ok(index) = cluster.vars.binary_search(&var) {
      values[index] += partial;
    }
  }
  values
}

/// One issue per constraint that has dependent rows: conflicting when one of them is not satisfied.
/// A redundant internal constraint (an arc whose end points are both fixed) is not the user's doing and not reported.
fn dependency_issues(
  dependent: &[DependentRow],
  options: &AnalysisOptions,
  is_internal: &dyn Fn(usize) -> bool,
) -> Vec<RawIssue> {
  let owners: BTreeSet<usize> = dependent.iter().map(|row| row.owner).collect();
  owners
    .into_iter()
    .filter_map(|owner| {
      let rows = dependent.iter().filter(|row| row.owner == owner);
      let mut constraints = BTreeSet::from([owner]);
      let mut conflicting = false;
      for row in rows {
        constraints.extend(row.support.iter().copied());
        conflicting |= row.residual.abs() > options.residual_tolerance;
      }
      if is_internal(owner) && !conflicting {
        return None;
      }
      Some(RawIssue {
        kind: if conflicting {
          IssueKind::Conflicting
        } else {
          IssueKind::Redundant
        },
        constraints,
      })
    })
    .collect()
}

/// Independent rows that are not satisfied and not part of a reported conflict form one conflict of their own.
fn add_unsatisfied(issues: &mut Vec<RawIssue>, violated: BTreeSet<usize>) {
  let reported: BTreeSet<usize> = issues
    .iter()
    .filter(|issue| issue.kind == IssueKind::Conflicting)
    .flat_map(|issue| issue.constraints.iter().copied())
    .collect();
  let rest: BTreeSet<usize> = violated.difference(&reported).copied().collect();
  if !rest.is_empty() {
    issues.push(RawIssue {
      kind: IssueKind::Conflicting,
      constraints: rest,
    });
  }
}

/// The constraint ids as handles.
pub(super) fn ids(indices: impl IntoIterator<Item = usize>) -> Vec<ConstraintId> {
  indices.into_iter().map(ConstraintId).collect()
}
