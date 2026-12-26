//! Degrees-of-freedom analysis: how far a sketch is constrained, which entities are still free, and which constraints
//! are redundant (consistent but dependent) or conflicting (inconsistent).
//!
//! The analysis works on the Jacobian of the constraints at the *current* geometry, so run it after a solve. The
//! Jacobian rows are added one by one to an orthonormal basis of the row space ([`row_space`]):
//!
//! - the rank is the number of rows that add a direction; `dof = parameters - rank`;
//! - a parameter is *determined* when its unit vector lies in the row space (the free part is below
//!   [`FREE_THRESHOLD`]); an entity is fully constrained when all its parameters are determined;
//! - a row that is a combination of earlier rows is dependent. It is **redundant** when its residual is within the
//!   residual tolerance and **conflicting** when it is not. The earlier rows of the combination are reported with it,
//!   so the highlighted set is the smallest set that explains the dependency;
//! - rows that are independent but unsatisfied (for example sides 3, 4 and 10 of a triangle) are reported together as
//!   one conflict.
//!
//! Internal constraints (the end points of arcs) take part in the maths but never appear in the output. Clusters are
//! analysed one by one with dense vectors, so they are bounded by [`MAX_CLUSTER_VARIABLES`](crate::MAX_CLUSTER_VARIABLES).

mod cluster;
mod entities;
mod row_space;

use crate::cluster::split;
use crate::constraint::ConstraintId;
use crate::entity::EntityId;
use crate::error::{SketchError, SketchResult};
use crate::sketch::{Sketch, finite};
use crate::solve::MAX_CLUSTER_VARIABLES;

/// A free direction is only noticed when the unit vector of a parameter has at least this much of its squared length
/// outside the row space (1e-6 is a component of 0.1 %; rounding errors are about 1e-14).
pub const FREE_THRESHOLD: f64 = 1e-6;

/// Tolerances of the analysis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalysisOptions {
  /// A Jacobian row is independent when the part outside the earlier rows is larger than this fraction of its own
  /// length (rows are of order one at any sketch size, so a relative measure is enough). Default 1e-6.
  pub rank_tolerance: f64,
  /// A dependent row is consistent (redundant, not conflicting) when its residual is at most this many millimetres
  /// or radians. Default 1e-6, a thousand times the default solver tolerance.
  pub residual_tolerance: f64,
}

impl Default for AnalysisOptions {
  fn default() -> Self {
    Self {
      rank_tolerance: 1e-6,
      residual_tolerance: 1e-6,
    }
  }
}

impl AnalysisOptions {
  fn validate(&self) -> SketchResult<()> {
    finite(&[self.rank_tolerance, self.residual_tolerance])?;
    if self.rank_tolerance <= 0.0 || self.rank_tolerance >= 1.0 || self.residual_tolerance <= 0.0 {
      return Err(SketchError::InvalidValue {
        what: "analysis options",
        requirement: "a rank tolerance between 0 and 1 and a positive residual tolerance",
      });
    }
    Ok(())
  }
}

/// The kind of a constraint problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueKind {
  /// The constraints repeat what others already say; the geometry satisfies all of them.
  Redundant,
  /// The constraints contradict each other; the geometry cannot satisfy all of them.
  Conflicting,
}

/// A group of constraints to highlight together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstraintIssue {
  /// Redundant or conflicting.
  pub kind: IssueKind,
  /// The user-visible constraints involved, sorted by id (internal constraints are left out).
  pub constraints: Vec<ConstraintId>,
}

/// How an entity is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityState {
  /// At least one of its parameters can still change.
  UnderConstrained,
  /// All its parameters are determined.
  FullyConstrained,
  /// A conflicting constraint refers to it.
  Conflicting,
}

/// Analysis of one entity.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityAnalysis {
  /// The entity.
  pub id: EntityId,
  /// Its colour state.
  pub state: EntityState,
  /// The free directions of its own parameters (the points it is built from and its radius), rounded; approximate and
  /// meant for colouring, not for counting. A line counts
  /// the freedom of both end points, so a line fixed in direction only has 3; a point shared by several entities is
  /// counted for each of them.
  pub dof: usize,
}

/// Analysis of one cluster of connected constraints.
#[derive(Debug, Clone, PartialEq)]
pub struct ClusterAnalysis {
  /// Number of unknowns.
  pub variables: usize,
  /// Rank of the Jacobian of the cluster.
  pub rank: usize,
  /// `variables - rank`.
  pub dof: usize,
  /// The user-visible constraints of the cluster.
  pub constraints: Vec<ConstraintId>,
}

/// The overall state of a sketch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchStatus {
  /// Free directions remain.
  UnderConstrained,
  /// No free direction, no redundant and no conflicting constraint.
  FullyConstrained,
  /// No free direction; some constraints are redundant (but consistent).
  OverConstrained,
  /// Some constraints contradict each other.
  Conflicting,
}

/// Result of [`Sketch::analyze`].
#[derive(Debug, Clone, PartialEq)]
pub struct SketchAnalysis {
  /// The overall state.
  pub status: SketchStatus,
  /// Total degrees of freedom: parameters of live entities minus the rank. A sketch that is not pinned down has at
  /// least the rigid motions (2 translations and 1 rotation) left.
  pub dof: usize,
  /// The clusters of connected constraints (entities without constraints are in none).
  pub clusters: Vec<ClusterAnalysis>,
  /// Every live entity.
  pub entities: Vec<EntityAnalysis>,
  /// Redundant and conflicting constraints, conflicts first.
  pub issues: Vec<ConstraintIssue>,
}

impl SketchAnalysis {
  /// The analysis of one entity.
  pub fn entity(&self, id: EntityId) -> Option<&EntityAnalysis> {
    self.entities.iter().find(|entity| entity.id == id)
  }

  /// The redundant constraint groups.
  pub fn redundant(&self) -> impl Iterator<Item = &ConstraintIssue> {
    self.issues.iter().filter(|issue| issue.kind == IssueKind::Redundant)
  }

  /// The conflicting constraint groups.
  pub fn conflicting(&self) -> impl Iterator<Item = &ConstraintIssue> {
    self.issues.iter().filter(|issue| issue.kind == IssueKind::Conflicting)
  }
}

impl Sketch {
  /// Analyses the constraints at the current geometry (solve first). `Err` is for invalid options and clusters
  /// beyond [`MAX_CLUSTER_VARIABLES`](crate::MAX_CLUSTER_VARIABLES).
  pub fn analyze(&self, options: &AnalysisOptions) -> SketchResult<SketchAnalysis> {
    options.validate()?;
    let terms = self.terms();
    let clusters = split(&terms, self.params().len());
    if let Some(large) = clusters
      .iter()
      .find(|cluster| cluster.vars.len() > MAX_CLUSTER_VARIABLES)
    {
      return Err(SketchError::TooLarge {
        variables: large.vars.len(),
        limit: MAX_CLUSTER_VARIABLES,
      });
    }
    let (outcomes, loose) = cluster::analyze_all(self, &clusters, options);
    Ok(entities::assemble(self, outcomes, loose))
  }
}
