//! The Draft dialog (AC-4.5): the faces to tilt, the neutral plane (the intersection with it stays where it is), the pull
//! direction and the angle. A positive angle leans the faces so that the body narrows along the pull direction.

use daidalos_model::document::{AxisRef, Document, DraftStep, FaceRef, OriginAxis, StepKind};

use super::candidates;
use super::editor::StepEditor;
use super::expr::ExprKind;
use super::field::{FieldDesc, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::helpers::{axis_in, expression_field, expression_of, plane_in, ref_field};

pub const FACES: &str = "faces";
pub const PLANE: &str = "plane";
pub const PULL: &str = "pull";
pub const ANGLE: &str = "angle";

/// The largest draft the kernel makes (radians, either sign).
const MAX_ANGLE: f64 = 1.5;

pub struct DraftEditor;

fn faces_in(values: &FormValues) -> Vec<FaceRef> {
  values
    .refs(FACES)
    .iter()
    .filter_map(|value| match value {
      RefValue::Face(face) => Some(face.clone()),
      _ => None,
    })
    .collect()
}

impl StepEditor for DraftEditor {
  fn title(&self) -> &'static str {
    "Draft"
  }

  fn icon(&self) -> &'static str {
    "daidalos-draft-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    vec![
      ref_field(
        FACES,
        "Faces",
        "Switch Select on and click the faces to tilt",
        RefKind::Face,
        true,
      ),
      ref_field(
        PLANE,
        "Neutral plane",
        "The faces keep their place where they meet this plane (a plane or a flat face)",
        RefKind::Plane,
        false,
      ),
      ref_field(
        PULL,
        "Pull direction",
        "The direction the body leaves its mould in (an axis or a straight edge)",
        RefKind::Axis,
        false,
      ),
      expression_field(
        ANGLE,
        "Angle",
        "Positive narrows the body along the pull direction",
        ExprKind::Angle,
        Some((-MAX_ANGLE, MAX_ANGLE)),
      ),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(FACES, FieldValue::Refs(Vec::new()));
    values.set(PLANE, FieldValue::Refs(Vec::new()));
    let z = RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Z });
    values.set(PULL, FieldValue::Refs(vec![z]));
    values.set(ANGLE, FieldValue::Text("5 deg".to_string()));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Draft(step) = kind else {
      return Err("This step is not a draft.".to_string());
    };
    let mut values = self.defaults(document);
    let faces = step.faces.iter().cloned().map(RefValue::Face).collect();
    values.set(FACES, FieldValue::Refs(faces));
    values.set(
      PLANE,
      FieldValue::Refs(vec![RefValue::Plane(step.neutral_plane.clone())]),
    );
    values.set(PULL, FieldValue::Refs(vec![RefValue::Axis(step.pull.clone())]));
    values.set(ANGLE, FieldValue::Text(step.angle.as_str().to_string()));
    Ok(values)
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Plane => candidates::planes(document),
      RefKind::Axis => candidates::axes(document),
      _ => Vec::new(),
    }
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let faces = faces_in(values);
    let body = match faces.first().map(|face| face.body) {
      Some(Some(body)) => body,
      Some(None) => {
        return Err(FormProblem::on(
          FACES,
          "The faces do not say which body they belong to.",
        ));
      }
      None => return Err(FormProblem::on(FACES, "Select the faces to tilt.")),
    };
    let neutral_plane = plane_in(values, PLANE).ok_or_else(|| FormProblem::on(PLANE, "Select the neutral plane."))?;
    let pull = axis_in(values, PULL).ok_or_else(|| FormProblem::on(PULL, "Select the pull direction."))?;
    Ok(StepKind::Draft(DraftStep {
      body,
      faces,
      pull,
      neutral_plane,
      angle: expression_of(values, ANGLE)?,
    }))
  }
}
