//! The check behind every numeric field of a form (pure): the text is an expression of the model's expression
//! language (`10 mm`, `width / 2`, a parameter name), and the field shows what it evaluates to, in which unit, or the
//! problem with the position where it is.

use daidalos_model::document::Document;
use daidalos_model::expr::{
  Dimension, ExprError, MAX_EXPR_CHARS, NameValue, Node, Quantity, Unit, evaluate, evaluate_as, parse,
};
use daidalos_model::parameters::ParameterTable;

/// What a field's expression has to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExprKind {
  /// A length; a plain number is millimetres.
  Length,
  /// An angle; a plain number is degrees.
  Angle,
  /// A whole number of at least 1, without a unit.
  Count,
  /// A plain number, without a unit.
  Number,
}

/// A problem with the text, with the characters it belongs to when the parser knows them.
#[derive(Clone, Debug, PartialEq)]
pub struct ExprProblem {
  pub message: String,
  pub span: Option<(usize, usize)>,
}

/// What the expression evaluates to.
#[derive(Clone, Debug, PartialEq)]
pub struct ExprValue {
  /// In base units: mm, rad, or the plain number.
  pub base: f64,
  /// For display: `12.5 mm`, `30 deg`, `3`.
  pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprStatus {
  /// Nothing typed yet.
  Empty,
  Value(ExprValue),
  Error(ExprProblem),
}

impl std::str::FromStr for ExprKind {
  type Err = String;

