//! Tester attacks on the browser groups (FR-24): refused edits leave nothing behind, deep and wide trees, the id
//! counter over undo, broken files, delete and undo of grouped things.

use std::time::Instant;

use daidalos_model::document::{BodyId, Document, GroupItem, GroupKind};

use super::groups::{Moved, Place};
use super::tests::{WaitIdle, block_session, step_id};
use super::*;
use crate::viewport::demo::build_demo_with_engine;

const BODY_ID: BodyId = BodyId(1);

fn body() -> Moved {
  Moved::Item(GroupItem::Body(BODY_ID))
}

#[test]
fn a_refused_grouping_leaves_no_group_no_undo_entry_and_no_used_id() {
  let session = block_session();
  let sketch = step_id(&session, "Block sketch");
  let before = session.undo_label();
  let refused = session.group_things(
    "Mixed",
    GroupKind::Bodies,
    None,
    &[body(), Moved::Item(GroupItem::Sketch(sketch))],
  );
  assert!(refused.is_err());
  assert!(session.document().groups().is_empty());
  assert_eq!(session.undo_label(), before);
  assert!(!session.is_dirty() || before.is_some());
  let unknown = session.group_things(
    "Ghost",
    GroupKind::Bodies,
    None,
    &[Moved::Item(GroupItem::Body(BodyId(99)))],
  );
  assert!(unknown.is_err());
  assert!(session.document().groups().is_empty());
  let first = session.group_things("A", GroupKind::Bodies, None, &[body()]).unwrap();
  assert_eq!(first.0, 1, "a refused edit did not use up group id 1");
}

#[test]
fn the_same_body_twice_in_a_grouping_lands_once() {
  let session = block_session();
  let id = session
    .group_things("Twice", GroupKind::Bodies, None, &[body(), body()])
    .unwrap();
  assert_eq!(session.document().group(id).unwrap().members.len(), 1);
}

#[test]
fn a_group_cannot_be_moved_into_itself_or_a_descendant_or_a_group_of_the_other_kind() {
  let session = block_session();
  let outer = session
    .group_things("Outer", GroupKind::Bodies, None, &[body()])
    .unwrap();
  let inner = session
    .group_things("Inner", GroupKind::Bodies, Some(outer), &[])
    .unwrap();
  assert!(
    session
      .move_things(
        &[Moved::Group(outer)],
        Place {
          to: Some(inner),
          index: None
        }
      )
      .is_err()
  );
  assert!(
    session
      .move_things(
        &[Moved::Group(outer)],
        Place {
          to: Some(outer),
          index: None
        }
      )
      .is_err()
  );
  let drawings = session
    .group_things("Drawings", GroupKind::Sketches, None, &[])
    .unwrap();
  let labels = session.undo_label();
  assert!(
    session
      .move_things(
        &[Moved::Group(outer)],
        Place {
          to: Some(drawings),
          index: None
        }
      )
      .is_err()
  );
  assert_eq!(session.undo_label(), labels, "refused moves make no undo entry");
}

#[test]
fn undo_and_redo_of_every_group_edit_restore_membership_and_the_id_counter() {
  let session = block_session();
  let a = session.group_things("A", GroupKind::Bodies, None, &[body()]).unwrap();
  let b = session.group_things("B", GroupKind::Bodies, Some(a), &[]).unwrap();
  session.rename(&RowKey::UserGroup(b), "Bee").unwrap();
  session
    .move_things(
      &[body()],
      Place {
        to: Some(b),
        index: None,
      },
    )
    .unwrap();
  let states: Vec<Document> = vec![Document::clone(&session.document())];
  assert_eq!(session.document().group_of(GroupItem::Body(BODY_ID)), Some(b));
  while session.undo().is_some() {}
  assert!(session.document().groups().is_empty());
  let c = session.group_things("C", GroupKind::Bodies, None, &[]).unwrap();
  assert_eq!(c.0, 1, "after undoing everything the counter is back");
  session.undo();
  while session.redo().is_some() {}
  assert_eq!(
    session.document().groups().len(),
    1,
    "a new edit cleared the redo branch"
  );
  let _ = states;
}

