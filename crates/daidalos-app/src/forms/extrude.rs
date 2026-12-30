//! The Extrude dialog (AC-4.1): profiles, an extent (a distance, through all, up to a face, a plane or a body), flip and
//! symmetric, and the operation (new body, join, cut, intersect) with its target body. Editing an existing extrusion
//! can switch the operation between "New body" and the others: the body record is added or removed in the same edit.

use daidalos_model::document::{Document, Expression, Extent, ExtentTarget, ExtrudeStep, StepId, StepKind};
use daidalos_model::rebuild::Model;

use super::candidates;
use super::editor::StepEditor;
use super::expr::{ExprKind, ExprStatus, check_expression};
use super::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::HandleContext;
use super::handles::HandleSpec;
use super::operation;
use super::profiles::{find, framed, profiles_of};
use crate::session::EditResult;
use crate::tools::overlay::{Anchor, OverlayItem, Stroke};
use daidalos_kernel::MAX_SIZE;

pub const PROFILE: &str = "profile";
pub const EXTENT: &str = "extent";
pub const DISTANCE: &str = "distance";
pub const TO_FACE: &str = "to_face";
pub const TO_PLANE: &str = "to_plane";
pub const TO_BODY: &str = "to_body";
pub const FLIP: &str = "flip";
pub const SYMMETRIC: &str = "symmetric";

/// The entries of the extent choice.
const EXTENTS: [&str; 5] = ["Distance", "Through all", "To face", "To plane", "To body"];
const DISTANCE_EXTENT: usize = 0;
const THROUGH_ALL: usize = 1;
const FACE_EXTENT: usize = 2;
const PLANE_EXTENT: usize = 3;
const BODY_EXTENT: usize = 4;

pub struct ExtrudeEditor;

fn expression(text: &str) -> Result<Expression, FormProblem> {
  Expression::new(text).ok_or_else(|| FormProblem::on(DISTANCE, "The expression is too long."))
}

/// The target a to-object extent field holds, made by `take` from its first reference.
fn picked(
  values: &FormValues,
  field: &'static str,
  what: &str,
  take: fn(&RefValue) -> Option<ExtentTarget>,
) -> Result<ExtentTarget, FormProblem> {
  let first = values.refs(field).first();
  first
    .and_then(take)
    .ok_or_else(|| FormProblem::on(field, format!("Select the {what} to extrude up to.")))
}

fn take_face(value: &RefValue) -> Option<ExtentTarget> {
  match value {
    RefValue::Face(face) => Some(ExtentTarget::Face { face: face.clone() }),
    _ => None,
  }
}

fn take_plane(value: &RefValue) -> Option<ExtentTarget> {
  match value {
    RefValue::Plane(plane) => Some(ExtentTarget::Plane { plane: plane.clone() }),
    _ => None,
  }
}

fn take_body(value: &RefValue) -> Option<ExtentTarget> {
  match value {
    RefValue::Body(body) => Some(ExtentTarget::Body { body: *body }),
    _ => None,
  }
}

impl ExtrudeEditor {
  fn extent(values: &FormValues) -> Result<Extent, FormProblem> {
    match values.choice(EXTENT) {
      THROUGH_ALL => Ok(Extent::ThroughAll),
      FACE_EXTENT | PLANE_EXTENT | BODY_EXTENT => Self::target(values).map(object),
      _ => Ok(Extent::Distance {
        distance: expression(values.text(DISTANCE).trim())?,
      }),
    }
  }

