//! Moving things between groups (FR-24): what a drag carries, what a drop on a row means and why one is refused. Pure,
//! so the rules are tested without a display; `groups.rs` connects them to the widgets and the session.

use daidalos_model::document::{Document, GroupId, GroupItem, GroupKind, StepKind};

use crate::session::groups::{Moved, Place};
use crate::session::{Group, RowKey};

/// The start of the text a drag carries, so that text from elsewhere is not taken for a drag of rows.
const MARK: &str = "daidalos-rows:";

/// Where the owner drops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
  /// The header of the Bodies or Sketches section: the top of the section.
  Section(GroupKind),
  /// A group: into it, at its end.
  Group(GroupId),
  /// A sketch or a body: next to it, in its group.
  Item(GroupItem),
}

/// What a row stands for when it is moved; `None` for rows that cannot be moved (sections, parameters, construction
/// geometry, steps that are not sketches).
pub fn moved_of(document: &Document, key: &RowKey) -> Option<Moved> {
  match key {
    RowKey::Body(id) => Some(Moved::Item(GroupItem::Body(*id))),
    RowKey::UserGroup(id) => Some(Moved::Group(*id)),
    RowKey::Step(id) => {
      matches!(document.step(*id)?.kind, StepKind::Sketch(_)).then_some(Moved::Item(GroupItem::Sketch(*id)))
    }
    RowKey::Group(_) | RowKey::Parameter(_) => None,
  }
}

/// What dropping on a row means; `None` for rows that take no drop.
pub fn target_of(document: &Document, key: &RowKey) -> Option<Target> {
  match key {
    RowKey::Group(Group::Bodies) => Some(Target::Section(GroupKind::Bodies)),
    RowKey::Group(Group::Sketches) => Some(Target::Section(GroupKind::Sketches)),
    RowKey::UserGroup(id) => Some(Target::Group(*id)),
    other => match moved_of(document, other)? {
      Moved::Item(item) => Some(Target::Item(item)),
      Moved::Group(_) => None,
    },
  }
}

fn word(moved: Moved) -> String {
  match moved {
    Moved::Item(GroupItem::Body(id)) => format!("b{}", id.0),
    Moved::Item(GroupItem::Sketch(id)) => format!("s{}", id.0),
    Moved::Group(id) => format!("g{}", id.0),
  }
}

fn parse_word(word: &str) -> Option<Moved> {
  let number = word.get(1..)?.parse::<u64>().ok()?;
  match word.as_bytes().first()? {
    b'b' => Some(Moved::Item(GroupItem::Body(daidalos_model::document::BodyId(number)))),
    b's' => Some(Moved::Item(GroupItem::Sketch(daidalos_model::document::StepId(number)))),
    b'g' => Some(Moved::Group(GroupId(number))),
    _ => None,
  }
}

/// The text a drag of `moved` carries.
pub fn encode(moved: &[Moved]) -> String {
  let words: Vec<String> = moved.iter().copied().map(word).collect();
  format!("{MARK}{}", words.join(","))
}

/// The things a text names; empty when the text is not from `encode` or names something unreadable.
pub fn decode(text: &str) -> Vec<Moved> {
  let Some(list) = text.strip_prefix(MARK) else {
    return Vec::new();
  };
  list
    .split(',')
    .map(parse_word)
    .collect::<Option<Vec<_>>>()
    .unwrap_or_default()
}

/// The group the things share as their parent, or `None` (the top of the section) when they have different ones.
pub fn common_parent(document: &Document, moved: &[Moved]) -> Option<GroupId> {
  let parent_of = |thing: &Moved| match thing {
    Moved::Item(item) => document.group_of(*item),
    Moved::Group(id) => document.parent_of_group(*id),
  };
  let first = moved.first().map(parent_of)?;
  moved
    .iter()
    .all(|thing| parent_of(thing) == first)
    .then_some(first)
    .flatten()
}

fn target_kind(document: &Document, target: Target) -> Option<GroupKind> {
  match target {
    Target::Section(kind) => Some(kind),
    Target::Group(id) => document.group(id).map(|group| group.kind),
    Target::Item(item) => Some(item.kind()),
  }
}

/// Whether `group` is `ancestor` or lies below it.
fn is_inside(document: &Document, group: Option<GroupId>, ancestor: GroupId) -> bool {
  let mut current = group;
  for _ in 0..=document.groups().len() {
    match current {
      Some(id) if id == ancestor => return true,
      Some(id) => current = document.parent_of_group(id),
      None => return false,
    }
  }
  false
}

