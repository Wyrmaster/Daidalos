//! Field descriptors and values of a feature form (pure): what a dialog asks for and what the user has entered.

use std::collections::BTreeMap;

use daidalos_model::document::{
  AxisRef, BodyId, Document, EdgeRef, FaceRef, OriginAxis, OriginPlane, PathRef, PlaneRef, ProfileRef, StepId,
};

use super::expr::ExprKind;

/// What a reference field picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
  /// A closed profile of a sketch (chosen from a list: sketches are drawn by T-35).
  Profile,
  Face,
  Edge,
  Body,
  /// A plane: an origin plane, a construction plane or a planar face.
  Plane,
  /// An axis: an origin axis, a construction axis, a straight edge or a line of a sketch.
  Axis,
  /// A chain of curves of one sketch (a sweep's path).
  Path,
  /// A whole sketch.
  Sketch,
  /// A corner of a body (its position is kept, not a reference that follows the body).
  Point,
  /// An earlier feature step whose tool a mirror or a pattern repeats (chosen from a list).
  Feature,
}

/// Every kind with the noun a descriptor, a message and a chip use for it.
const NOUNS: [(RefKind, &str); 10] = [
  (RefKind::Profile, "profile"),
  (RefKind::Face, "face"),
  (RefKind::Edge, "edge"),
  (RefKind::Body, "body"),
  (RefKind::Plane, "plane"),
  (RefKind::Axis, "axis"),
  (RefKind::Path, "path"),
  (RefKind::Sketch, "sketch"),
  (RefKind::Point, "point"),
  (RefKind::Feature, "feature"),
];

impl std::str::FromStr for RefKind {
  type Err = String;

  /// The kind by the noun a descriptor uses: `profile`, `face`, `edge`, `body`, `plane`, `axis`, `path`, `sketch`, `point` or
  /// `feature`.
  fn from_str(noun: &str) -> Result<Self, String> {
    NOUNS
      .iter()
      .find(|(_, known)| *known == noun)
      .map(|(kind, _)| *kind)
      .ok_or_else(|| format!("unknown kind of reference '{noun}'"))
  }
}

impl RefKind {
  /// The noun for messages and chips.
  pub fn noun(self) -> &'static str {
    NOUNS
      .iter()
      .find(|(kind, _)| *kind == self)
      .map_or("reference", |(_, noun)| noun)
  }

  /// Whether a pick of this kind makes a face or edge reference, which has to resolve against the real model: the
  /// preview is hidden while such a field is in select mode (`FormSession::set_picking`).
  pub fn needs_base_model(self) -> bool {
    matches!(self, Self::Face | Self::Edge | Self::Plane | Self::Axis | Self::Point)
  }
}

/// What a field holds.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldKind {
  /// An expression of a given kind (length, angle, count, number).
  Expression(ExprKind),
  Bool,
  /// One of a list of names.
  Choice(Vec<&'static str>),
  /// References, from the viewport selection or a list.
  Reference {
    kind: RefKind,
    multiple: bool,
  },
  /// Several references of one kind, none needed (a mirror takes bodies, features or both).
  OptionalRefs(RefKind),
  /// An ordered list of references (the profiles of a loft): picks are added at the end, entries are removed and
  /// moved up or down, and fewer than `min` entries is a problem.
  List {
    kind: RefKind,
    min: usize,
  },
}

/// One field of a form.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldDesc {
  pub id: &'static str,
  pub label: &'static str,
  /// A line under the label.
  pub hint: &'static str,
  pub kind: FieldKind,
  /// For expressions: the allowed values in base units (mm, rad, plain), both ends included.
  pub range: Option<(f64, f64)>,
}

/// A picked reference.
#[derive(Clone, Debug, PartialEq)]
pub enum RefValue {
  Profile(ProfileRef),
  Face(FaceRef),
  Edge(EdgeRef),
  Body(BodyId),
  Plane(PlaneRef),
  Axis(AxisRef),
  Path(PathRef),
  Sketch(StepId),
  /// A position in mm.
  Point([f64; 3]),
  Feature(StepId),
}

impl RefValue {
  #[cfg(test)]
  pub fn kind(&self) -> RefKind {
    match self {
      Self::Profile(_) => RefKind::Profile,
      Self::Face(_) => RefKind::Face,
      Self::Edge(_) => RefKind::Edge,
      Self::Body(_) => RefKind::Body,
      Self::Plane(_) => RefKind::Plane,
      Self::Axis(_) => RefKind::Axis,
      Self::Path(_) => RefKind::Path,
      Self::Sketch(_) => RefKind::Sketch,
      Self::Point(_) => RefKind::Point,
      Self::Feature(_) => RefKind::Feature,
    }
  }

