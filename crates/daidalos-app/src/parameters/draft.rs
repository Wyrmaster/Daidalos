//! The rows of the Parameters dialog as plain data (no GTK): what the user has typed, the live check of every row
//! against the expression language, and applying the rows to the document as one edit.

use daidalos_model::document::{Document, MAX_PARAMETERS};
use daidalos_model::expr::{MAX_EXPR_CHARS, Unit, parse};
use daidalos_model::parameters::{Parameter, ParameterTable, is_valid_parameter_name};

use crate::forms::expr::format_number;
use crate::session::edit::{self, EditError, EditResult};

/// The units of the drop-down: none (a plain number), the lengths and the angles.
pub const UNITS: [Unit; 8] = [
  Unit::None,
  Unit::Mm,
  Unit::Cm,
  Unit::M,
  Unit::In,
  Unit::Ft,
  Unit::Deg,
  Unit::Rad,
];

/// The text the drop-down shows for a unit.
pub fn unit_label(unit: Unit) -> &'static str {
  match unit {
    Unit::None => "none",
    other => other.name(),
  }
}

/// A row: a parameter being edited.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
  /// The name the parameter has in the document; `None` for a row that was added in the dialog.
  pub original: Option<String>,
  pub name: String,
  pub expression: String,
  pub unit: Unit,
  pub comment: String,
}

impl Draft {
  /// A new, empty row (a length, the most common kind).
  pub fn blank() -> Self {
    Self {
      original: None,
      name: String::new(),
      expression: String::new(),
      unit: Unit::Mm,
      comment: String::new(),
    }
  }

  fn of(parameter: &Parameter) -> Self {
    Self {
      original: Some(parameter.name.clone()),
      name: parameter.name.clone(),
      expression: parameter.expression.clone(),
      unit: parameter.unit,
      comment: parameter.comment.clone(),
    }
  }

  fn to_parameter(&self) -> Parameter {
    Parameter {
      name: self.name.clone(),
      expression: self.expression.clone(),
      unit: self.unit,
      comment: self.comment.clone(),
    }
  }
}

/// The rows for the parameters of `document`.
pub fn drafts_of(document: &Document) -> Vec<Draft> {
  document.parameters().iter().map(Draft::of).collect()
}

/// What an expression comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
  /// Nothing typed, or no name to evaluate it under.
  Empty,
  /// The value in the unit of the row (`12.7 mm`).
  Shown(String),
  /// What is wrong with it.
  Problem(String),
}

/// The check of one row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowCheck {
  /// What is wrong with the name.
  pub name: Option<String>,
  pub value: Value,
}

impl RowCheck {
  pub fn is_ok(&self) -> bool {
    self.name.is_none() && matches!(self.value, Value::Shown(_))
  }

  /// The first thing wrong with the row, for the line under it.
  pub fn problem(&self) -> Option<&str> {
    match (&self.name, &self.value) {
      (Some(problem), _) | (None, Value::Problem(problem)) => Some(problem),
      _ => None,
    }
  }
}

fn name_problem(document: &Document, drafts: &[Draft], index: usize) -> Option<String> {
  let draft = &drafts[index];
  if index >= MAX_PARAMETERS {
    return Some(format!("There can be at most {MAX_PARAMETERS} parameters."));
  }
  if draft.name.is_empty() {
    return Some("Enter a name.".to_string());
  }
  if !is_valid_parameter_name(&draft.name) {
    return Some(format!(
      "'{}' is not a valid name: letters, digits and '_', not starting with a digit, not a unit or function.",
      draft.name
    ));
  }
  if drafts[..index].iter().any(|earlier| earlier.name == draft.name) {
    return Some(format!("The name '{}' is used twice.", draft.name));
  }
  match &draft.original {
    Some(original) if *original != draft.name => edit::check_parameter_rename(document, original, &draft.name)
      .err()
      .map(|error| {
        format!(
          "{} (change or remove its users and apply that first, then rename)",
          error.0
        )
      }),
    _ => None,
  }
}

