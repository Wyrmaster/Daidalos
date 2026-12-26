//! Solving a sketch: options, reports, and the `Sketch` methods that split into clusters, run Levenberg-Marquardt and
//! drag points.

use std::time::{Duration, Instant};

use crate::cluster::{Cluster, split};
use crate::constraint::ConstraintId;
use crate::entity::EntityId;
use crate::error::{SketchError, SketchResult};
use crate::lm;
use crate::residual::scaled_by_one;
use crate::sketch::{Sketch, finite};
use crate::term::Term;

/// The most unknowns one cluster may have (the normal equations are dense: 2048 unknowns take two buffers of 32 MB,
/// about 70 MB in all).
pub const MAX_CLUSTER_VARIABLES: usize = 2048;
/// Weight of the soft drag target against the (weight 1) constraints.
const DRAG_WEIGHT: f64 = 0.1;
const MAX_ITERATION_LIMIT: usize = 10_000;

/// How a solve ended, ordered from good to bad; a sketch reports the worst of its clusters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SolveStatus {
  /// All residuals are within the tolerance.
  Converged,
  /// No step lowers the residual any more but the tolerance is not met: the constraints are inconsistent, or the
  /// start is in a local minimum. The unknowns hold the best point found.
  Stalled,
  /// The iteration limit was reached first.
  MaxIterations,
  /// The time limit was reached first.
  TimedOut,
}

/// Limits and tolerance of a solve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolveOptions {
  /// Iterations per cluster (1 to 10 000).
  pub max_iterations: usize,
  /// Largest absolute residual that counts as solved (millimetres / radians).
  pub tolerance: f64,
  /// Wall-clock budget of the whole solve; `None` for no limit.
  pub time_limit: Option<Duration>,
}

impl Default for SolveOptions {
  fn default() -> Self {
    Self {
      max_iterations: 100,
      tolerance: 1e-9,
      time_limit: Some(Duration::from_secs(2)),
    }
  }
}

impl SolveOptions {
  fn validate(&self) -> SketchResult<()> {
    finite(&[self.tolerance])?;
    if self.tolerance <= 0.0 || !(1..=MAX_ITERATION_LIMIT).contains(&self.max_iterations) {
      return Err(SketchError::InvalidValue {
        what: "solve options",
        requirement: "a positive tolerance and 1 to 10000 iterations",
      });
    }
    Ok(())
  }
}

/// Outcome for one cluster of connected constraints.
#[derive(Debug, Clone, PartialEq)]
pub struct ClusterReport {
  /// Number of unknowns of the cluster.
  pub variables: usize,
  /// The constraints of the cluster the user can see.
  pub constraints: Vec<ConstraintId>,
  /// The internal constraints of the cluster (the end points of arcs), kept apart so they are not highlighted or
  /// reported as conflicts.
  pub internal_constraints: Vec<ConstraintId>,
  /// How the solve ended.
  pub status: SolveStatus,
  /// Iterations used.
  pub iterations: usize,
  /// Largest absolute residual at the end.
  pub residual: f64,
}

/// Outcome of a solve over the whole sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct SolveReport {
  /// The worst status of all clusters ([`SolveStatus::Converged`] when there was nothing to solve).
  pub status: SolveStatus,
  /// The most iterations any cluster used.
  pub iterations: usize,
  /// The largest absolute residual of any cluster.
  pub residual: f64,
  /// Details per cluster.
  pub clusters: Vec<ClusterReport>,
}

impl SolveReport {
  fn from_clusters(clusters: Vec<ClusterReport>) -> Self {
    Self {
      status: clusters
        .iter()
        .map(|c| c.status)
        .max()
        .unwrap_or(SolveStatus::Converged),
      iterations: clusters.iter().map(|c| c.iterations).max().unwrap_or(0),
      residual: clusters.iter().fold(0.0, |max, c| max.max(c.residual)),
      clusters,
    }
  }
}

fn constraint_ids(terms: &[Term], cluster: &Cluster) -> Vec<ConstraintId> {
  let mut ids: Vec<usize> = cluster.terms.iter().filter_map(|&index| terms[index].owner()).collect();
  ids.sort_unstable();
  ids.dedup();
  ids.into_iter().map(ConstraintId).collect()
}

