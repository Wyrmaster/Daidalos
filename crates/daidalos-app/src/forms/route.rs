//! Which field of a form takes a pick (pure): a click in the viewport fills the field it fits, with or without the
//! field's "Select" toggle (FR-17). Every selected item is given to one field, remembered, and given up again when it is
//! deselected, so that a field can add and remove what it took (Ctrl+click) and an empty click changes nothing.

use super::capture::PickRules;
use super::field::RefKind;
use crate::viewport::selection::{ItemKind, SelectionItem};

/// A reference field as the router sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
  pub id: &'static str,
  pub kind: RefKind,
  pub rules: PickRules,
  /// Takes several items (a list, optional references, a profile field of several).
  pub multiple: bool,
  /// Holds something already.
  pub filled: bool,
}

/// Whether a selected item can be the value of a field of `kind` (a face fits a plane field, a corner a point field, any
/// part of a body a body field, a sketch or one of its edges a profile or sketch field).
pub fn fits(kind: RefKind, rules: PickRules, item: &SelectionItem) -> bool {
  match (kind, item.kind()) {
    (RefKind::Body, _) => item.body().is_some(),
    (RefKind::Face | RefKind::Plane, ItemKind::Face) => true,
    (RefKind::Edge, ItemKind::Face) => rules.face_edges,
    (RefKind::Edge | RefKind::Axis, ItemKind::Edge) => true,
    (RefKind::Point, ItemKind::Vertex) | (RefKind::Path, ItemKind::SketchElement) => true,
    (RefKind::Profile | RefKind::Sketch, ItemKind::Profile | ItemKind::Sketch | ItemKind::SketchElement) => true,
    _ => false,
  }
}

/// What the router did with a selection change.
#[derive(Debug, Default, PartialEq)]
pub struct Routed {
  /// The fields whose items changed (an item came, or one went).
  pub changed: Vec<&'static str>,
  /// New items that no field takes.
  pub ignored: Vec<SelectionItem>,
}

#[derive(Debug, Default)]
pub struct Router {
  /// The selection after the last update.
  seen: Vec<SelectionItem>,
  /// The field each selected item was given to.
  owner: Vec<(SelectionItem, &'static str)>,
}

impl Router {
  /// The items a field holds, in the order they came.
  pub fn owned(&self, field: &str) -> Vec<SelectionItem> {
    self
      .owner
      .iter()
      .filter(|(_, id)| *id == field)
      .map(|(item, _)| *item)
      .collect()
  }

  /// Takes the selection `items`: the owners of items that are gone give them up (the fields are `changed`), and every
  /// new item goes to the field that fits it, or to `forced` alone when the user switched a field's select mode on.
  pub fn update(&mut self, items: &[SelectionItem], targets: &[Target], forced: Option<&'static str>) -> Routed {
    let mut routed = Routed {
      changed: self.give_up(items, targets),
      ignored: Vec::new(),
    };
    let fresh: Vec<SelectionItem> = items.iter().filter(|item| !self.seen.contains(item)).copied().collect();
    self.seen = items.to_vec();
    let mut taken: Vec<&'static str> = Vec::new();
    for item in fresh {
      match choose(targets, &taken, forced, &item) {
        Some(target) => {
          self.give(target, item);
          taken.push(target.id);
          note_change(&mut routed.changed, target.id);
        }
        None => routed.ignored.push(item),
      }
    }
    routed
  }

  /// Drops the items that are not selected any more; the fields that took several of them are the result. A field of one
  /// value keeps what it holds when its item is deselected (a click elsewhere replaces it).
  fn give_up(&mut self, items: &[SelectionItem], targets: &[Target]) -> Vec<&'static str> {
    let mut changed = Vec::new();
    for (_, id) in self.owner.iter().filter(|(item, _)| !items.contains(item)) {
      if targets.iter().any(|target| target.id == *id && target.multiple) {
        note_change(&mut changed, id);
      }
    }
    self.owner.retain(|(item, _)| items.contains(item));
    changed
  }

  /// Gives `item` to the field; a field of one value gives up what it had.
  fn give(&mut self, target: &Target, item: SelectionItem) {
    if !target.multiple {
      self.owner.retain(|(_, id)| *id != target.id);
    }
    self.owner.push((item, target.id));
  }

