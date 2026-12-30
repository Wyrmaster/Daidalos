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

/// Tells whether the list has a row for a key.
type RowExists<'a> = dyn Fn(&RowKey) -> bool + 'a;

/// The row that stands for an item.
fn row_of(item: GroupItem) -> RowKey {
  match item {
    GroupItem::Body(id) => RowKey::Body(id),
    GroupItem::Sketch(id) => RowKey::Step(id),
  }
}

/// The rows of the groups that were picked and are not any more, when the owner deselected the group row itself (Ctrl+click
/// on it). The list selection alone cannot tell that from a plain click on a row inside the group, so only a clear case
/// counts: the group has at least two rows in the list and all of them are still selected. Anything else (one row, no
/// rows because the group is collapsed, some rows gone) is read as a plain click and keeps what was clicked; an empty
/// selection after a click is worse than members left selected after a Ctrl+click on a group. Rows of a group that is
/// still picked (a nested one) stay.
fn items_of_gone_groups(
  document: &Document,
  (prev, now): (&[RowKey], &[RowKey]),
  row_exists: &RowExists<'_>,
) -> BTreeSet<RowKey> {
  let mut gone = BTreeSet::new();
  for key in prev {
    let RowKey::UserGroup(id) = key else {
      continue;
    };
    if now.contains(key) {
      continue;
    }
    let rows: Vec<RowKey> = document
      .group_items(*id)
      .unwrap_or_default()
      .into_iter()
      .map(row_of)
      .collect();
    let shown: Vec<&RowKey> = rows.iter().filter(|row| row_exists(row)).collect();
    if shown.len() >= 2 && shown.iter().all(|row| now.contains(row)) {
      gone.extend(rows);
    }
  }
  for key in now {
    if let RowKey::UserGroup(id) = key {
      for item in document.group_items(*id).unwrap_or_default() {
        gone.remove(&row_of(item));
      }
    }
  }
  gone
}

