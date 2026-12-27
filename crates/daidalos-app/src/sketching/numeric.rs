//! Numeric entry while drawing (pure): type a number and the tool uses it instead of the pointer (a length, an angle, a
//! radius, a width), Tab moves to the next field, Backspace edits, Enter accepts. The text is an expression of the
//! model's language, so `12`, `2 * width` and `45 deg` all work; it is checked with the document's parameters.

use daidalos_model::document::Document;

use crate::forms::expr::{ExprKind, ExprStatus, check_expression};
use crate::tools::event::ToolKey;

/// One field of the entry: its name and what its text has to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
  pub label: &'static str,
  pub kind: ExprKind,
}

/// The fields of one drawing step and what has been typed in them.
#[derive(Clone, Debug, PartialEq)]
pub struct NumericInput {
  fields: Vec<Field>,
  texts: Vec<String>,
  active: usize,
}

/// Whether `c` may be typed into a field that already holds text (`first`: it is empty).
pub fn accepts(first: bool, c: char) -> bool {
  if first {
    return c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '(');
  }
  c.is_alphanumeric() || matches!(c, '_' | '.' | ',' | '+' | '-' | '*' | '/' | '^' | '(' | ')' | '%' | ' ')
}

impl NumericInput {
  pub fn new(fields: &[Field]) -> Self {
    Self {
      fields: fields.to_vec(),
      texts: vec![String::new(); fields.len()],
      active: 0,
    }
  }

  /// Whether anything has been typed.
  pub fn is_typing(&self) -> bool {
    self.texts.iter().any(|text| !text.is_empty())
  }

  /// Makes field `index` the one that receives the typing.
  pub fn focus(&mut self, index: usize) {
    self.active = index.min(self.fields.len() - 1);
  }

  pub fn clear(&mut self) {
    self.texts.iter_mut().for_each(String::clear);
    self.active = 0;
  }

  /// Handles a key; returns whether the entry used it. A character that cannot start a number is left alone while the
  /// field is empty (so the tool's own keys work), and everything that edits the text is used.
  pub fn key(&mut self, key: ToolKey) -> bool {
    match key {
      ToolKey::Char(c) => self.push(c),
      ToolKey::Backspace if self.is_typing() => {
        self.texts[self.active].pop();
        true
      }
      ToolKey::Tab if self.is_typing() && self.fields.len() > 1 => {
        self.active = (self.active + 1) % self.fields.len();
        true
      }
      _ => false,
    }
  }

  fn push(&mut self, c: char) -> bool {
    let text = &mut self.texts[self.active];
    if !accepts(text.is_empty(), c) {
      return false;
    }
    text.push(c);
    true
  }

  fn status(&self, index: usize, document: &Document) -> ExprStatus {
    let text = self.texts[index].replace(',', ".");
    check_expression(&text, self.fields[index].kind, document)
  }

  /// The value typed into field `index`, in mm or radians: `None` when nothing was typed or the text is wrong.
  pub fn value(&self, index: usize, document: &Document) -> Option<f64> {
    match self.status(index, document) {
      ExprStatus::Value(value) => Some(value.base),
      _ => None,
    }
  }

  /// Whether a field holds text that is not a valid value (Enter must not accept it).
  pub fn has_error(&self, document: &Document) -> bool {
    (0..self.fields.len()).any(|index| matches!(self.status(index, document), ExprStatus::Error(_)))
  }

  /// The line shown next to the pointer: every field with what was typed or, for the others, the live value from the
  /// pointer (`live`, one text per field); the active field has a caret.
  pub fn display(&self, live: &[String], document: &Document) -> String {
    let parts: Vec<String> = self
      .fields
      .iter()
      .enumerate()
      .map(|(index, field)| self.part(index, field, live.get(index).map_or("", String::as_str), document))
      .collect();
    parts.join("   ")
  }

