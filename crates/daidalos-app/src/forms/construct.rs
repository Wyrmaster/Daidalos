//! The construction dialogs (AC-4.8): a plane (offset from a plane or a flat face, turned about an axis, or through three
//! points) and an axis (through two points, or along a straight edge).
//!
//! Points are picked as corners of a body in the viewport (or the origin from the list) and kept as numbers, so a plane
//! through three corners does not follow the body when it changes. Not in the payload, so not in the dialogs: a plane midway
//! between two planes, an axis where two planes meet and an axis normal to a face.

use daidalos_kernel::MAX_SIZE;
use daidalos_model::document::{
  AxisDefinition, ConstructionAxisStep, ConstructionPlaneStep, Document, EdgeRef, PlaneDefinition, StepId, StepKind,
};
use daidalos_model::rebuild::Model;

use super::candidates;
use super::editor::StepEditor;
use super::expr::{ExprKind, ExprStatus, check_expression};
use super::field::{FieldDesc, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::{HandleContext, plane_origin_normal};
use super::handles::HandleSpec;
use super::helpers::{
  axis_in, choice_field, expression_field, expression_of, plane_in, point_expressions, point_in, ref_field,
};
use super::overlays;
use crate::tools::overlay::OverlayItem;

pub const TYPE: &str = "type";
pub const BASE: &str = "base";
pub const DISTANCE: &str = "distance";
pub const AXIS: &str = "axis";
pub const ANGLE: &str = "angle";
pub const POINT_1: &str = "point_1";
pub const POINT_2: &str = "point_2";
pub const POINT_3: &str = "point_3";
pub const EDGE: &str = "edge";

const PLANE_TYPES: [&str; 3] = ["Offset from a plane", "Angle to a plane", "Through three points"];
const OFFSET: usize = 0;
const ANGLED: usize = 1;
const THREE_POINTS: usize = 2;
const AXIS_TYPES: [&str; 2] = ["Through two points", "Along an edge"];
const TWO_POINTS: usize = 0;

pub struct PlaneEditor;
pub struct AxisEditor;

fn point_field(id: &'static str, label: &'static str) -> FieldDesc {
  ref_field(
    id,
    label,
    "Switch Select on and click a corner of a body, or choose the origin from the list",
    RefKind::Point,
    false,
  )
}

/// A point kept as expressions, as a point reference (the value of the expressions, in mm).
pub(super) fn load_point(
  points: &[daidalos_model::document::Expression; 3],
  document: &Document,
) -> Result<RefValue, String> {
  let mut position = [0.0; 3];
  for (slot, expression) in position.iter_mut().zip(points) {
    match check_expression(expression.as_str(), ExprKind::Length, document) {
      ExprStatus::Value(value) => *slot = value.base,
      _ => return Err("This step has a point the dialog cannot show.".to_string()),
    }
  }
  Ok(RefValue::Point(position))
}

fn set_point(values: &mut FormValues, field: &'static str, point: RefValue) {
  values.set(field, FieldValue::Refs(vec![point]));
}

fn point_candidates(kind: RefKind) -> Vec<(String, RefValue)> {
  match kind {
    RefKind::Point => candidates::origin_point(),
    _ => Vec::new(),
  }
}

impl PlaneEditor {
  fn through(values: &FormValues) -> Result<PlaneDefinition, FormProblem> {
    let point = |field: &'static str| {
      point_in(values, field)
        .map(point_expressions)
        .ok_or_else(|| FormProblem::on(field, "Select the point."))
    };
    Ok(PlaneDefinition::ThroughPoints {
      points: [point(POINT_1)?, point(POINT_2)?, point(POINT_3)?],
    })
  }

  fn base(values: &FormValues) -> Result<daidalos_model::document::PlaneRef, FormProblem> {
    plane_in(values, BASE).ok_or_else(|| FormProblem::on(BASE, "Select the plane or flat face to start from."))
  }
}

