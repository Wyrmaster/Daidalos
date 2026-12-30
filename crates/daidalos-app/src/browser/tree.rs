//! The tree of the user's groups inside the Sketches and Bodies sections (FR-24): which entries are listed, at which
//! depth, with how many items inside and whether anything inside is shown. Pure and linear in the size of the
//! document, so a deep or wide tree does not slow the browser down.

use std::collections::{BTreeSet, HashMap};

use daidalos_model::document::{Document, Group, GroupEntry, GroupId, GroupItem, GroupKind};

/// What a group holds in total, nested groups included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
  /// The items (sketches or bodies) inside.
  pub items: usize,
  /// Whether any of them is shown (an empty group counts as shown).
  pub shown: bool,
}

/// One listed entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
  pub entry: GroupEntry,
  /// 1 for the top of the section, one more per level below.
  pub depth: u8,
  /// Set for a group.
  pub totals: Option<Totals>,
}

/// The entries of the section of `kind` in browser order: sub-groups first, then items, at every level. A group in
/// `collapsed` is listed without what is inside it. `shown` tells whether an item is shown.
pub fn list(
  document: &Document,
  kind: GroupKind,
  collapsed: &BTreeSet<GroupId>,
  shown: &dyn Fn(GroupItem) -> bool,
) -> Vec<Listed> {
  let by_id: ById = document.groups().iter().map(|group| (group.id, group)).collect();
  let children = children_by_parent(document, kind);
  let totals = totals_of(&by_id, &children, shown);
  let mut listed = Vec::new();
  let mut stack: Vec<(GroupEntry, u8)> = entries_below((document, &by_id), &children, None, kind)
    .into_iter()
    .rev()
    .map(|entry| (entry, 1))
    .collect();
  while let Some((entry, depth)) = stack.pop() {
    let group = match entry {
      GroupEntry::Group(id) => Some(id),
      GroupEntry::Item(_) => None,
    };
    listed.push(Listed {
      entry,
      depth,
      totals: group.and_then(|id| totals.get(&id).copied()),
    });
    if let Some(id) = group.filter(|id| !collapsed.contains(id)) {
      let below = entries_below((document, &by_id), &children, Some(id), kind);
      stack.extend(below.into_iter().rev().map(|entry| (entry, depth.saturating_add(1))));
    }
  }
  listed
}

type Children = HashMap<Option<GroupId>, Vec<GroupId>>;
type ById<'a> = HashMap<GroupId, &'a Group>;

fn children_by_parent(document: &Document, kind: GroupKind) -> Children {
  let mut children = Children::new();
  for group in document.groups().iter().filter(|group| group.kind == kind) {
    children.entry(group.parent).or_default().push(group.id);
  }
  children
}

/// Like `Document::group_children`, from the map made once.
fn entries_below(
  (document, by_id): (&Document, &ById),
  children: &Children,
  parent: Option<GroupId>,
  kind: GroupKind,
) -> Vec<GroupEntry> {
  let mut entries: Vec<GroupEntry> = children
    .get(&parent)
    .map(|ids| ids.iter().map(|id| GroupEntry::Group(*id)).collect())
    .unwrap_or_default();
  match parent {
    Some(id) => {
      let members = by_id.get(&id).map(|group| group.members.as_slice()).unwrap_or_default();
      entries.extend(members.iter().map(|item| GroupEntry::Item(*item)));
    }
    None => entries.extend(document.ungrouped(kind).into_iter().map(GroupEntry::Item)),
  }
  entries
}

