//! The Shell dialog (AC-4.5): the body, the faces that are left open and the wall thickness. The kernel hollows inwards
//! only (the payload has no direction); a thickness that is too large for the body shows as the kernel's message.

use daidalos_model::document::{Document, FaceRef, ShellStep, StepKind};

use super::candidates;
use super::editor::StepEditor;
use super::expr::ExprKind;
use super::field::{FieldDesc, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::{HandleContext, face_anchor};
use super::handles::HandleSpec;
use super::helpers::{bodies_in, expression_field, expression_of, ref_field};
use daidalos_kernel::MAX_SIZE;

pub const BODY: &str = "body";
pub const FACES: &str = "faces";
pub const THICKNESS: &str = "thickness";

const MIN_THICKNESS: f64 = 1e-3;

pub struct ShellEditor;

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

impl StepEditor for ShellEditor {
  fn title(&self) -> &'static str {
    "Shell"
  }

  fn icon(&self) -> &'static str {
    "daidalos-shell-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    vec![
      ref_field(BODY, "Body", "The body to hollow out", RefKind::Body, false),
      ref_field(
        FACES,
        "Faces to remove",
        "Switch Select on and click the faces that are left open",
        RefKind::Face,
        true,
      ),
      expression_field(
        THICKNESS,
        "Wall thickness",
        "The walls grow inwards from the surface",
        ExprKind::Length,
        Some((MIN_THICKNESS, MAX_SIZE)),
      ),
    ]
  }

  fn defaults(&self, document: &Document) -> FormValues {
    let mut values = FormValues::default();
    let bodies = candidates::bodies(document);
    let preselected = match bodies.as_slice() {
      [(_, only)] => vec![only.clone()],
      _ => Vec::new(),
    };
    values.set(BODY, FieldValue::Refs(preselected));
    values.set(FACES, FieldValue::Refs(Vec::new()));
    values.set(THICKNESS, FieldValue::Text("2 mm".to_string()));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Shell(step) = kind else {
      return Err("This step is not a shell.".to_string());
    };
    let mut values = self.defaults(document);
    values.set(BODY, FieldValue::Refs(vec![RefValue::Body(step.body)]));
    let faces = step.open_faces.iter().cloned().map(RefValue::Face).collect();
    values.set(FACES, FieldValue::Refs(faces));
    values.set(THICKNESS, FieldValue::Text(step.thickness.as_str().to_string()));
    Ok(values)
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Body => candidates::bodies(document),
      _ => Vec::new(),
    }
  }

  fn validate(&self, values: &FormValues, _: &Document) -> Vec<FormProblem> {
    let body = bodies_in(values, BODY).first().copied();
    let stray = faces_in(values)
      .iter()
      .any(|face| body.is_some() && face.body.is_some() && face.body != body);
    if stray {
      vec![FormProblem::on(FACES, "These faces belong to another body.")]
    } else {
      Vec::new()
    }
  }

  /// One arrow into the body from the first open face drives the wall thickness (AC-26.4).
  fn handles(&self, values: &FormValues, _: &Document, _: &HandleContext) -> Vec<HandleSpec> {
    let anchor = faces_in(values).first().and_then(face_anchor);
    match anchor {
      Some((at, normal)) if normal != glam::Vec3::ZERO => {
        vec![HandleSpec::arrow(THICKNESS, THICKNESS, (at, -normal), 1.0)]
      }
      _ => Vec::new(),
    }
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let Some(&body) = bodies_in(values, BODY).first() else {
      return Err(FormProblem::on(BODY, "Select the body to hollow out."));
    };
    let open_faces = faces_in(values);
    if open_faces.is_empty() {
      return Err(FormProblem::on(FACES, "Select at least one face to remove."));
    }
    Ok(StepKind::Shell(ShellStep {
      body,
      open_faces,
      thickness: expression_of(values, THICKNESS)?,
    }))
  }
}
