//! The Pattern dialog (AC-4.7): bodies and/or earlier features repeated in a rectangular pattern (one or two directions, a
//! count and a spacing each), a circular pattern (an axis, a count and a total angle or an angle between the copies) or
//! along a path of sketch curves (a count, spread over the whole path or over a length).
//!
//! The copies are joined to what they are copies of (the payload has no other operation). A count above
//! `MAX_PATTERN_COUNT` is limited by the rebuild with a warning on the step; the dialog says so under the field.

use daidalos_kernel::{MAX_PATTERN_COUNT, MAX_SIZE};
use daidalos_model::document::{AxisRef, Document, Expression, PathRef, PatternKind, PatternStep, StepId, StepKind};
use daidalos_model::rebuild::Model;

use super::candidates;
use super::editor::StepEditor;
use super::expr::{ExprKind, ExprStatus, check_expression};
use super::field::{FieldDesc, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::{HandleContext, axis_line};
use super::handles::HandleSpec;
use super::helpers::{
  axis_in, bodies_in, choice_field, expression_field, expression_of, features_in, flag_field, optional_refs_field,
  ref_field,
};
use super::overlays;
use crate::tools::overlay::OverlayItem;

pub const BODIES: &str = "bodies";
pub const FEATURES: &str = "features";
pub const KIND: &str = "kind";
pub const DIRECTION_A: &str = "direction_a";
pub const COUNT_A: &str = "count_a";
pub const SPACING_A: &str = "spacing_a";
pub const SECOND: &str = "second";
pub const DIRECTION_B: &str = "direction_b";
pub const COUNT_B: &str = "count_b";
pub const SPACING_B: &str = "spacing_b";
pub const AXIS: &str = "axis";
pub const COUNT: &str = "count";
pub const FULL: &str = "full";
pub const ANGLE_MODE: &str = "angle_mode";
pub const ANGLE: &str = "angle";
pub const PATH: &str = "path";
pub const WHOLE_PATH: &str = "whole_path";
pub const DISTANCE: &str = "distance";

const KINDS: [&str; 3] = ["Rectangular", "Circular", "Along a path"];
const RECTANGULAR: usize = 0;
const CIRCULAR: usize = 1;
const ALONG_PATH: usize = 2;
const ANGLE_MODES: [&str; 2] = ["Total angle", "Angle between copies"];
const TOTAL: usize = 0;
const FULL_TURN: &str = "360 deg";
const MAX_ANGLE: f64 = 100.0 * std::f64::consts::TAU;

pub struct PatternEditor;

impl PatternEditor {
  fn rectangular(values: &FormValues) -> Result<PatternKind, FormProblem> {
    let direction_a =
      axis_in(values, DIRECTION_A).ok_or_else(|| FormProblem::on(DIRECTION_A, "Select the direction."))?;
    let second = values.flag(SECOND);
    let direction_b = if second {
      Some(axis_in(values, DIRECTION_B).ok_or_else(|| FormProblem::on(DIRECTION_B, "Select the second direction."))?)
    } else {
      None
    };
    let (count_b, spacing_b) = if second {
      (expression_of(values, COUNT_B)?, expression_of(values, SPACING_B)?)
    } else {
      (
        Expression::new("1").unwrap_or_default(),
        Expression::new("0 mm").unwrap_or_default(),
      )
    };
    Ok(PatternKind::Rectangular {
      direction_a,
      count_a: expression_of(values, COUNT_A)?,
      spacing_a: expression_of(values, SPACING_A)?,
      direction_b,
      count_b,
      spacing_b,
    })
  }

  fn circular(values: &FormValues) -> Result<PatternKind, FormProblem> {
    let axis = axis_in(values, AXIS).ok_or_else(|| FormProblem::on(AXIS, "Select the axis to turn about."))?;
    let count = expression_of(values, COUNT)?;
    let angle = if values.flag(FULL) {
      Expression::new(FULL_TURN).unwrap_or_default()
    } else if values.choice(ANGLE_MODE) == TOTAL {
      expression_of(values, ANGLE)?
    } else {
      // The copies sit `angle` apart, so the last one is `angle` x (count - 1) away from the first.
      let text = format!("({}) * (({}) - 1)", values.text(ANGLE).trim(), count.as_str());
      Expression::new(text).ok_or_else(|| FormProblem::on(ANGLE, "The expression is too long."))?
    };
    Ok(PatternKind::Circular { axis, count, angle })
  }

  fn along_path(values: &FormValues) -> Result<PatternKind, FormProblem> {
    let Some(RefValue::Path(path)) = values.refs(PATH).first() else {
      return Err(FormProblem::on(PATH, "Select the path."));
    };
    let distance = if values.flag(WHOLE_PATH) {
      None
    } else {
      Some(expression_of(values, DISTANCE)?)
    };
    Ok(PatternKind::AlongPath {
      path: PathRef {
        sketch: path.sketch,
        entities: path.entities.clone(),
      },
      count: expression_of(values, COUNT)?,
      distance,
    })
  }

  /// Warns when the count asks for more copies than the kernel makes.
  fn count_hint(text: &str, document: &Document) -> Option<String> {
    let ExprStatus::Value(value) = check_expression(text, ExprKind::Count, document) else {
      return None;
    };
    (value.base > MAX_PATTERN_COUNT as f64)
      .then(|| format!("At most {MAX_PATTERN_COUNT} copies are made; the pattern is limited to that."))
  }
}

/// The fields of a circular pattern, and the ones every kind has.
fn circular_field_is_shown(field: &str, values: &FormValues) -> bool {
  match field {
    AXIS | FULL | COUNT | BODIES | FEATURES | KIND => true,
    ANGLE_MODE | ANGLE => !values.flag(FULL),
    _ => false,
  }
}

/// The fields of a pattern along a path, and the ones every kind has.
fn path_field_is_shown(field: &str, values: &FormValues) -> bool {
  match field {
    PATH | WHOLE_PATH | COUNT | BODIES | FEATURES | KIND => true,
    DISTANCE => !values.flag(WHOLE_PATH),
    _ => false,
  }
}

fn load_rectangular(values: &mut FormValues, kind: &PatternKind) {
  let PatternKind::Rectangular {
    direction_a,
    count_a,
    spacing_a,
    direction_b,
    count_b,
    spacing_b,
  } = kind
  else {
    return;
  };
  values.set(KIND, FieldValue::Choice(RECTANGULAR));
  values.set(DIRECTION_A, FieldValue::Refs(vec![RefValue::Axis(direction_a.clone())]));
  values.set(COUNT_A, FieldValue::Text(count_a.as_str().to_string()));
  values.set(SPACING_A, FieldValue::Text(spacing_a.as_str().to_string()));
  if let Some(direction) = direction_b {
    values.set(SECOND, FieldValue::Bool(true));
    values.set(DIRECTION_B, FieldValue::Refs(vec![RefValue::Axis(direction.clone())]));
    values.set(COUNT_B, FieldValue::Text(count_b.as_str().to_string()));
    values.set(SPACING_B, FieldValue::Text(spacing_b.as_str().to_string()));
  }
}

fn load_other(values: &mut FormValues, kind: &PatternKind) {
  match kind {
    PatternKind::Circular { axis, count, angle } => {
      values.set(KIND, FieldValue::Choice(CIRCULAR));
      values.set(AXIS, FieldValue::Refs(vec![RefValue::Axis(axis.clone())]));
      values.set(COUNT, FieldValue::Text(count.as_str().to_string()));
      let full = angle.as_str().trim() == FULL_TURN;
      values.set(FULL, FieldValue::Bool(full));
      if !full {
        values.set(ANGLE, FieldValue::Text(angle.as_str().to_string()));
      }
    }
    PatternKind::AlongPath { path, count, distance } => {
      values.set(KIND, FieldValue::Choice(ALONG_PATH));
      values.set(PATH, FieldValue::Refs(vec![RefValue::Path(path.clone())]));
      values.set(COUNT, FieldValue::Text(count.as_str().to_string()));
      values.set(WHOLE_PATH, FieldValue::Bool(distance.is_none()));
      if let Some(distance) = distance {
        values.set(DISTANCE, FieldValue::Text(distance.as_str().to_string()));
      }
    }
    PatternKind::Rectangular { .. } => {}
  }
}

impl StepEditor for PatternEditor {
  fn title(&self) -> &'static str {
    "Pattern"
  }

  fn icon(&self) -> &'static str {
    "daidalos-pattern-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let count = |id, label, hint| expression_field(id, label, hint, ExprKind::Count, None);
    let spacing = |id, label, hint| expression_field(id, label, hint, ExprKind::Length, Some((-MAX_SIZE, MAX_SIZE)));
    vec![
      optional_refs_field(
        BODIES,
        "Bodies",
        "The bodies to repeat; the copies are joined to the body",
        RefKind::Body,
      ),
      optional_refs_field(
        FEATURES,
        "Features",
        "Earlier joins and cuts to repeat",
        RefKind::Feature,
      ),
      choice_field(KIND, "Pattern", "", &KINDS),
      ref_field(
        DIRECTION_A,
        "Direction",
        "An axis or a straight edge: the copies follow it",
        RefKind::Axis,
        false,
      ),
      count(COUNT_A, "Count", "Copies in this direction, the original included"),
      spacing(SPACING_A, "Spacing", "The distance between two copies"),
      flag_field(SECOND, "Second direction", "A grid of copies"),
      ref_field(
        DIRECTION_B,
        "Second direction",
        "An axis or a straight edge",
        RefKind::Axis,
        false,
      ),
      count(COUNT_B, "Second count", "Copies in the second direction"),
      spacing(SPACING_B, "Second spacing", "The distance between two rows"),
      ref_field(AXIS, "Axis", "The axis the copies turn about", RefKind::Axis, false),
      count(COUNT, "Count", "The number of copies, the original included"),
      flag_field(FULL, "Full circle", "The copies are spread evenly over 360 degrees"),
      choice_field(ANGLE_MODE, "Angle given as", "", &ANGLE_MODES),
      expression_field(ANGLE, "Angle", "", ExprKind::Angle, Some((-MAX_ANGLE, MAX_ANGLE))),
      ref_field(PATH, "Path", "A chain of curves of a sketch", RefKind::Path, false),
      flag_field(WHOLE_PATH, "Whole path", "Spread the copies over the whole path"),
      expression_field(
        DISTANCE,
        "Length",
        "Spread the copies over this length of the path",
        ExprKind::Length,
        Some((1e-3, MAX_SIZE)),
      ),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(BODIES, FieldValue::Refs(Vec::new()));
    values.set(FEATURES, FieldValue::Refs(Vec::new()));
    values.set(KIND, FieldValue::Choice(RECTANGULAR));
    values.set(DIRECTION_A, FieldValue::Refs(Vec::new()));
    values.set(COUNT_A, FieldValue::Text("3".to_string()));
    values.set(SPACING_A, FieldValue::Text("10 mm".to_string()));
    values.set(SECOND, FieldValue::Bool(false));
    values.set(DIRECTION_B, FieldValue::Refs(Vec::new()));
    values.set(COUNT_B, FieldValue::Text("2".to_string()));
    values.set(SPACING_B, FieldValue::Text("10 mm".to_string()));
    values.set(AXIS, FieldValue::Refs(Vec::new()));
    values.set(COUNT, FieldValue::Text("4".to_string()));
    values.set(FULL, FieldValue::Bool(true));
    values.set(ANGLE_MODE, FieldValue::Choice(TOTAL));
    values.set(ANGLE, FieldValue::Text("90 deg".to_string()));
    values.set(PATH, FieldValue::Refs(Vec::new()));
    values.set(WHOLE_PATH, FieldValue::Bool(true));
    values.set(DISTANCE, FieldValue::Text("20 mm".to_string()));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Pattern(step) = kind else {
      return Err("This step is not a pattern.".to_string());
    };
    let mut values = self.defaults(document);
    let bodies = step.bodies.iter().copied().map(RefValue::Body).collect();
    values.set(BODIES, FieldValue::Refs(bodies));
    let features = step.features.iter().copied().map(RefValue::Feature).collect();
    values.set(FEATURES, FieldValue::Refs(features));
    load_rectangular(&mut values, &step.pattern);
    load_other(&mut values, &step.pattern);
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    match values.choice(KIND) {
      RECTANGULAR => {
        !matches!(
          field,
          AXIS | FULL | ANGLE_MODE | ANGLE | COUNT | PATH | WHOLE_PATH | DISTANCE
        ) && (values.flag(SECOND) || !matches!(field, DIRECTION_B | COUNT_B | SPACING_B))
      }
      CIRCULAR => circular_field_is_shown(field, values),
      _ => path_field_is_shown(field, values),
    }
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Body => candidates::bodies(document),
      RefKind::Feature => candidates::features(document),
      RefKind::Axis => candidates::axes(document),
      RefKind::Path => candidates::paths(document),
      _ => Vec::new(),
    }
  }

  fn hint(&self, field: &str, values: &FormValues, document: &Document) -> Option<String> {
    match field {
      COUNT_A => Self::count_hint(values.text(COUNT_A), document),
      COUNT_B => Self::count_hint(values.text(COUNT_B), document),
      COUNT => Self::count_hint(values.text(COUNT), document),
      ANGLE if values.choice(ANGLE_MODE) == TOTAL => {
        Some("The last copy sits at this angle (a full turn spreads them evenly)".to_string())
      }
      ANGLE => Some("The angle from one copy to the next".to_string()),
      _ => None,
    }
  }

  fn validate(&self, values: &FormValues, _: &Document) -> Vec<FormProblem> {
    if bodies_in(values, BODIES).is_empty() && features_in(values, FEATURES).is_empty() {
      return vec![FormProblem::on(BODIES, "Select bodies or features to repeat.")];
    }
    Vec::new()
  }

  /// Rectangular patterns: an arrow along each direction, at the centre of the bodies, drives its spacing (AC-26.4).
  fn handles(&self, values: &FormValues, document: &Document, context: &HandleContext) -> Vec<HandleSpec> {
    if values.choice(KIND) != RECTANGULAR {
      return Vec::new();
    }
    let centre = context.centre(&bodies_in(values, BODIES));
    let mut specs = Vec::new();
    let mut add = |direction: &str, spacing: &'static str| {
      let line = axis_in(values, direction).and_then(|axis| axis_line(document, &axis, context.latest()));
      if let Some(line) = line {
        specs.push(HandleSpec::arrow(
          spacing,
          spacing,
          (centre.unwrap_or(line.0), line.1),
          1.0,
        ));
      }
    };
    add(DIRECTION_A, SPACING_A);
    if values.flag(SECOND) {
      add(DIRECTION_B, SPACING_B);
    }
    specs
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let (bodies, features) = (bodies_in(values, BODIES), features_in(values, FEATURES));
    if bodies.is_empty() && features.is_empty() {
      return Err(FormProblem::on(BODIES, "Select bodies or features to repeat."));
    }
    let pattern = match values.choice(KIND) {
      CIRCULAR => Self::circular(values)?,
      ALONG_PATH => Self::along_path(values)?,
      _ => Self::rectangular(values)?,
    };
    Ok(StepKind::Pattern(PatternStep {
      bodies,
      features,
      pattern,
    }))
  }

  fn overlay_with(
    &self,
    values: &FormValues,
    document: &Document,
    preview: Option<(&Model, StepId)>,
  ) -> Vec<OverlayItem> {
    let model = preview.map(|(model, _)| model);
    let directions: Vec<AxisRef> = match values.choice(KIND) {
      RECTANGULAR => [DIRECTION_A, DIRECTION_B]
        .into_iter()
        .filter(|field| *field == DIRECTION_A || values.flag(SECOND))
        .filter_map(|field| axis_in(values, field))
        .collect(),
      CIRCULAR => axis_in(values, AXIS).into_iter().collect(),
      _ => Vec::new(),
    };
    let mut items: Vec<OverlayItem> = directions
      .iter()
      .flat_map(|axis| overlays::axis_ref(document, axis, model))
      .collect();
    if let Some(RefValue::Path(path)) = values.refs(PATH).first().filter(|_| values.choice(KIND) == ALONG_PATH) {
      items.extend(overlays::path(document, path, model));
    }
    items
  }
}
