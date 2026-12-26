//! Evaluating the expressions of a step to numbers in mm and rad, and remembering which parameters were read (the
//! step's cache entry depends on exactly those).

use std::cell::RefCell;
use std::collections::BTreeMap;

use daidalos_kernel::{MAX_PATTERN_COUNT, MAX_SIZE};

use super::error::{StepError, StepResult};
use crate::document::Expression;
use crate::expr::{Dimension, NameValue, Quantity, Unit, evaluate, evaluate_as, parse};
use crate::parameters::{Parameter, ParameterTable};

/// A count that was limited to what the kernel allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Count {
  /// The count to use.
  pub value: usize,
  /// Whether the expression asked for more.
  pub clamped: bool,
}

/// The parameters of a document, evaluated, with a record of the names that were looked up.
pub struct Evaluator {
  table: ParameterTable,
  used: RefCell<BTreeMap<String, NameValue>>,
}

impl Evaluator {
  /// Evaluates all parameters.
  pub fn new(parameters: &[Parameter]) -> Self {
    Self {
      table: ParameterTable::from_parameters(parameters),
      used: RefCell::new(BTreeMap::new()),
    }
  }

  /// What a name stands for now.
  pub fn lookup(&self, name: &str) -> NameValue {
    match (self.table.value(name), self.table.get(name)) {
      (Some(Ok(value)), Some(parameter)) => NameValue::Found(Quantity {
        value,
        dimension: parameter.unit.dimension(),
      }),
      (Some(Err(_)), _) => NameValue::Failed,
      _ => NameValue::Missing,
    }
  }

  fn lookup_recording(&self, name: &str) -> NameValue {
    let value = self.lookup(name);
    self.used.borrow_mut().insert(name.to_string(), value);
    value
  }

  /// The parameters read since the last call, with the values they had.
  pub fn take_used(&self) -> Vec<(String, NameValue)> {
    std::mem::take(&mut *self.used.borrow_mut()).into_iter().collect()
  }

  fn failure(expression: &Expression, error: impl std::fmt::Display) -> StepError {
    StepError::failed(format!("'{}': {error}", expression.as_str()))
  }

  fn quantity(&self, expression: &Expression) -> StepResult<Quantity> {
    let tree = parse(expression.as_str()).map_err(|error| Self::failure(expression, error))?;
    evaluate(&tree, &|name| self.lookup_recording(name)).map_err(|error| Self::failure(expression, error))
  }

  fn dimensional(&self, expression: &Expression, expected: Dimension, unit: Unit) -> StepResult<f64> {
    let tree = parse(expression.as_str()).map_err(|error| Self::failure(expression, error))?;
    evaluate_as(&tree, &|name| self.lookup_recording(name), expected, unit)
      .map_err(|error| Self::failure(expression, error))
  }

  /// A length in mm, finite and within the kernel's size limit.
  pub fn length(&self, expression: &Expression) -> StepResult<f64> {
    let value = self.dimensional(expression, Dimension::LENGTH, Unit::Mm)?;
    if value.abs() > MAX_SIZE {
      return Err(Self::failure(
        expression,
        format!("a length is limited to {MAX_SIZE:e} mm"),
      ));
    }
    Ok(value)
  }

  /// An angle in rad; a plain number is read as degrees.
  pub fn angle(&self, expression: &Expression) -> StepResult<f64> {
    self.dimensional(expression, Dimension::ANGLE, Unit::Deg)
  }

  /// A plain number (a factor).
  pub fn number(&self, expression: &Expression) -> StepResult<f64> {
    let quantity = self.quantity(expression)?;
    if quantity.dimension.is_none() {
      Ok(quantity.value)
    } else {
      Err(Self::failure(
        expression,
        "a plain number is needed here, without a unit",
      ))
    }
  }

  /// A whole number of at least 1, limited to the kernel's pattern limit.
  pub fn count(&self, expression: &Expression) -> StepResult<Count> {
    let value = self.number(expression)?;
    let rounded = value.round();
    if (value - rounded).abs() > 1e-9 {
      return Err(Self::failure(expression, "a count must be a whole number"));
    }
    if rounded < 1.0 {
      return Err(Self::failure(expression, "a count must be at least 1"));
    }
    let limit = MAX_PATTERN_COUNT as f64;
    Ok(Count {
      value: rounded.min(limit) as usize,
      clamped: rounded > limit,
    })
  }

  /// Three lengths (a point or a vector).
  pub fn point(&self, expressions: &[Expression; 3]) -> StepResult<[f64; 3]> {
    Ok([
      self.length(&expressions[0])?,
      self.length(&expressions[1])?,
      self.length(&expressions[2])?,
    ])
  }
}
