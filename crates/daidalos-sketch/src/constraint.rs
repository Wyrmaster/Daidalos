//! The constraints and dimensions a sketch can hold. Dimension values are plain numbers (millimetres and radians);
//! evaluating expressions is the job of the model crate.

use crate::EntityId;
use serde::{Deserialize, Serialize};

/// Handle of a constraint of one sketch (its index in creation order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConstraintId(pub(crate) usize);

impl ConstraintId {
  /// The index of the constraint in the sketch.
  pub fn index(self) -> usize {
    self.0
  }
}

/// Constraints that place geometry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Position {
  /// Two points coincide, or a point lies on a line or on a circle/arc.
  Coincident {
    /// A point (or, with `b` a point, any of the two).
    a: EntityId,
    /// A point, line, circle or arc.
    b: EntityId,
  },
  /// The centres of two circles, arcs, ellipses or points coincide.
  Concentric {
    /// First entity.
    a: EntityId,
    /// Second entity.
    b: EntityId,
  },
  /// A point is the midpoint of a line.
  Midpoint {
    /// The point.
    point: EntityId,
    /// The line.
    line: EntityId,
  },
  /// Two points are mirror images about a line.
  Symmetric {
    /// First point.
    a: EntityId,
    /// Second point.
    b: EntityId,
    /// The axis (a line).
    axis: EntityId,
  },
  /// A point is fixed at a position.
  Fix {
    /// The point.
    point: EntityId,
    /// Fixed x.
    x: f64,
    /// Fixed y.
    y: f64,
  },
  /// Keeps the end points of an arc on its circle. Added by `add_arc`; there is no need to add it by hand.
  ArcEnds {
    /// The arc.
    arc: EntityId,
  },
}

/// Constraints on direction, tangency and size relations.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Orientation {
  /// A line (`b` is `None`) or two points (`b` is `Some`) lie on a horizontal.
  Horizontal {
    /// A line, or the first point.
    a: EntityId,
    /// The second point, if `a` is a point.
    b: Option<EntityId>,
  },
  /// A line (`b` is `None`) or two points (`b` is `Some`) lie on a vertical.
  Vertical {
    /// A line, or the first point.
    a: EntityId,
    /// The second point, if `a` is a point.
    b: Option<EntityId>,
  },
  /// Two lines are parallel.
  Parallel {
    /// First line.
    a: EntityId,
    /// Second line.
    b: EntityId,
  },
  /// Two lines are perpendicular.
  Perpendicular {
    /// First line.
    a: EntityId,
    /// Second line.
    b: EntityId,
  },
  /// A line touches a circle/arc, or two circles/arcs touch (external or internal, whichever they are at the
  /// moment the constraint is added).
  Tangent {
    /// A line or circle/arc.
    a: EntityId,
    /// A circle/arc, or a line if `a` is a circle/arc.
    b: EntityId,
  },
  /// Two lines are equally long, or two circles/arcs have the same radius.
  Equal {
    /// First entity.
    a: EntityId,
    /// Second entity.
    b: EntityId,
  },
}

/// Dimensions: a constraint with a value.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Dimension {
  /// Length of a line, greater than zero.
  Length {
    /// The line.
    line: EntityId,
    /// Length.
    value: f64,
  },
  /// Distance between two points, or (unsigned) from a point to the infinite line, at least zero.
  Distance {
    /// A point.
    a: EntityId,
    /// A point or a line.
    b: EntityId,
    /// Distance.
    value: f64,
  },
  /// Radius of a circle or arc, greater than zero.
  Radius {
    /// The circle or arc.
    circle: EntityId,
    /// Radius.
    value: f64,
  },
  /// Diameter of a circle or arc, greater than zero.
  Diameter {
    /// The circle or arc.
    circle: EntityId,
    /// Diameter.
    value: f64,
  },
  /// Counter-clockwise angle in radians from the direction of line `a` to the direction of line `b`.
  Angle {
    /// First line.
    a: EntityId,
    /// Second line.
    b: EntityId,
    /// Angle in radians; equal to itself plus any multiple of a full turn.
    value: f64,
  },
}

/// A constraint of a sketch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Constraint {
  /// Placement of geometry.
  Position(Position),
  /// Direction, tangency and size relations.
  Orientation(Orientation),
  /// A dimension.
  Dimension(Dimension),
}

impl From<Position> for Constraint {
  fn from(value: Position) -> Self {
    Self::Position(value)
  }
}

impl From<Orientation> for Constraint {
  fn from(value: Orientation) -> Self {
    Self::Orientation(value)
  }
}

impl From<Dimension> for Constraint {
  fn from(value: Dimension) -> Self {
    Self::Dimension(value)
  }
}

impl Dimension {
  /// The same dimension with another value.
  pub fn with_value(self, value: f64) -> Self {
    match self {
      Self::Length { line, .. } => Self::Length { line, value },
      Self::Distance { a, b, .. } => Self::Distance { a, b, value },
      Self::Radius { circle, .. } => Self::Radius { circle, value },
      Self::Diameter { circle, .. } => Self::Diameter { circle, value },
      Self::Angle { a, b, .. } => Self::Angle { a, b, value },
    }
  }
}

impl Position {
  fn entities(&self) -> Vec<EntityId> {
    match *self {
      Self::Coincident { a, b } | Self::Concentric { a, b } => vec![a, b],
      Self::Midpoint { point, line } => vec![point, line],
      Self::Symmetric { a, b, axis } => vec![a, b, axis],
      Self::Fix { point, .. } => vec![point],
      Self::ArcEnds { arc } => vec![arc],
    }
  }
}

impl Orientation {
  fn entities(&self) -> Vec<EntityId> {
    match *self {
      Self::Horizontal { a, b } | Self::Vertical { a, b } => std::iter::once(a).chain(b).collect(),
      Self::Parallel { a, b } | Self::Perpendicular { a, b } | Self::Tangent { a, b } | Self::Equal { a, b } => {
        vec![a, b]
      }
    }
  }
}

impl Dimension {
  fn entities(&self) -> Vec<EntityId> {
    match *self {
      Self::Length { line, .. } => vec![line],
      Self::Distance { a, b, .. } | Self::Angle { a, b, .. } => vec![a, b],
      Self::Radius { circle, .. } | Self::Diameter { circle, .. } => vec![circle],
    }
  }
}

impl Constraint {
  /// The entities the constraint refers to.
  pub fn entities(&self) -> Vec<EntityId> {
    match self {
      Self::Position(position) => position.entities(),
      Self::Orientation(orientation) => orientation.entities(),
      Self::Dimension(dimension) => dimension.entities(),
    }
  }

  /// Internal bookkeeping added by the sketch itself (the end points of an arc): not shown to the user, not counted
  /// by `constraint_count`, listed separately in solver reports and removed only together with its entity.
  pub fn is_internal(&self) -> bool {
    matches!(self, Self::Position(Position::ArcEnds { .. }))
  }
}