  fn part(&self, index: usize, field: &Field, live: &str, document: &Document) -> String {
    let text = &self.texts[index];
    if text.is_empty() {
      return format!("{}: {live}", field.label);
    }
    let caret = if index == self.active { "|" } else { "" };
    let mark = if matches!(self.status(index, document), ExprStatus::Error(_)) {
      " ?"
    } else {
      ""
    };
    format!("{}: {text}{caret}{mark}", field.label)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_model::expr::Unit;
  use daidalos_model::parameters::Parameter;

  const LENGTH: Field = Field {
    label: "Length",
    kind: ExprKind::Length,
  };
  const ANGLE: Field = Field {
    label: "Angle",
    kind: ExprKind::Angle,
  };

  fn document() -> Document {
    let mut document = Document::new();
    document
      .set_parameter(Parameter {
        name: "width".into(),
        expression: "40 mm".into(),
        unit: Unit::Mm,
        comment: String::new(),
      })
      .unwrap();
    document
  }

  fn type_text(input: &mut NumericInput, text: &str) {
    for c in text.chars() {
      assert!(input.key(ToolKey::Char(c)), "{c}");
    }
  }

  #[test]
  fn a_number_can_only_start_with_a_digit_a_point_a_minus_or_a_bracket() {
    let mut input = NumericInput::new(&[LENGTH]);
    for c in ['l', 'x', '+', '*', ' '] {
      assert!(!input.key(ToolKey::Char(c)), "{c}");
    }
    assert!(!input.is_typing());
    assert!(input.key(ToolKey::Char('1')));
    assert!(input.key(ToolKey::Char('x')), "later characters may be letters");
    assert!(input.is_typing());
  }

  #[test]
  fn expressions_and_units_are_evaluated_with_the_parameters() {
    let doc = document();
    let mut input = NumericInput::new(&[LENGTH]);
    type_text(&mut input, "2.5 + 1");
    assert_eq!(input.value(0, &doc), Some(3.5));
    input.clear();
    type_text(&mut input, "12,5");
    assert_eq!(input.value(0, &doc), Some(12.5));
    input.clear();
    type_text(&mut input, "2 * width");
    assert_eq!(input.value(0, &doc), Some(80.0));
    input.clear();
    type_text(&mut input, "1 in");
    assert_eq!(input.value(0, &doc), Some(25.4));
  }

  #[test]
  fn angles_are_degrees_and_come_back_in_radians() {
    let doc = document();
    let mut input = NumericInput::new(&[LENGTH, ANGLE]);
    type_text(&mut input, "10");
    assert!(input.key(ToolKey::Tab));
    type_text(&mut input, "90");
    assert_eq!(input.value(0, &doc), Some(10.0));
    assert!((input.value(1, &doc).unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
  }

  #[test]
  fn backspace_edits_and_is_left_alone_when_nothing_was_typed() {
    let mut input = NumericInput::new(&[LENGTH]);
    assert!(!input.key(ToolKey::Backspace));
    assert!(!input.key(ToolKey::Tab));
    type_text(&mut input, "12");
    assert!(input.key(ToolKey::Backspace));
    assert_eq!(input.value(0, &document()), Some(1.0));
    assert!(input.key(ToolKey::Backspace));
    assert!(!input.is_typing());
  }

  #[test]
  fn wrong_text_is_an_error_and_untouched_fields_are_not() {
    let doc = document();
    let mut input = NumericInput::new(&[LENGTH, ANGLE]);
    assert!(!input.has_error(&doc));
    type_text(&mut input, "1 +");
    assert!(input.has_error(&doc));
    assert_eq!(input.value(0, &doc), None);
    assert_eq!(input.value(1, &doc), None);
  }

  #[test]
  fn the_display_shows_typed_text_with_a_caret_and_live_values_for_the_rest() {
    let doc = document();
    let mut input = NumericInput::new(&[LENGTH, ANGLE]);
    let live = ["10 mm".to_string(), "30 deg".to_string()];
    assert_eq!(input.display(&live, &doc), "Length: 10 mm   Angle: 30 deg");
    type_text(&mut input, "12");
    assert_eq!(input.display(&live, &doc), "Length: 12|   Angle: 30 deg");
    input.key(ToolKey::Tab);
    type_text(&mut input, "4x");
    assert_eq!(input.display(&live, &doc), "Length: 12   Angle: 4x| ?");
    input.clear();
    assert!(!input.is_typing());
  }
}
