//! The Move/Copy and Scale dialogs (AC-4.9). Move: bodies, a translation (x, y, z), an optional rotation about an axis
//! (done first, then the translation) and "copy", which leaves the original and makes a new body per copied body (the body
//! records are added and removed with the step, like the operation of an extrusion). Scale: bodies and a uniform factor
//! about the origin (the payload has neither a per-axis factor nor another centre).

use daidalos_kernel::MAX_SIZE;
use daidalos_model::document::{BodyKind, Document, MoveStep, RotationSpec, ScaleStep, StepId, StepKind};

use super::candidates;
use super::editor::StepEditor;
use super::expr::ExprKind;
use super::field::{FieldDesc, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::helpers::{axis_in, bodies_in, expression_field, expression_of, flag_field, optional_refs_field};
use super::operation;
use crate::session::{EditError, EditResult};

pub const BODIES: &str = "bodies";
pub const X: &str = "x";
pub const Y: &str = "y";
pub const Z: &str = "z";
pub const ROTATE: &str = "rotate";
pub const AXIS: &str = "axis";
pub const ANGLE: &str = "angle";
pub const COPY: &str = "copy";
pub const FACTOR: &str = "factor";

/// The factors that make sense: a thousandth up to a thousand times.
const MIN_FACTOR: f64 = 1e-3;
const MAX_FACTOR: f64 = 1e3;

pub struct MoveEditor;
pub struct ScaleEditor;

fn bodies_field() -> FieldDesc {
  optional_refs_field(BODIES, "Bodies", "Solid and imported mesh bodies", RefKind::Body)
}

fn all_bodies(document: &Document, kind: RefKind) -> Vec<(String, RefValue)> {
  match kind {
    RefKind::Body => candidates::all_bodies(document),
    _ => Vec::new(),
  }
}

impl StepEditor for MoveEditor {
  fn title(&self) -> &'static str {
    "Move"
  }

  fn icon(&self) -> &'static str {
    "daidalos-move-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let distance = |id, label| expression_field(id, label, "", ExprKind::Length, Some((-MAX_SIZE, MAX_SIZE)));
    vec![
      bodies_field(),
      distance(X, "Move X"),
      distance(Y, "Move Y"),
      distance(Z, "Move Z"),
      flag_field(ROTATE, "Rotate", "Turn about an axis before the move"),
      super::helpers::ref_field(AXIS, "Axis", "The axis to turn about", RefKind::Axis, false),
      expression_field(ANGLE, "Angle", "", ExprKind::Angle, Some((-1e4, 1e4))),
      flag_field(COPY, "Copy", "Leave the original and make a new body"),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(BODIES, FieldValue::Refs(Vec::new()));
    for field in [X, Y, Z] {
      values.set(field, FieldValue::Text("0 mm".to_string()));
    }
    values.set(ROTATE, FieldValue::Bool(false));
    values.set(AXIS, FieldValue::Refs(Vec::new()));
    values.set(ANGLE, FieldValue::Text("90 deg".to_string()));
    values.set(COPY, FieldValue::Bool(false));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Move(step) = kind else {
      return Err("This step is not a move.".to_string());
    };
    let mut values = self.defaults(document);
    values.set(
      BODIES,
      FieldValue::Refs(step.bodies.iter().copied().map(RefValue::Body).collect()),
    );
    for (field, expression) in [X, Y, Z].into_iter().zip(&step.translation) {
      values.set(field, FieldValue::Text(expression.as_str().to_string()));
    }
    if let Some(rotation) = &step.rotation {
      values.set(ROTATE, FieldValue::Bool(true));
      values.set(AXIS, FieldValue::Refs(vec![RefValue::Axis(rotation.axis.clone())]));
      values.set(ANGLE, FieldValue::Text(rotation.angle.as_str().to_string()));
    }
    values.set(COPY, FieldValue::Bool(step.copy));
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    !matches!(field, AXIS | ANGLE) || values.flag(ROTATE)
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Axis => candidates::axes(document),
      other => all_bodies(document, other),
    }
  }

  fn hint(&self, field: &str, values: &FormValues, _: &Document) -> Option<String> {
    (field == COPY).then(|| {
      if values.flag(COPY) {
        "The original stays where it is; every copied body gets a body of its own"
      } else {
        "The bodies move; nothing is added"
      }
      .to_string()
    })
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let bodies = bodies_in(values, BODIES);
    if bodies.is_empty() {
      return Err(FormProblem::on(BODIES, "Select the bodies to move."));
    }
    let rotation = if values.flag(ROTATE) {
      let axis = axis_in(values, AXIS).ok_or_else(|| FormProblem::on(AXIS, "Select the axis to turn about."))?;
      Some(RotationSpec {
        axis,
        angle: expression_of(values, ANGLE)?,
      })
    } else {
      None
    };
    Ok(StepKind::Move(MoveStep {
      bodies,
      translation: [
        expression_of(values, X)?,
        expression_of(values, Y)?,
        expression_of(values, Z)?,
      ],
      rotation,
      copy: values.flag(COPY),
    }))
  }

  /// A copy makes one body record per copied body, in the order of the bodies.
  fn add(&self, document: &mut Document, kind: StepKind) -> EditResult<StepId> {
    let copies = copies_of(&kind);
    let id = document.add_step(None, kind).map_err(EditError::from)?;
    add_copies(document, id, copies)?;
    Ok(id)
  }

  fn replace(&self, document: &mut Document, id: StepId, kind: StepKind) -> EditResult<()> {
    let copies = copies_of(&kind);
    document
      .edit_step(id, |step| step.kind = kind)
      .map_err(EditError::from)?;
    if document.bodies_created_by(id).len() == copies {
      return Ok(());
    }
    document
      .remove_bodies_created_by(id)
      .map_err(|error| operation::in_use(document, &error))?;
    add_copies(document, id, copies)
  }
}

/// How many bodies the step makes.
fn copies_of(kind: &StepKind) -> usize {
  match kind {
    StepKind::Move(step) if step.copy => step.bodies.len(),
    _ => 0,
  }
}

fn add_copies(document: &mut Document, step: StepId, copies: usize) -> EditResult<()> {
  for _ in 0..copies {
    document
      .add_body(None, BodyKind::Solid { created_by: step })
      .map_err(EditError::from)?;
  }
  Ok(())
}

impl StepEditor for ScaleEditor {
  fn title(&self) -> &'static str {
    "Scale"
  }

  fn icon(&self) -> &'static str {
    "daidalos-scale-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    vec![
      bodies_field(),
      expression_field(
        FACTOR,
        "Factor",
        "The same in every direction, about the origin (2 doubles every size)",
        ExprKind::Number,
        Some((MIN_FACTOR, MAX_FACTOR)),
      ),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(BODIES, FieldValue::Refs(Vec::new()));
    values.set(FACTOR, FieldValue::Text("2".to_string()));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Scale(step) = kind else {
      return Err("This step is not a scale.".to_string());
    };
    let mut values = self.defaults(document);
    values.set(
      BODIES,
      FieldValue::Refs(step.bodies.iter().copied().map(RefValue::Body).collect()),
    );
    values.set(FACTOR, FieldValue::Text(step.factor.as_str().to_string()));
    Ok(values)
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    all_bodies(document, kind)
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let bodies = bodies_in(values, BODIES);
    if bodies.is_empty() {
      return Err(FormProblem::on(BODIES, "Select the bodies to scale."));
    }
    Ok(StepKind::Scale(ScaleStep {
      bodies,
      factor: expression_of(values, FACTOR)?,
    }))
  }
}
