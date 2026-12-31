//! Numeric entry while drawing (pure): type a number and the tool uses it instead of the pointer (a length, an angle, a
//! radius, a width), Tab moves to the next field, Backspace edits, Enter accepts. The text is an expression of the
//! model's language, so `12`, `2 * width` and `45 deg` all work; it is checked with the document's parameters.

use daidalos_model::document::Document;

use crate::forms::expr::{ExprKind, ExprProblem, ExprStatus, ExprValue, check_expression};
use crate::tools::event::ToolKey;
use crate::tools::overlay::{FieldBox, FieldState};

/// One field of the entry: its name and what its text has to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
  pub label: &'static str,
  pub kind: ExprKind,
}

/// What a field's value has to be besides being a valid expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
  /// Anything the expression gives (an angle, a signed length).
  Free,
  /// A size: greater than zero and at most `MAX_SIZE` mm; zero, negative and huge values are errors in the box.
  Positive,
  /// Not zero (a line's length, where a negative one turns the line round) and at most `MAX_SIZE` mm.
  NonZero,
}

/// The biggest size (mm) a box takes.
pub const MAX_SIZE: f64 = 1e9;

/// The fields of one drawing step and what has been typed in them.
#[derive(Clone, Debug, PartialEq)]
pub struct NumericInput {
  fields: Vec<Field>,
  texts: Vec<String>,
  rules: Vec<Rule>,
  active: usize,
  /// Any accepted character may start the text (a parameter name); drawing tools keep letters for their keys.
  free_start: bool,
  /// Box 1 follows box 0 times this (a circle: the diameter is twice the radius); typing in one clears the other.
  ratio: Option<f64>,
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
      rules: vec![Rule::Free; fields.len()],
      active: 0,
      free_start: false,
      ratio: None,
    }
  }

  /// Two boxes that follow each other: box 1 is box 0 times `ratio`. What is typed in one is the value; the other shows
  /// what follows from it.
  pub fn linked(fields: &[Field; 2], ratio: f64) -> Self {
    Self {
      ratio: Some(ratio),
      ..Self::new(fields).with_rule(Rule::Positive, &[0, 1])
    }
  }

  /// Gives the boxes `indices` this rule.
  pub fn with_rule(mut self, rule: Rule, indices: &[usize]) -> Self {
    for index in indices {
      if let Some(slot) = self.rules.get_mut(*index) {
        *slot = rule;
      }
    }
    self
  }

  /// An entry that is the whole point of the moment (a dimension's value): letters may start the text, so parameter names
  /// can be typed.
  pub fn free(fields: &[Field]) -> Self {
    Self {
      free_start: true,
      ..Self::new(fields)
    }
  }

  /// Puts text into a field (the expression of a dimension that is edited).
  pub fn set_text(&mut self, index: usize, text: &str) {
    if let Some(slot) = self.texts.get_mut(index) {
      *slot = text.to_string();
    }
  }

  /// What was typed in field `index`.
  pub fn text(&self, index: usize) -> &str {
    self.texts.get(index).map_or("", String::as_str)
  }

  /// The text of field `index` when it is an expression and not just a number (`width / 2`, `12 mm`): the dimension then
  /// keeps it, so a parameter that changes drives the sketch. `None` for an empty, wrong or plain-number field.
  pub fn expression(&self, index: usize, document: &Document) -> Option<String> {
    let text = self.text(index).trim().replace(',', ".");
    let plain = text.parse::<f64>().is_ok();
    (!text.is_empty() && !plain && self.value(index, document).is_some()).then_some(text)
  }

  /// Whether anything has been typed.
  pub fn is_typing(&self) -> bool {
    self.texts.iter().any(|text| !text.is_empty())
  }

  /// The box that holds typed text (the last one with text), if any.
  pub fn source(&self) -> Option<usize> {
    (0..self.fields.len())
      .rev()
      .find(|index| !self.texts[*index].is_empty())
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
      ToolKey::Tab if self.fields.len() > 1 => self.step(1),
      ToolKey::BackTab if self.fields.len() > 1 => self.step(self.fields.len() - 1),
      _ => false,
    }
  }

  /// Moves the cursor `by` boxes on, wrapping around.
  fn step(&mut self, by: usize) -> bool {
    self.active = (self.active + by) % self.fields.len();
    true
  }

  fn push(&mut self, c: char) -> bool {
    let text = &mut self.texts[self.active];
    if !accepts(text.is_empty() && !self.free_start, c) {
      return false;
    }
    text.push(c);
    if self.ratio.is_some() {
      self.texts[1 - self.active].clear();
    }
    true
  }

  fn status(&self, index: usize, document: &Document) -> ExprStatus {
    let text = self.texts[index].replace(',', ".");
    match check_expression(&text, self.fields[index].kind, document) {
      ExprStatus::Value(value) => self.ruled(index, value),
      other => other,
    }
  }

  /// The value, or the problem when it breaks the rule of its box.
  fn ruled(&self, index: usize, value: ExprValue) -> ExprStatus {
    let reason = match self.rules[index] {
      Rule::Free => None,
      Rule::Positive if value.base <= 0.0 => Some("greater than zero"),
      Rule::NonZero if value.base == 0.0 => Some("greater than zero"),
      Rule::Positive | Rule::NonZero if value.base.abs() > MAX_SIZE => Some("at most 1e9 mm"),
      _ => None,
    };
    match reason {
      None => ExprStatus::Value(value),
      Some(reason) => ExprStatus::Error(ExprProblem {
        message: format!("The {} must be {reason}.", self.fields[index].label.to_lowercase()),
        span: None,
      }),
    }
  }

  /// The value typed into field `index`, in mm or radians: `None` when nothing was typed or the text is wrong. In linked
  /// boxes the one that was not typed has the value that follows from the other.
  pub fn value(&self, index: usize, document: &Document) -> Option<f64> {
    if let ExprStatus::Value(value) = self.status(index, document) {
      return Some(value.base);
    }
    let ratio = self.ratio.filter(|_| self.texts[index].is_empty())?;
    let ExprStatus::Value(other) = self.status(1 - index, document) else {
      return None;
    };
    Some(if index == 1 {
      other.base * ratio
    } else {
      other.base / ratio
    })
  }

  /// Whether a field holds text that is not a valid value (Enter must not accept it).
  pub fn has_error(&self, document: &Document) -> bool {
    self.first_error(document).is_some()
  }

  /// The reason of the first box with a wrong text, for the toast of a refused Enter.
  pub fn first_error(&self, document: &Document) -> Option<String> {
    (0..self.fields.len()).find_map(|index| match self.status(index, document) {
      ExprStatus::Error(problem) => Some(problem.message),
      _ => None,
    })
  }

  /// The boxes shown next to the pointer: every field with what was typed or, for the others, the live value from the
  /// pointer (`live`, one text per field; a linked box shows what follows from the typed one); the active box gets the
  /// cursor.
  pub fn boxes(&self, live: &[String], document: &Document) -> Vec<FieldBox> {
    self
      .fields
      .iter()
      .enumerate()
      .map(|(index, field)| FieldBox {
        label: field.label.to_string(),
        text: self.shown(index, live.get(index).map_or("", String::as_str), document),
        state: self.state(index, document),
        active: index == self.active,
      })
      .collect()
  }

  fn state(&self, index: usize, document: &Document) -> FieldState {
    if self.texts[index].is_empty() {
      return FieldState::Live;
    }
    match self.status(index, document) {
      ExprStatus::Error(problem) => FieldState::Error(problem.message),
      _ => FieldState::Typed,
    }
  }

  fn shown(&self, index: usize, live: &str, document: &Document) -> String {
    if !self.texts[index].is_empty() {
      return self.texts[index].clone();
    }
    let follows = self.ratio.is_some() && !self.texts[1 - index].is_empty();
    match (follows, self.value(index, document)) {
      (true, Some(value)) => crate::sketching::draw::number_text(self.fields[index].kind, value),
      (true, None) => String::new(),
      _ => live.to_string(),
    }
  }

  /// The boxes as one line of text, `Length: 12|   Angle: 45 deg` (the cursor is the bar, a wrong text has a question mark),
  /// for the tests and the hint of a screen reader.
  pub fn display(&self, live: &[String], document: &Document) -> String {
    text_of(&self.boxes(live, document))
  }
}

