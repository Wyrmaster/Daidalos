//! T-17: undo and redo through document snapshots.

use std::sync::Arc;

use super::support::{parameter, sample_document, sketch_kind};
use crate::document::{Document, StepState};
use crate::expr::Unit;
use crate::history::{DEFAULT_MAX_DEPTH, History, HistoryError};

fn with_parameter(history: &History, value: &str) -> Arc<Document> {
  let mut document = Document::clone(history.document());
  document.set_parameter(parameter("width", value, Unit::Mm)).unwrap();
  Arc::new(document)
}

fn width(history: &History) -> String {
  let found = history.document().parameters().iter().find(|p| p.name == "width");
  found.unwrap().expression.as_str().to_string()
}

fn history() -> History {
  History::new(sample_document())
}

fn set_width(history: &mut History, value: &str) {
  let document = with_parameter(history, value);
  history.commit(format!("width {value}"), document);
}

#[test]
fn undo_and_redo_walk_through_the_edits() {
  let mut h = history();
  set_width(&mut h, "1 mm");
  set_width(&mut h, "2 mm");
  set_width(&mut h, "3 mm");
  assert_eq!(h.undo_label(), Some("width 3 mm"));
  assert_eq!(h.undo().as_deref(), Some("width 3 mm"));
  assert_eq!(width(&h), "2 mm");
  assert_eq!(h.redo_label(), Some("width 3 mm"));
  h.undo();
  h.undo();
  assert_eq!(width(&h), "40 mm");
  assert!(!h.can_undo());
  assert_eq!(h.undo(), None);
  assert_eq!(h.redo().as_deref(), Some("width 1 mm"));
  h.redo();
  h.redo();
  assert_eq!(width(&h), "3 mm");
  assert_eq!(h.redo(), None);
  assert_eq!((h.undo_len(), h.redo_len()), (3, 0));
}

#[test]
fn a_new_commit_clears_redo() {
  let mut h = history();
  set_width(&mut h, "1 mm");
  set_width(&mut h, "2 mm");
  h.undo();
  assert!(h.can_redo());
  set_width(&mut h, "9 mm");
  assert!(!h.can_redo());
  assert_eq!(h.redo(), None);
  assert_eq!(width(&h), "9 mm");
  h.undo();
  assert_eq!(width(&h), "1 mm");
}

#[test]
fn committing_the_same_document_does_nothing() {
  let mut h = history();
  let same = Arc::clone(h.document());
  h.commit("nothing", same);
  assert_eq!(h.undo_len(), 0);
  assert!(!h.is_dirty());
}

#[test]
fn a_group_is_one_undo_step_and_groups_nest() {
  let mut h = history();
  h.begin_group("Move hole");
  set_width(&mut h, "1 mm");
  h.begin_group("inner");
  set_width(&mut h, "2 mm");
  h.end_group().unwrap();
  assert!(h.in_group());
  assert!(!h.can_undo(), "no undo inside a group");
  assert_eq!(h.undo(), None);
  set_width(&mut h, "3 mm");
  h.end_group().unwrap();
  assert!(!h.in_group());
  assert_eq!(h.undo_len(), 1);
  assert_eq!(h.undo().as_deref(), Some("Move hole"));
  assert_eq!(width(&h), "40 mm");
  h.redo();
  assert_eq!(width(&h), "3 mm");
}

#[test]
fn an_empty_group_leaves_no_entry_and_redo_alone() {
  let mut h = history();
  set_width(&mut h, "1 mm");
  h.undo();
  h.begin_group("nothing");
  h.end_group().unwrap();
  assert_eq!(h.undo_len(), 0);
  assert!(h.can_redo());
}

#[test]
fn group_errors_and_cancel() {
  let mut h = history();
  assert_eq!(h.end_group(), Err(HistoryError::NoGroup));
  assert_eq!(h.cancel_group(), Err(HistoryError::NoGroup));
  h.begin_group("g");
  set_width(&mut h, "1 mm");
  h.begin_group("inner");
  set_width(&mut h, "2 mm");
  h.cancel_group().unwrap();
  assert_eq!(width(&h), "40 mm");
  assert!(!h.in_group());
  assert_eq!(h.undo_len(), 0);
  assert!(!h.is_dirty());
}

#[test]
fn edit_commits_on_success_and_not_on_error() {
  let mut h = history();
  let added = h.edit("Add sketch", |document| document.add_step(None, sketch_kind()));
  assert!(added.is_ok());
  assert_eq!(h.document().timeline().len(), 3);
  let failed: Result<(), _> = h.edit("Bad", |document| {
    document.set_step_state(document.timeline()[0].id, StepState::Stale)?;
    document.rename_step(document.timeline()[1].id, " ".into())
  });
  assert!(failed.is_err());
  assert_eq!(h.undo_len(), 1);
  assert_eq!(
    h.document().timeline()[0].state,
    StepState::Ok,
    "the failed edit left no trace"
  );
}

#[test]
fn repeated_edits_with_one_key_merge() {
  let mut h = history();
  for value in ["1 mm", "2 mm", "3 mm"] {
    let document = with_parameter(&h, value);
    h.commit_merging("Drag dimension", "drag:width", document);
  }
  assert_eq!(h.undo_len(), 1);
  assert_eq!(width(&h), "3 mm");
  let other = with_parameter(&h, "4 mm");
  h.commit_merging("Drag other", "drag:other", other);
  assert_eq!(h.undo_len(), 2);
  h.undo();
  assert_eq!(width(&h), "3 mm");
  h.undo();
  assert_eq!(width(&h), "40 mm");
  assert_eq!(h.redo_len(), 2);
}