/// What a group row in the new list selection brings along. A group picked now expands fully. A group that was picked
/// before as well (the list keeps its row selected while the owner changes other rows) brings only the items whose row
/// is still selected or has no row (a collapsed group); when none of its rows is left selected it expands fully, so a
/// Ctrl+click on the LAST remaining row of a picked group brings the whole group back (the list cannot tell it from a plain
/// click on the group row).
fn group_keys(
  document: &Document,
  group: GroupId,
  was_picked: bool,
  (now, row_exists): (&[RowKey], &RowExists<'_>),
) -> Vec<RowKey> {
  let items = document.group_items(group).unwrap_or_default();
  let rows: Vec<RowKey> = items.into_iter().map(row_of).collect();
  let kept = |row: &&RowKey| !row_exists(row) || now.contains(row);
  let any_left = rows.iter().any(|row| row_exists(row) && now.contains(row));
  if !was_picked || !any_left {
    return vec![RowKey::UserGroup(group)];
  }
  rows.iter().filter(kept).cloned().collect()
}

/// The selection for the new list selection `now` given the one before it, `prev` (FR-24). Selecting a group row also
/// selects the rows inside it, so a plain `picked` would bring back a body the owner just deselected with Ctrl+click and
/// could not deselect the group. Here a group that was picked and still is brings only the rows still picked; a group
/// that was picked and is gone takes its items out of the picks; `row_exists` tells whether the list has a row (a
/// collapsed group has none for what is inside).
pub fn picked_with_history(
  document: &Document,
  (prev, now): (&[RowKey], &[RowKey]),
  row_exists: &RowExists<'_>,
) -> Picked {
  let gone = items_of_gone_groups(document, (prev, now), row_exists);
  let keys: Vec<RowKey> = now
    .iter()
    .flat_map(|key| match key {
      RowKey::UserGroup(id) => group_keys(document, *id, prev.contains(key), (now, row_exists)),
      other => vec![other.clone()],
    })
    .filter(|key| !gone.contains(key))
    .collect();
  picked(document, &keys)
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

  /// A group of both bodies and a third body outside it.
  fn group_and_outsider() -> (Document, GroupId, [BodyId; 3]) {
    let mut document = bracket();
    let extra = document
      .add_body(
        None,
        daidalos_model::document::BodyKind::Solid {
          created_by: document.timeline()[1].id,
        },
      )
      .unwrap();
    let bodies = [document.bodies()[0].id, document.bodies()[1].id, extra];
    let group = document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
    for id in &bodies[..2] {
      document.move_item(GroupItem::Body(*id), Some(group), None).unwrap();
    }
    (document, group, bodies)
  }

  fn keys_of(group: GroupId, bodies: &[BodyId]) -> Vec<RowKey> {
    std::iter::once(RowKey::UserGroup(group))
      .chain(bodies.iter().map(|id| RowKey::Body(*id)))
      .collect()
  }

  fn bodies_of(picked: &Picked) -> Vec<BodyId> {
    picked
      .items
      .iter()
      .filter_map(|item| match item {
        SelectionItem::Body(id) => Some(*id),
        _ => None,
      })
      .collect()
  }

  #[test]
  fn clicking_a_group_row_picks_all_its_bodies() {
    let (document, group, bodies) = group_and_outsider();
    let now = [RowKey::UserGroup(group)];
    let picked = picked_with_history(&document, (&[], &now), &|_| true);
    assert_eq!(bodies_of(&picked), [bodies[0], bodies[1]]);
  }

  #[test]
  fn deselecting_one_body_of_a_selected_group_keeps_it_out() {
    let (document, group, bodies) = group_and_outsider();
    let prev = keys_of(group, &bodies[..2]);
    let now = keys_of(group, &bodies[1..2]);
    let picked = picked_with_history(&document, (&prev, &now), &|_| true);
    assert_eq!(
      bodies_of(&picked),
      [bodies[1]],
      "the deselected body does not come back"
    );
  }

  #[test]
  fn deselecting_the_group_row_deselects_what_it_brought() {
    let (document, group, bodies) = group_and_outsider();
    let prev = keys_of(group, &bodies[..2]);
    let now: Vec<RowKey> = bodies[..2].iter().map(|id| RowKey::Body(*id)).collect();
    let picked = picked_with_history(&document, (&prev, &now), &|_| true);
    assert!(picked.items.is_empty(), "{:?}", picked.items);
  }

  #[test]
  fn a_collapsed_group_brings_all_its_bodies_as_it_has_no_rows_to_deselect() {
    let (document, group, bodies) = group_and_outsider();
    let prev = vec![RowKey::UserGroup(group)];
    let now = vec![RowKey::UserGroup(group), RowKey::Body(bodies[2])];
    let no_member_rows = |key: &RowKey| !matches!(key, RowKey::Body(id) if *id != bodies[2]);
    let picked = picked_with_history(&document, (&prev, &now), &no_member_rows);
    assert_eq!(bodies_of(&picked), [bodies[2], bodies[0], bodies[1]]);
  }

  #[test]
  fn a_ctrl_click_on_a_body_outside_adds_it_and_keeps_the_group() {
    let (document, group, bodies) = group_and_outsider();
    let prev = keys_of(group, &bodies[..2]);
    let now = keys_of(group, &bodies);
    let picked = picked_with_history(&document, (&prev, &now), &|_| true);
    let mut found = bodies_of(&picked);
    found.sort();
    assert_eq!(found, bodies);
  }

  #[test]
  fn a_plain_click_on_a_member_row_of_a_picked_group_picks_that_row() {
    let (document, group, bodies) = group_and_outsider();
    let prev = keys_of(group, &bodies[..2]);
    let now = vec![RowKey::Body(bodies[0])];
    let picked = picked_with_history(&document, (&prev, &now), &|_| true);
    assert_eq!(bodies_of(&picked), [bodies[0]]);
    let then = vec![RowKey::Body(bodies[1])];
    let picked = picked_with_history(&document, (&now, &then), &|_| true);
    assert_eq!(bodies_of(&picked), [bodies[1]], "and then the next one");
  }

  #[test]
  fn a_plain_click_on_the_only_member_of_a_group_picks_it() {
    let mut document = bracket();
    let body = document.bodies()[0].id;
    let group = document.create_group("one".into(), GroupKind::Bodies, None).unwrap();
    document.move_item(GroupItem::Body(body), Some(group), None).unwrap();
    let prev = vec![RowKey::UserGroup(group), RowKey::Body(body)];
    let now = vec![RowKey::Body(body)];
    let picked = picked_with_history(&document, (&prev, &now), &|_| true);
    assert_eq!(bodies_of(&picked), [body], "not an empty selection");
  }

  #[test]
  fn a_plain_click_on_a_row_beside_a_collapsed_sub_group_keeps_it() {
    let mut document = bracket();
    let [a, m] = [document.bodies()[0].id, document.bodies()[1].id];
    let outer = document.create_group("O".into(), GroupKind::Bodies, None).unwrap();
    let inner = document
      .create_group("I".into(), GroupKind::Bodies, Some(outer))
      .unwrap();
    document.move_item(GroupItem::Body(a), Some(outer), None).unwrap();
    document.move_item(GroupItem::Body(m), Some(inner), None).unwrap();
    let hidden = |key: &RowKey| *key != RowKey::Body(m);
    let prev = vec![RowKey::UserGroup(outer), RowKey::Body(a)];
    let now = vec![RowKey::Body(a)];
    let picked = picked_with_history(&document, (&prev, &now), &hidden);
    assert_eq!(
      bodies_of(&picked),
      [a],
      "the row clicked stays, whatever the collapsed rows are"
    );
  }

  #[test]
  fn deselecting_an_outer_group_leaves_a_still_picked_inner_group_alone() {
    let mut document = bracket();
    let [a, m, n] = {
      let step = document.timeline()[1].id;
      let extra = document
        .add_body(None, daidalos_model::document::BodyKind::Solid { created_by: step })
        .unwrap();
      [document.bodies()[0].id, document.bodies()[1].id, extra]
    };
    let outer = document.create_group("O".into(), GroupKind::Bodies, None).unwrap();
    let inner = document
      .create_group("I".into(), GroupKind::Bodies, Some(outer))
      .unwrap();
    document.move_item(GroupItem::Body(a), Some(outer), None).unwrap();
    document.move_item(GroupItem::Body(m), Some(inner), None).unwrap();
    document.move_item(GroupItem::Body(n), Some(inner), None).unwrap();
    let prev = vec![
      RowKey::UserGroup(outer),
      RowKey::UserGroup(inner),
      RowKey::Body(a),
      RowKey::Body(m),
      RowKey::Body(n),
    ];
    let now = vec![
      RowKey::UserGroup(inner),
      RowKey::Body(a),
      RowKey::Body(m),
      RowKey::Body(n),
    ];
    let picked = picked_with_history(&document, (&prev, &now), &|_| true);
    let mut found = bodies_of(&picked);
    found.sort();
    assert_eq!(
      found,
      [m, n],
      "the outer group's own body goes, the inner group stays picked"
    );
  }

  #[test]
  fn a_shift_click_from_the_group_to_an_outsider_adds_the_range() {
    let (document, group, bodies) = group_and_outsider();
    let prev = keys_of(group, &bodies[..2]);
    let now = keys_of(group, &bodies);
    let picked = picked_with_history(&document, (&prev, &now), &|_| true);
    let mut found = bodies_of(&picked);
    found.sort();
    assert_eq!(found, bodies);
  }

  #[test]
  fn a_plain_click_on_the_selected_group_row_again_picks_all_of_it() {
    let (document, group, bodies) = group_and_outsider();
    let prev = keys_of(group, &bodies[..2]);
    let now = vec![RowKey::UserGroup(group)];
    let picked = picked_with_history(&document, (&prev, &now), &|_| true);
    assert_eq!(bodies_of(&picked), [bodies[0], bodies[1]]);
    let other = vec![RowKey::Body(bodies[2])];
    let picked = picked_with_history(&document, (&prev, &other), &|_| true);
    assert_eq!(bodies_of(&picked), [bodies[2]], "another row replaces the group");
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