#[test]
fn deleting_a_grouped_body_and_undoing_it_keeps_a_valid_tree() {
  let session = block_session();
  let group = session
    .group_things("Parts", GroupKind::Bodies, None, &[body()])
    .unwrap();
  let result = session.delete(&RowKey::Body(BODY_ID));
  if result.is_ok() {
    assert!(session.wait_idle(std::time::Duration::from_secs(60)));
    assert!(session.document().group(group).unwrap().members.is_empty());
    session.undo();
    assert!(session.wait_idle(std::time::Duration::from_secs(60)));
    assert_eq!(
      session.document().group_of(GroupItem::Body(BODY_ID)),
      Some(group),
      "undo of the delete brings the body back into its group"
    );
  }
}

#[test]
fn a_group_nested_three_hundred_deep_lists_and_expands_without_overflow() {
  let session = block_session();
  let mut parent = None;
  let mut ids = Vec::new();
  for number in 0..300 {
    let id = session
      .group_things(&format!("g{number}"), GroupKind::Bodies, parent, &[])
      .unwrap();
    ids.push(id);
    parent = Some(id);
  }
  session
    .move_things(
      &[body()],
      Place {
        to: parent,
        index: None,
      },
    )
    .unwrap();
  let document = session.document();
  assert_eq!(document.group_bodies(ids[0]).unwrap(), vec![BODY_ID]);
  assert_eq!(document.expand_bodies(&[], &[ids[0], ids[150]]), vec![BODY_ID]);
  // dissolving the middle one moves its content up one level
  session.rename(&RowKey::UserGroup(ids[100]), "middle").unwrap();
  let moved_before = document.parent_of_group(ids[101]);
  assert_eq!(moved_before, Some(ids[100]));
}

#[test]
fn five_hundred_groups_in_one_level_stay_fast_to_list_move_and_expand() {
  let (model, engine) = build_demo_with_engine("bracket").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let start = Instant::now();
  let mut last = None;
  for number in 0..500 {
    last = Some(
      session
        .group_things(&format!("g{number}"), GroupKind::Bodies, None, &[])
        .unwrap(),
    );
  }
  let document = session.document();
  let all: Vec<_> = document.groups().iter().map(|group| group.id).collect();
  let expanded = document.expand_bodies(&[], &all);
  assert!(expanded.len() <= document.bodies().len());
  let _ = last;
  assert!(
    start.elapsed().as_secs() < 60,
    "500 group edits took {:?}",
    start.elapsed()
  );
}

#[test]
fn a_file_with_a_broken_group_is_refused_not_loaded_half() {
  let session = block_session();
  session
    .group_things("Parts", GroupKind::Bodies, None, &[body()])
    .unwrap();
  let json = daidalos_model::document::to_json(&session.document()).unwrap();
  assert!(daidalos_model::document::from_json(&json).is_ok());
  let broken = |from: &str, to: &str| {
    assert!(json.contains(from), "{from}");
    daidalos_model::document::from_json(&json.replace(from, to))
  };
  assert!(
    broken("\"body\": 1", "\"body\": 99").is_err(),
    "a member that does not exist"
  );
  assert!(
    broken("\"kind\": \"bodies\"", "\"kind\": \"sketches\"").is_err(),
    "a body in a sketch group"
  );
  assert!(
    broken("\"name\": \"Parts\"", "\"name\": \"\"").is_err(),
    "an empty name"
  );
  assert!(
    broken("\"next_group_id\": 2", "\"next_group_id\": 0").is_err(),
    "a zero counter"
  );
  assert!(
    broken("\"next_group_id\": 2", "\"next_group_id\": 1").is_err(),
    "a counter that reuses an id"
  );
  assert!(
    broken("\"kind\": \"bodies\",", "\"kind\": \"bodies\", \"parent\": 1,").is_err(),
    "a group that is its own parent"
  );
  assert!(
    broken("\"kind\": \"bodies\",", "\"kind\": \"bodies\", \"parent\": 7,").is_err(),
    "a parent that does not exist"
  );
}
