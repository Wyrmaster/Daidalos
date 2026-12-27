//! Field descriptors and values of a feature form (pure): what a dialog asks for and what the user has entered.

use std::collections::BTreeMap;

use daidalos_model::document::{BodyId, Document, EdgeRef, FaceRef, ProfileRef, StepId};

use super::expr::ExprKind;

/// What a reference field picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
  /// A closed profile of a sketch (chosen from a list: sketches are drawn by T-35).
  Profile,
  Face,
  Edge,
  Body,
}

impl std::str::FromStr for RefKind {
  type Err = String;

  /// The kind by the noun a descriptor uses: `profile`, `face`, `edge` or `body`.
  fn from_str(noun: &str) -> Result<Self, String> {
    match noun {
      "profile" => Ok(Self::Profile),
      "face" => Ok(Self::Face),
      "edge" => Ok(Self::Edge),
      "body" => Ok(Self::Body),
      other => Err(format!("unknown kind of reference '{other}'")),
    }
  }
}

impl RefKind {
  /// The noun for messages and chips.
  pub fn noun(self) -> &'static str {
    match self {
      Self::Profile => "profile",
      Self::Face => "face",
      Self::Edge => "edge",
      Self::Body => "body",
    }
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
}

impl RefValue {
  #[cfg(test)]
  pub fn kind(&self) -> RefKind {
    match self {
      Self::Profile(_) => RefKind::Profile,
      Self::Face(_) => RefKind::Face,
      Self::Edge(_) => RefKind::Edge,
      Self::Body(_) => RefKind::Body,
    }
  }

  /// The text of the chip.
  pub fn label(&self, document: &Document) -> String {
    match self {
      Self::Profile(profile) => super::profiles::find(document, profile).map_or_else(
        || format!("profile of {}", step_name(document, profile.sketch)),
        |info| info.label(),
      ),
      Self::Face(face) => format!("Face {} of {}", face.key, step_name(document, face.step)),
      Self::Edge(edge) => format!("Edge {} of {}", edge.key, step_name(document, edge.step)),
      Self::Body(id) => document
        .body(*id)
        .map_or_else(|| format!("body {id}"), |body| body.name.clone()),
    }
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
    for kind in [RefKind::Profile, RefKind::Face, RefKind::Edge, RefKind::Body] {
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
}