  /// What the to-object extent ends at.
  fn target(values: &FormValues) -> Result<ExtentTarget, FormProblem> {
    match values.choice(EXTENT) {
      FACE_EXTENT => picked(values, TO_FACE, "face", take_face),
      PLANE_EXTENT => picked(values, TO_PLANE, "plane", take_plane),
      _ => picked(values, TO_BODY, "body", take_body),
    }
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

fn object(target: ExtentTarget) -> Extent {
  Extent::ToObject { target }
}

/// Puts the extent of a step into the form's values.
fn load_extent(values: &mut FormValues, extent: &Extent) {
  let (choice, distance) = match extent {
    Extent::Distance { distance } => (DISTANCE_EXTENT, distance.as_str().to_string()),
    Extent::ThroughAll => (THROUGH_ALL, "10 mm".to_string()),
    Extent::ToObject { target } => {
      let (field, value) = match target {
        ExtentTarget::Face { face } => (TO_FACE, RefValue::Face(face.clone())),
        ExtentTarget::Plane { plane } => (TO_PLANE, RefValue::Plane(plane.clone())),
        ExtentTarget::Body { body } => (TO_BODY, RefValue::Body(*body)),
      };
      values.set(field, FieldValue::Refs(vec![value]));
      let choice = match target {
        ExtentTarget::Face { .. } => FACE_EXTENT,
        ExtentTarget::Plane { .. } => PLANE_EXTENT,
        ExtentTarget::Body { .. } => BODY_EXTENT,
      };
      (choice, "10 mm".to_string())
    }
  };
  values.set(EXTENT, FieldValue::Choice(choice));
  values.set(DISTANCE, FieldValue::Text(distance));
}

fn reference_field(id: &'static str, label: &'static str, kind: RefKind, hint: &'static str) -> FieldDesc {
  FieldDesc {
    id,
    label,
    hint,
    kind: FieldKind::Reference { kind, multiple: false },
    range: None,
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
        id: EXTENT,
        label: "Extent",
        hint: "",
        kind: FieldKind::Choice(EXTENTS.to_vec()),
        range: None,
      },
      FieldDesc {
        id: DISTANCE,
        label: "Distance",
        hint: "A length or an expression such as height / 2",
        kind: FieldKind::Expression(ExprKind::Length),
        range: Some((-MAX_SIZE, MAX_SIZE)),
      },
      reference_field(TO_FACE, "Face", RefKind::Face, "The face the extrusion ends at"),
      reference_field(TO_PLANE, "Plane", RefKind::Plane, "A plane parallel to the sketch"),
      reference_field(TO_BODY, "Body", RefKind::Body, "The body the extrusion reaches"),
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
    values.set(EXTENT, FieldValue::Choice(DISTANCE_EXTENT));
    values.set(DISTANCE, FieldValue::Text("10 mm".to_string()));
    for field in [TO_FACE, TO_PLANE, TO_BODY] {
      values.set(field, FieldValue::Refs(Vec::new()));
    }
    values.set(FLIP, FieldValue::Bool(false));
    values.set(SYMMETRIC, FieldValue::Bool(false));
    operation::set_defaults(&mut values);
    values
  }

  fn load(&self, kind: &StepKind, _: &Document) -> Result<FormValues, String> {
    let StepKind::Extrude(step) = kind else {
      return Err("This step is not an extrusion.".to_string());
    };
    let mut values = self.defaults(&Document::new());
    let profiles = step.profiles.iter().cloned().map(RefValue::Profile).collect();
    values.set(PROFILE, FieldValue::Refs(profiles));
    load_extent(&mut values, &step.extent);
    values.set(FLIP, FieldValue::Bool(step.reverse));
    values.set(SYMMETRIC, FieldValue::Bool(step.symmetric));
    operation::load(&mut values, &step.operation);
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    let extent = values.choice(EXTENT);
    match field {
      DISTANCE => extent == DISTANCE_EXTENT,
      TO_FACE => extent == FACE_EXTENT,
      TO_PLANE => extent == PLANE_EXTENT,
      TO_BODY => extent == BODY_EXTENT,
      FLIP => extent == DISTANCE_EXTENT || extent == THROUGH_ALL,
      SYMMETRIC => extent == DISTANCE_EXTENT || extent == THROUGH_ALL,
      other => operation::is_visible(other, values),
    }
  }

  fn hint(&self, field: &str, values: &FormValues, _: &Document) -> Option<String> {
    if field != EXTENT {
      return None;
    }
    Some(
      match values.choice(EXTENT) {
        THROUGH_ALL => "Reaches through everything it meets",
        FACE_EXTENT => {
          "Ends at a face (pick it in the viewport). A curved face uses the shortest distance to its body; an object behind the sketch makes it go backwards"
        }
        PLANE_EXTENT => "Ends at a plane parallel to the sketch",
        BODY_EXTENT => "Ends at the shortest distance to the body; a body behind the sketch makes it go backwards",
        _ => "A distance along the sketch normal",
      }
      .to_string(),
    )
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Profile => profiles_of(document)
        .into_iter()
        .map(|info| (info.label(), RefValue::Profile(info.reference)))
        .collect(),
      RefKind::Body => candidates::bodies(document),
      RefKind::Plane => candidates::planes(document),
      _ => Vec::new(),
    }
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let profiles = Self::profiles(values)?;
    let extent = Self::extent(values)?;
    let on_object = matches!(extent, Extent::ToObject { .. });
    Ok(StepKind::Extrude(ExtrudeStep {
      profiles,
      extent,
      symmetric: values.flag(SYMMETRIC) && !on_object,
      reverse: values.flag(FLIP) && !on_object,
      operation: operation::from_values(values)?,
    }))
  }