/// Totals of every group of the kind: the groups in pre-order, then added up from the end into their parents.
fn totals_of(by_id: &ById, children: &Children, shown: &dyn Fn(GroupItem) -> bool) -> HashMap<GroupId, Totals> {
  let mut order = Vec::new();
  let mut stack: Vec<GroupId> = children.get(&None).cloned().unwrap_or_default();
  while let Some(id) = stack.pop() {
    order.push(id);
    stack.extend(children.get(&Some(id)).into_iter().flatten().copied());
  }
  let mut own: HashMap<GroupId, (usize, bool)> = HashMap::new();
  for id in order.iter().rev() {
    let members = by_id.get(id).map(|group| group.members.as_slice()).unwrap_or_default();
    let (items, any) = own.get(id).copied().unwrap_or((0, false));
    let items = items + members.len();
    let any = any || members.iter().any(|item| shown(*item));
    own.insert(*id, (items, any));
    if let Some(parent) = by_id.get(id).and_then(|group| group.parent) {
      let up = own.entry(parent).or_insert((0, false));
      up.0 += items;
      up.1 |= any;
    }
  }
  own
    .into_iter()
    .map(|(id, (items, any))| {
      (
        id,
        Totals {
          items,
          shown: items == 0 || any,
        },
      )
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::demo::build_demo;

  fn bracket() -> Document {
    Document::clone(build_demo("bracket").unwrap().document())
  }

  fn all_shown(_: GroupItem) -> bool {
    true
  }

  fn bodies(document: &Document) -> Vec<GroupItem> {
    document.bodies().iter().map(|body| GroupItem::Body(body.id)).collect()
  }

  #[test]
  fn without_groups_the_section_lists_its_items_at_depth_one() {
    let document = bracket();
    let listed = list(&document, GroupKind::Bodies, &BTreeSet::new(), &all_shown);
    let items: Vec<GroupEntry> = bodies(&document).into_iter().map(GroupEntry::Item).collect();
    assert_eq!(listed.iter().map(|row| row.entry).collect::<Vec<_>>(), items);
    assert!(listed.iter().all(|row| row.depth == 1 && row.totals.is_none()));
  }

  #[test]
  fn groups_nest_to_any_depth_with_sub_groups_before_items() {
    let mut document = bracket();
    let [first, second] = [bodies(&document)[0], bodies(&document)[1]];
    let outer = document.create_group("outer".into(), GroupKind::Bodies, None).unwrap();
    let inner = document
      .create_group("inner".into(), GroupKind::Bodies, Some(outer))
      .unwrap();
    document.move_item(first, Some(outer), None).unwrap();
    document.move_item(second, Some(inner), None).unwrap();
    let listed = list(&document, GroupKind::Bodies, &BTreeSet::new(), &all_shown);
    let shape: Vec<(GroupEntry, u8)> = listed.iter().map(|row| (row.entry, row.depth)).collect();
    assert_eq!(
      shape,
      [
        (GroupEntry::Group(outer), 1),
        (GroupEntry::Group(inner), 2),
        (GroupEntry::Item(second), 3),
        (GroupEntry::Item(first), 2),
      ]
    );
    assert_eq!(listed[0].totals.map(|totals| totals.items), Some(2));
    assert_eq!(listed[1].totals.map(|totals| totals.items), Some(1));
  }

  #[test]
  fn a_collapsed_group_hides_everything_below_it() {
    let mut document = bracket();
    let first = bodies(&document)[0];
    let outer = document.create_group("outer".into(), GroupKind::Bodies, None).unwrap();
    let inner = document
      .create_group("inner".into(), GroupKind::Bodies, Some(outer))
      .unwrap();
    document.move_item(first, Some(inner), None).unwrap();
    let collapsed = BTreeSet::from([outer]);
    let listed = list(&document, GroupKind::Bodies, &collapsed, &all_shown);
    let entries: Vec<GroupEntry> = listed.iter().map(|row| row.entry).collect();
    assert_eq!(entries[0], GroupEntry::Group(outer));
    assert!(!entries.contains(&GroupEntry::Group(inner)) && !entries.contains(&GroupEntry::Item(first)));
    assert_eq!(
      listed[0].totals.map(|totals| totals.items),
      Some(1),
      "the count still includes what is hidden"
    );
  }

  #[test]
  fn a_group_shows_when_anything_inside_shows() {
    let mut document = bracket();
    let [first, second] = [bodies(&document)[0], bodies(&document)[1]];
    let group = document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
    document.move_item(first, Some(group), None).unwrap();
    document.move_item(second, Some(group), None).unwrap();
    let only_second = |item: GroupItem| item == second;
    let listed = list(&document, GroupKind::Bodies, &BTreeSet::new(), &only_second);
    assert_eq!(listed[0].totals.map(|totals| totals.shown), Some(true));
    let none = |_: GroupItem| false;
    let listed = list(&document, GroupKind::Bodies, &BTreeSet::new(), &none);
    assert_eq!(listed[0].totals.map(|totals| totals.shown), Some(false));
  }

  #[test]
  fn an_empty_group_counts_as_shown_and_sketch_groups_are_kept_apart() {
    let mut document = bracket();
    let sketches = document.create_group("s".into(), GroupKind::Sketches, None).unwrap();
    let listed = list(&document, GroupKind::Bodies, &BTreeSet::new(), &|_| false);
    assert!(listed.iter().all(|row| row.entry != GroupEntry::Group(sketches)));
    let listed = list(&document, GroupKind::Sketches, &BTreeSet::new(), &|_| false);
    assert_eq!(listed[0].entry, GroupEntry::Group(sketches));
    assert_eq!(listed[0].totals, Some(Totals { items: 0, shown: true }));
  }

  /// A document with `bodies` more bodies (made in bulk, the builder validates once) and a chain of `groups` nested
  /// groups.
  fn big_document(bodies: usize, groups: usize) -> Document {
    let base = bracket();
    let step = base.timeline()[1].id;
    let mut builder = base.into_builder();
    for _ in 0..bodies {
      builder
        .body(None, daidalos_model::document::BodyKind::Solid { created_by: step })
        .unwrap();
    }
    let mut document = builder.build().unwrap();
    let mut parent = None;
    for depth in 0..groups {
      parent = Some(
        document
          .create_group(format!("g{depth}"), GroupKind::Bodies, parent)
          .unwrap(),
      );
    }
    document
  }

  #[test]
  fn two_thousand_nested_groups_and_a_thousand_bodies_are_listed_quickly() {
    let document = big_document(1000, 2000);
    let started = std::time::Instant::now();
    let listed = list(&document, GroupKind::Bodies, &BTreeSet::new(), &all_shown);
    assert_eq!(listed.len(), 3002);
    // The limit is generous on purpose (a loaded machine); the linear walk takes a few milliseconds.
    assert!(
      started.elapsed() < std::time::Duration::from_secs(1),
      "{:?}",
      started.elapsed()
    );
  }

  #[test]
  fn a_very_deep_chain_is_listed_without_trouble() {
    let mut document = bracket();
    let mut parent = None;
    for depth in 0..2000 {
      parent = Some(
        document
          .create_group(format!("g{depth}"), GroupKind::Bodies, parent)
          .unwrap(),
      );
    }
    let listed = list(&document, GroupKind::Bodies, &BTreeSet::new(), &all_shown);
    let groups = listed
      .iter()
      .filter(|row| matches!(row.entry, GroupEntry::Group(_)))
      .count();
    assert_eq!(groups, 2000);
    assert_eq!(
      listed.iter().map(|row| row.depth).max(),
      Some(u8::MAX),
      "the depth stops at the largest value"
    );
  }
}
