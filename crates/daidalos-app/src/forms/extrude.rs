//! The Extrude dialog (minimal version, T-34): profile, distance as an expression, direction and symmetric toggles,
//! and the operation (new body, join, cut, intersect) with its target body. The complete set of feature dialogs is
//! T-38 and T-39; this one proves the framework end to end.

use daidalos_model::document::{
  BodyKind, Document, DocumentError, Expression, Extent, ExtrudeStep, Operation, StepId, StepKind,
};

use super::editor::StepEditor;
use super::expr::{ExprKind, ExprStatus, check_expression};
use super::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::profiles::{find, profiles_of};
use super::session::FormMode;
use crate::session::{EditError, EditResult};
use crate::tools::overlay::{Anchor, OverlayItem, Stroke};
use daidalos_kernel::MAX_SIZE;

pub const PROFILE: &str = "profile";
pub const DISTANCE: &str = "distance";
pub const FLIP: &str = "flip";
pub const SYMMETRIC: &str = "symmetric";
pub const OPERATION: &str = "operation";
pub const TARGET: &str = "target";

/// The entries of the operation choice, in the order of `Operation`'s variants.
const OPERATIONS: [&str; 4] = ["New body", "Join", "Cut", "Intersect"];
const NEW_BODY: usize = 0;

pub struct ExtrudeEditor;

fn operation_index(operation: &Operation) -> usize {
  match operation {
    Operation::NewBody => 0,
    Operation::Join { .. } => 1,
    Operation::Cut { .. } => 2,
    Operation::Intersect { .. } => 3,
  }
}

fn target_of(operation: &Operation) -> Option<daidalos_model::document::BodyId> {
  match operation {
    Operation::NewBody => None,
    Operation::Join { target } | Operation::Cut { target } | Operation::Intersect { target } => Some(*target),
  }
}

fn expression(text: &str) -> Result<Expression, FormProblem> {
  Expression::new(text).ok_or_else(|| FormProblem::on(DISTANCE, "The expression is too long."))
}

impl ExtrudeEditor {
  fn operation(values: &FormValues) -> Result<Operation, FormProblem> {
    let index = values.choice(OPERATION);
    if index == NEW_BODY {
      return Ok(Operation::NewBody);
    }
    let Some(RefValue::Body(target)) = values.refs(TARGET).first() else {
      return Err(FormProblem::on(TARGET, "Select the body to work on."));
    };
    let target = *target;
    Ok(match index {
      1 => Operation::Join { target },
      2 => Operation::Cut { target },
      _ => Operation::Intersect { target },
    })
  }

  fn profiles(values: &FormValues) -> Result<Vec<daidalos_model::document::ProfileRef>, FormProblem> {
    let profiles: Vec<_> = values
      .refs(PROFILE)
      .iter()
      .filter_map(|value| match value {
        RefValue::Profile(profile) => Some(*profile),
        _ => None,
      })
      .collect();
    if profiles.is_empty() {
      Err(FormProblem::on(PROFILE, "Select a profile."))
    } else {
      Ok(profiles)
    }
  }
}

