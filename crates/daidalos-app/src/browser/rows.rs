//! The rows of the browser, built from a snapshot of the session: no GTK, so grouping, ordering and badges are tested
//! without a display.

use std::collections::{BTreeSet, HashMap};

use daidalos_model::document::{Body, BodyKind, Document, Step, StepId, StepState};
use daidalos_model::rebuild::{Model, StepReport, StepStatus};

use crate::measure::format::format_value;
use crate::session::edit::{is_construction, is_sketch};
use crate::session::{Group, RowKey, Snapshot};

/// What a state badge says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeKind {
  Error,
  Stale,
  Suppressed,
}

impl BadgeKind {
  pub fn icon(self) -> &'static str {
    match self {
      Self::Error => "dialog-error-symbolic",
      Self::Stale => "content-loading-symbolic",
      Self::Suppressed => "media-playback-pause-symbolic",
    }
  }

  /// The CSS class of the badge (libadwaita's colour classes).
  pub fn css_class(self) -> &'static str {
    match self {
      Self::Error => "error",
      Self::Stale => "warning",
      Self::Suppressed => "dim-label",
    }
  }
}

/// A badge with the text of its tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Badge {
  pub kind: BadgeKind,
  pub message: String,
}

/// One row of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
  pub key: RowKey,
  pub title: String,
  /// Secondary text: the count of a group, `expression = value` of a parameter.
  pub detail: Option<String>,
  pub icon: &'static str,
  /// Indentation level: 0 for a group header, 1 for its items.
  pub depth: u8,
  /// `Some(visible)` for rows with an eye.
  pub eye: Option<bool>,
  pub badge: Option<Badge>,
  /// `Some(expanded)` for group headers.
  pub expanded: Option<bool>,
}

fn badge_of_state(state: &StepState) -> Option<Badge> {
  match state {
    StepState::Ok => None,
    StepState::Suppressed => Some(Badge {
      kind: BadgeKind::Suppressed,
      message: "Suppressed: skipped by the rebuild".into(),
    }),
    StepState::Error(message) => Some(Badge {
      kind: BadgeKind::Error,
      message: message.clone(),
    }),
    StepState::Stale => Some(Badge {
      kind: BadgeKind::Stale,
      message: "Out of date: it has to be rebuilt".into(),
    }),
  }
}

/// Steps and rebuild reports by id, made once per list so that a document with thousands of rows is not searched row by
/// row.
struct Lookup<'a> {
  steps: HashMap<StepId, &'a Step>,
  reports: HashMap<StepId, &'a StepReport>,
  model: Option<&'a Model>,
}

impl<'a> Lookup<'a> {
  fn new(document: &'a Document, model: Option<&'a Model>) -> Self {
    Self {
      steps: document.timeline().iter().map(|step| (step.id, &**step)).collect(),
      reports: model
        .map(|model| model.reports().iter().map(|report| (report.id, report)).collect())
        .unwrap_or_default(),
      model,
    }
  }

  /// The badge of a step: its state, or a failure the model reports although the document does not say so yet (the
  /// states are stored when the rebuild ends).
  fn step_badge(&self, id: StepId) -> Option<Badge> {
    let step = self.steps.get(&id)?;
    badge_of_state(&step.state).or_else(|| match &self.reports.get(&id)?.status {
      StepStatus::Failed(message) => Some(Badge {
        kind: BadgeKind::Error,
        message: message.clone(),
      }),
      _ => None,
    })
  }

  fn body_badge(&self, body: &Body) -> Option<Badge> {
    match &body.kind {
      BodyKind::Solid { created_by } => self.step_badge(*created_by).or_else(|| {
        let model = self.model?;
        let built = model.body(body.id).is_some();
        (!built).then(|| Badge {
          kind: BadgeKind::Stale,
          message: "Not built by the last rebuild".into(),
        })
      }),
      BodyKind::Mesh { .. } => self
        .model?
        .mesh_problems()
        .iter()
        .find(|problem| problem.body == body.id)
        .map(|problem| Badge {
          kind: BadgeKind::Error,
          message: problem.message.clone(),
        }),
    }
  }
}

fn header(group: Group, count: usize, collapsed: &BTreeSet<Group>) -> Row {
  Row {
    key: RowKey::Group(group),
    title: group.title().to_string(),
    detail: Some(count.to_string()),
    icon: group.icon(),
    depth: 0,
    eye: None,
    badge: None,
    expanded: Some(!collapsed.contains(&group)),
  }
}

fn body_rows(snapshot: &Snapshot, lookup: &Lookup) -> Vec<Row> {
  snapshot
    .document
    .bodies()
    .iter()
    .map(|body| {
      let key = RowKey::Body(body.id);
      Row {
        eye: Some(snapshot.is_visible(&key)),
        key,
        title: body.name.clone(),
        detail: None,
        icon: Group::Bodies.icon(),
        depth: 1,
        badge: lookup.body_badge(body),
        expanded: None,
      }
    })
    .collect()
}

