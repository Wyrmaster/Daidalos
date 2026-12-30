//! The session edits of the browser groups (FR-24): undo, visibility, rename, dissolve and the membership after a
//! rebuild.

use std::time::Duration;

use daidalos_model::document::{BodyId, BodyKind, Expression, GroupItem, GroupKind, MoveStep, StepKind};

use super::groups::{Moved, Place};
use super::tests::{WaitIdle, block_session, step_id};
use super::*;
use crate::viewport::demo::build_demo_with_engine;

const BODY: RowKey = RowKey::Body(BodyId(1));
const LIMIT: Duration = Duration::from_secs(60);

fn bracket_session() -> Rc<Session> {
  let (model, engine) = build_demo_with_engine("bracket").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  session
}

fn body_moved(session: &Session, nth: usize) -> Moved {
  Moved::Item(GroupItem::Body(session.document().bodies()[nth].id))
}

#[test]
fn grouping_is_one_undoable_edit_without_a_rebuild() {
  let session = block_session();
  let id = session
    .group_things(
      "Parts",
      GroupKind::Bodies,
      None,
      &[Moved::Item(GroupItem::Body(BodyId(1)))],
    )
    .unwrap();
  assert_eq!(session.document().group_of(GroupItem::Body(BodyId(1))), Some(id));
  assert_eq!(session.undo_label().as_deref(), Some("Group into 'Parts'"));
  assert!(session.is_dirty() && !session.is_rebuilding());
  session.undo();
  assert!(session.document().groups().is_empty());
  session.redo();
  assert_eq!(session.document().groups().len(), 1);
}

#[test]
fn a_group_is_renamed_and_dissolved_through_the_session() {
  let session = block_session();
  let id = session
    .group_things(
      "Parts",
      GroupKind::Bodies,
      None,
      &[Moved::Item(GroupItem::Body(BodyId(1)))],
    )
    .unwrap();
  let key = RowKey::UserGroup(id);
  assert_eq!(session.name_of(&key).as_deref(), Some("Parts"));
  session.rename(&key, "Frame").unwrap();
  assert_eq!(session.name_of(&key).as_deref(), Some("Frame"));
  assert_eq!(session.undo_label().as_deref(), Some("Rename to 'Frame'"));
  assert!(
    session.rename(&key, "").is_err(),
    "an empty name is refused like for other rows"
  );
  let plan = session.delete_plan(&key).unwrap();
  assert!(plan.what.contains("Frame") && plan.notes[0].contains("nothing inside is deleted"));
  session.delete(&key).unwrap();
  assert!(session.document().groups().is_empty());
  assert!(session.document().body(BodyId(1)).is_some(), "the body stays");
  assert_eq!(session.document().group_of(GroupItem::Body(BodyId(1))), None);
  session.undo();
  assert_eq!(session.document().group_of(GroupItem::Body(BodyId(1))), Some(id));
}

#[test]
fn a_wrong_kind_is_refused_and_changes_nothing() {
  let session = block_session();
  let sketch = step_id(&session, "Block sketch");
  let result = session.group_things(
    "Mixed",
    GroupKind::Bodies,
    None,
    &[Moved::Item(GroupItem::Sketch(sketch))],
  );
  assert!(result.is_err());
  assert!(session.document().groups().is_empty() && !session.can_undo());
}

#[test]
fn hiding_a_group_hides_everything_inside_including_nested_groups() {
  let session = bracket_session();
  let outer = session
    .group_things("outer", GroupKind::Bodies, None, &[body_moved(&session, 0)])
    .unwrap();
  let inner = session
    .group_things("inner", GroupKind::Bodies, Some(outer), &[body_moved(&session, 1)])
    .unwrap();
  let key = RowKey::UserGroup(outer);
  assert!(session.is_visible(&key));
  session.set_visible(&key, false);
  assert!(session.document().bodies().iter().all(|body| !body.visible));
  assert!(!session.is_visible(&key) && !session.is_visible(&RowKey::UserGroup(inner)));
  assert_eq!(session.undo_label().as_deref(), Some("Hide 'outer'"));
  session.set_visible(&RowKey::UserGroup(inner), true);
  assert!(session.is_visible(&key), "a group shows when anything inside shows");
  session.undo();
  session.undo();
  assert!(session.document().bodies().iter().all(|body| body.visible));
}

