//! 2D sketch geometry, constraints and solver (pure Rust, no OpenCascade).
//!
//! A [`Sketch`] keeps every number in one flat parameter vector. Entities ([`EntityKind`]) store indices into it,
//! constraints ([`Constraint`]) resolve to residual functions with analytic Jacobians, and
//! [`Sketch::solve`] / [`Sketch::drag`] run Levenberg-Marquardt on independent clusters of constraints.

mod analysis;
mod cluster;
mod constraint;
mod data;
mod edit;
mod entity;
mod error;
mod geometry;
mod linalg;
mod lm;
mod profile;
mod projected;
mod residual;
mod resolve;
mod sketch;
mod solve;
mod term;

pub use analysis::{
  AnalysisOptions, ClusterAnalysis, ConstraintIssue, EntityAnalysis, EntityState, FREE_THRESHOLD, IssueKind,
  SketchAnalysis, SketchStatus,
};
pub use constraint::{Constraint, ConstraintId, Dimension, Orientation, Position};
pub use data::{MAX_STORED_COORDINATE, MAX_STORED_PARAMS, SketchData};
pub use edit::{
  CircularPattern, EditResult, MAX_PATTERN_COPIES, MAX_SNAP_CANDIDATES, RectangularPattern, SnapCandidate, SnapKind,
  SnapQuery,
};
pub use entity::{Entity, EntityId, EntityKind, SplineKind};
pub use error::{SketchError, SketchResult};
pub use profile::{MAX_PROFILE_PIECES, Profile, ProfileCurve, ProfileId, ProfileLoop, ProfileOptions, ProfileShape};
pub use projected::{PROJECTED_BASE, ProjectedCurve};
pub use sketch::{JacobianRow, MAX_CONSTRAINTS, MAX_ENTITIES, MAX_SPLINE_DEGREE, MAX_SPLINE_POINTS, Removal, Sketch};
pub use solve::{ClusterReport, MAX_CLUSTER_VARIABLES, SolveOptions, SolveReport, SolveStatus};

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests;