  fn add(&self, document: &mut Document, kind: StepKind) -> EditResult<StepId> {
    operation::add(document, kind)
  }

  fn replace(&self, document: &mut Document, id: StepId, kind: StepKind) -> EditResult<()> {
    operation::replace(document, id, kind)
  }

  /// One arrow on the profile normal at the profile's centre drives the distance (AC-26.2). The grip sits at the end of the
  /// extrusion: flipped it is on the other side, symmetric at half of the distance.
  fn handles(&self, values: &FormValues, document: &Document, context: &HandleContext) -> Vec<HandleSpec> {
    if values.choice(EXTENT) != DISTANCE_EXTENT {
      return Vec::new();
    }
    let Some(info) = first_profile(values, document, context.preview) else {
      return Vec::new();
    };
    let Some(frame) = info.frame else {
      return Vec::new();
    };
    let sign = if values.flag(FLIP) { -1.0 } else { 1.0 };
    let half = if values.flag(SYMMETRIC) { 0.5 } else { 1.0 };
    let centre = frame.to_world(info.centroid.0, info.centroid.1).as_vec3();
    vec![HandleSpec::arrow(
      DISTANCE,
      DISTANCE,
      (centre, frame.normal().as_vec3()),
      sign * half,
    )]
  }

  fn overlay_with(
    &self,
    values: &FormValues,
    document: &Document,
    preview: Option<(&Model, StepId)>,
  ) -> Vec<OverlayItem> {
    let Some(info) = first_profile(values, document, preview) else {
      return Vec::new();
    };
    let Some(frame) = info.frame else {
      return Vec::new();
    };
    let centre = Anchor::Sketch {
      frame,
      u: info.centroid.0,
      v: info.centroid.1,
    };
    match values.choice(EXTENT) {
      DISTANCE_EXTENT => {
        let ExprStatus::Value(distance) = check_expression(values.text(DISTANCE), ExprKind::Length, document) else {
          return Vec::new();
        };
        arrow(&frame, info.centroid, &distance.text, distance.base, values)
      }
      THROUGH_ALL => vec![label(centre, "Through all".to_string())],
      _ => vec![label(centre, extent_text(values, document))],
    }
  }
}

/// The first selected profile with its frame, from the preview model when the sketch needs one.
pub(super) fn first_profile(
  values: &FormValues,
  document: &Document,
  preview: Option<(&Model, StepId)>,
) -> Option<super::profiles::ProfileInfo> {
  let Some(RefValue::Profile(profile)) = values.refs(PROFILE).first() else {
    return None;
  };
  find(document, profile).map(|info| framed(info, document, preview.map(|(model, _)| model)))
}

fn label(at: Anchor, text: String) -> OverlayItem {
  OverlayItem::Label {
    at,
    text,
    stroke: Stroke::Normal,
  }
}

/// `Up to XY plane`: the extent's target for the label.
fn extent_text(values: &FormValues, document: &Document) -> String {
  let field = match values.choice(EXTENT) {
    FACE_EXTENT => TO_FACE,
    PLANE_EXTENT => TO_PLANE,
    _ => TO_BODY,
  };
  match values.refs(field).first() {
    Some(target) => format!("Up to {}", target.label(document)),
    None => "Select the target".to_string(),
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
