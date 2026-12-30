//! The rows of the browser, built from a snapshot of the session: no GTK, so grouping, ordering and badges are tested
//! without a display.

use std::collections::{BTreeSet, HashMap};

use daidalos_model::document::{
  Body, BodyId, BodyKind, Document, GroupEntry, GroupId, GroupItem, GroupKind, Step, StepId, StepState,
};
use daidalos_model::rebuild::{Model, StepReport, StepStatus};

use super::tree::{self, Listed};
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
  /// Indentation level: 0 for a section header, 1 for its items, one more per level of the groups of the owner.
  pub depth: u8,
  /// `Some(visible)` for rows with an eye.
  pub eye: Option<bool>,
  pub badge: Option<Badge>,
  /// `Some(expanded)` for section headers and groups of the owner.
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
  bodies: HashMap<BodyId, &'a Body>,
  groups: HashMap<GroupId, &'a daidalos_model::document::Group>,
  reports: HashMap<StepId, &'a StepReport>,
  model: Option<&'a Model>,
}

impl<'a> Lookup<'a> {
  fn new(document: &'a Document, model: Option<&'a Model>) -> Self {
    Self {
      steps: document.timeline().iter().map(|step| (step.id, &**step)).collect(),
      bodies: document.bodies().iter().map(|body| (body.id, body)).collect(),
      groups: document.groups().iter().map(|group| (group.id, group)).collect(),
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

/// What is collapsed: sections and groups of the owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collapsed {
  pub sections: BTreeSet<Group>,
  pub groups: BTreeSet<GroupId>,
}

fn body_row(lookup: &Lookup, body: &Body, depth: u8) -> Row {
  let key = RowKey::Body(body.id);
  Row {
    eye: Some(body.visible),
    key,
    title: body.name.clone(),
    detail: None,
    icon: Group::Bodies.icon(),
    depth,
    badge: lookup.body_badge(body),
    expanded: None,
  }
}

fn step_row(snapshot: &Snapshot, lookup: &Lookup, step: &Step, group: Group, depth: u8) -> Row {
  let key = RowKey::Step(step.id);
  Row {
    eye: Some(snapshot.is_visible(&key)),
    key,
    title: step.name.clone(),
    detail: None,
    icon: group.icon(),
    depth,
    badge: lookup.step_badge(step.id),
    expanded: None,
  }
}

fn group_row(lookup: &Lookup, listed: &Listed, id: GroupId, collapsed: &Collapsed) -> Option<Row> {
  let group = lookup.groups.get(&id)?;
  let totals = listed.totals.unwrap_or_default();
  Some(Row {
    key: RowKey::UserGroup(id),
    title: group.name.clone(),
    detail: Some(totals.items.to_string()),
    icon: "folder-symbolic",
    depth: listed.depth,
    eye: Some(totals.shown),
    badge: None,
    expanded: Some(!collapsed.groups.contains(&id)),
  })
}

fn item_visible(snapshot: &Snapshot, lookup: &Lookup, item: GroupItem) -> bool {
  match item {
    GroupItem::Body(id) => lookup.bodies.get(&id).is_none_or(|body| body.visible),
    GroupItem::Sketch(id) => snapshot.view.is_visible(&RowKey::Step(id)),
  }
}

/// The rows of the Bodies or Sketches section: the tree of groups and items (FR-24) with the number of items in it.
fn tree_rows(snapshot: &Snapshot, lookup: &Lookup, kind: GroupKind, collapsed: &Collapsed) -> Vec<Row> {
  let shown = |item| item_visible(snapshot, lookup, item);
  let listed = tree::list(&snapshot.document, kind, &collapsed.groups, &shown);
  let section = match kind {
    GroupKind::Bodies => Group::Bodies,
    GroupKind::Sketches => Group::Sketches,
  };
  listed
    .iter()
    .filter_map(|row| match row.entry {
      GroupEntry::Group(id) => group_row(lookup, row, id, collapsed),
      GroupEntry::Item(GroupItem::Body(id)) => Some(body_row(lookup, lookup.bodies.get(&id)?, row.depth)),
      GroupEntry::Item(GroupItem::Sketch(id)) => {
        Some(step_row(snapshot, lookup, lookup.steps.get(&id)?, section, row.depth))
      }
    })
    .collect()
}

fn construction_rows(snapshot: &Snapshot, lookup: &Lookup) -> Vec<Row> {
  snapshot
    .document
    .timeline()
    .iter()
    .filter(|step| is_construction(&step.kind))
    .map(|step| step_row(snapshot, lookup, step, Group::Construction, 1))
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

/// The number of every section's items: the sum over the whole tree, so collapsing a group does not change it.
fn item_count(snapshot: &Snapshot, kind: GroupKind) -> usize {
  match kind {
    GroupKind::Bodies => snapshot.document.bodies().len(),
    GroupKind::Sketches => snapshot
      .document
      .timeline()
      .iter()
      .filter(|step| is_sketch(&step.kind))
      .count(),
  }
}

/// The rows, section by section (a section without items or groups is left out; a collapsed one keeps only its
/// header). Empty when the document has nothing to list.
pub fn build_rows(snapshot: &Snapshot, collapsed: &Collapsed) -> Vec<Row> {
  let lookup = Lookup::new(&snapshot.document, snapshot.model.as_deref());
  let bodies = tree_rows(snapshot, &lookup, GroupKind::Bodies, collapsed);
  let sketches = tree_rows(snapshot, &lookup, GroupKind::Sketches, collapsed);
  let counts = [
    item_count(snapshot, GroupKind::Bodies),
    item_count(snapshot, GroupKind::Sketches),
  ];
  let groups = [
    (Group::Bodies, bodies, counts[0]),
    (Group::Sketches, sketches, counts[1]),
  ];
  let others = [
    (Group::Construction, construction_rows(snapshot, &lookup)),
    (Group::Parameters, parameter_rows(snapshot)),
  ];
  let mut rows = Vec::new();
  let sections = groups.into_iter().chain(others.into_iter().map(|(group, items)| {
    let count = items.len();
    (group, items, count)
  }));
  for (group, items, count) in sections.filter(|(_, items, _)| !items.is_empty()) {
    rows.push(header(group, count, &collapsed.sections));
    if !collapsed.sections.contains(&group) {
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
    let rows = build_rows(&snapshot_of("block"), &Collapsed::default());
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
    let rows = build_rows(&snapshot_of("block"), &Collapsed::default());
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
    let rows = build_rows(&snapshot, &Collapsed::default());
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
    let rows = build_rows(&snapshot_of("bracket"), &Collapsed::default());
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
    let collapsed = Collapsed {
      sections: BTreeSet::from([Group::Bodies, Group::Parameters]),
      groups: BTreeSet::new(),
    };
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
    let rows = build_rows(&snapshot, &Collapsed::default());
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
    assert!(build_rows(&snapshot, &Collapsed::default()).is_empty());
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
    let rows = build_rows(&snapshot, &Collapsed::default());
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
    let rows = build_rows(&snapshot, &Collapsed::default());
    let body = rows.iter().find(|row| row.title == "Block").unwrap();
    assert_eq!(body.badge.as_ref().map(|badge| badge.kind), Some(BadgeKind::Suppressed));
  }

  fn snapshot_with(document: Document) -> Snapshot {
    Snapshot {
      document: Arc::new(document),
      model: None,
      view: ViewState::default(),
    }
  }

  fn two_groups() -> (
    Document,
    daidalos_model::document::GroupId,
    daidalos_model::document::GroupId,
  ) {
    let mut document = Document::clone(&snapshot_of("bracket").document);
    let outer = document.create_group("Frame".into(), GroupKind::Bodies, None).unwrap();
    let inner = document
      .create_group("Arm".into(), GroupKind::Bodies, Some(outer))
      .unwrap();
    let ids: Vec<BodyId> = document.bodies().iter().map(|body| body.id).collect();
    document.move_item(GroupItem::Body(ids[0]), Some(outer), None).unwrap();
    document.move_item(GroupItem::Body(ids[1]), Some(inner), None).unwrap();
    (document, outer, inner)
  }

  #[test]
  fn groups_are_rows_with_their_depth_count_and_eye_inside_the_bodies_section() {
    let (document, outer, inner) = two_groups();
    let rows = build_rows(&snapshot_with(document), &Collapsed::default());
    let shape: Vec<(&str, u8)> = rows.iter().take(4).map(|row| (row.title.as_str(), row.depth)).collect();
    assert_eq!(rows[0].key, RowKey::Group(Group::Bodies));
    assert_eq!(
      rows[0].detail.as_deref(),
      Some("2"),
      "the section counts bodies, not groups"
    );
    assert_eq!(shape[1], ("Frame", 1));
    assert_eq!(shape[2], ("Arm", 2));
    assert_eq!(shape[3].1, 3, "the body inside the inner group");
    assert_eq!(rows[1].key, RowKey::UserGroup(outer));
    assert_eq!(rows[1].detail.as_deref(), Some("2"), "nested items count");
    assert_eq!(rows[2].key, RowKey::UserGroup(inner));
    assert_eq!(rows[1].expanded, Some(true));
    assert_eq!(rows[1].eye, Some(true));
  }

  #[test]
  fn a_collapsed_group_keeps_only_its_row_and_a_hidden_content_closes_its_eye() {
    let (mut document, outer, _) = two_groups();
    let collapsed = Collapsed {
      sections: BTreeSet::new(),
      groups: BTreeSet::from([outer]),
    };
    let rows = build_rows(&snapshot_with(document.clone()), &collapsed);
    assert_eq!(rows[1].expanded, Some(false));
    assert!(
      rows
        .iter()
        .all(|row| row.depth <= 1 || !matches!(row.key, RowKey::Body(_)))
    );
    assert_eq!(rows[0].detail.as_deref(), Some("2"));
    for id in document.bodies().iter().map(|body| body.id).collect::<Vec<_>>() {
      document.set_body_visible(id, false).unwrap();
    }
    let rows = build_rows(&snapshot_with(document), &collapsed);
    assert_eq!(rows[1].eye, Some(false));
  }

  #[test]
  fn an_empty_group_still_gets_its_section_and_a_group_of_sketches_sits_in_the_sketches() {
    let mut document = Document::new();
    document.create_group("Later".into(), GroupKind::Bodies, None).unwrap();
    let rows = build_rows(&snapshot_with(document), &Collapsed::default());
    assert_eq!(titles(&rows), ["Bodies", "Later"]);
    assert_eq!(rows[0].detail.as_deref(), Some("0"));
    assert_eq!(rows[1].detail.as_deref(), Some("0"));
    let mut document = Document::clone(&snapshot_of("block").document);
    let sketch = document.timeline()[0].id;
    let group = document
      .create_group("Drawings".into(), GroupKind::Sketches, None)
      .unwrap();
    document
      .move_item(GroupItem::Sketch(sketch), Some(group), None)
      .unwrap();
    let rows = build_rows(&snapshot_with(document), &Collapsed::default());
    assert_eq!(
      titles(&rows)[..5],
      ["Bodies", "Block", "Sketches", "Drawings", "Block sketch"]
    );
    assert_eq!(rows[4].depth, 2);
  }
}