  /// The selection was changed by the program, not by the user (a body was tessellated again): no field holds an item any
  /// more, so nothing is given up when the items go.
  pub fn freeze(&mut self, items: &[SelectionItem]) {
    self.owner.clear();
    self.seen = items.to_vec();
  }

  /// Lets the items that no field holds count as new again (a field's select mode went on: it takes them).
  pub fn unsee_unowned(&mut self) {
    let owner = &self.owner;
    self.seen.retain(|item| owner.iter().any(|(held, _)| held == item));
  }
}

fn note_change(changed: &mut Vec<&'static str>, id: &'static str) {
  if !changed.contains(&id) {
    changed.push(id);
  }
}

/// The field for a new item: the one the user switched on; else among the fields that fit the item as what it is (a face
/// for a face field; a body field takes a face only when nothing else does) the first, in the form's order, that is
/// still empty or takes several (a pick adds); else the first (a pick replaces).
fn choose<'a>(
  targets: &'a [Target],
  taken: &[&'static str],
  forced: Option<&'static str>,
  item: &SelectionItem,
) -> Option<&'a Target> {
  let fitting = targets
    .iter()
    .filter(|target| fits(target.kind, target.rules, item))
    .filter(|target| forced.is_none_or(|id| target.id == id));
  let (exact, derived): (Vec<&Target>, Vec<&Target>) = fitting.partition(|target| is_exact(target.kind, item));
  let open = |target: &&&Target| target.multiple || (!target.filled && !taken.contains(&target.id));
  [&exact, &derived]
    .into_iter()
    .find_map(|group| group.iter().find(open))
    .or_else(|| exact.first())
    .or_else(|| derived.first())
    .copied()
}

/// Whether the item is what the field asks for, not only something that stands for it (a face is not a body).
fn is_exact(kind: RefKind, item: &SelectionItem) -> bool {
  kind != RefKind::Body || matches!(item, SelectionItem::Body(_))
}

