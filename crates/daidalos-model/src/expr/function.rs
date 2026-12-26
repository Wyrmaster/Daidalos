//! The functions of the expression language and their evaluation.

use super::ast::Node;
use super::dimension::{Dimension, Quantity};
use super::error::{ExprError, ExprErrorKind, ExprResult};

/// The most arguments `min` and `max` accept.
pub const MAX_ARGUMENTS: usize = 16;

/// A function of the language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Function {
  /// Sine of an angle.
  Sin,
  /// Cosine of an angle.
  Cos,
  /// Tangent of an angle.
  Tan,
  /// Arc sine, gives an angle.
  Asin,
  /// Arc cosine, gives an angle.
  Acos,
  /// Arc tangent, gives an angle.
  Atan,
  /// Square root.
  Sqrt,
  /// Absolute value.
  Abs,
  /// Smallest of several values of one dimension.
  Min,
  /// Largest of several values of one dimension.
  Max,
}

impl Function {
  const ALL: [Function; 10] = [
    Function::Sin,
    Function::Cos,
    Function::Tan,
    Function::Asin,
    Function::Acos,
    Function::Atan,
    Function::Sqrt,
    Function::Abs,
    Function::Min,
    Function::Max,
  ];

  /// The function called `name`.
  pub fn from_name(name: &str) -> Option<Function> {
    Self::ALL.into_iter().find(|function| function.name() == name)
  }

  /// Its name in an expression.
  pub fn name(self) -> &'static str {
    match self {
      Self::Sin => "sin",
      Self::Cos => "cos",
      Self::Tan => "tan",
      Self::Asin => "asin",
      Self::Acos => "acos",
      Self::Atan => "atan",
      Self::Sqrt => "sqrt",
      Self::Abs => "abs",
      Self::Min => "min",
      Self::Max => "max",
    }
  }

  fn variadic(self) -> bool {
    matches!(self, Self::Min | Self::Max)
  }

  /// Checks the number of arguments.
  pub(crate) fn check_count(self, found: usize) -> Result<(), ExprErrorKind> {
    let (ok, expected) = if self.variadic() {
      ((2..=MAX_ARGUMENTS).contains(&found), "2 to 16")
    } else {
      (found == 1, "1")
    };
    if ok {
      Ok(())
    } else {
      Err(ExprErrorKind::ArgumentCount {
        name: self.name(),
        expected,
        found,
      })
    }
  }

  /// Applies the function to evaluated arguments (`nodes` give the spans for errors).
  pub(crate) fn apply(self, arguments: &[Quantity], nodes: &[Node]) -> ExprResult<Quantity> {
    let first = &nodes[0];
    let value = arguments[0];
    match self {
      Self::Sin | Self::Cos | Self::Tan => angle_argument(value, first).map(|v| plain(self.compute(v))),
      Self::Asin | Self::Acos => unit_range(value, first).map(|v| angle(self.compute(v))),
      Self::Atan => plain_argument(value, first).map(|v| angle(v.atan())),
      Self::Sqrt => square_root(value, first),
      Self::Abs => Ok(Quantity {
        value: value.value.abs(),
        dimension: value.dimension,
      }),
      Self::Min | Self::Max => self.extreme(arguments, nodes),
    }
  }

  fn compute(self, v: f64) -> f64 {
    match self {
      Self::Sin => v.sin(),
      Self::Cos => v.cos(),
      Self::Tan => v.tan(),
      Self::Asin => v.asin(),
      _ => v.acos(),
    }
  }

  fn extreme(self, arguments: &[Quantity], nodes: &[Node]) -> ExprResult<Quantity> {
    let dimension = arguments[0].dimension;
    let mut best = arguments[0].value;
    for (argument, node) in arguments.iter().zip(nodes).skip(1) {
      if argument.dimension != dimension {
        return Err(mismatch(dimension, argument.dimension, node));
      }
      best = if self == Self::Min {
        best.min(argument.value)
      } else {
        best.max(argument.value)
      };
    }
    Ok(Quantity { value: best, dimension })
  }
}

fn plain(value: f64) -> Quantity {
  Quantity::number(value)
}

fn angle(value: f64) -> Quantity {
  Quantity {
    value,
    dimension: Dimension::ANGLE,
  }
}

fn mismatch(expected: Dimension, found: Dimension, node: &Node) -> ExprError {
  ExprError::at_node(ExprErrorKind::DimensionMismatch { expected, found }, node)
}

/// An angle, or a plain number read as radians.
fn angle_argument(value: Quantity, node: &Node) -> ExprResult<f64> {
  if value.dimension == Dimension::ANGLE || value.dimension.is_none() {
    Ok(value.value)
  } else {
    Err(mismatch(Dimension::ANGLE, value.dimension, node))
  }
}

fn plain_argument(value: Quantity, node: &Node) -> ExprResult<f64> {
  if value.dimension.is_none() {
    Ok(value.value)
  } else {
    Err(mismatch(Dimension::NONE, value.dimension, node))
  }
}

fn unit_range(value: Quantity, node: &Node) -> ExprResult<f64> {
  let number = plain_argument(value, node)?;
  if (-1.0..=1.0).contains(&number) {
    Ok(number)
  } else {
    Err(ExprError::at_node(
      ExprErrorKind::Domain("the argument of asin and acos must be between -1 and 1"),
      node,
    ))
  }
}

fn square_root(value: Quantity, node: &Node) -> ExprResult<Quantity> {
  if value.value < 0.0 {
    return Err(ExprError::at_node(
      ExprErrorKind::Domain("the square root of a negative number"),
      node,
    ));
  }
  let dimension = value.dimension.sqrt().ok_or_else(|| {
    ExprError::at_node(
      ExprErrorKind::Domain("the square root needs an even power of every unit"),
      node,
    )
  })?;
  Ok(Quantity {
    value: value.value.sqrt(),
    dimension,
  })
}
