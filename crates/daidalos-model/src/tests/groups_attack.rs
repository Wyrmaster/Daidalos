//! Tester pass on FR-24 (groups, model part): hostile files, huge and deep trees, undo and redo, deleted members.

use std::time::Instant;

use super::rebuild_support::*;
use crate::document::{
  BodyId, BodyKind, Document, GroupId, GroupItem, GroupKind, Operation, StepId, from_json, to_json,
};
use crate::history::History;
use crate::rebuild::Engine;

fn plate_with_second_body() -> (Document, StepId, [BodyId; 2]) {
  let mut plate = plate();
  let (sketch, profile, first) = (plate.sketch, plate.profile, plate.body);
  let step = plate
    .document
    .add_step(None, extrude(sketch, profile, "5 mm", Operation::NewBody))
    .unwrap();
  let second = plate
    .document
    .add_body(None, BodyKind::Solid { created_by: step })
    .unwrap();
  (plate.document, sketch, [first, second])
}

#[test]
fn undo_and_redo_restore_membership_and_the_group_counter() {
  let (document, sketch, [first, second]) = plate_with_second_body();
  let mut history = History::new(document);
  let group = history
    .edit("Group", |d| d.create_group("A".into(), GroupKind::Bodies, None))
    .unwrap();
  history
    .edit("Move", |d| d.move_item(GroupItem::Body(first), Some(group), None))
    .unwrap();
  history
    .edit("Move", |d| d.move_item(GroupItem::Body(second), Some(group), Some(0)))
    .unwrap();
  history
    .edit("Sketch group", |d| {
      let g = d.create_group("S".into(), GroupKind::Sketches, None)?;
      d.move_item(GroupItem::Sketch(sketch), Some(g), None)
    })
    .unwrap();
  let full = history.document().clone();
  for _ in 0..4 {
    history.undo().unwrap();
  }
  assert!(history.document().groups().is_empty());
  assert!(history.document().ungrouped(GroupKind::Bodies).len() >= 2);
  // the counter came back with the document: the same id is handed out again
  let again = history
    .edit("Group", |d| d.create_group("B".into(), GroupKind::Bodies, None))
    .unwrap();
  assert_eq!(again, group);
  history.undo().unwrap();
  history.redo().unwrap();
  assert_eq!(history.document().groups().len(), 1);
  // redo past the end is a no-op
  assert!(history.redo().is_none());
  let _ = full;
}

#[test]
fn undo_after_a_delete_brings_the_member_back_into_its_group() {
  let (document, sketch, [first, _]) = plate_with_second_body();
  let mut history = History::new(document);
  let group = history
    .edit("g", |d| d.create_group("S".into(), GroupKind::Sketches, None))
    .unwrap();
  history
    .edit("m", |d| d.move_item(GroupItem::Sketch(sketch), Some(group), None))
    .unwrap();
  let _ = first;
  history.edit("del", |d| d.delete_step(sketch)).unwrap();
  history.document().validate().unwrap();
  assert!(history.document().group(group).unwrap().members.is_empty());
  history.undo().unwrap();
  assert_eq!(
    history.document().group(group).unwrap().members,
    vec![GroupItem::Sketch(sketch)]
  );
  history.document().validate().unwrap();
}