#[test]
fn a_run_ends_at_undo_seal_save_and_plain_commits() {
  let mut h = history();
  let drag = |h: &mut History, value: &str| {
    let document = with_parameter(h, value);
    h.commit_merging("Drag", "k", document);
  };
  drag(&mut h, "1 mm");
  h.undo();
  drag(&mut h, "2 mm");
  assert_eq!(h.undo_len(), 1, "a run does not continue across an undo");
  drag(&mut h, "3 mm");
  assert_eq!(h.undo_len(), 1);
  h.seal();
  drag(&mut h, "4 mm");
  assert_eq!(h.undo_len(), 2);
  h.mark_saved();
  drag(&mut h, "5 mm");
  assert_eq!(h.undo_len(), 3);
  set_width(&mut h, "6 mm");
  drag(&mut h, "7 mm");
  assert_eq!(h.undo_len(), 5);
}

#[test]
fn dirty_follows_the_saved_state() {
  let mut h = history();
  assert!(!h.is_dirty());
  set_width(&mut h, "1 mm");
  assert!(h.is_dirty());
  h.mark_saved();
  assert!(!h.is_dirty());
  set_width(&mut h, "2 mm");
  assert!(h.is_dirty());
  h.undo();
  assert!(!h.is_dirty(), "back at the saved state");
  h.undo();
  assert!(h.is_dirty());
  h.redo();
  assert!(!h.is_dirty());
  h.redo();
  assert!(h.is_dirty());
}

#[test]
fn a_history_can_start_dirty_and_a_save_cleans_it() {
  let mut h = history();
  h.mark_unsaved();
  assert!(h.is_dirty());
  h.mark_saved();
  assert!(!h.is_dirty());
}

#[test]
fn a_different_edit_after_undo_to_the_saved_state_is_dirty() {
  let mut h = history();
  set_width(&mut h, "1 mm");
  h.mark_saved();
  h.undo();
  set_width(&mut h, "1 mm");
  assert!(h.is_dirty(), "equal text, but not the saved snapshot");
}

#[test]
fn the_depth_is_limited_and_the_saved_point_can_fall_off() {
  let mut h = History::with_max_depth(sample_document(), 3);
  for value in 1..=5 {
    set_width(&mut h, &format!("{value} mm"));
  }
  assert_eq!(h.undo_len(), 3);
  for _ in 0..3 {
    assert!(h.undo().is_some());
  }
  assert_eq!(h.undo(), None);
  assert_eq!(width(&h), "2 mm");
  assert!(h.is_dirty(), "the saved state (the start) is out of reach");
  assert_eq!(History::new(sample_document()).max_depth(), DEFAULT_MAX_DEPTH);
}

#[test]
fn the_depth_can_be_changed_later() {
  let mut h = history();
  for value in 1..=5 {
    set_width(&mut h, &format!("{value} mm"));
  }
  h.undo();
  h.undo();
  h.set_max_depth(2);
  assert_eq!((h.undo_len(), h.redo_len()), (2, 2));
  h.set_max_depth(0);
  assert_eq!((h.max_depth(), h.undo_len(), h.redo_len()), (1, 1, 1));
}

#[test]
fn snapshots_share_the_steps() {
  let mut h = history();
  let first_steps: Vec<_> = h.document().timeline().to_vec();
  set_width(&mut h, "1 mm");
  let edited = h.edit("Suppress", |document| document.set_suppressed(first_steps[1].id, true));
  assert!(edited.is_ok());
  let now = h.document();
  assert!(
    Arc::ptr_eq(&now.timeline()[0], &first_steps[0]),
    "an untouched step is shared"
  );
  assert!(
    !Arc::ptr_eq(&now.timeline()[1], &first_steps[1]),
    "the edited step was copied"
  );
  h.undo();
  assert!(Arc::ptr_eq(&h.document().timeline()[1], &first_steps[1]));
}

#[test]
fn amend_changes_the_state_without_an_entry_or_dirt() {
  let mut h = history();
  set_width(&mut h, "1 mm");
  h.mark_saved();
  let id = h.document().timeline()[0].id;
  h.amend(|document| document.set_step_state(id, StepState::Stale))
    .unwrap();
  assert!(!h.is_dirty());
  assert_eq!(h.undo_len(), 1);
  assert_eq!(h.document().timeline()[0].state, StepState::Stale);
  assert!(
    h.amend(|document| document.set_step_state(crate::document::StepId(99), StepState::Ok))
      .is_err()
  );
}

#[test]
fn cancelling_a_group_brings_the_redo_stack_back() {
  let mut h = history();
  set_width(&mut h, "1 mm");
  set_width(&mut h, "2 mm");
  h.undo();
  h.begin_group("g");
  set_width(&mut h, "9 mm");
  assert_eq!(h.redo_len(), 0);
  h.cancel_group().unwrap();
  assert_eq!(width(&h), "1 mm");
  assert_eq!(h.redo_len(), 1);
  h.redo();
  assert_eq!(width(&h), "2 mm");
}

#[test]
fn redo_respects_the_depth_after_it_shrinks() {
  let mut h = history();
  for value in 1..=4 {
    set_width(&mut h, &format!("{value} mm"));
  }
  h.undo();
  h.undo();
  h.undo();
  h.set_max_depth(2);
  h.redo();
  h.redo();
  assert!(h.undo_len() <= 2);
  assert_eq!(width(&h), "3 mm");
}
