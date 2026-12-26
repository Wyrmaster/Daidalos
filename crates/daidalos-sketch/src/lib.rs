//! 2D sketch geometry, constraints and solver (pure Rust, no OpenCascade).
//!
//! A [`Sketch`] keeps every number in one flat parameter vector. Entities ([`EntityKind`]) store indices into it,
//! constraints ([`Constraint`]) resolve to residual functions with analytic Jacobians, and
//! [`Sketch::solve`] / [`Sketch::drag`] run Levenberg-Marquardt on independent clusters of constraints.

mod cluster;
mod constraint;
mod entity;
mod error;
mod linalg;
mod lm;
mod residual;
mod resolve;
mod sketch;
mod solve;
mod term;

pub use constraint::{Constraint, ConstraintId, Dimension, Orientation, Position};
pub use entity::{Entity, EntityId, EntityKind, SplineKind};
pub use error::{SketchError, SketchResult};
pub use sketch::{JacobianRow, MAX_CONSTRAINTS, MAX_ENTITIES, MAX_SPLINE_DEGREE, MAX_SPLINE_POINTS, Removal, Sketch};
pub use solve::{ClusterReport, MAX_CLUSTER_VARIABLES, SolveOptions, SolveReport, SolveStatus};

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests;