fn value_of(table: &ParameterTable, draft: &Draft) -> Value {
  let text = draft.expression.trim();
  if text.is_empty() {
    return Value::Problem("Enter an expression.".to_string());
  }
  if text.chars().take(MAX_EXPR_CHARS + 1).count() > MAX_EXPR_CHARS {
    return Value::Problem(format!("The expression is longer than {MAX_EXPR_CHARS} characters."));
  }
  if let Err(error) = parse(text) {
    return Value::Problem(error.to_string());
  }
  match table.value(&draft.name) {
    Some(Ok(base)) => Value::Shown(shown(draft.unit, base)),
    Some(Err(error)) => Value::Problem(error.to_string()),
    None => Value::Empty,
  }
}

fn shown(unit: Unit, base: f64) -> String {
  let number = format_number(unit.from_base(base));
  match unit {
    Unit::None => number,
    unit => format!("{number} {}", unit.name()),
  }
}

/// Checks every row: the names (valid, unique, renamable) and what the expressions evaluate to when all rows are the
/// parameters (so a row that uses another row's new value or name, and a cycle between rows, show at once).
pub fn check(document: &Document, drafts: &[Draft]) -> Vec<RowCheck> {
  let names: Vec<Option<String>> = (0..drafts.len())
    .map(|index| name_problem(document, drafts, index))
    .collect();
  let usable: Vec<Parameter> = drafts
    .iter()
    .zip(&names)
    .filter(|(_, problem)| problem.is_none())
    .map(|(draft, _)| draft.to_parameter())
    .collect();
  let table = ParameterTable::from_parameters(&usable);
  drafts
    .iter()
    .zip(names)
    .map(|(draft, name)| RowCheck {
      value: if name.is_none() {
        value_of(&table, draft)
      } else {
        Value::Empty
      },
      name,
    })
    .collect()
}

/// Whether the rows hold something other than the parameters of `document`.
pub fn is_changed(document: &Document, drafts: &[Draft]) -> bool {
  drafts != drafts_of(document)
}

/// Makes the parameters of `document` the rows: removes the ones whose row is gone, renames, updates and adds. Refused
/// (nothing changed) when a row has a problem.
pub fn apply(document: &mut Document, drafts: &[Draft]) -> EditResult<()> {
  if let Some(problem) = check(document, drafts).iter().find_map(RowCheck::problem) {
    return Err(EditError(problem.to_string()));
  }
  let parameters = drafts.iter().map(Draft::to_parameter).collect();
  Ok(document.set_parameters(parameters)?)
}

/// What applying the rows would break: for every parameter whose row is gone, the steps and parameters that use it.
pub fn warnings(document: &Document, drafts: &[Draft]) -> Vec<String> {
  let kept: Vec<&str> = drafts.iter().filter_map(|draft| draft.original.as_deref()).collect();
  let table = document.parameter_table();
  let mut lines = Vec::new();
  for parameter in document
    .parameters()
    .iter()
    .filter(|p| !kept.contains(&p.name.as_str()))
  {
    let mut users: Vec<String> = document
      .parameter_users(&parameter.name)
      .into_iter()
      .filter_map(|id| document.step(id).map(|step| step.name.clone()))
      .collect();
    users.extend(table.dependents(&parameter.name));
    if !users.is_empty() {
      lines.push(format!(
        "Removing '{}' breaks what uses it: {}. You can undo this.",
        parameter.name,
        users.join(", ")
      ));
    }
  }
  lines
}

#[cfg(test)]
mod tests {
  use super::*;

  fn parameter(name: &str, expression: &str, unit: Unit) -> Parameter {
    Parameter {
      name: name.into(),
      expression: expression.into(),
      unit,
      comment: String::new(),
    }
  }

  fn document() -> Document {
    let mut document = Document::new();
    document.set_parameter(parameter("width", "40 mm", Unit::Mm)).unwrap();
    document
      .set_parameter(parameter("half", "width / 2", Unit::Mm))
      .unwrap();
    document.set_parameter(parameter("tilt", "30", Unit::Deg)).unwrap();
    document
  }

  fn row(name: &str, expression: &str, unit: Unit) -> Draft {
    Draft {
      original: None,
      name: name.into(),
      expression: expression.into(),
      unit,
      comment: String::new(),
    }
  }

