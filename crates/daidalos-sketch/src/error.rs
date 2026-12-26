//! Error type of the sketch engine.

/// A sketch operation was rejected. The sketch is left unchanged.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SketchError {
  /// A coordinate, radius, dimension value or option was NaN or infinite.
  #[error("a value is not a finite number")]
  NonFinite,
  /// An entity id does not belong to this sketch.
  #[error("entity {0} does not exist")]
  UnknownEntity(usize),
  /// A constraint id does not belong to this sketch.
  #[error("constraint {0} does not exist")]
  UnknownConstraint(usize),
  /// An entity of the wrong kind was passed (for example a circle where a line is needed).
  #[error("entity {id} is not {expected}")]
  WrongKind {
    /// The offending entity.
    id: usize,
    /// What was expected, for example "a line".
    expected: &'static str,
  },
  /// A value is finite but outside its allowed range.
  #[error("{what} must be {requirement}")]
  InvalidValue {
    /// The name of the value.
    what: &'static str,
    /// The requirement it violates, for example "greater than zero".
    requirement: &'static str,
  },
  /// The constraint is not a dimension, so it has no value to change.
  #[error("constraint {0} is not a dimension")]
  NotADimension(usize),
  /// The constraint is not a `Fix`, so it has no position to change.
  #[error("constraint {0} is not a fix")]
  NotAFix(usize),
  /// The constraint is internal bookkeeping and cannot be removed on its own.
  #[error("constraint {0} is internal and goes with its entity")]
  InternalConstraint(usize),
  /// `extend` found no entity the line or arc would meet when continued.
  #[error("there is nothing to extend entity {0} to")]
  NothingToExtendTo(usize),
  /// The entity limit was reached.
  #[error("a sketch holds at most {0} entities")]
  TooManyEntities(usize),
  /// The constraint limit was reached.
  #[error("a sketch holds at most {0} constraints")]
  TooManyConstraints(usize),
  /// A spline got more points than allowed.
  #[error("a spline holds at most {0} points")]
  TooManySplinePoints(usize),
  /// The sketch splits into more pieces than the profile finder accepts.
  #[error("the sketch splits into more than {0} pieces")]
  TooManyPieces(usize),
  /// One group of connected constraints has more unknowns than the dense solver accepts.
  #[error("{variables} connected unknowns exceed the solver limit of {limit}")]
  TooLarge {
    /// The number of unknowns of the group.
    variables: usize,
    /// The limit.
    limit: usize,
  },
}

/// Result of a sketch operation.
pub type SketchResult<T> = Result<T, SketchError>;