/// Where `moved` goes when dropped on `target`: `Ok(None)` when nothing would change (dropped on itself), `Err` with
/// the words of the note when it is refused.
pub fn plan(document: &Document, moved: &[Moved], target: Target) -> Result<Option<Place>, String> {
  if moved.is_empty() {
    return Err("There is nothing to move.".into());
  }
  let kind = target_kind(document, target).ok_or("That group does not exist.")?;
  if moved.iter().any(|thing| thing.kind(document) != Some(kind)) {
    return Err("A group holds either sketches or bodies, not both.".into());
  }
  let place = place_of(document, moved, target);
  let into_itself = moved
    .iter()
    .any(|thing| matches!(thing, Moved::Group(id) if is_inside(document, place.to, *id)));
  if into_itself {
    return Err("A group cannot be moved into itself.".into());
  }
  let on_itself = matches!(target, Target::Item(item) if moved.contains(&Moved::Item(item)));
  Ok((!on_itself).then_some(place))
}

/// The place of a drop: next to an item means in its group before it, on a group means at its end.
fn place_of(document: &Document, moved: &[Moved], target: Target) -> Place {
  match target {
    Target::Section(_) => Place { to: None, index: None },
    Target::Group(id) => Place {
      to: Some(id),
      index: None,
    },
    Target::Item(item) => {
      let to = document.group_of(item);
      let index = to.and_then(|id| document.group(id)).and_then(|group| {
        let rest: Vec<&GroupItem> = group
          .members
          .iter()
          .filter(|member| !moved.contains(&Moved::Item(**member)))
          .collect();
        rest.iter().position(|member| **member == item)
      });
      Place { to, index }
    }
  }
}

#[cfg(test)]
mod tests {
  use daidalos_model::document::{BodyId, StepId};

  use super::*;
  use crate::viewport::demo::build_demo;

  fn bracket() -> Document {
    Document::clone(build_demo("bracket").unwrap().document())
  }

  fn first_sketch(document: &Document) -> StepId {
    document
      .timeline()
      .iter()
      .find(|step| matches!(step.kind, StepKind::Sketch(_)))
      .unwrap()
      .id
  }

  #[test]
  fn what_a_drag_carries_comes_back() {
    let moved = [
      Moved::Item(GroupItem::Body(BodyId(3))),
      Moved::Item(GroupItem::Sketch(StepId(7))),
      Moved::Group(GroupId(2)),
    ];
    assert_eq!(decode(&encode(&moved)), moved);
  }

  #[test]
  fn text_that_is_not_a_drag_of_rows_is_ignored() {
    for text in [
      "",
      "hello",
      "daidalos-rows:",
      "daidalos-rows:b1,x2",
      "daidalos-rows:b-1",
      "b1",
    ] {
      assert!(decode(text).is_empty(), "{text:?}");
    }
  }

  #[test]
  fn only_bodies_sketches_and_groups_move_and_only_sections_items_and_groups_take_a_drop() {
    let mut document = bracket();
    let group = document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
    let body = document.bodies()[0].id;
    let sketch = first_sketch(&document);
    let extrude = document
      .timeline()
      .iter()
      .find(|step| !matches!(step.kind, StepKind::Sketch(_)))
      .unwrap()
      .id;
    assert_eq!(
      moved_of(&document, &RowKey::Body(body)),
      Some(Moved::Item(GroupItem::Body(body)))
    );
    assert_eq!(
      moved_of(&document, &RowKey::Step(sketch)),
      Some(Moved::Item(GroupItem::Sketch(sketch)))
    );
    assert_eq!(moved_of(&document, &RowKey::Step(extrude)), None);
    assert_eq!(moved_of(&document, &RowKey::Group(Group::Bodies)), None);
    assert_eq!(
      moved_of(&document, &RowKey::UserGroup(group)),
      Some(Moved::Group(group))
    );
    assert_eq!(
      target_of(&document, &RowKey::Group(Group::Sketches)),
      Some(Target::Section(GroupKind::Sketches))
    );
    assert_eq!(target_of(&document, &RowKey::Group(Group::Parameters)), None);
    assert_eq!(
      target_of(&document, &RowKey::UserGroup(group)),
      Some(Target::Group(group))
    );
    assert_eq!(
      target_of(&document, &RowKey::Body(body)),
      Some(Target::Item(GroupItem::Body(body)))
    );
    assert_eq!(target_of(&document, &RowKey::Step(extrude)), None);
  }

  #[test]
  fn a_drop_on_a_group_goes_to_its_end_and_on_a_section_to_the_top() {
    let mut document = bracket();
    let group = document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
    let body = Moved::Item(GroupItem::Body(document.bodies()[0].id));
    assert_eq!(
      plan(&document, &[body], Target::Group(group)),
      Ok(Some(Place {
        to: Some(group),
        index: None
      }))
    );
    assert_eq!(
      plan(&document, &[body], Target::Section(GroupKind::Bodies)),
      Ok(Some(Place { to: None, index: None }))
    );
  }