  #[test]
  fn the_rows_start_as_the_parameters_and_show_their_values_in_their_unit() {
    let document = document();
    let drafts = drafts_of(&document);
    assert!(!is_changed(&document, &drafts));
    let values: Vec<Value> = check(&document, &drafts).into_iter().map(|check| check.value).collect();
    assert_eq!(
      values,
      [
        Value::Shown("40 mm".into()),
        Value::Shown("20 mm".into()),
        Value::Shown("30 deg".into())
      ]
    );
    let mut inches = drafts_of(&document);
    inches[0].unit = Unit::In;
    inches[0].expression = "2 in + 25.4 mm".into();
    assert_eq!(check(&document, &inches)[0].value, Value::Shown("3 in".into()));
  }

  #[test]
  fn expressions_use_other_rows_and_units_and_mistakes_are_named() {
    let document = document();
    let mut drafts = drafts_of(&document);
    drafts.push(row("depth", "half * 2 + 1 cm", Unit::Mm));
    drafts.push(row("bad", "2 +", Unit::Mm));
    drafts.push(row("angle", "10 mm", Unit::Deg));
    drafts.push(row("lost", "nothing * 2", Unit::Mm));
    drafts.push(row("blank", "  ", Unit::Mm));
    let checks = check(&document, &drafts);
    assert_eq!(checks[3].value, Value::Shown("50 mm".into()));
    assert!(
      matches!(&checks[4].value, Value::Problem(text) if !text.is_empty()),
      "{:?}",
      checks[4]
    );
    assert!(
      matches!(&checks[5].value, Value::Problem(text) if text.contains("angle")),
      "{:?}",
      checks[5]
    );
    assert!(
      matches!(&checks[6].value, Value::Problem(text) if text.contains("nothing")),
      "{:?}",
      checks[6]
    );
    assert_eq!(checks[7].problem(), Some("Enter an expression."));
    assert!(checks[3].is_ok() && !checks[4].is_ok());
  }

  #[test]
  fn cycles_between_rows_are_rejected_live() {
    let document = document();
    let mut drafts = drafts_of(&document);
    drafts[0].expression = "half * 2".into();
    let checks = check(&document, &drafts);
    for index in [0, 1] {
      assert!(
        matches!(&checks[index].value, Value::Problem(_)),
        "{index}: {:?}",
        checks[index]
      );
    }
    assert!(checks[2].is_ok());
    let mut own = drafts_of(&document);
    own[2].expression = "tilt + 1".into();
    assert!(matches!(&check(&document, &own)[2].value, Value::Problem(_)));
  }

  #[test]
  fn names_must_be_valid_unique_and_renamable() {
    let document = document();
    let mut drafts = drafts_of(&document);
    drafts.push(row("", "1", Unit::None));
    drafts.push(row("1x", "1", Unit::None));
    drafts.push(row("mm", "1", Unit::None));
    drafts.push(row("width", "1", Unit::None));
    let checks = check(&document, &drafts);
    assert_eq!(checks[3].name.as_deref(), Some("Enter a name."));
    for index in [4, 5] {
      assert!(
        checks[index]
          .name
          .as_deref()
          .is_some_and(|text| text.contains("not a valid name"))
      );
    }
    assert!(
      checks[6]
        .name
        .as_deref()
        .is_some_and(|text| text.contains("used twice"))
    );
    let mut renamed = drafts_of(&document);
    renamed[0].name = "w".into();
    let problem = check(&document, &renamed)[0].name.clone().unwrap();
    assert!(
      problem.contains("is used by"),
      "a parameter that is in use keeps its name: {problem}"
    );
    renamed[0].name = "width".into();
    renamed[2].name = "slope".into();
    assert!(check(&document, &renamed).iter().all(RowCheck::is_ok));
  }

