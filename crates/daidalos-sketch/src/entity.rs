//! Sketch entities. Their numbers live in the flat parameter vector of the [`Sketch`](crate::Sketch); an entity only
//! stores the indices, so the solver can address every unknown by one number.

use serde::{Deserialize, Serialize};

/// Handle of an entity of one sketch (its index in creation order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntityId(pub(crate) usize);

impl EntityId {
  /// The index of the entity in the sketch, stable for the life of the sketch.
  pub fn index(self) -> usize {
    self.0
  }
}

/// How the points of a spline are meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplineKind {
  /// The curve passes through the points.
  Fit,
  /// The points are the control polygon of a B-spline.
  Control,
}

/// The geometry of an entity. `usize` fields are indices into the parameter vector; [`EntityId`] fields refer to
/// point entities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EntityKind {
  /// A point; the parameters `x` and `x + 1` hold its coordinates.
  Point {
    /// Index of the x coordinate.
    x: usize,
  },
  /// A line segment from point `a` to point `b` (the direction matters for angles).
  Line {
    /// Start point.
    a: EntityId,
    /// End point.
    b: EntityId,
  },
  /// A circle.
  Circle {
    /// Centre point.
    center: EntityId,
    /// Index of the radius.
    radius: usize,
  },
  /// A counter-clockwise arc from `start` to `end`. The radius is an own unknown that two internal constraints
  /// tie to both end points.
  Arc {
    /// Centre point.
    center: EntityId,
    /// Start point.
    start: EntityId,
    /// End point.
    end: EntityId,
    /// Index of the radius.
    radius: usize,
  },
  /// An ellipse: the major axis runs from the centre to the `major` point, `minor` is the half minor axis.
  Ellipse {
    /// Centre point.
    center: EntityId,
    /// Vertex of the major axis.
    major: EntityId,
    /// Index of the minor radius.
    minor: usize,
  },
  /// A B-spline through (fit) or controlled by (control) the points.
  Spline {
    /// Fit or control points.
    kind: SplineKind,
    /// The points in order.
    points: Vec<EntityId>,
    /// Degree of the curve.
    degree: usize,
  },
}

/// An entity with its construction flag (construction geometry is not part of profiles).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
  /// The geometry.
  pub kind: EntityKind,
  /// Whether the entity is construction geometry.
  pub construction: bool,
}

impl EntityKind {
  /// The entities this one is built from (the points of a line, the centre of a circle, and so on).
  pub fn references(&self) -> Vec<EntityId> {
    match self {
      Self::Point { .. } => Vec::new(),
      Self::Line { a, b } => vec![*a, *b],
      Self::Circle { center, .. } => vec![*center],
      Self::Arc { center, start, end, .. } => vec![*center, *start, *end],
      Self::Ellipse { center, major, .. } => vec![*center, *major],
      Self::Spline { points, .. } => points.clone(),
    }
  }
}
