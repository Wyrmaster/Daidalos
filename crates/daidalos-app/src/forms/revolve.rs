//! The Revolve dialog (AC-4.2): profiles, an axis (a sketch line, a construction axis, an origin axis or a straight edge
//! of a body), the angle (a full turn or an expression) and the operation with its target body.

use daidalos_model::document::{Document, Expression, RevolveStep, StepId, StepKind};
use daidalos_model::rebuild::Model;

use super::candidates;
use super::editor::StepEditor;
use super::expr::ExprKind;
use super::extrude::first_profile;
use super::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::{HandleContext, axis_line, nearest_on};
use super::handles::HandleSpec;
use super::operation;
use super::overlays;
use super::profiles::profiles_of;
use crate::session::EditResult;
use crate::tools::overlay::OverlayItem;

pub const PROFILE: &str = "profile";
pub const AXIS: &str = "axis";
pub const FULL: &str = "full";
pub const ANGLE: &str = "angle";

/// What a full turn is written as; a step with exactly this angle opens with "Full revolution" on.
const FULL_TURN: &str = "360 deg";
/// The smallest angle that is a revolution at all (radians), and the full turn with room for rounding.
const MIN_ANGLE: f64 = 1e-6;
const MAX_ANGLE: f64 = std::f64::consts::TAU + 1e-9;

pub struct RevolveEditor;

impl StepEditor for RevolveEditor {
  fn title(&self) -> &'static str {
    "Revolve"
  }

  fn icon(&self) -> &'static str {
    "daidalos-revolve-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let mut fields = vec![
      FieldDesc {
        id: PROFILE,
        label: "Profile",
        hint: "A closed region of a sketch",
        kind: FieldKind::Reference {
          kind: RefKind::Profile,
          multiple: true,
        },
        range: None,
      },
      FieldDesc {
        id: AXIS,
        label: "Axis",
        hint: "A sketch line, an origin or construction axis, or a straight edge",
        kind: FieldKind::Reference {
          kind: RefKind::Axis,
          multiple: false,
        },
        range: None,
      },
      FieldDesc {
        id: FULL,
        label: "Full revolution",
        hint: "A complete turn of 360 degrees",
        kind: FieldKind::Bool,
        range: None,
      },
      FieldDesc {
        id: ANGLE,
        label: "Angle",
        hint: "Up to 360 degrees, or an expression",
        kind: FieldKind::Expression(ExprKind::Angle),
        range: Some((MIN_ANGLE, MAX_ANGLE)),
      },
    ];
    fields.extend(operation::fields());
    fields
  }

  fn defaults(&self, document: &Document) -> FormValues {
    let mut values = FormValues::default();
    let profiles = profiles_of(document);
    let preselected = match profiles.as_slice() {
      [only] => vec![RefValue::Profile(only.reference)],
      _ => Vec::new(),
    };
    values.set(PROFILE, FieldValue::Refs(preselected));
    values.set(AXIS, FieldValue::Refs(Vec::new()));
    values.set(FULL, FieldValue::Bool(true));
    values.set(ANGLE, FieldValue::Text("90 deg".to_string()));
    operation::set_defaults(&mut values);
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Revolve(step) = kind else {
      return Err("This step is not a revolve.".to_string());
    };
    let mut values = self.defaults(document);
    let profiles = step.profiles.iter().cloned().map(RefValue::Profile).collect();
    values.set(PROFILE, FieldValue::Refs(profiles));
    values.set(AXIS, FieldValue::Refs(vec![RefValue::Axis(step.axis.clone())]));
    let full = step.angle.as_str().trim() == FULL_TURN;
    values.set(FULL, FieldValue::Bool(full));
    if !full {
      values.set(ANGLE, FieldValue::Text(step.angle.as_str().to_string()));
    }
    operation::load(&mut values, &step.operation);
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    match field {
      ANGLE => !values.flag(FULL),
      other => operation::is_visible(other, values),
    }
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Profile => profiles_of(document)
        .into_iter()
        .map(|info| (info.label(), RefValue::Profile(info.reference)))
        .collect(),
      RefKind::Body => candidates::bodies(document),
      RefKind::Axis => candidates::axes(document),
      _ => Vec::new(),
    }
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let profiles: Vec<_> = values
      .refs(PROFILE)
      .iter()
      .filter_map(|value| match value {
        RefValue::Profile(profile) => Some(*profile),
        _ => None,
      })
      .collect();
    if profiles.is_empty() {
      return Err(FormProblem::on(PROFILE, "Select a profile."));
    }
    let Some(RefValue::Axis(axis)) = values.refs(AXIS).first() else {
      return Err(FormProblem::on(AXIS, "Select the axis to turn about."));
    };
    let text = if values.flag(FULL) {
      FULL_TURN
    } else {
      values.text(ANGLE).trim()
    };
    let angle = Expression::new(text).ok_or_else(|| FormProblem::on(ANGLE, "The expression is too long."))?;
    Ok(StepKind::Revolve(RevolveStep {
      profiles,
      axis: axis.clone(),
      angle,
      operation: operation::from_values(values)?,
    }))
  }

  fn add(&self, document: &mut Document, kind: StepKind) -> EditResult<StepId> {
    operation::add(document, kind)
  }

  fn replace(&self, document: &mut Document, id: StepId, kind: StepKind) -> EditResult<()> {
    operation::replace(document, id, kind)
  }

  /// A ring about the axis, at the point of the axis nearest to the profile, drives the angle (AC-26.4); a full turn has
  /// no angle to drag.
  fn handles(&self, values: &FormValues, document: &Document, context: &HandleContext) -> Vec<HandleSpec> {
    let Some(RefValue::Axis(axis)) = values.refs(AXIS).first() else {
      return Vec::new();
    };
    let line = axis_line(document, axis, context.latest());
    let profile = first_profile(values, document, context.preview).and_then(|info| {
      let frame = info.frame?;
      Some(frame.to_world(info.centroid.0, info.centroid.1).as_vec3())
    });
    match (values.flag(FULL), line, profile) {
      (false, Some(line), Some(profile)) => {
        vec![HandleSpec::ring(
          ANGLE,
          ANGLE,
          (nearest_on(&line, profile), line.1),
          1.0,
        )]
      }
      _ => Vec::new(),
    }
  }

  fn overlay_with(
    &self,
    values: &FormValues,
    document: &Document,
    preview: Option<(&Model, StepId)>,
  ) -> Vec<OverlayItem> {
    match values.refs(AXIS).first() {
      Some(RefValue::Axis(axis)) => overlays::axis(document, axis, preview.map(|(model, _)| model)),
      _ => Vec::new(),
    }
  }
}
