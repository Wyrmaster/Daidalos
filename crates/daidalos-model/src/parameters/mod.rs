//! User parameters: the stored [`Parameter`], the dependency graph and the evaluated [`ParameterTable`].

mod graph;
mod table;

use serde::{Deserialize, Serialize};

use crate::expr::{Unit, is_reserved_name};

pub use graph::{Analysis, analyze};
pub use table::{ParameterTable, Update};

/// The longest parameter name in characters.
pub const MAX_PARAMETER_NAME_CHARS: usize = 64;

/// A user parameter: a name, an expression, the unit it is shown in and a comment. The value is derived (see
/// [`ParameterTable`]) and not stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parameter {
  /// Unique name: a letter or underscore, then letters, digits and underscores; not a unit, function or `pi`.
  pub name: String,
  /// The expression text.
  pub expression: String,
  /// The unit of the value; a plain number in the expression is read in this unit.
  #[serde(default)]
  pub unit: Unit,
  /// Free text.
  #[serde(default)]
  pub comment: String,
}

/// Whether `name` can be a parameter name.
pub fn is_valid_parameter_name(name: &str) -> bool {
  let mut chars = name.chars();
  let starts_well = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
  starts_well
    && name.chars().count() <= MAX_PARAMETER_NAME_CHARS
    && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    && !is_reserved_name(name)
}