  /// The kind by the name a field descriptor gives it: `length`, `angle`, `count` or `number`.
  fn from_str(name: &str) -> Result<Self, String> {
    match name {
      "length" => Ok(Self::Length),
      "angle" => Ok(Self::Angle),
      "count" => Ok(Self::Count),
      "number" => Ok(Self::Number),
      other => Err(format!("unknown kind of expression '{other}'")),
    }
  }
}

fn lookup(table: &ParameterTable, name: &str) -> NameValue {
  match (table.value(name), table.get(name)) {
    (Some(Ok(value)), Some(parameter)) => NameValue::Found(Quantity {
      value,
      dimension: parameter.unit.dimension(),
    }),
    (Some(Err(_)), _) => NameValue::Failed,
    _ => NameValue::Missing,
  }
}

/// A number for display: at most 4 decimals, no trailing zeros.
pub fn format_number(value: f64) -> String {
  let text = format!("{value:.4}");
  let text = text.trim_end_matches('0').trim_end_matches('.');
  if text == "-0" {
    "0".to_string()
  } else {
    text.to_string()
  }
}

fn problem(message: impl Into<String>, span: Option<(usize, usize)>) -> ExprStatus {
  ExprStatus::Error(ExprProblem {
    message: message.into(),
    span,
  })
}

fn plain(quantity: Quantity) -> Result<f64, String> {
  if quantity.dimension.is_none() {
    Ok(quantity.value)
  } else {
    Err("a plain number is needed here, without a unit".to_string())
  }
}

fn whole_count(value: f64) -> Result<f64, String> {
  if (value - value.round()).abs() > 1e-9 {
    Err("a count must be a whole number".to_string())
  } else if value.round() < 1.0 {
    Err("a count must be at least 1".to_string())
  } else {
    Ok(value.round())
  }
}

pub fn shown(kind: ExprKind, base: f64) -> String {
  match kind {
    ExprKind::Length => format!("{} mm", format_number(base)),
    ExprKind::Angle => format!("{} deg", format_number(Unit::Deg.from_base(base))),
    ExprKind::Count | ExprKind::Number => format_number(base),
  }
}

type Failure = (String, Option<(usize, usize)>);

fn spanned(error: ExprError) -> Failure {
  (error.to_string(), Some((error.start, error.end)))
}

fn unspanned(message: String) -> Failure {
  (message, None)
}

fn plain_value(tree: &Node, names: &dyn Fn(&str) -> NameValue) -> Result<f64, Failure> {
  let quantity = evaluate(tree, names).map_err(spanned)?;
  plain(quantity).map_err(unspanned)
}

fn evaluate_kind(tree: &Node, names: &dyn Fn(&str) -> NameValue, kind: ExprKind) -> Result<f64, Failure> {
  match kind {
    ExprKind::Length => evaluate_as(tree, names, Dimension::LENGTH, Unit::Mm).map_err(spanned),
    ExprKind::Angle => evaluate_as(tree, names, Dimension::ANGLE, Unit::Deg).map_err(spanned),
    ExprKind::Count => plain_value(tree, names).and_then(|value| whole_count(value).map_err(unspanned)),
    ExprKind::Number => plain_value(tree, names),
  }
}

/// Evaluates `text` for a field of `kind` against the parameters of `document`.
pub fn check_expression(text: &str, kind: ExprKind, document: &Document) -> ExprStatus {
  if text.trim().is_empty() {
    return ExprStatus::Empty;
  }
  if text.chars().take(MAX_EXPR_CHARS + 1).count() > MAX_EXPR_CHARS {
    return problem(
      format!("The expression is longer than {MAX_EXPR_CHARS} characters."),
      None,
    );
  }
  let tree = match parse(text) {
    Ok(tree) => tree,
    Err(error) => return problem(error.to_string(), Some((error.start, error.end))),
  };
  let table = document.parameter_table();
  match evaluate_kind(&tree, &|name| lookup(&table, name), kind) {
    Ok(base) => ExprStatus::Value(ExprValue {
      base,
      text: shown(kind, base),
    }),
    Err((message, span)) => problem(message, span),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_model::parameters::Parameter;

  fn document() -> Document {
    let mut document = Document::new();
    for (name, text, unit) in [("width", "40 mm", Unit::Mm), ("angle", "30 deg", Unit::Deg)] {
      document
        .set_parameter(Parameter {
          name: name.into(),
          expression: text.into(),
          unit,
          comment: String::new(),
        })
        .unwrap();
    }
    document
  }

  fn value(text: &str, kind: ExprKind) -> ExprValue {
    match check_expression(text, kind, &document()) {
      ExprStatus::Value(value) => value,
      other => panic!("{text}: {other:?}"),
    }
  }

  fn error(text: &str, kind: ExprKind) -> ExprProblem {
    match check_expression(text, kind, &document()) {
      ExprStatus::Error(problem) => problem,
      other => panic!("{text}: {other:?}"),
    }
  }

  #[test]
  fn lengths_accept_units_names_and_plain_numbers() {
    assert_eq!(value("10 mm", ExprKind::Length).base, 10.0);
    assert_eq!(value("2.5cm + 1 in", ExprKind::Length).text, "50.4 mm");
    assert_eq!(value("width / 2", ExprKind::Length).base, 20.0);
    assert_eq!(value("12", ExprKind::Length).text, "12 mm");
  }

  #[test]
  fn angles_are_shown_in_degrees_and_plain_numbers_are_degrees() {
    assert_eq!(value("angle", ExprKind::Angle).text, "30 deg");
    assert_eq!(value("45", ExprKind::Angle).text, "45 deg");
    assert!((value("180 deg", ExprKind::Angle).base - std::f64::consts::PI).abs() < 1e-12);
  }

  #[test]
  fn counts_are_whole_numbers_of_at_least_one() {
    assert_eq!(value("2 + 1", ExprKind::Count).text, "3");
    assert!(error("2.5", ExprKind::Count).message.contains("whole"));
    assert!(error("0", ExprKind::Count).message.contains("at least 1"));
    assert!(error("3 mm", ExprKind::Count).message.contains("plain number"));
  }

  #[test]
  fn problems_name_the_kind_and_the_place() {
    let syntax = error("2 +", ExprKind::Length);
    assert!(syntax.span.is_some(), "{syntax:?}");
    let unknown = error("depth * 2", ExprKind::Length);
    assert!(unknown.message.contains("depth"), "{unknown:?}");
    assert_eq!(unknown.span, Some((0, 5)));
    let mismatch = error("10 deg", ExprKind::Length);
    assert!(mismatch.message.contains("length"), "{mismatch:?}");
  }

  #[test]
  fn the_kinds_are_known_by_name() {
    assert_eq!("angle".parse::<ExprKind>(), Ok(ExprKind::Angle));
    assert_eq!("count".parse::<ExprKind>(), Ok(ExprKind::Count));
    assert_eq!("number".parse::<ExprKind>(), Ok(ExprKind::Number));
    assert_eq!("length".parse::<ExprKind>(), Ok(ExprKind::Length));
    assert!("mass".parse::<ExprKind>().is_err());
  }

  #[test]
  fn empty_text_is_neither_a_value_nor_an_error() {
    assert_eq!(check_expression("  ", ExprKind::Length, &document()), ExprStatus::Empty);
  }

  #[test]
  fn hostile_text_is_an_error_and_never_a_panic() {
    let deep = "(".repeat(5000);
    assert!(matches!(
      check_expression(&deep, ExprKind::Length, &document()),
      ExprStatus::Error(_)
    ));
    let long = "1+".repeat(2000);
    assert!(matches!(
      check_expression(&long, ExprKind::Number, &document()),
      ExprStatus::Error(_)
    ));
  }

  #[test]
  fn huge_and_foreign_text_is_an_error_and_never_slow_or_a_panic() {
    let megabyte = "1".repeat(1 << 20);
    let started = std::time::Instant::now();
    let long = error(&megabyte, ExprKind::Length);
    assert!(long.message.contains("longer than"), "{long:?}");
    assert!(started.elapsed().as_secs() < 10);
    for text in [
      "\u{ff11}\u{ff10} mm",
      "\u{5d0}\u{5d1} + 1",
      "10 \u{1f600}",
      "\u{202e}10 mm",
      "1\u{0}0",
    ] {
      let _ = check_expression(text, ExprKind::Length, &document());
    }
  }

  #[test]
  fn numbers_are_shown_without_trailing_zeros() {
    assert_eq!(format_number(10.0), "10");
    assert_eq!(format_number(0.25), "0.25");
    assert_eq!(format_number(-0.00001), "0");
  }
}