  /// The text of the chip.
  pub fn label(&self, document: &Document) -> String {
    match self {
      Self::Profile(profile) => profile_label(document, profile),
      Self::Face(face) => format!("Face {} of {}", face.key, step_name(document, face.step)),
      Self::Edge(edge) => format!("Edge {} of {}", edge.key, step_name(document, edge.step)),
      Self::Body(id) => body_label(document, *id),
      Self::Plane(plane) => plane_label(document, plane),
      Self::Axis(axis) => axis_label(document, axis),
      Self::Path(path) => path_label(document, path),
      Self::Sketch(id) => step_name(document, *id),
      Self::Point(point) => point_label(point),
      Self::Feature(id) => step_name(document, *id),
    }
  }
}

/// `Point (10, 5, 0) mm`, `Origin` for the origin.
pub fn point_label(point: &[f64; 3]) -> String {
  if point.iter().all(|value| value.abs() < 1e-9) {
    return "Origin".to_string();
  }
  let [x, y, z] = point.map(super::expr::format_number);
  format!("Point ({x}, {y}, {z}) mm")
}

fn profile_label(document: &Document, profile: &ProfileRef) -> String {
  match super::profiles::find(document, profile) {
    Some(info) => info.label(),
    None => format!("profile of {}", step_name(document, profile.sketch)),
  }
}

fn body_label(document: &Document, id: BodyId) -> String {
  match document.body(id) {
    Some(body) => body.name.clone(),
    None => format!("body {id}"),
  }
}

fn path_label(document: &Document, path: &PathRef) -> String {
  let curves = path.entities.len();
  let plural = if curves == 1 { "" } else { "s" };
  format!("Path of {} ({curves} curve{plural})", step_name(document, path.sketch))
}

impl RefValue {
  /// The step this reference points at (the step a body, profile or construction geometry comes from), if any.
  pub fn made_by(&self, document: &Document) -> Option<StepId> {
    match self {
      Self::Profile(profile) => Some(profile.sketch),
      Self::Face(face) => Some(face.step),
      Self::Edge(edge) => Some(edge.step),
      Self::Body(id) => body_creator(document, *id),
      Self::Plane(plane) => plane_step(plane),
      Self::Axis(axis) => axis_step(axis),
      Self::Path(path) => Some(path.sketch),
      Self::Sketch(step) => Some(*step),
      Self::Point(_) => None,
      Self::Feature(step) => Some(*step),
    }
  }
}

fn body_creator(document: &Document, id: BodyId) -> Option<StepId> {
  match document.body(id)?.kind {
    daidalos_model::document::BodyKind::Solid { created_by } => Some(created_by),
    daidalos_model::document::BodyKind::Mesh { .. } => None,
  }
}

fn plane_step(plane: &PlaneRef) -> Option<StepId> {
  match plane {
    PlaneRef::Origin { .. } => None,
    PlaneRef::Construction { step } => Some(*step),
    PlaneRef::Face { face } => Some(face.step),
  }
}

fn axis_step(axis: &AxisRef) -> Option<StepId> {
  match axis {
    AxisRef::Origin { .. } => None,
    AxisRef::Construction { step } => Some(*step),
    AxisRef::Edge { edge } => Some(edge.step),
    AxisRef::SketchLine { sketch, .. } => Some(*sketch),
  }
}

/// `XY plane`, the name of a construction plane, `Face f3 of Extrude`.
pub fn plane_label(document: &Document, plane: &PlaneRef) -> String {
  match plane {
    PlaneRef::Origin { plane } => match plane {
      OriginPlane::Xy => "XY plane",
      OriginPlane::Xz => "XZ plane",
      OriginPlane::Yz => "YZ plane",
    }
    .to_string(),
    PlaneRef::Construction { step } => step_name(document, *step),
    PlaneRef::Face { face } => format!("Face {} of {}", face.key, step_name(document, face.step)),
  }
}

/// `Y axis`, the name of a construction axis, `Edge e3 of Extrude`, `Line 2 of Sketch`.
pub fn axis_label(document: &Document, axis: &AxisRef) -> String {
  match axis {
    AxisRef::Origin { axis } => match axis {
      OriginAxis::X => "X axis",
      OriginAxis::Y => "Y axis",
      OriginAxis::Z => "Z axis",
    }
    .to_string(),
    AxisRef::Construction { step } => step_name(document, *step),
    AxisRef::Edge { edge } => format!("Edge {} of {}", edge.key, step_name(document, edge.step)),
    AxisRef::SketchLine { sketch, entity } => format!("Line {entity} of {}", step_name(document, *sketch)),
  }
}

fn step_name(document: &Document, id: StepId) -> String {
  document
    .step(id)
    .map_or_else(|| format!("step {id}"), |step| step.name.clone())
}

/// What the user entered in a field.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
  Text(String),
  Bool(bool),
  Choice(usize),
  Refs(Vec<RefValue>),
}

/// The values of all fields by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormValues(BTreeMap<&'static str, FieldValue>);

