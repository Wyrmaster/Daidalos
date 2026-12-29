//! Small helpers the dialogs of T-39 share (pure): field descriptors in one line and reading the values back.

use daidalos_model::document::{AxisRef, BodyId, Expression, PlaneRef, StepId};

use super::expr::ExprKind;
use super::field::{FieldDesc, FieldKind, FormProblem, FormValues, RefKind, RefValue};

pub fn expression_field(
  id: &'static str,
  label: &'static str,
  hint: &'static str,
  kind: ExprKind,
  range: Option<(f64, f64)>,
) -> FieldDesc {
  FieldDesc {
    id,
    label,
    hint,
    kind: FieldKind::Expression(kind),
    range,
  }
}

pub fn ref_field(
  id: &'static str,
  label: &'static str,
  hint: &'static str,
  kind: RefKind,
  multiple: bool,
) -> FieldDesc {
  FieldDesc {
    id,
    label,
    hint,
    kind: FieldKind::Reference { kind, multiple },
    range: None,
  }
}

pub fn optional_refs_field(id: &'static str, label: &'static str, hint: &'static str, kind: RefKind) -> FieldDesc {
  FieldDesc {
    id,
    label,
    hint,
    kind: FieldKind::OptionalRefs(kind),
    range: None,
  }
}

pub fn choice_field(id: &'static str, label: &'static str, hint: &'static str, names: &[&'static str]) -> FieldDesc {
  FieldDesc {
    id,
    label,
    hint,
    kind: FieldKind::Choice(names.to_vec()),
    range: None,
  }
}

pub fn flag_field(id: &'static str, label: &'static str, hint: &'static str) -> FieldDesc {
  FieldDesc {
    id,
    label,
    hint,
    kind: FieldKind::Bool,
    range: None,
  }
}

/// The expression typed in a field.
pub fn expression_of(values: &FormValues, field: &'static str) -> Result<Expression, FormProblem> {
  Expression::new(values.text(field).trim()).ok_or_else(|| FormProblem::on(field, "The expression is too long."))
}

/// A length in mm as an expression (`12.5 mm`).
pub fn length_expression(value: f64) -> Expression {
  Expression::new(format!("{} mm", round(value))).unwrap_or_default()
}

/// A number without noise from the tessellation (6 decimals), and without `-0`.
pub fn round(value: f64) -> f64 {
  let rounded = (value * 1e6).round() / 1e6;
  if rounded == 0.0 { 0.0 } else { rounded }
}

pub fn bodies_in(values: &FormValues, field: &str) -> Vec<BodyId> {
  values
    .refs(field)
    .iter()
    .filter_map(|value| match value {
      RefValue::Body(id) => Some(*id),
      _ => None,
    })
    .collect()
}

pub fn features_in(values: &FormValues, field: &str) -> Vec<StepId> {
  values
    .refs(field)
    .iter()
    .filter_map(|value| match value {
      RefValue::Feature(id) => Some(*id),
      _ => None,
    })
    .collect()
}

pub fn plane_in(values: &FormValues, field: &str) -> Option<PlaneRef> {
  match values.refs(field).first() {
    Some(RefValue::Plane(plane)) => Some(plane.clone()),
    _ => None,
  }
}

pub fn axis_in(values: &FormValues, field: &str) -> Option<AxisRef> {
  match values.refs(field).first() {
    Some(RefValue::Axis(axis)) => Some(axis.clone()),
    _ => None,
  }
}

pub fn point_in(values: &FormValues, field: &str) -> Option<[f64; 3]> {
  match values.refs(field).first() {
    Some(RefValue::Point(point)) => Some(*point),
    _ => None,
  }
}

/// The three coordinates of a point as expressions.
pub fn point_expressions(point: [f64; 3]) -> [Expression; 3] {
  point.map(length_expression)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn numbers_lose_the_noise_of_the_tessellation_and_the_sign_of_zero() {
    assert_eq!(round(0.100_000_001_490_116), 0.1);
    assert_eq!(round(-0.000_000_2), 0.0);
    assert_eq!(length_expression(12.5).as_str(), "12.5 mm");
    assert_eq!(length_expression(-0.0).as_str(), "0 mm");
  }

  #[test]
  fn a_missing_or_wrong_kind_of_reference_reads_as_none() {
    let values = FormValues::default();
    assert!(plane_in(&values, "plane").is_none() && axis_in(&values, "axis").is_none());
    assert!(point_in(&values, "point").is_none() && bodies_in(&values, "bodies").is_empty());
  }
}