impl StepEditor for PlaneEditor {
  fn title(&self) -> &'static str {
    "Plane"
  }

  fn icon(&self) -> &'static str {
    "daidalos-plane-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    vec![
      choice_field(TYPE, "Type", "", &PLANE_TYPES),
      ref_field(
        BASE,
        "Plane",
        "An origin or construction plane, or click a flat face",
        RefKind::Plane,
        false,
      ),
      expression_field(
        DISTANCE,
        "Distance",
        "Along the normal of the plane (negative goes the other way)",
        ExprKind::Length,
        Some((-MAX_SIZE, MAX_SIZE)),
      ),
      ref_field(AXIS, "Axis", "The plane turns about this line", RefKind::Axis, false),
      expression_field(ANGLE, "Angle", "How far the plane is turned", ExprKind::Angle, None),
      point_field(POINT_1, "First point"),
      point_field(POINT_2, "Second point"),
      point_field(POINT_3, "Third point"),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(TYPE, FieldValue::Choice(OFFSET));
    values.set(BASE, FieldValue::Refs(Vec::new()));
    values.set(DISTANCE, FieldValue::Text("10 mm".to_string()));
    values.set(AXIS, FieldValue::Refs(Vec::new()));
    values.set(ANGLE, FieldValue::Text("45 deg".to_string()));
    for field in [POINT_1, POINT_2, POINT_3] {
      values.set(field, FieldValue::Refs(Vec::new()));
    }
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::ConstructionPlane(step) = kind else {
      return Err("This step is not a construction plane.".to_string());
    };
    let mut values = self.defaults(document);
    match &step.definition {
      PlaneDefinition::Offset { base, distance } => {
        values.set(TYPE, FieldValue::Choice(OFFSET));
        values.set(BASE, FieldValue::Refs(vec![RefValue::Plane(base.clone())]));
        values.set(DISTANCE, FieldValue::Text(distance.as_str().to_string()));
      }
      PlaneDefinition::Angled { base, axis, angle } => {
        values.set(TYPE, FieldValue::Choice(ANGLED));
        values.set(BASE, FieldValue::Refs(vec![RefValue::Plane(base.clone())]));
        values.set(AXIS, FieldValue::Refs(vec![RefValue::Axis(axis.clone())]));
        values.set(ANGLE, FieldValue::Text(angle.as_str().to_string()));
      }
      PlaneDefinition::ThroughPoints { points } => {
        values.set(TYPE, FieldValue::Choice(THREE_POINTS));
        for (field, point) in [POINT_1, POINT_2, POINT_3].into_iter().zip(points) {
          set_point(&mut values, field, load_point(point, document)?);
        }
      }
    }
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    let kind = values.choice(TYPE);
    match field {
      BASE => kind != THREE_POINTS,
      DISTANCE => kind == OFFSET,
      AXIS | ANGLE => kind == ANGLED,
      POINT_1 | POINT_2 | POINT_3 => kind == THREE_POINTS,
      _ => true,
    }
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Plane => candidates::planes(document),
      RefKind::Axis => candidates::axes(document),
      other => point_candidates(other),
    }
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let definition = match values.choice(TYPE) {
      ANGLED => PlaneDefinition::Angled {
        base: Self::base(values)?,
        axis: axis_in(values, AXIS).ok_or_else(|| FormProblem::on(AXIS, "Select the axis to turn about."))?,
        angle: expression_of(values, ANGLE)?,
      },
      THREE_POINTS => Self::through(values)?,
      _ => PlaneDefinition::Offset {
        base: Self::base(values)?,
        distance: expression_of(values, DISTANCE)?,
      },
    };
    Ok(StepKind::ConstructionPlane(ConstructionPlaneStep { definition }))
  }

  /// An arrow on the base plane's normal drives the offset distance (AC-26.4).
  fn handles(&self, values: &FormValues, _: &Document, context: &HandleContext) -> Vec<HandleSpec> {
    let base = match values.refs(BASE).first() {
      Some(RefValue::Plane(plane)) if values.choice(TYPE) == OFFSET => plane,
      _ => return Vec::new(),
    };
    plane_origin_normal(base, context.latest())
      .map(|anchor| vec![HandleSpec::arrow(DISTANCE, DISTANCE, anchor, 1.0)])
      .unwrap_or_default()
  }

  /// The plane as it is, drawn from the preview model (the quad is the size of a small plate; the plane goes on forever).
  fn overlay_with(&self, _: &FormValues, _: &Document, preview: Option<(&Model, StepId)>) -> Vec<OverlayItem> {
    let Some((model, step)) = preview else {
      return Vec::new();
    };
    model
      .plane_of(step)
      .map(|plane| overlays::plane_quad(&plane, "New plane"))
      .unwrap_or_default()
  }
}

impl AxisEditor {
  fn edge(values: &FormValues) -> Result<EdgeRef, FormProblem> {
    match values.refs(EDGE).first() {
      Some(RefValue::Edge(edge)) => Ok(edge.clone()),
      _ => Err(FormProblem::on(EDGE, "Select a straight edge.")),
    }
  }
}

impl StepEditor for AxisEditor {
  fn title(&self) -> &'static str {
    "Axis"
  }

  fn icon(&self) -> &'static str {
    "daidalos-axis-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    vec![
      choice_field(TYPE, "Type", "", &AXIS_TYPES),
      point_field(POINT_1, "First point"),
      point_field(POINT_2, "Second point"),
      ref_field(
        EDGE,
        "Edge",
        "Switch Select on and click a straight edge",
        RefKind::Edge,
        false,
      ),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(TYPE, FieldValue::Choice(TWO_POINTS));
    for field in [POINT_1, POINT_2, EDGE] {
      values.set(field, FieldValue::Refs(Vec::new()));
    }
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::ConstructionAxis(step) = kind else {
      return Err("This step is not a construction axis.".to_string());
    };
    let mut values = self.defaults(document);
    match &step.definition {
      AxisDefinition::ThroughPoints { points } => {
        for (field, point) in [POINT_1, POINT_2].into_iter().zip(points) {
          set_point(&mut values, field, load_point(point, document)?);
        }
      }
      AxisDefinition::Edge { edge } => {
        values.set(TYPE, FieldValue::Choice(1));
        values.set(EDGE, FieldValue::Refs(vec![RefValue::Edge(edge.clone())]));
      }
    }
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    match field {
      POINT_1 | POINT_2 => values.choice(TYPE) == TWO_POINTS,
      EDGE => values.choice(TYPE) != TWO_POINTS,
      _ => true,
    }
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, _: &Document) -> Vec<(String, RefValue)> {
    point_candidates(kind)
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let definition = if values.choice(TYPE) == TWO_POINTS {
      let point = |field: &'static str| {
        point_in(values, field)
          .map(point_expressions)
          .ok_or_else(|| FormProblem::on(field, "Select the point."))
      };
      AxisDefinition::ThroughPoints {
        points: [point(POINT_1)?, point(POINT_2)?],
      }
    } else {
      AxisDefinition::Edge {
        edge: Self::edge(values)?,
      }
    };
    Ok(StepKind::ConstructionAxis(ConstructionAxisStep { definition }))
  }

  fn overlay_with(&self, _: &FormValues, _: &Document, preview: Option<(&Model, StepId)>) -> Vec<OverlayItem> {
    let Some((model, step)) = preview else {
      return Vec::new();
    };
    model
      .axis_of(step)
      .map(|axis| overlays::axis_line(&axis, "New axis"))
      .unwrap_or_default()
  }
}