/// The text form of boxes: the typed ones with the cursor bar when active, the live ones as they are.
pub fn text_of(boxes: &[FieldBox]) -> String {
  let parts: Vec<String> = boxes
    .iter()
    .map(|field| match &field.state {
      FieldState::Live => format!("{}: {}", field.label, field.text),
      FieldState::Typed => format!("{}: {}{}", field.label, field.text, if field.active { "|" } else { "" }),
      FieldState::Error(_) => format!(
        "{}: {}{} ?",
        field.label,
        field.text,
        if field.active { "|" } else { "" }
      ),
    })
    .collect();
  parts.join("   ")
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

  #[test]
  fn a_free_entry_starts_with_a_parameter_name_and_reports_expressions() {
    let doc = document();
    let mut input = NumericInput::free(&[LENGTH]);
    for c in "width / 2".chars() {
      assert!(input.key(ToolKey::Char(c)), "{c}");
    }
    assert_eq!(input.value(0, &doc), Some(20.0));
    assert_eq!(input.expression(0, &doc).as_deref(), Some("width / 2"));
    input.clear();
    type_text(&mut input, "12,5");
    assert_eq!(input.expression(0, &doc), None, "a plain number is no expression");
    input.clear();
    type_text(&mut input, "1 +");
    assert_eq!(input.expression(0, &doc), None, "neither is a wrong text");
    input.set_text(0, "width");
    assert_eq!(input.text(0), "width");
    assert_eq!(input.expression(0, &doc).as_deref(), Some("width"));
  }

  const RADIUS: Field = Field {
    label: "Radius",
    kind: ExprKind::Length,
  };
  const DIAMETER: Field = Field {
    label: "Diameter",
    kind: ExprKind::Length,
  };

  fn active_box(input: &NumericInput, doc: &Document) -> usize {
    input.boxes(&[], doc).iter().position(|field| field.active).unwrap()
  }

  #[test]
  fn tab_and_shift_tab_wrap_around_with_nothing_typed() {
    let doc = document();
    let mut input = NumericInput::new(&[LENGTH, ANGLE]);
    assert_eq!(active_box(&input, &doc), 0);
    assert!(input.key(ToolKey::Tab));
    assert_eq!(active_box(&input, &doc), 1);
    assert!(input.key(ToolKey::Tab));
    assert_eq!(active_box(&input, &doc), 0);
    assert!(input.key(ToolKey::BackTab));
    assert_eq!(active_box(&input, &doc), 1);
    let mut single = NumericInput::new(&[LENGTH]);
    assert!(
      !single.key(ToolKey::Tab) && !single.key(ToolKey::BackTab),
      "one box has nowhere to go"
    );
  }

  #[test]
  fn linked_boxes_follow_the_one_that_was_typed() {
    let doc = document();
    let mut input = NumericInput::linked(&[RADIUS, DIAMETER], 2.0);
    type_text(&mut input, "5");
    assert_eq!(input.value(0, &doc), Some(5.0));
    assert_eq!(input.value(1, &doc), Some(10.0));
    assert_eq!(input.source(), Some(0));
    input.key(ToolKey::Tab);
    type_text(&mut input, "7");
    assert_eq!(input.text(0), "", "typing in the other box clears the first");
    assert_eq!(input.value(0, &doc), Some(3.5));
    assert_eq!(input.source(), Some(1));
    let shown = input.boxes(&["0 mm".into(), "0 mm".into()], &doc);
    assert_eq!(
      (shown[0].text.as_str(), shown[0].state.clone()),
      ("3.5 mm", FieldState::Live)
    );
    assert_eq!(
      (shown[1].text.as_str(), shown[1].state.clone()),
      ("7", FieldState::Typed)
    );
    input.clear();
    assert_eq!(input.value(0, &doc), None);
  }

  #[test]
  fn a_wrong_text_gives_the_reason_in_its_box() {
    let doc = document();
    let mut input = NumericInput::new(&[LENGTH]);
    type_text(&mut input, "1 +");
    let shown = input.boxes(&[String::new()], &doc);
    assert!(matches!(&shown[0].state, FieldState::Error(reason) if !reason.is_empty()));
    assert_eq!(text_of(&shown), "Length: 1 +| ?");
  }

  #[test]
  fn sizes_that_are_zero_negative_or_huge_are_errors_with_their_reason() {
    let doc = document();
    let mut input = NumericInput::new(&[LENGTH]).with_rule(Rule::Positive, &[0]);
    for (text, reason) in [
      ("0", "greater than zero"),
      ("-3", "greater than zero"),
      ("2e9", "at most"),
    ] {
      input.clear();
      text.chars().for_each(|c| {
        input.key(ToolKey::Char(c));
      });
      assert!(input.has_error(&doc), "{text}");
      assert!(input.first_error(&doc).unwrap().contains(reason), "{text}");
      assert!(input.value(0, &doc).is_none(), "{text}");
    }
    let mut signed = NumericInput::new(&[LENGTH]).with_rule(Rule::NonZero, &[0]);
    "-4".chars().for_each(|c| {
      signed.key(ToolKey::Char(c));
    });
    assert_eq!(signed.value(0, &doc), Some(-4.0));
  }
}