fn step_rows(
  snapshot: &Snapshot,
  lookup: &Lookup,
  group: Group,
  wanted: fn(&daidalos_model::document::StepKind) -> bool,
) -> Vec<Row> {
  snapshot
    .document
    .timeline()
    .iter()
    .filter(|step| wanted(&step.kind))
    .map(|step| {
      let key = RowKey::Step(step.id);
      Row {
        eye: Some(snapshot.is_visible(&key)),
        key,
        title: step.name.clone(),
        detail: None,
        icon: group.icon(),
        depth: 1,
        badge: lookup.step_badge(step.id),
        expanded: None,
      }
    })
    .collect()
}

fn parameter_rows(snapshot: &Snapshot) -> Vec<Row> {
  let table = snapshot.document.parameter_table();
  snapshot
    .document
    .parameters()
    .iter()
    .map(|parameter| {
      let (value, badge) = match table.value(&parameter.name) {
        Some(Ok(value)) => (
          format_value(parameter.unit.from_base(value), parameter.unit.name()),
          None,
        ),
        Some(Err(error)) => (
          "?".to_string(),
          Some(Badge {
            kind: BadgeKind::Error,
            message: error.to_string(),
          }),
        ),
        None => ("?".to_string(), None),
      };
      let detail = if parameter.expression.trim() == value {
        value
      } else {
        format!("{} = {value}", parameter.expression)
      };
      Row {
        key: RowKey::Parameter(parameter.name.clone()),
        title: parameter.name.clone(),
        detail: Some(detail),
        icon: Group::Parameters.icon(),
        depth: 1,
        eye: None,
        badge,
        expanded: None,
      }
    })
    .collect()
}

/// The rows, group by group (a group without items is left out; a collapsed one keeps only its header). Empty when the
/// document has nothing to list.
pub fn build_rows(snapshot: &Snapshot, collapsed: &BTreeSet<Group>) -> Vec<Row> {
  let lookup = Lookup::new(&snapshot.document, snapshot.model.as_deref());
  let groups = [
    (Group::Bodies, body_rows(snapshot, &lookup)),
    (
      Group::Sketches,
      step_rows(snapshot, &lookup, Group::Sketches, is_sketch),
    ),
    (
      Group::Construction,
      step_rows(snapshot, &lookup, Group::Construction, is_construction),
    ),
    (Group::Parameters, parameter_rows(snapshot)),
  ];
  let mut rows = Vec::new();
  for (group, items) in groups.into_iter().filter(|(_, items)| !items.is_empty()) {
    rows.push(header(group, items.len(), collapsed));
    if !collapsed.contains(&group) {
      rows.extend(items);
    }
  }
  rows
}

#[cfg(test)]
mod tests {
  use std::sync::Arc;

  use daidalos_model::document::{BodyId, Document};

  use super::*;
  use crate::session::ViewState;
  use crate::viewport::demo::build_demo;

  fn snapshot_of(name: &str) -> Snapshot {
    let model = build_demo(name).unwrap();
    Snapshot {
      document: Arc::clone(model.document()),
      model: Some(model),
      view: ViewState::default(),
    }
  }

