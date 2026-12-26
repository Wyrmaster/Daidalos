//! Errors of the expression language, each with the position in the text where it happened.

use std::fmt;

use super::dimension::Dimension;

/// What went wrong.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ExprErrorKind {
  /// Nothing but blanks.
  #[error("the expression is empty")]
  Empty,
  /// More than [`MAX_EXPR_CHARS`](super::MAX_EXPR_CHARS) characters.
  #[error("the expression is longer than {0} characters")]
  TooLong(usize),
  /// A character the language does not use.
  #[error("unexpected character '{0}'")]
  UnexpectedChar(char),
  /// A number that cannot be read or is too large.
  #[error("'{0}' is not a valid number")]
  InvalidNumber(String),
  /// A word after a number that is not a unit.
  #[error("unknown unit '{0}' (use mm, cm, m, in, ft, deg or rad)")]
  UnknownUnit(String),
  /// A token in the wrong place.
  #[error("expected {expected}, found {found}")]
  Unexpected {
    /// What the parser needed.
    expected: &'static str,
    /// What it saw.
    found: String,
  },
  /// Parentheses or operators nested too deeply.
  #[error("the expression is nested deeper than {0} levels")]
  TooDeep(usize),
  /// A name followed by `(` that is no function.
  #[error("unknown function '{0}'")]
  UnknownFunction(String),
  /// A function called with the wrong number of arguments.
  #[error("{name} needs {expected} argument(s), found {found}")]
  ArgumentCount {
    /// Function name.
    name: &'static str,
    /// Description of the accepted count.
    expected: &'static str,
    /// Arguments given.
    found: usize,
  },
  /// A name that is no parameter.
  #[error("unknown name '{0}'")]
  UnknownName(String),
  /// A parameter that is used but has an error itself.
  #[error("'{0}' has an error")]
  BrokenDependency(String),
  /// Operands or the final result of the wrong dimension.
  #[error("dimension mismatch: expected {expected}, found {found}")]
  DimensionMismatch {
    /// The dimension that was needed.
    expected: Dimension,
    /// The dimension that was found.
    found: Dimension,
  },
  /// A division by zero.
  #[error("division by zero")]
  DivisionByZero,
  /// The result is infinite or not a number (overflow or an invalid operation).
  #[error("the result is not a finite number (overflow)")]
  NotFinite,
  /// An argument outside the domain of a function or operator.
  #[error("{0}")]
  Domain(&'static str),
  /// Parameters that refer to each other; the path starts and ends with the same name.
  #[error("parameters refer to each other in a cycle: {}", .0.join(" -> "))]
  Cycle(Vec<String>),
}

/// An error with the span (character offsets, end exclusive) of the text it belongs to.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub struct ExprError {
  /// What went wrong.
  pub kind: ExprErrorKind,
  /// Offset of the first character involved.
  pub start: usize,
  /// Offset after the last character involved.
  pub end: usize,
}

impl ExprError {
  pub(crate) fn new(kind: ExprErrorKind, start: usize, end: usize) -> Self {
    Self { kind, start, end }
  }

  pub(crate) fn at_node(kind: ExprErrorKind, node: &super::ast::Node) -> Self {
    Self::new(kind, node.start, node.end)
  }
}

impl fmt::Display for ExprError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{} (at position {})", self.kind, self.start + 1)
  }
}

/// Result of the expression language.
pub type ExprResult<T> = Result<T, ExprError>;
