//! Evaluates a syntax tree to a quantity (value in mm or rad with its dimension).

use super::ast::{BinaryOp, Node, NodeKind};
use super::dimension::{Dimension, Quantity, Unit};
use super::error::{ExprError, ExprErrorKind, ExprResult};
use super::function::Function;

/// What a name stands for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NameValue {
  /// A parameter with its value.
  Found(Quantity),
  /// A parameter that exists but could not be evaluated.
  Failed,
  /// No such parameter.
  Missing,
}

/// Evaluates `node`; `names` resolves parameter names.
pub fn evaluate(node: &Node, names: &dyn Fn(&str) -> NameValue) -> ExprResult<Quantity> {
  let quantity = match &node.kind {
    NodeKind::Number(quantity) => *quantity,
    NodeKind::Name(name) => name_value(node, name, names)?,
    NodeKind::Negate(inner) => negate(inner, names)?,
    NodeKind::Binary(op, left, right) => binary(node, *op, left, right, names)?,
    NodeKind::Call(function, arguments) => call(*function, arguments, names)?,
  };
  finite(quantity, node)
}

fn negate(inner: &Node, names: &dyn Fn(&str) -> NameValue) -> ExprResult<Quantity> {
  let inner = evaluate(inner, names)?;
  Ok(Quantity {
    value: -inner.value,
    dimension: inner.dimension,
  })
}

fn call(function: Function, arguments: &[Node], names: &dyn Fn(&str) -> NameValue) -> ExprResult<Quantity> {
  let values = arguments
    .iter()
    .map(|argument| evaluate(argument, names))
    .collect::<ExprResult<Vec<_>>>()?;
  function.apply(&values, arguments)
}

/// Evaluates `node` and requires `expected`. A plain number is accepted when `default_unit` has the expected
/// dimension: it is read in that unit (the unit of the parameter, so `5` in a length parameter in `cm` is 50 mm).
pub fn evaluate_as(
  node: &Node,
  names: &dyn Fn(&str) -> NameValue,
  expected: Dimension,
  default_unit: Unit,
) -> ExprResult<f64> {
  let quantity = evaluate(node, names)?;
  if quantity.dimension == expected {
    Ok(quantity.value)
  } else if quantity.dimension.is_none() && default_unit.dimension() == expected {
    finite(
      Quantity {
        value: quantity.value * default_unit.factor(),
        dimension: expected,
      },
      node,
    )
    .map(|scaled| scaled.value)
  } else {
    Err(ExprError::at_node(
      ExprErrorKind::DimensionMismatch {
        expected,
        found: quantity.dimension,
      },
      node,
    ))
  }
}

fn finite(quantity: Quantity, node: &Node) -> ExprResult<Quantity> {
  if quantity.value.is_finite() {
    Ok(quantity)
  } else {
    Err(ExprError::at_node(ExprErrorKind::NotFinite, node))
  }
}

fn name_value(node: &Node, name: &str, names: &dyn Fn(&str) -> NameValue) -> ExprResult<Quantity> {
  if name == "pi" {
    return Ok(Quantity::number(std::f64::consts::PI));
  }
  match names(name) {
    NameValue::Found(quantity) => Ok(quantity),
    NameValue::Failed => Err(ExprError::at_node(ExprErrorKind::BrokenDependency(name.into()), node)),
    NameValue::Missing => Err(ExprError::at_node(ExprErrorKind::UnknownName(name.into()), node)),
  }
}

fn binary(
  node: &Node,
  op: BinaryOp,
  left: &Node,
  right: &Node,
  names: &dyn Fn(&str) -> NameValue,
) -> ExprResult<Quantity> {
  let a = evaluate(left, names)?;
  let b = evaluate(right, names)?;
  match op {
    BinaryOp::Add | BinaryOp::Sub => add_or_subtract(op, a, b, right),
    BinaryOp::Mul => product(a, b, node, |x, y| x * y, Dimension::times),
    BinaryOp::Div => divide(a, b, node, right),
    BinaryOp::Pow => power(a, b, node, right),
  }
}

fn add_or_subtract(op: BinaryOp, a: Quantity, b: Quantity, right: &Node) -> ExprResult<Quantity> {
  if a.dimension != b.dimension {
    return Err(ExprError::at_node(
      ExprErrorKind::DimensionMismatch {
        expected: a.dimension,
        found: b.dimension,
      },
      right,
    ));
  }
  let value = if op == BinaryOp::Add {
    a.value + b.value
  } else {
    a.value - b.value
  };
  Ok(Quantity {
    value,
    dimension: a.dimension,
  })
}

fn product(
  a: Quantity,
  b: Quantity,
  node: &Node,
  combine: fn(f64, f64) -> f64,
  dimension: fn(Dimension, Dimension) -> Option<Dimension>,
) -> ExprResult<Quantity> {
  let dimension = dimension(a.dimension, b.dimension)
    .ok_or_else(|| ExprError::at_node(ExprErrorKind::Domain("the units of the result are too large"), node))?;
  Ok(Quantity {
    value: combine(a.value, b.value),
    dimension,
  })
}

fn divide(a: Quantity, b: Quantity, node: &Node, right: &Node) -> ExprResult<Quantity> {
  if b.value == 0.0 {
    return Err(ExprError::at_node(ExprErrorKind::DivisionByZero, right));
  }
  product(a, b, node, |x, y| x / y, Dimension::divided_by)
}

fn power(base: Quantity, exponent: Quantity, node: &Node, right: &Node) -> ExprResult<Quantity> {
  if !exponent.dimension.is_none() {
    return Err(ExprError::at_node(
      ExprErrorKind::DimensionMismatch {
        expected: Dimension::NONE,
        found: exponent.dimension,
      },
      right,
    ));
  }
  if base.value == 0.0 && exponent.value < 0.0 {
    return Err(ExprError::at_node(ExprErrorKind::DivisionByZero, node));
  }
  let dimension = power_dimension(base.dimension, exponent.value, node)?;
  let value = base.value.powf(exponent.value);
  if value.is_nan() {
    return Err(ExprError::at_node(
      ExprErrorKind::Domain("a negative number cannot be raised to a fractional power"),
      node,
    ));
  }
  Ok(Quantity { value, dimension })
}

fn power_dimension(base: Dimension, exponent: f64, node: &Node) -> ExprResult<Dimension> {
  if base.is_none() {
    return Ok(Dimension::NONE);
  }
  let whole = exponent.fract() == 0.0 && exponent.abs() <= f64::from(super::dimension::MAX_DIMENSION_EXPONENT);
  let message = if whole {
    "the units of the result are too large"
  } else {
    "a value with a unit needs a whole exponent (at most 8)"
  };
  // The cast is exact: `whole` guarantees an integer of magnitude at most 8.
  whole
    .then(|| base.powi(exponent as i32))
    .flatten()
    .ok_or_else(|| ExprError::at_node(ExprErrorKind::Domain(message), node))
}
