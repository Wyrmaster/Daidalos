use super::support::{close, parameter};
use crate::expr::{ExprErrorKind, Unit};
use crate::parameters::{ParameterTable, analyze, is_valid_parameter_name};
use std::collections::{BTreeMap, BTreeSet};

fn table() -> ParameterTable {
  ParameterTable::from_parameters(&[
    parameter("height", "width * 2", Unit::Mm),
    parameter("width", "4 cm", Unit::Mm),
    parameter("area", "width * height / 1 mm", Unit::Mm),
    parameter("tilt", "30", Unit::Deg),
  ])
}

fn value(table: &ParameterTable, name: &str) -> f64 {
  *table.value(name).unwrap().as_ref().unwrap()
}

#[test]
fn values_follow_the_dependency_order() {
  let table = table();
  assert_eq!(value(&table, "width"), 40.0);
  assert_eq!(value(&table, "height"), 80.0);
  assert!(close(value(&table, "tilt"), 30.0_f64.to_radians()));
  let order = table.order();
  let at = |name: &str| order.iter().position(|n| n == name).unwrap();
  assert!(at("width") < at("height") && at("height") < at("area"));
}

#[test]
fn unit_decides_how_a_plain_number_is_read() {
  let table = ParameterTable::from_parameters(&[parameter("w", "5", Unit::Cm)]);
  assert_eq!(value(&table, "w"), 50.0);
}

#[test]
fn changing_a_parameter_reevaluates_its_dependents_only() {
  let mut table = table();
  let update = table.set(parameter("width", "10 mm", Unit::Mm)).unwrap();
  assert_eq!(update.evaluated, vec!["width", "height", "area"]);
  assert_eq!(value(&table, "height"), 20.0);
  assert_eq!(value(&table, "area"), 200.0);
  assert_eq!(table.dependents("width"), vec!["height", "area"]);
  assert!(table.dependents("tilt").is_empty());
}

#[test]
fn a_new_parameter_is_added() {
  let mut table = table();
  let update = table.set(parameter("depth", "height / 4", Unit::Mm)).unwrap();
  assert_eq!(update.evaluated, vec!["depth"]);
  assert_eq!(value(&table, "depth"), 20.0);
}

#[test]
fn cycles_are_rejected_with_the_path() {
  let mut table = table();
  let error = table.set(parameter("width", "area + 1 mm", Unit::Mm)).unwrap_err();
  let ExprErrorKind::Cycle(path) = error.kind else {
    panic!("expected a cycle, got {error}");
  };
  assert_eq!(path.first(), path.last());
  for name in ["width", "area"] {
    assert!(path.iter().any(|n| n == name), "{path:?} lacks {name}");
  }
  assert_eq!(value(&table, "width"), 40.0, "the table is unchanged");
  let own = table.set(parameter("width", "width + 1 mm", Unit::Mm)).unwrap_err();
  assert_eq!(own.kind, ExprErrorKind::Cycle(vec!["width".into(), "width".into()]));
}

#[test]
fn a_loaded_cycle_marks_its_members_and_dependents() {
  let table = ParameterTable::from_parameters(&[
    parameter("a", "b", Unit::None),
    parameter("b", "a", Unit::None),
    parameter("c", "a + 1", Unit::None),
    parameter("d", "2", Unit::None),
  ]);
  assert!(matches!(table.value("a"), Some(Err(error)) if matches!(error.kind, ExprErrorKind::Cycle(_))));
  assert!(matches!(table.value("b"), Some(Err(error)) if matches!(error.kind, ExprErrorKind::Cycle(_))));
  assert!(matches!(table.value("c"), Some(Err(error)) if matches!(error.kind, ExprErrorKind::BrokenDependency(_))));
  assert_eq!(value(&table, "d"), 2.0);
}

#[test]
fn errors_are_kept_as_values_and_syntax_errors_refused() {
  let mut table = table();
  table.set(parameter("bad", "unknown_name + 1", Unit::None)).unwrap();
  assert!(
    matches!(table.value("bad"), Some(Err(error)) if error.kind == ExprErrorKind::UnknownName("unknown_name".into()))
  );
  assert!(table.set(parameter("worse", "1 +", Unit::None)).is_err());
  assert!(table.get("worse").is_none());
  assert!(table.set(parameter("1abc", "1", Unit::None)).is_err());
}

#[test]
fn removing_a_parameter_breaks_its_dependents() {
  let mut table = table();
  let update = table.remove("width");
  assert_eq!(update.evaluated, vec!["height", "area"]);
  assert!(
    matches!(table.value("height"), Some(Err(error)) if error.kind == ExprErrorKind::UnknownName("width".into()))
  );
  assert!(table.value("width").is_none());
  assert!(table.remove("width").evaluated.is_empty());
}

#[test]
fn names_follow_the_rules() {
  for good in ["a", "_x", "wall_thickness", "d2", "Width"] {
    assert!(is_valid_parameter_name(good), "{good}");
  }
  for bad in [
    "",
    "2a",
    "a b",
    "a-b",
    "mm",
    "sin",
    "pi",
    "deg",
    "größe",
    &"x".repeat(65),
  ] {
    assert!(!is_valid_parameter_name(bad), "{bad}");
  }
}

#[test]
fn a_long_chain_is_ordered_without_recursion() {
  let mut parameters = vec![parameter("p0", "1", Unit::None)];
  for i in 1..4000 {
    parameters.push(parameter(&format!("p{i}"), &format!("p{} + 1", i - 1), Unit::None));
  }
  parameters.reverse();
  let table = ParameterTable::from_parameters(&parameters);
  assert_eq!(value(&table, "p3999"), 4000.0);
}

#[test]
fn analyze_reports_each_cycle_member() {
  let deps: BTreeMap<String, BTreeSet<String>> = [("a", vec!["b"]), ("b", vec!["c"]), ("c", vec!["a", "missing"])]
    .into_iter()
    .map(|(name, uses)| (name.to_string(), uses.into_iter().map(String::from).collect()))
    .collect();
  let analysis = analyze(&deps);
  assert_eq!(analysis.cycles.len(), 3);
  assert_eq!(analysis.order.len(), 3);
}

#[test]
fn a_cycle_through_a_loaded_knot_is_found() {
  // a -> b, b -> a, a -> c: loaded with a cycle already. Setting c = b closes c -> b -> a -> c.
  let mut table = ParameterTable::from_parameters(&[
    parameter("a", "b + c", Unit::None),
    parameter("b", "a", Unit::None),
    parameter("c", "1", Unit::None),
  ]);
  let error = table.set(parameter("c", "b", Unit::None)).unwrap_err();
  let ExprErrorKind::Cycle(path) = error.kind else {
    panic!("expected a cycle");
  };
  assert_eq!(path.first().map(String::as_str), Some("c"));
  assert_eq!(path.last().map(String::as_str), Some("c"));
  assert!(path.len() >= 3);
  assert_eq!(table.get("c").unwrap().expression, "1", "unchanged");
}

#[test]
fn the_cycle_path_is_exact() {
  let mut table = ParameterTable::from_parameters(&[
    parameter("a", "1", Unit::None),
    parameter("b", "a", Unit::None),
    parameter("c", "b", Unit::None),
  ]);
  let error = table.set(parameter("a", "c", Unit::None)).unwrap_err();
  assert_eq!(
    error.kind,
    ExprErrorKind::Cycle(vec!["a".into(), "c".into(), "b".into(), "a".into()])
  );
}