  #[test]
  fn applying_adds_changes_renames_and_removes_in_one_edit() {
    let mut document = document();
    let mut drafts = drafts_of(&document);
    drafts[0].expression = "50 mm".into();
    drafts[2].name = "slope".into();
    drafts[2].comment = "roof".into();
    drafts.remove(1);
    drafts.push(row("depth", "width / 5 - 2 mm", Unit::Mm));
    assert!(is_changed(&document, &drafts));
    apply(&mut document, &drafts).unwrap();
    let names: Vec<&str> = document
      .parameters()
      .iter()
      .map(|parameter| parameter.name.as_str())
      .collect();
    assert_eq!(names, ["width", "slope", "depth"]);
    assert_eq!(document.parameters()[0].expression, "50 mm");
    assert_eq!(document.parameters()[1].comment, "roof");
    assert!(!is_changed(&document, &drafts_of(&document)));
  }

  #[test]
  fn a_row_with_a_problem_changes_nothing() {
    let mut document = document();
    let before = document.parameters().to_vec();
    let mut drafts = drafts_of(&document);
    drafts[0].expression = "half".into();
    let error = apply(&mut document, &drafts).unwrap_err();
    assert!(!error.0.is_empty());
    assert_eq!(document.parameters(), before);
  }

  fn plain_document() -> Document {
    let mut document = Document::new();
    document.set_parameter(parameter("a", "1", Unit::None)).unwrap();
    document.set_parameter(parameter("b", "a", Unit::None)).unwrap();
    document
  }

  fn expressions(document: &Document) -> Vec<(String, String)> {
    let all = document.parameters().iter();
    all.map(|p| (p.name.clone(), p.expression.clone())).collect()
  }

  #[test]
  fn a_swap_of_expressions_applies_whatever_the_row_order() {
    for reverse in [false, true] {
      let mut document = plain_document();
      let mut drafts = drafts_of(&document);
      drafts[0].expression = "b".into();
      drafts[1].expression = "1".into();
      if reverse {
        drafts.reverse();
      }
      assert!(
        check(&document, &drafts).iter().all(RowCheck::is_ok),
        "reverse {reverse}"
      );
      apply(&mut document, &drafts).unwrap();
      let mut found = expressions(&document);
      found.sort();
      assert_eq!(found, [("a".into(), "b".into()), ("b".into(), "1".into())]);
    }
  }

  #[test]
  fn a_new_row_may_use_a_row_typed_below_it() {
    let mut document = plain_document();
    let mut drafts = drafts_of(&document);
    drafts.push(row("c", "d + a", Unit::None));
    drafts.push(row("d", "2", Unit::None));
    assert!(check(&document, &drafts).iter().all(RowCheck::is_ok));
    apply(&mut document, &drafts).unwrap();
    assert_eq!(document.parameters().len(), 4);
  }

  #[test]
  fn a_cycle_that_check_misses_cannot_be_applied_either() {
    let mut document = plain_document();
    let mut drafts = drafts_of(&document);
    drafts[0].expression = "b".into();
    assert!(apply(&mut document, &drafts).is_err());
    assert_eq!(expressions(&document)[0], ("a".to_string(), "1".to_string()));
  }

  #[test]
  fn removing_a_used_parameter_warns_with_the_users() {
    let document = document();
    let mut drafts = drafts_of(&document);
    assert!(warnings(&document, &drafts).is_empty());
    drafts.remove(0);
    let lines = warnings(&document, &drafts);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("'width'") && lines[0].contains("half"), "{lines:?}");
  }

  #[test]
  fn too_many_rows_are_flagged_live() {
    let document = Document::new();
    let drafts: Vec<Draft> = (0..=MAX_PARAMETERS)
      .map(|i| row(&format!("p{i}"), "1", Unit::None))
      .collect();
    let checks = check(&document, &drafts);
    assert!(
      checks[MAX_PARAMETERS]
        .name
        .as_deref()
        .is_some_and(|text| text.contains("at most"))
    );
    assert!(checks[0].is_ok());
  }

  #[test]
  fn units_have_labels_and_a_plain_number_has_none() {
    assert_eq!(unit_label(Unit::None), "none");
    assert_eq!(unit_label(Unit::Deg), "deg");
    assert_eq!(UNITS.len(), 8);
    assert_eq!(shown(Unit::None, 3.0), "3");
    assert_eq!(shown(Unit::Cm, 25.0), "2.5 cm");
  }
}
