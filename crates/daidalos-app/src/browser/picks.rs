//! What a pick of rows means for the viewport (FR-24): a group of bodies stands for all its bodies, nested groups
//! included, so every tool takes them as if they were picked one by one (AC-24.5); selecting a group of sketches picks
//! its sketches. Pure.

use std::collections::{BTreeSet, HashMap};

use daidalos_model::document::{BodyId, Document, GroupId, GroupItem, GroupKind, StepId, StepKind};

use crate::session::RowKey;
use crate::viewport::selection::SelectionItem;

/// The viewport selection and the focus of the properties panel for the picked rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picked {
  pub items: Vec<SelectionItem>,
  /// The first picked row that is neither a body nor a group: the properties panel shows it.
  pub focus: Option<RowKey>,
}

fn is_sketch(document: &Document, id: StepId) -> bool {
  document
    .step(id)
    .is_some_and(|step| matches!(step.kind, StepKind::Sketch(_)))
}

/// The picked rows by kind.
#[derive(Default)]
struct Rows {
  bodies: Vec<BodyId>,
  groups: Vec<GroupId>,
  sketches: Vec<StepId>,
}

fn sort_rows(document: &Document, keys: &[RowKey]) -> Rows {
  let mut rows = Rows::default();
  for key in keys {
    match key {
      RowKey::Body(id) => rows.bodies.push(*id),
      RowKey::UserGroup(id) => rows.groups.push(*id),
      RowKey::Step(id) if is_sketch(document, *id) => rows.sketches.push(*id),
      _ => {}
    }
  }
  rows
}

/// The picked sketches followed by those of the picked groups, each once.
fn all_sketches(document: &Document, rows: &Rows) -> Vec<StepId> {
  let from_groups = rows
    .groups
    .iter()
    .flat_map(|id| document.group_items(*id).unwrap_or_default())
    .filter_map(|item| match item {
      GroupItem::Sketch(step) => Some(step),
      GroupItem::Body(_) => None,
    });
  let mut seen = BTreeSet::new();
  rows
    .sketches
    .iter()
    .copied()
    .chain(from_groups)
    .filter(|id| seen.insert(*id))
    .collect()
}

/// The selection for `keys`: the picked bodies, then the bodies of the picked groups (each once), then the picked
/// sketches and the sketches of the picked groups.
pub fn picked(document: &Document, keys: &[RowKey]) -> Picked {
  let rows = sort_rows(document, keys);
  let sketches = all_sketches(document, &rows);
  let items = document
    .expand_bodies(&rows.bodies, &rows.groups)
    .into_iter()
    .map(SelectionItem::Body)
    .chain(sketches.into_iter().map(|id| SelectionItem::Sketch { sketch: id.0 }))
    .collect();
  let focus = keys
    .iter()
    .find(|key| !matches!(key, RowKey::Body(_) | RowKey::UserGroup(_)))
    .cloned();
  Picked { items, focus }
}

/// The groups whose whole content (nested groups included) is in `selected`; an empty group is never one. Linear in
/// the size of the document.
pub fn fully_selected(document: &Document, selected: &BTreeSet<GroupItem>) -> BTreeSet<GroupId> {
  let mut children: HashMap<Option<GroupId>, Vec<GroupId>> = HashMap::new();
  for group in document.groups() {
    children.entry(group.parent).or_default().push(group.id);
  }
  let mut order = Vec::new();
  let mut stack: Vec<GroupId> = children.get(&None).cloned().unwrap_or_default();
  while let Some(id) = stack.pop() {
    order.push(id);
    stack.extend(children.get(&Some(id)).into_iter().flatten().copied());
  }
  let mut full: BTreeSet<GroupId> = BTreeSet::new();
  for id in order.into_iter().rev() {
    let members = document
      .group(id)
      .map(|group| group.members.as_slice())
      .unwrap_or_default();
    let subs = children.get(&Some(id)).map(Vec::as_slice).unwrap_or_default();
    let filled = !members.is_empty() || !subs.is_empty();
    if filled && members.iter().all(|item| selected.contains(item)) && subs.iter().all(|sub| full.contains(sub)) {
      full.insert(id);
    }
  }
  full
}