impl StepEditor for ExtrudeEditor {
  fn title(&self) -> &'static str {
    "Extrude"
  }

  fn icon(&self) -> &'static str {
    "daidalos-extrude-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    vec![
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
        id: DISTANCE,
        label: "Distance",
        hint: "A length or an expression such as height / 2",
        kind: FieldKind::Expression(ExprKind::Length),
        range: Some((-MAX_SIZE, MAX_SIZE)),
      },
      FieldDesc {
        id: FLIP,
        label: "Flip direction",
        hint: "Extrude against the sketch normal",
        kind: FieldKind::Bool,
        range: None,
      },
      FieldDesc {
        id: SYMMETRIC,
        label: "Symmetric",
        hint: "Half of the distance to each side",
        kind: FieldKind::Bool,
        range: None,
      },
      FieldDesc {
        id: OPERATION,
        label: "Operation",
        hint: "",
        kind: FieldKind::Choice(OPERATIONS.to_vec()),
        range: None,
      },
      FieldDesc {
        id: TARGET,
        label: "Target body",
        hint: "The body to join, cut or intersect",
        kind: FieldKind::Reference {
          kind: RefKind::Body,
          multiple: false,
        },
        range: None,
      },
    ]
  }

  fn defaults(&self, document: &Document) -> FormValues {
    let mut values = FormValues::default();
    let profiles = profiles_of(document);
    let preselected = match profiles.as_slice() {
      [only] => vec![RefValue::Profile(only.reference)],
      _ => Vec::new(),
    };
    values.set(PROFILE, FieldValue::Refs(preselected));
    values.set(DISTANCE, FieldValue::Text("10 mm".to_string()));
    values.set(FLIP, FieldValue::Bool(false));
    values.set(SYMMETRIC, FieldValue::Bool(false));
    values.set(OPERATION, FieldValue::Choice(NEW_BODY));
    values.set(TARGET, FieldValue::Refs(Vec::new()));
    values
  }

  fn load(&self, kind: &StepKind, _: &Document) -> Result<FormValues, String> {
    let StepKind::Extrude(step) = kind else {
      return Err("This step is not an extrusion.".to_string());
    };
    let Extent::Distance { distance } = &step.extent else {
      return Err("This extrusion ends at an object or goes through everything; its dialog comes with T-38.".into());
    };
    let mut values = FormValues::default();
    let profiles = step.profiles.iter().cloned().map(RefValue::Profile).collect();
    values.set(PROFILE, FieldValue::Refs(profiles));
    values.set(DISTANCE, FieldValue::Text(distance.as_str().to_string()));
    values.set(FLIP, FieldValue::Bool(step.reverse));
    values.set(SYMMETRIC, FieldValue::Bool(step.symmetric));
    values.set(OPERATION, FieldValue::Choice(operation_index(&step.operation)));
    let target = target_of(&step.operation).map(RefValue::Body).into_iter().collect();
    values.set(TARGET, FieldValue::Refs(target));
    Ok(values)
  }

  fn locked(&self, field: &str, mode: FormMode) -> Option<&'static str> {
    (field == OPERATION && matches!(mode, FormMode::Edit(_)))
      .then_some("Fixed while editing: delete the feature and make it again to change it")
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    field != TARGET || values.choice(OPERATION) != NEW_BODY
  }

  fn candidates(&self, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Profile => profiles_of(document)
        .into_iter()
        .map(|info| (info.label(), RefValue::Profile(info.reference)))
        .collect(),
      RefKind::Body => document
        .bodies()
        .iter()
        .filter(|body| matches!(body.kind, BodyKind::Solid { .. }))
        .map(|body| (body.name.clone(), RefValue::Body(body.id)))
        .collect(),
      RefKind::Face | RefKind::Edge => Vec::new(),
    }
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let profiles = Self::profiles(values)?;
    let distance = expression(values.text(DISTANCE).trim())?;
    Ok(StepKind::Extrude(ExtrudeStep {
      profiles,
      extent: Extent::Distance { distance },
      symmetric: values.flag(SYMMETRIC),
      reverse: values.flag(FLIP),
      operation: Self::operation(values)?,
    }))
  }

  fn add(&self, document: &mut Document, kind: StepKind) -> EditResult<StepId> {
    let makes_body = matches!(&kind, StepKind::Extrude(step) if step.operation == Operation::NewBody);
    let id = document.add_step(None, kind).map_err(EditError::from)?;
    if makes_body {
      document
        .add_body(None, BodyKind::Solid { created_by: id })
        .map_err(EditError::from)?;
    }
    Ok(id)
  }

  fn replace(&self, document: &mut Document, id: StepId, kind: StepKind) -> EditResult<()> {
    let was_new_body = matches!(
      document.step(id).map(|step| &step.kind),
      Some(StepKind::Extrude(step)) if step.operation == Operation::NewBody
    );
    let is_new_body = matches!(&kind, StepKind::Extrude(step) if step.operation == Operation::NewBody);
    if was_new_body != is_new_body {
      return Err(EditError(
        "Changing between New body and Join, Cut or Intersect is not possible while editing. Delete the feature and make it again."
          .to_string(),
      ));
    }
    document
      .edit_step(id, |step| step.kind = kind)
      .map_err(|error: DocumentError| EditError::from(error))
  }

  fn overlay(&self, values: &FormValues, document: &Document) -> Vec<OverlayItem> {
    let Some(RefValue::Profile(profile)) = values.refs(PROFILE).first() else {
      return Vec::new();
    };
    let Some(info) = find(document, profile) else {
      return Vec::new();
    };
    let ExprStatus::Value(distance) = check_expression(values.text(DISTANCE), ExprKind::Length, document) else {
      return Vec::new();
    };
    let Some(frame) = info.frame else {
      return Vec::new();
    };
    arrow(&frame, info.centroid, &distance.text, distance.base, values)
  }
}

/// An arrow from the profile's centre along the sketch normal (both ways when symmetric) with the distance written at its
/// tip.
fn arrow(
  frame: &crate::tools::overlay::SketchFrame,
  centre: (f64, f64),
  text: &str,
  distance: f64,
  values: &FormValues,
) -> Vec<OverlayItem> {
  let signed = if values.flag(FLIP) { -distance } else { distance };
  let (start, end) = if values.flag(SYMMETRIC) {
    (-signed / 2.0, signed / 2.0)
  } else {
    (0.0, signed)
  };
  let base = frame.to_world(centre.0, centre.1).as_vec3();
  let normal = frame.normal().as_vec3();
  let at = |offset: f64| {
    if offset == 0.0 {
      Anchor::Sketch {
        frame: *frame,
        u: centre.0,
        v: centre.1,
      }
    } else {
      Anchor::World(base + normal * offset as f32)
    }
  };
  let tip = at(end);
  vec![
    OverlayItem::Polyline {
      points: vec![at(start), tip],
      closed: false,
      stroke: Stroke::Normal,
    },
    OverlayItem::Point {
      at: tip,
      stroke: Stroke::Normal,
    },
    OverlayItem::Label {
      at: tip,
      text: text.to_string(),
      stroke: Stroke::Normal,
    },
  ]
}