#[test]
fn hostile_group_json_is_refused_or_loads_valid() {
  let (document, _, _) = plate_with_second_body();
  let base: serde_json::Value = serde_json::from_str(&to_json(&document).unwrap()).unwrap();
  let long_name = "x".repeat(1_000_000);
  let cases: Vec<(&str, serde_json::Value)> = vec![
    (
      "negative body",
      serde_json::json!([{ "id": 1, "name": "g", "kind": "bodies", "members": [{ "body": -1 }] }]),
    ),
    (
      "fractional body",
      serde_json::json!([{ "id": 1, "name": "g", "kind": "bodies", "members": [{ "body": 1.5 }] }]),
    ),
    (
      "huge body id",
      serde_json::json!([{ "id": 1, "name": "g", "kind": "bodies", "members": [{ "body": 1e30 }] }]),
    ),
    (
      "two kinds in a member",
      serde_json::json!([{ "id": 1, "name": "g", "kind": "bodies", "members": [{ "body": 1, "sketch": 1 }] }]),
    ),
    (
      "empty member",
      serde_json::json!([{ "id": 1, "name": "g", "kind": "bodies", "members": [{}] }]),
    ),
    (
      "null members",
      serde_json::json!([{ "id": 1, "name": "g", "kind": "bodies", "members": null }]),
    ),
    ("groups is an object", serde_json::json!({ "id": 1 })),
    (
      "long name",
      serde_json::json!([{ "id": 1, "name": long_name, "kind": "bodies" }]),
    ),
    (
      "id zero",
      serde_json::json!([{ "id": 0, "name": "g", "kind": "bodies" }]),
    ),
    (
      "id max",
      serde_json::json!([{ "id": u64::MAX, "name": "g", "kind": "bodies" }]),
    ),
    (
      "control name",
      serde_json::json!([{ "id": 1, "name": "a\u{0}b", "kind": "bodies" }]),
    ),
    (
      "rtl name",
      serde_json::json!([{ "id": 1, "name": "\u{202e}abc", "kind": "bodies" }]),
    ),
  ];
  for (what, groups) in cases {
    let mut json = base.clone();
    json["document"]["groups"] = groups;
    json["document"]["next_group_id"] = serde_json::json!(u64::MAX);
    let started = Instant::now();
    match from_json(&json.to_string()) {
      Err(_) => {}
      Ok(loaded) => {
        loaded
          .validate()
          .unwrap_or_else(|error| panic!("{what}: loaded but invalid: {error}"));
        // and a loaded document must still be able to hand out ids
        let mut loaded = loaded;
        let _ = loaded.create_group("next".into(), GroupKind::Bodies, None);
      }
    }
    assert!(started.elapsed().as_secs() < 5, "{what}");
  }
}

#[test]
fn a_deep_tree_does_not_blow_the_stack_or_take_forever() {
  let (mut document, _, [first, _]) = plate_with_second_body();
  let started = Instant::now();
  let mut parent = None;
  let mut first_group = None;
  let depth = 1500;
  for level in 0..depth {
    let id = document
      .create_group(format!("level {level}"), GroupKind::Bodies, parent)
      .unwrap();
    first_group.get_or_insert(id);
    parent = Some(id);
  }
  document.move_item(GroupItem::Body(first), parent, None).unwrap();
  let top = first_group.unwrap();
  assert_eq!(document.group_bodies(top).unwrap(), vec![first]);
  assert_eq!(document.expand_bodies(&[], &[top]), vec![first]);
  document.dissolve_group(top).unwrap();
  document.validate().unwrap();
  let text = to_json(&document).unwrap();
  let loaded = from_json(&text).unwrap();
  assert_eq!(loaded, document);
  let rebuilt = rebuild(&Engine::new(), &loaded);
  assert!(rebuilt.is_complete());
  assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

#[test]
fn many_groups_can_be_made_one_by_one_in_reasonable_time() {
  // creating at the limit takes about 20 ms a group in a debug build (every edit checks the whole tree): a note, not a fault
  let mut document = Document::new();
  let started = Instant::now();
  for _ in 0..1000 {
    document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
  }
  assert_eq!(document.groups().len(), 1000);
  assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
  document.validate().unwrap();
}

#[test]
fn unknown_and_stale_ids_are_normal_errors() {
  let (mut document, _, [first, _]) = plate_with_second_body();
  let group = document.create_group("g".into(), GroupKind::Bodies, None).unwrap();
  assert!(document.rename_group(GroupId(99), "x".into()).is_err());
  assert!(document.delete_group(GroupId(99)).is_err());
  assert!(document.move_group(GroupId(99), None).is_err());
  assert!(document.move_group(group, Some(GroupId(99))).is_err());
  assert!(
    document
      .move_item(GroupItem::Body(BodyId(99)), Some(group), None)
      .is_err()
  );
  assert!(
    document
      .move_item(GroupItem::Body(first), Some(GroupId(99)), None)
      .is_err()
  );
  assert!(
    document
      .move_item(GroupItem::Body(first), Some(group), Some(usize::MAX))
      .is_ok()
  );
  assert!(document.group_bodies(GroupId(99)).is_err());
  assert!(document.expand_bodies(&[BodyId(99), first, first], &[GroupId(99), group]) == vec![BodyId(99), first]);
  document.delete_group(group).unwrap();
  assert!(document.delete_group(group).is_err());
  document.validate().unwrap();
}