#[test]
fn hiding_a_group_of_sketches_hides_its_sketches() {
  let session = block_session();
  let sketch = step_id(&session, "Block sketch");
  let group = session
    .group_things(
      "Sketches",
      GroupKind::Sketches,
      None,
      &[Moved::Item(GroupItem::Sketch(sketch))],
    )
    .unwrap();
  session.set_visible(&RowKey::UserGroup(group), false);
  assert!(!session.is_visible(&RowKey::Step(sketch)));
  session.set_visible(&RowKey::UserGroup(group), true);
  assert!(session.is_visible(&RowKey::Step(sketch)));
}

#[test]
fn moving_things_goes_before_an_item_or_to_the_top() {
  let session = bracket_session();
  let group = session
    .group_things(
      "g",
      GroupKind::Bodies,
      None,
      &[body_moved(&session, 0), body_moved(&session, 1)],
    )
    .unwrap();
  let first = body_moved(&session, 0);
  let second = body_moved(&session, 1);
  session
    .move_things(
      &[second],
      Place {
        to: Some(group),
        index: Some(0),
      },
    )
    .unwrap();
  let members = session.document().group(group).unwrap().members.clone();
  assert_eq!(Moved::Item(members[0]), second);
  session.move_things(&[first], Place { to: None, index: None }).unwrap();
  assert_eq!(session.document().group(group).unwrap().members.len(), 1);
}

fn copy_of(body: BodyId) -> StepKind {
  StepKind::Move(MoveStep {
    bodies: vec![body],
    translation: [
      Expression::new("100 mm").unwrap(),
      Expression::new("0 mm").unwrap(),
      Expression::new("0 mm").unwrap(),
    ],
    rotation: None,
    copy: true,
  })
}

fn add_copy(session: &Session, source: BodyId) {
  session
    .edit("Copy", |document| {
      let step = document.add_step(None, copy_of(source)).map_err(EditError::from)?;
      document
        .add_body(None, BodyKind::Solid { created_by: step })
        .map_err(EditError::from)?;
      Ok(())
    })
    .unwrap();
  assert!(session.wait_idle(LIMIT));
}

#[test]
fn a_body_made_by_an_edit_joins_the_group_of_its_source_and_keeps_it_over_undo_and_redo() {
  let session = block_session();
  let group = session
    .group_things(
      "Parts",
      GroupKind::Bodies,
      None,
      &[Moved::Item(GroupItem::Body(BodyId(1)))],
    )
    .unwrap();
  add_copy(&session, BodyId(1));
  let joined = |session: &Session| {
    let copy = session.document().bodies()[1].id;
    session.document().group_of(GroupItem::Body(copy))
  };
  assert_eq!(joined(&session), Some(group), "joined after the rebuild");
  session.undo();
  assert!(session.wait_idle(LIMIT));
  assert_eq!(session.document().bodies().len(), 1);
  session.redo();
  assert!(session.wait_idle(LIMIT));
  assert_eq!(
    joined(&session),
    Some(group),
    "the redo restores the amended document, so nothing has to be adopted again"
  );
  assert_eq!(session.document().group_of(GroupItem::Body(BODY_ID)), Some(group));
}

const BODY_ID: BodyId = BodyId(1);

#[test]
fn a_loaded_document_keeps_its_membership_as_saved() {
  let session = block_session();
  let group = session
    .group_things(
      "Parts",
      GroupKind::Bodies,
      None,
      &[Moved::Item(GroupItem::Body(BODY_ID))],
    )
    .unwrap();
  let saved = daidalos_model::document::to_json(&session.document()).unwrap();
  let loaded = daidalos_model::document::from_json(&saved).unwrap();
  let other = Session::new();
  other.load_document(loaded);
  assert!(other.wait_idle(LIMIT));
  assert_eq!(other.document().group_of(GroupItem::Body(BODY_ID)), Some(group));
  assert!(other.is_visible(&BODY));
}
