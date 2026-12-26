//! The text of an expression stored in a step; parsed and evaluated when the model is rebuilt.

use serde::{Deserialize, Serialize};

use crate::expr::MAX_EXPR_CHARS;

/// An expression as the user typed it (`"12 mm"`, `"width / 2"`). Limited to [`MAX_EXPR_CHARS`] characters when read
/// from a file; its syntax is checked when it is evaluated, so one bad input never makes a file unreadable.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Expression(String);

impl Expression {
  /// An expression from text; `None` when it is too long.
  pub fn new(text: impl Into<String>) -> Option<Self> {
    Self::try_from(text.into()).ok()
  }

  /// The text.
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl TryFrom<String> for Expression {
  type Error = String;

  fn try_from(text: String) -> Result<Self, String> {
    if text.chars().take(MAX_EXPR_CHARS + 1).count() > MAX_EXPR_CHARS {
      Err(format!("an expression is longer than {MAX_EXPR_CHARS} characters"))
    } else {
      Ok(Self(text))
    }
  }
}

impl From<Expression> for String {
  fn from(expression: Expression) -> String {
    expression.0
  }
}