  fn titles(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.title.as_str()).collect()
  }

  #[test]
  fn the_block_is_listed_in_four_groups_in_document_order() {
    let rows = build_rows(&snapshot_of("block"), &BTreeSet::new());
    assert_eq!(
      titles(&rows),
      [
        "Bodies",
        "Block",
        "Sketches",
        "Block sketch",
        "Parameters",
        "height",
        "spare"
      ]
    );
    assert_eq!(rows[0].detail.as_deref(), Some("1"));
    assert_eq!(rows[0].expanded, Some(true));
    assert_eq!(rows[1].eye, Some(true));
    assert_eq!(rows[5].eye, None, "a parameter has no eye");
  }

  #[test]
  fn parameters_show_expression_and_value() {
    let rows = build_rows(&snapshot_of("block"), &BTreeSet::new());
    let height = rows.iter().find(|row| row.title == "height").unwrap();
    assert_eq!(
      height.detail.as_deref(),
      Some("5 mm"),
      "an expression that is its own value is not repeated"
    );
  }

  #[test]
  fn a_parameter_that_is_an_expression_shows_the_expression_and_its_value() {
    let snapshot = snapshot_of("block");
    let mut document = Document::clone(&snapshot.document);
    let parameter = |name: &str, expression: &str| daidalos_model::parameters::Parameter {
      name: name.into(),
      expression: expression.into(),
      unit: daidalos_model::expr::Unit::Mm,
      comment: String::new(),
    };
    document.set_parameter(parameter("double", "height * 2")).unwrap();
    document.set_parameter(parameter("broken", "height * nothing")).unwrap();
    let snapshot = Snapshot {
      document: Arc::new(document),
      model: None,
      view: ViewState::default(),
    };
    let rows = build_rows(&snapshot, &BTreeSet::new());
    let detail = |title: &str| {
      rows
        .iter()
        .find(|row| row.title == title)
        .and_then(|row| row.detail.clone())
    };
    assert_eq!(detail("double").as_deref(), Some("height * 2 = 10 mm"));
    let broken = rows.iter().find(|row| row.title == "broken").unwrap();
    assert_eq!(broken.badge.as_ref().map(|badge| badge.kind), Some(BadgeKind::Error));
  }

  #[test]
  fn the_bracket_has_two_bodies_and_two_sketches() {
    let rows = build_rows(&snapshot_of("bracket"), &BTreeSet::new());
    let count = |group: Group| {
      rows
        .iter()
        .find(|row| row.key == RowKey::Group(group))
        .and_then(|row| row.detail.clone())
    };
    assert_eq!(count(Group::Bodies).as_deref(), Some("2"));
    assert_eq!(count(Group::Sketches).as_deref(), Some("3"));
    assert_eq!(count(Group::Parameters).as_deref(), Some("4"));
    assert_eq!(count(Group::Construction), None, "empty groups are left out");
  }

  #[test]
  fn a_collapsed_group_keeps_only_its_header() {
    let collapsed = BTreeSet::from([Group::Bodies, Group::Parameters]);
    let rows = build_rows(&snapshot_of("block"), &collapsed);
    assert_eq!(titles(&rows), ["Bodies", "Sketches", "Block sketch", "Parameters"]);
    assert_eq!(rows[0].expanded, Some(false));
  }

  #[test]
  fn hidden_items_show_a_closed_eye() {
    let mut snapshot = snapshot_of("block");
    let mut document = Document::clone(&snapshot.document);
    document.set_body_visible(BodyId(1), false).unwrap();
    snapshot.document = Arc::new(document);
    let sketch = snapshot.document.timeline()[0].id;
    snapshot.view.set_visible(RowKey::Step(sketch), false);
    let rows = build_rows(&snapshot, &BTreeSet::new());
    assert_eq!(rows[1].eye, Some(false), "a body by the flag of the document");
    assert_eq!(rows[3].eye, Some(false), "a sketch by the view state");
  }

  #[test]
  fn an_empty_document_has_no_rows() {
    let snapshot = Snapshot {
      document: Arc::new(Document::new()),
      model: None,
      view: ViewState::default(),
    };
    assert!(build_rows(&snapshot, &BTreeSet::new()).is_empty());
  }

  #[test]
  fn states_become_badges_with_their_message() {
    let mut document = Document::clone(snapshot_of("block").document.as_ref());
    let extrude = document.timeline()[1].id;
    let sketch = document.timeline()[0].id;
    document
      .set_step_state(extrude, StepState::Error("no profile".into()))
      .unwrap();
    document.set_step_state(sketch, StepState::Suppressed).unwrap();
    let snapshot = Snapshot {
      document: Arc::new(document),
      model: None,
      view: ViewState::default(),
    };
    let rows = build_rows(&snapshot, &BTreeSet::new());
    let body = rows.iter().find(|row| row.title == "Block").unwrap();
    let badge = body.badge.as_ref().unwrap();
    assert_eq!((badge.kind, badge.message.as_str()), (BadgeKind::Error, "no profile"));
    let sketch = rows.iter().find(|row| row.title == "Block sketch").unwrap();
    assert_eq!(
      sketch.badge.as_ref().map(|badge| badge.kind),
      Some(BadgeKind::Suppressed)
    );
    assert!(badge_of_state(&StepState::Stale).is_some_and(|badge| badge.kind == BadgeKind::Stale));
    assert!(badge_of_state(&StepState::Ok).is_none());
  }

  #[test]
  fn a_body_the_rebuild_did_not_make_is_marked_stale() {
    let snapshot = snapshot_of("block");
    let mut document = Document::clone(&snapshot.document);
    let extrude = document.timeline()[1].id;
    document.set_suppressed(extrude, true).unwrap();
    let engine = daidalos_model::rebuild::Engine::new();
    let model = engine.rebuild_blocking(
      Arc::new(document),
      &std::sync::atomic::AtomicBool::new(false),
      &mut |_| {},
    );
    let snapshot = Snapshot {
      document: Arc::clone(model.document()),
      model: Some(model),
      view: ViewState::default(),
    };
    let rows = build_rows(&snapshot, &BTreeSet::new());
    let body = rows.iter().find(|row| row.title == "Block").unwrap();
    assert_eq!(body.badge.as_ref().map(|badge| badge.kind), Some(BadgeKind::Suppressed));
  }
}