impl FormValues {
  pub fn set(&mut self, id: &'static str, value: FieldValue) {
    self.0.insert(id, value);
  }

  pub fn get(&self, id: &str) -> Option<&FieldValue> {
    self.0.get(id)
  }

  pub fn text(&self, id: &str) -> &str {
    match self.0.get(id) {
      Some(FieldValue::Text(text)) => text,
      _ => "",
    }
  }

  pub fn flag(&self, id: &str) -> bool {
    matches!(self.0.get(id), Some(FieldValue::Bool(true)))
  }

  pub fn choice(&self, id: &str) -> usize {
    match self.0.get(id) {
      Some(FieldValue::Choice(index)) => *index,
      _ => 0,
    }
  }

  pub fn refs(&self, id: &str) -> &[RefValue] {
    match self.0.get(id) {
      Some(FieldValue::Refs(refs)) => refs,
      _ => &[],
    }
  }
}

/// Why a form cannot build its step: the field it belongs to (when there is one) and the message.
#[derive(Clone, Debug, PartialEq)]
pub struct FormProblem {
  pub field: Option<&'static str>,
  pub message: String,
}

impl FormProblem {
  pub fn on(field: &'static str, message: impl Into<String>) -> Self {
    Self {
      field: Some(field),
      message: message.into(),
    }
  }

  pub fn general(message: impl Into<String>) -> Self {
    Self {
      field: None,
      message: message.into(),
    }
  }
}

/// `items` with the entry at `index` moved one place up (towards the start) or down; unchanged at the ends.
pub fn moved<T: Clone>(items: &[T], index: usize, up: bool) -> Vec<T> {
  let mut items = items.to_vec();
  let other = if up { index.checked_sub(1) } else { index.checked_add(1) };
  if let Some(other) = other.filter(|other| index < items.len() && *other < items.len()) {
    items.swap(index, other);
  }
  items
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn values_read_back_with_neutral_defaults() {
    let mut values = FormValues::default();
    values.set("distance", FieldValue::Text("10 mm".into()));
    values.set("symmetric", FieldValue::Bool(true));
    values.set("operation", FieldValue::Choice(2));
    assert_eq!(values.text("distance"), "10 mm");
    assert!(values.flag("symmetric"));
    assert_eq!(values.choice("operation"), 2);
    assert_eq!(values.text("missing"), "");
    assert!(!values.flag("missing"));
    assert_eq!(values.choice("missing"), 0);
    assert!(values.refs("missing").is_empty());
  }

  #[test]
  fn reference_kinds_are_known_by_noun() {
    for kind in [
      RefKind::Profile,
      RefKind::Face,
      RefKind::Edge,
      RefKind::Body,
      RefKind::Plane,
      RefKind::Axis,
      RefKind::Path,
      RefKind::Sketch,
      RefKind::Point,
      RefKind::Feature,
    ] {
      assert_eq!(kind.noun().parse::<RefKind>(), Ok(kind));
    }
    assert!("vertex".parse::<RefKind>().is_err());
  }

  #[test]
  fn a_body_chip_shows_the_name_of_the_body() {
    let document = Document::new();
    assert_eq!(RefValue::Body(BodyId(7)).label(&document), "body 7");
    assert_eq!(RefValue::Body(BodyId(7)).kind().noun(), "body");
  }

  #[test]
  fn entries_move_one_place_and_stop_at_the_ends() {
    let items = [1, 2, 3];
    assert_eq!(moved(&items, 1, true), vec![2, 1, 3]);
    assert_eq!(moved(&items, 1, false), vec![1, 3, 2]);
    assert_eq!(moved(&items, 0, true), vec![1, 2, 3]);
    assert_eq!(moved(&items, 2, false), vec![1, 2, 3]);
    assert_eq!(moved(&items, 7, true), vec![1, 2, 3]);
  }

  #[test]
  fn plane_axis_path_and_sketch_chips_have_readable_labels() {
    let document = Document::new();
    let plane = RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Xz });
    assert_eq!(plane.label(&document), "XZ plane");
    assert_eq!(plane.kind(), RefKind::Plane);
    let axis = RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Y });
    assert_eq!(axis.label(&document), "Y axis");
    let path = RefValue::Path(PathRef {
      sketch: StepId(3),
      entities: vec![1, 2],
    });
    assert_eq!(path.label(&document), "Path of step 3 (2 curves)");
    assert_eq!(RefValue::Sketch(StepId(3)).label(&document), "step 3");
    assert_eq!(RefValue::Sketch(StepId(3)).kind().noun(), "sketch");
  }

  #[test]
  fn only_faces_edges_and_what_they_make_need_the_real_model_to_be_picked() {
    assert!(RefKind::Face.needs_base_model() && RefKind::Plane.needs_base_model() && RefKind::Axis.needs_base_model());
    assert!(!RefKind::Body.needs_base_model() && !RefKind::Profile.needs_base_model());
  }
}