  #[test]
  fn the_wrong_kind_is_refused_with_a_note() {
    let mut document = bracket();
    let sketches = document.create_group("s".into(), GroupKind::Sketches, None).unwrap();
    let body = Moved::Item(GroupItem::Body(document.bodies()[0].id));
    let note = plan(&document, &[body], Target::Group(sketches)).unwrap_err();
    assert!(note.contains("either sketches or bodies"), "{note}");
    assert!(plan(&document, &[body], Target::Section(GroupKind::Sketches)).is_err());
    let sketch = Moved::Item(GroupItem::Sketch(first_sketch(&document)));
    assert!(
      plan(&document, &[sketch, body], Target::Group(sketches)).is_err(),
      "one wrong item refuses all"
    );
    let bodies = document.create_group("b".into(), GroupKind::Bodies, None).unwrap();
    assert!(
      plan(&document, &[Moved::Group(sketches)], Target::Group(bodies)).is_err(),
      "groups too"
    );
  }

  #[test]
  fn a_group_cannot_go_into_itself_or_below_itself() {
    let mut document = bracket();
    let outer = document.create_group("o".into(), GroupKind::Bodies, None).unwrap();
    let inner = document
      .create_group("i".into(), GroupKind::Bodies, Some(outer))
      .unwrap();
    for (moved, target) in [(outer, outer), (outer, inner)] {
      let note = plan(&document, &[Moved::Group(moved)], Target::Group(target)).unwrap_err();
      assert!(note.contains("into itself"), "{note}");
    }
    assert_eq!(
      plan(&document, &[Moved::Group(inner)], Target::Section(GroupKind::Bodies)),
      Ok(Some(Place { to: None, index: None })),
      "out of the group is fine"
    );
    let item = GroupItem::Body(document.bodies()[0].id);
    document.move_item(item, Some(inner), None).unwrap();
    assert!(
      plan(&document, &[Moved::Group(outer)], Target::Item(item)).is_err(),
      "next to an item inside it"
    );
  }

  #[test]
  fn a_drop_on_an_item_goes_before_it_in_its_group() {
    let mut document = bracket();
    let group = document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
    let ids: Vec<BodyId> = document.bodies().iter().map(|body| body.id).collect();
    let items: Vec<GroupItem> = ids.iter().map(|id| GroupItem::Body(*id)).collect();
    for item in &items {
      document.move_item(*item, Some(group), None).unwrap();
    }
    let place = plan(&document, &[Moved::Item(items[1])], Target::Item(items[0]))
      .unwrap()
      .unwrap();
    assert_eq!(
      place,
      Place {
        to: Some(group),
        index: Some(0)
      }
    );
    let after_removal = plan(&document, &[Moved::Item(items[0])], Target::Item(items[1]))
      .unwrap()
      .unwrap();
    assert_eq!(
      after_removal.index,
      Some(0),
      "the index counts the members without the moved ones"
    );
    assert_eq!(
      plan(&document, &[Moved::Item(items[0])], Target::Item(items[0])),
      Ok(None),
      "on itself: nothing"
    );
  }

  #[test]
  fn a_drop_on_an_ungrouped_item_takes_the_item_out_of_its_group() {
    let mut document = bracket();
    let group = document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
    let [first, second] = [document.bodies()[0].id, document.bodies()[1].id];
    document.move_item(GroupItem::Body(first), Some(group), None).unwrap();
    let place = plan(
      &document,
      &[Moved::Item(GroupItem::Body(first))],
      Target::Item(GroupItem::Body(second)),
    )
    .unwrap()
    .unwrap();
    assert_eq!(place, Place { to: None, index: None });
  }

  #[test]
  fn a_new_group_goes_where_the_things_were_when_they_share_a_parent() {
    let mut document = bracket();
    let group = document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
    let [first, second] = [
      GroupItem::Body(document.bodies()[0].id),
      GroupItem::Body(document.bodies()[1].id),
    ];
    assert_eq!(
      common_parent(&document, &[Moved::Item(first), Moved::Item(second)]),
      None
    );
    document.move_item(first, Some(group), None).unwrap();
    assert_eq!(common_parent(&document, &[Moved::Item(first)]), Some(group));
    assert_eq!(
      common_parent(&document, &[Moved::Item(first), Moved::Item(second)]),
      None,
      "they differ"
    );
    document.move_item(second, Some(group), None).unwrap();
    assert_eq!(
      common_parent(&document, &[Moved::Item(first), Moved::Item(second)]),
      Some(group)
    );
    assert_eq!(common_parent(&document, &[]), None);
  }

  #[test]
  fn nothing_to_move_is_refused() {
    let document = bracket();
    assert!(plan(&document, &[], Target::Section(GroupKind::Bodies)).is_err());
  }
}