/// The plural of a kind's noun, for the hint over the viewport (`Pick edges`).
pub fn plural(kind: RefKind) -> String {
  let noun = kind.noun();
  if let Some(stem) = noun.strip_suffix('y') {
    format!("{stem}ies")
  } else if let Some(stem) = noun.strip_suffix("is") {
    format!("{stem}es")
  } else {
    format!("{noun}s")
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_model::document::BodyId;

  fn target(id: &'static str, kind: RefKind, multiple: bool, filled: bool) -> Target {
    Target {
      id,
      kind,
      rules: PickRules::default(),
      multiple,
      filled,
    }
  }

  fn body(id: u64) -> SelectionItem {
    SelectionItem::Body(BodyId(id))
  }

  fn face(id: u64) -> SelectionItem {
    SelectionItem::Face {
      body: BodyId(id),
      index: 0,
    }
  }

  #[test]
  fn what_fits_which_field() {
    let none = PickRules::default();
    let sketch = SelectionItem::Sketch { sketch: 3 };
    let edge_of_sketch = SelectionItem::SketchElement { sketch: 3, element: 1 };
    assert!(fits(RefKind::Profile, none, &sketch));
    assert!(fits(RefKind::Profile, none, &edge_of_sketch));
    assert!(fits(RefKind::Sketch, none, &sketch));
    assert!(!fits(RefKind::Body, none, &sketch));
    assert!(
      fits(RefKind::Body, none, &face(1)),
      "a click on a body's face is a click on the body"
    );
    assert!(fits(RefKind::Plane, none, &face(1)));
    assert!(!fits(RefKind::Edge, none, &face(1)));
    let face_edges = PickRules {
      face_edges: true,
      tangent_chain: false,
    };
    assert!(fits(RefKind::Edge, face_edges, &face(1)));
    assert!(!fits(RefKind::Face, none, &body(1)));
  }

  #[test]
  fn a_new_item_goes_to_the_first_empty_field_that_fits() {
    let targets = [
      target("target", RefKind::Body, false, false),
      target("tools", RefKind::Body, true, false),
    ];
    let mut router = Router::default();
    let first = router.update(&[body(1)], &targets, None);
    assert_eq!(first.changed, vec!["target"]);
    let filled = [target("target", RefKind::Body, false, true), targets[1].clone()];
    let second = router.update(&[body(1), body(2)], &filled, None);
    assert_eq!(second.changed, vec!["tools"]);
    let both = [filled[0].clone(), target("tools", RefKind::Body, true, true)];
    let third = router.update(&[body(1), body(2), body(3)], &both, None);
    assert_eq!(third.changed, vec!["tools"], "a filled field that takes several adds");
    assert_eq!(router.owned("tools"), vec![body(2), body(3)]);
  }

  #[test]
  fn a_face_goes_to_a_face_field_before_a_body_field_and_to_the_first_field_that_takes_several() {
    let targets = [
      target("body", RefKind::Body, false, false),
      target("faces", RefKind::Face, true, true),
      target("plane", RefKind::Plane, false, false),
    ];
    let mut router = Router::default();
    let routed = router.update(&[face(1)], &targets, None);
    assert_eq!(
      routed.changed,
      vec!["faces"],
      "not the body field, not the empty plane after it"
    );
    let only_body = [targets[0].clone()];
    assert_eq!(
      router.update(&[face(1), face(2)], &only_body, None).changed,
      vec!["body"]
    );
  }

  #[test]
  fn a_field_of_one_value_gives_up_the_old_item_for_the_new_one() {
    let targets = [target("face", RefKind::Face, false, false)];
    let mut router = Router::default();
    router.update(&[face(1)], &targets, None);
    let replaced = router.update(&[face(1), face(2)], &targets, None);
    assert_eq!(router.owned("face"), vec![face(2)]);
    assert_eq!(replaced.changed, vec!["face"]);
    let none = router.update(&[face(1), face(2), face(3)], &[], None);
    assert_eq!(
      none.ignored,
      vec![face(3)],
      "with no field that fits, a new item is ignored"
    );
  }

  #[test]
  fn a_deselected_item_changes_its_field_and_nothing_else_does() {
    let targets = [target("edges", RefKind::Edge, true, true)];
    let edge = |index| SelectionItem::Edge { body: BodyId(1), index };
    let mut router = Router::default();
    router.update(&[edge(1), edge(2)], &targets, None);
    let removed = router.update(&[edge(2)], &targets, None);
    assert_eq!(removed.changed, vec!["edges"]);
    assert_eq!(router.owned("edges"), vec![edge(2)]);
    let same = router.update(&[edge(2)], &targets, None);
    assert_eq!(same, Routed::default());
  }

  #[test]
  fn the_forced_field_takes_only_what_fits_it() {
    let targets = [
      target("profile", RefKind::Profile, true, false),
      target("body", RefKind::Body, false, false),
    ];
    let mut router = Router::default();
    let routed = router.update(&[body(1)], &targets, Some("profile"));
    assert_eq!(routed.ignored, vec![body(1)]);
    assert!(routed.changed.is_empty());
    let forced = router.update(&[body(1), body(2)], &targets, Some("body"));
    assert_eq!(forced.changed, vec!["body"]);
  }

  #[test]
  fn a_frozen_router_gives_nothing_up() {
    let targets = [target("edges", RefKind::Edge, true, true)];
    let edge = |index| SelectionItem::Edge { body: BodyId(1), index };
    let mut router = Router::default();
    router.update(&[edge(1)], &targets, None);
    router.freeze(&[]);
    assert_eq!(router.update(&[], &targets, None), Routed::default());
    assert!(router.owned("edges").is_empty());
  }

  #[test]
  fn items_nobody_holds_count_as_new_again_when_a_field_is_switched_on() {
    let mut router = Router::default();
    router.update(&[body(1), body(2)], &[], None);
    router.unsee_unowned();
    let targets = [target("body", RefKind::Body, true, false)];
    let routed = router.update(&[body(1), body(2)], &targets, Some("body"));
    assert_eq!(routed.changed, vec!["body"]);
    assert_eq!(router.owned("body"), vec![body(1), body(2)]);
  }

  #[test]
  fn the_hint_names_the_plural() {
    assert_eq!(plural(RefKind::Edge), "edges");
    assert_eq!(plural(RefKind::Axis), "axes");
    assert_eq!(plural(RefKind::Body), "bodies");
    assert_eq!(plural(RefKind::Profile), "profiles");
  }
}