/// The kind of a group, for the New group button: sketches when sketches are picked, bodies otherwise.
pub fn kind_of_picks(document: &Document, keys: &[RowKey]) -> GroupKind {
  let sketch = keys.iter().any(|key| match key {
    RowKey::Step(id) => is_sketch(document, *id),
    RowKey::UserGroup(id) => document
      .group(*id)
      .is_some_and(|group| group.kind == GroupKind::Sketches),
    _ => false,
  });
  if sketch { GroupKind::Sketches } else { GroupKind::Bodies }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::demo::build_demo;

  fn bracket() -> Document {
    Document::clone(build_demo("bracket").unwrap().document())
  }

  fn body_ids(document: &Document) -> Vec<BodyId> {
    document.bodies().iter().map(|body| body.id).collect()
  }

  fn sketch_ids(document: &Document) -> Vec<StepId> {
    document
      .timeline()
      .iter()
      .filter(|step| matches!(step.kind, StepKind::Sketch(_)))
      .map(|step| step.id)
      .collect()
  }

  #[test]
  fn a_group_of_bodies_stands_for_all_its_bodies_nested_ones_included() {
    let mut document = bracket();
    let bodies = body_ids(&document);
    let outer = document.create_group("outer".into(), GroupKind::Bodies, None).unwrap();
    let inner = document
      .create_group("inner".into(), GroupKind::Bodies, Some(outer))
      .unwrap();
    document
      .move_item(GroupItem::Body(bodies[0]), Some(outer), None)
      .unwrap();
    document
      .move_item(GroupItem::Body(bodies[1]), Some(inner), None)
      .unwrap();
    let picked = picked(&document, &[RowKey::UserGroup(outer)]);
    assert_eq!(
      picked.items,
      [SelectionItem::Body(bodies[1]), SelectionItem::Body(bodies[0])],
      "nested groups come first, like the rows"
    );
    assert_eq!(picked.focus, None);
  }

  #[test]
  fn bodies_picked_by_hand_come_first_and_nothing_is_taken_twice() {
    let mut document = bracket();
    let bodies = body_ids(&document);
    let group = document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
    document
      .move_item(GroupItem::Body(bodies[0]), Some(group), None)
      .unwrap();
    document
      .move_item(GroupItem::Body(bodies[1]), Some(group), None)
      .unwrap();
    let picked = picked(&document, &[RowKey::UserGroup(group), RowKey::Body(bodies[1])]);
    assert_eq!(
      picked.items,
      [SelectionItem::Body(bodies[1]), SelectionItem::Body(bodies[0])]
    );
  }

  #[test]
  fn a_group_of_sketches_picks_its_sketches_and_no_body() {
    let mut document = bracket();
    let sketches = sketch_ids(&document);
    let group = document.create_group("s".into(), GroupKind::Sketches, None).unwrap();
    document
      .move_item(GroupItem::Sketch(sketches[0]), Some(group), None)
      .unwrap();
    let picked = picked(&document, &[RowKey::UserGroup(group), RowKey::Step(sketches[0])]);
    assert_eq!(picked.items, [SelectionItem::Sketch { sketch: sketches[0].0 }]);
    assert_eq!(
      picked.focus,
      Some(RowKey::Step(sketches[0])),
      "a sketch row is a focus; a group is not"
    );
  }

  #[test]
  fn an_empty_group_picks_nothing() {
    let mut document = bracket();
    let group = document.create_group("e".into(), GroupKind::Bodies, None).unwrap();
    let picked = picked(&document, &[RowKey::UserGroup(group)]);
    assert!(picked.items.is_empty() && picked.focus.is_none());
  }

  #[test]
  fn a_group_is_fully_selected_when_all_of_it_is() {
    let mut document = bracket();
    let bodies = body_ids(&document);
    let outer = document.create_group("outer".into(), GroupKind::Bodies, None).unwrap();
    let inner = document
      .create_group("inner".into(), GroupKind::Bodies, Some(outer))
      .unwrap();
    let empty = document.create_group("empty".into(), GroupKind::Bodies, None).unwrap();
    document
      .move_item(GroupItem::Body(bodies[0]), Some(outer), None)
      .unwrap();
    document
      .move_item(GroupItem::Body(bodies[1]), Some(inner), None)
      .unwrap();
    let both: BTreeSet<GroupItem> = bodies.iter().map(|id| GroupItem::Body(*id)).collect();
    assert_eq!(fully_selected(&document, &both), BTreeSet::from([outer, inner]));
    let one = BTreeSet::from([GroupItem::Body(bodies[0])]);
    assert!(
      fully_selected(&document, &one).is_empty(),
      "the inner group is not, so the outer is not either"
    );
    assert!(!fully_selected(&document, &both).contains(&empty));
  }

  #[test]
  fn the_new_group_button_picks_the_kind_from_the_picks() {
    let mut document = bracket();
    let sketch = sketch_ids(&document)[0];
    assert_eq!(kind_of_picks(&document, &[]), GroupKind::Bodies);
    assert_eq!(
      kind_of_picks(&document, &[RowKey::Body(body_ids(&document)[0])]),
      GroupKind::Bodies
    );
    assert_eq!(kind_of_picks(&document, &[RowKey::Step(sketch)]), GroupKind::Sketches);
    let group = document.create_group("s".into(), GroupKind::Sketches, None).unwrap();
    assert_eq!(
      kind_of_picks(&document, &[RowKey::UserGroup(group)]),
      GroupKind::Sketches
    );
  }
}
