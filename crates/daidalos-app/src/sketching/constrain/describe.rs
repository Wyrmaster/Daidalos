//! Names of entities and constraints for messages (pure): `Line 3`, `Parallel (Line 3, Line 5)`, `Length 10 mm (Line 3)`.

use daidalos_sketch::{Constraint, ConstraintId, Dimension, EntityId, EntityKind, Orientation, Position, Sketch};

use crate::sketching::draw::{degrees, mm};

/// `Line 3`: the kind of the entity and its number.
pub fn entity_name(sketch: &Sketch, id: EntityId) -> String {
  let kind = match sketch.entity(id).map(|entity| &entity.kind) {
    Ok(EntityKind::Point { .. }) => "Point",
    Ok(EntityKind::Line { .. }) => "Line",
    Ok(EntityKind::Circle { .. }) => "Circle",
    Ok(EntityKind::Arc { .. }) => "Arc",
    Ok(EntityKind::Ellipse { .. }) => "Ellipse",
    Ok(EntityKind::Spline { .. }) => "Spline",
    Err(_) => "Entity",
  };
  format!("{kind} {}", id.index() + 1)
}

fn names(sketch: &Sketch, ids: &[EntityId]) -> String {
  ids
    .iter()
    .map(|id| entity_name(sketch, *id))
    .collect::<Vec<_>>()
    .join(", ")
}

fn position_name(position: &Position) -> &'static str {
  match position {
    Position::Coincident { .. } => "Coincident",
    Position::Concentric { .. } => "Concentric",
    Position::Midpoint { .. } => "Midpoint",
    Position::Symmetric { .. } => "Symmetric",
    Position::Fix { .. } => "Fix",
    Position::ArcEnds { .. } => "Arc ends",
  }
}

fn orientation_name(orientation: &Orientation) -> &'static str {
  match orientation {
    Orientation::Horizontal { .. } => "Horizontal",
    Orientation::Vertical { .. } => "Vertical",
    Orientation::Parallel { .. } => "Parallel",
    Orientation::Perpendicular { .. } => "Perpendicular",
    Orientation::Tangent { .. } => "Tangent",
    Orientation::Equal { .. } => "Equal",
  }
}

fn dimension_name(dimension: &Dimension) -> &'static str {
  match dimension {
    Dimension::Length { .. } => "Length",
    Dimension::Distance { .. } => "Distance",
    Dimension::Radius { .. } => "Radius",
    Dimension::Diameter { .. } => "Diameter",
    Dimension::Angle { .. } => "Angle",
  }
}

/// The name of a kind of constraint (the label of its tool), and for a dimension its kind.
pub fn kind_name(constraint: &Constraint) -> &'static str {
  match constraint {
    Constraint::Position(position) => position_name(position),
    Constraint::Orientation(orientation) => orientation_name(orientation),
    Constraint::Dimension(dimension) => dimension_name(dimension),
  }
}

/// The value of a dimension with its unit: `10 mm`, `45 deg`.
pub fn value_text(dimension: &Dimension) -> String {
  match *dimension {
    Dimension::Length { value, .. }
    | Dimension::Distance { value, .. }
    | Dimension::Radius { value, .. }
    | Dimension::Diameter { value, .. } => mm(value),
    Dimension::Angle { value, .. } => degrees(value),
  }
}

/// `Parallel (Line 3, Line 5)` or `Length 10 mm (Line 3)`.
pub fn constraint_name(sketch: &Sketch, id: ConstraintId) -> String {
  let Ok(constraint) = sketch.constraint(id) else {
    return "Constraint".into();
  };
  let what = names(sketch, &constraint.entities());
  match constraint {
    Constraint::Dimension(dimension) => format!("{} {} ({what})", kind_name(constraint), value_text(dimension)),
    other => format!("{} ({what})", kind_name(other)),
  }
}

/// The names of several constraints, separated by commas.
pub fn constraint_names(sketch: &Sketch, ids: &[ConstraintId]) -> String {
  ids
    .iter()
    .map(|id| constraint_name(sketch, *id))
    .collect::<Vec<_>>()
    .join(", ")
}