fn deadline_of(options: &SolveOptions) -> Option<Instant> {
  options.time_limit.map(|limit| Instant::now() + limit)
}

impl Sketch {
  /// Solves all constraints from the current geometry (warm start). Independent clusters are solved separately.
  /// Inconsistent or unsolvable sketches return a status, never panic or hang; `Err` is for invalid options and
  /// clusters beyond [`MAX_CLUSTER_VARIABLES`].
  pub fn solve(&mut self, options: &SolveOptions) -> SketchResult<SolveReport> {
    options.validate()?;
    let terms = self.terms();
    self.run(&terms, options, &[], deadline_of(options))
  }

  /// Drags a point towards `target` while keeping the constraints satisfied. Only the cluster of the point is
  /// solved, starting from the current geometry, so everything else stays exactly where it is. The target is a soft
  /// pull: unreachable targets end at a nearby point on the constraints. The report is the one of the final solve of
  /// the hard constraints. Both phases share the one time limit.
  pub fn drag(&mut self, point: EntityId, target: (f64, f64), options: &SolveOptions) -> SketchResult<SolveReport> {
    options.validate()?;
    let deadline = deadline_of(options);
    finite(&[target.0, target.1])?;
    let x = self.point_var(point)?;
    let hard = self.terms();
    let mut soft = hard.clone();
    soft.push(Term::new(scaled_by_one, &[x], target.0).weighted(DRAG_WEIGHT));
    soft.push(Term::new(scaled_by_one, &[x + 1], target.1).weighted(DRAG_WEIGHT));
    let pulled = self.run(&soft, options, &[x, x + 1], deadline)?;
    let settled = self.run(&hard, options, &[x, x + 1], deadline)?;
    if settled.clusters.is_empty() {
      return Ok(pulled);
    }
    Ok(settled)
  }

  /// Solves the clusters that contain one of the `focus` unknowns (all clusters when it is empty). All sizes are
  /// checked before the first cluster is solved, so a refusal leaves the sketch unchanged.
  fn run(
    &mut self,
    terms: &[Term],
    options: &SolveOptions,
    focus: &[usize],
    deadline: Option<Instant>,
  ) -> SketchResult<SolveReport> {
    let clusters: Vec<Cluster> = split(terms, self.params().len())
      .into_iter()
      .filter(|cluster| focus.is_empty() || focus.iter().any(|var| cluster.vars.binary_search(var).is_ok()))
      .collect();
    if let Some(large) = clusters
      .iter()
      .find(|cluster| cluster.vars.len() > MAX_CLUSTER_VARIABLES)
    {
      return Err(SketchError::TooLarge {
        variables: large.vars.len(),
        limit: MAX_CLUSTER_VARIABLES,
      });
    }
    let mut reports = Vec::new();
    for cluster in &clusters {
      reports.push(self.solve_cluster(terms, cluster, options, deadline));
    }
    Ok(SolveReport::from_clusters(reports))
  }

  fn solve_cluster(
    &mut self,
    terms: &[Term],
    cluster: &Cluster,
    options: &SolveOptions,
    deadline: Option<Instant>,
  ) -> ClusterReport {
    let local = |var: usize| cluster.vars.binary_search(&var).unwrap_or(0);
    let local_terms: Vec<Term> = cluster
      .terms
      .iter()
      .map(|&index| terms[index].remapped(local))
      .collect();
    let mut x: Vec<f64> = cluster.vars.iter().map(|&var| self.params()[var]).collect();
    let outcome = lm::solve(&local_terms, &mut x, options, deadline);
    for (&var, value) in cluster.vars.iter().zip(x) {
      self.params_set(var, value);
    }
    let (internal_constraints, constraints) = constraint_ids(terms, cluster)
      .into_iter()
      .partition(|&id| self.is_internal(id).unwrap_or(false));
    ClusterReport {
      variables: cluster.vars.len(),
      constraints,
      internal_constraints,
      status: outcome.status,
      iterations: outcome.iterations,
      residual: outcome.residual,
    }
  }
}
