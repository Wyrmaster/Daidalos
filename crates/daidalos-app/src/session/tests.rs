use std::cell::RefCell;
use std::time::{Duration, Instant};

use daidalos_model::document::{BodyId, StepId, StepState};

use super::*;
use crate::viewport::demo::build_demo_with_engine;

const LIMIT: Duration = Duration::from_secs(60);

pub(super) trait WaitIdle {
  /// Polls (blocking) until no rebuild runs or waits, or `limit` has passed; returns whether it is idle.
  fn wait_idle(&self, limit: Duration) -> bool;
}

impl WaitIdle for Session {
  fn wait_idle(&self, limit: Duration) -> bool {
    let started = Instant::now();
    while self.poll() {
      if started.elapsed() > limit {
        return false;
      }
      std::thread::sleep(Duration::from_millis(5));
    }
    true
  }
}
const BODY: RowKey = RowKey::Body(BodyId(1));

/// A session with the one-block demo, built and loaded.
pub(super) fn block_session() -> Rc<Session> {
  let (model, engine) = build_demo_with_engine("block").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  session
}

pub(super) fn step_id(session: &Session, name: &str) -> StepId {
  session
    .document()
    .timeline()
    .iter()
    .find(|step| step.name == name)
    .unwrap_or_else(|| panic!("no step '{name}'"))
    .id
}

fn state_of(session: &Session, name: &str) -> StepState {
  session.document().step(step_id(session, name)).unwrap().state.clone()
}

fn recorded(session: &Session) -> Rc<RefCell<Vec<Change>>> {
  let changes = Rc::new(RefCell::new(Vec::new()));
  let sink = Rc::clone(&changes);
  session.connect(move |_, change| sink.borrow_mut().push(change));
  changes
}

#[test]
fn a_loaded_demo_has_its_model_and_a_clean_history() {
  let session = block_session();
  assert!(session.model().is_some_and(|model| model.is_complete()));
  assert!(!session.can_undo() && !session.can_redo() && !session.is_dirty());
  assert_eq!(session.document().bodies().len(), 1);
  assert!(session.view().is_visible(&BODY));
}

#[test]
fn a_rename_goes_through_the_history_and_can_be_undone() {
  let session = block_session();
  session.rename(&BODY, "Plate").unwrap();
  assert_eq!(session.name_of(&BODY).as_deref(), Some("Plate"));
  assert!(session.can_undo() && session.is_dirty());
  assert_eq!(session.undo_label().as_deref(), Some("Rename to 'Plate'"));
  assert!(session.undo().is_some());
  assert_eq!(session.name_of(&BODY).as_deref(), Some("Block"));
  assert!(session.can_redo());
  session.redo();
  assert_eq!(session.name_of(&BODY).as_deref(), Some("Plate"));
  assert!(session.wait_idle(LIMIT));
  assert!(session.model().is_some_and(|model| model.is_complete()));
}

#[test]
fn a_rename_that_the_document_refuses_changes_nothing_and_says_why() {
  let session = block_session();
  let sketch = RowKey::Step(step_id(&session, "Block sketch"));
  let error = session.rename(&sketch, "Block extrude").unwrap_err();
  assert!(error.0.contains("already in use"), "{error}");
  assert!(session.rename(&BODY, "").unwrap_err().0.contains("empty"));
  assert!(session.rename(&BODY, " padded ").is_err());
  assert!(session.check_rename(&BODY, "Fine").is_ok());
  assert!(!session.can_undo(), "refused edits leave no undo entry");
  session.rename(&BODY, "Block").unwrap();
  assert!(!session.can_undo(), "the same name is no edit");
}

#[test]
fn parameters_are_renamed_unless_something_uses_them() {
  let session = block_session();
  let spare = RowKey::Parameter("spare".into());
  let height = RowKey::Parameter("height".into());
  assert!(
    session
      .rename(&height, "h")
      .unwrap_err()
      .0
      .contains("is used by Block extrude")
  );
  session.rename(&spare, "unused").unwrap();
  assert!(
    session
      .document()
      .parameters()
      .iter()
      .any(|parameter| parameter.name == "unused")
  );
  session.undo();
  assert!(
    session
      .document()
      .parameters()
      .iter()
      .any(|parameter| parameter.name == "spare")
  );
}

#[test]
fn suppressing_a_step_rebuilds_and_stores_the_states() {
  let session = block_session();
  let sketch = RowKey::Step(step_id(&session, "Block sketch"));
  let changes = recorded(&session);
  session.set_suppressed(&sketch, true).unwrap();
  assert_eq!(state_of(&session, "Block sketch"), StepState::Suppressed);
  assert!(session.is_rebuilding());
  assert!(session.wait_idle(LIMIT));
  assert!(
    matches!(state_of(&session, "Block extrude"), StepState::Error(_)),
    "the extrude lost its sketch"
  );
  assert!(changes.borrow().contains(&Change::States) && changes.borrow().contains(&Change::Model));
  assert!(session.is_suppressed(&sketch));
  assert!(session.undo().is_some());
  assert!(session.wait_idle(LIMIT));
  assert_eq!(state_of(&session, "Block extrude"), StepState::Ok);
  assert_eq!(state_of(&session, "Block sketch"), StepState::Ok);
}

#[test]
fn suppressing_a_body_suppresses_the_step_that_made_it() {
  let session = block_session();
  session.set_suppressed(&BODY, true).unwrap();
  assert_eq!(state_of(&session, "Block extrude"), StepState::Suppressed);
  assert!(
    session
      .undo_label()
      .is_some_and(|label| label.contains("Block extrude"))
  );
  assert!(
    session
      .set_suppressed(&RowKey::Parameter("spare".into()), true)
      .is_err()
  );
}

#[test]
fn deleting_a_step_names_and_flags_its_dependents() {
  let session = block_session();
  let sketch = RowKey::Step(step_id(&session, "Block sketch"));
  let plan = session.delete_plan(&sketch).unwrap();
  assert_eq!(plan.what, "Step 'Block sketch'");
  assert_eq!(plan.dependents, vec!["Block extrude".to_string()]);
  let flagged = session.delete(&sketch).unwrap();
  assert_eq!(flagged, vec!["Block extrude".to_string()]);
  assert!(matches!(state_of(&session, "Block extrude"), StepState::Error(message) if message.contains("deleted")));
  assert!(session.undo().is_some());
  assert!(session.document().step(step_id(&session, "Block sketch")).is_some());
}

#[test]
fn deleting_a_body_deletes_its_step_and_a_parameter_just_goes() {
  let session = block_session();
  let plan = session.delete_plan(&BODY).unwrap();
  assert!(plan.notes.iter().any(|note| note.contains("Block extrude")));
  session.delete(&BODY).unwrap();
  assert!(session.document().bodies().is_empty());
  assert!(session.delete(&RowKey::Parameter("spare".into())).is_ok());
  assert!(session.delete(&RowKey::Group(Group::Bodies)).is_err());
  assert!(session.delete_plan(&RowKey::Group(Group::Bodies)).is_none());
}

#[test]
fn hiding_a_body_is_an_undoable_edit_without_a_rebuild() {
  let session = block_session();
  let changes = recorded(&session);
  session.set_visible(&BODY, false);
  assert!(!session.is_visible(&BODY));
  assert_eq!(session.hidden_bodies(), vec![BodyId(1)]);
  assert_eq!(session.undo_label().as_deref(), Some("Hide 'Block'"));
  assert!(session.is_dirty() && !session.is_rebuilding(), "no rebuild for a flag");
  assert_eq!(*changes.borrow(), vec![Change::Document]);
  session.set_visible(&BODY, false);
  assert_eq!(changes.borrow().len(), 1, "no change, no entry");
  assert!(
    !daidalos_model::mesh::ExportGroup::visible(&session.document())
      .bodies
      .contains(&BodyId(1))
  );
  session.undo();
  assert!(session.is_visible(&BODY) && session.hidden_bodies().is_empty());
  session.redo();
  assert!(!session.is_visible(&BODY));
  session.show_all();
  assert!(session.is_visible(&BODY));
  assert_eq!(session.undo_label().as_deref(), Some("Show all"));
}

#[test]
fn sketches_are_view_state_and_show_only_covers_bodies_and_sketches() {
  let session = block_session();
  let sketch = RowKey::Step(step_id(&session, "Block sketch"));
  session.set_visible(&sketch, false);
  assert!(!session.is_visible(&sketch));
  assert!(
    !session.can_undo() && !session.is_dirty(),
    "a sketch has no flag in the document"
  );
  session.show_only(&sketch);
  assert!(session.is_visible(&sketch) && !session.is_visible(&BODY));
  session.show_all();
  assert!(session.is_visible(&BODY) && session.is_visible(&sketch));
}

#[test]
fn a_deleted_item_keeps_its_view_state_for_the_undo() {
  let session = block_session();
  let sketch = RowKey::Step(step_id(&session, "Block sketch"));
  session.set_visible(&sketch, false);
  session.set_focus(Some(sketch.clone()));
  session
    .delete(&RowKey::Step(step_id(&session, "Block extrude")))
    .unwrap();
  session.delete(&sketch).unwrap();
  session.undo();
  assert!(!session.is_visible(&sketch), "it comes back hidden");
  assert_eq!(session.view().focus, Some(sketch));
}

#[test]
fn a_cancelled_rebuild_waits_for_retry_or_the_next_edit() {
  let session = block_session();
  session.rename(&BODY, "One").unwrap();
  session.rename(&BODY, "Two").unwrap();
  session.cancel_rebuild();
  while session.is_rebuilding() {
    session.poll();
    std::thread::sleep(Duration::from_millis(5));
  }
  assert!(session.is_cancelled(), "wanted but paused");
  session.retry();
  assert!(!session.is_cancelled() && session.wait_idle(LIMIT));
  assert!(session.model().is_some_and(|model| model.is_complete()));
  session.rename(&BODY, "Three").unwrap();
  session.rename(&BODY, "Four").unwrap();
  session.cancel_rebuild();
  session.rename(&BODY, "Five").unwrap();
  assert!(!session.is_cancelled(), "an edit starts the rebuild again");
  assert!(session.wait_idle(LIMIT));
}

#[test]
fn an_edit_during_a_rebuild_ends_with_a_model_of_the_newest_document() {
  let session = block_session();
  session.rename(&BODY, "One").unwrap();
  session.rename(&BODY, "Two").unwrap();
  session.set_suppressed(&BODY, true).unwrap();
  assert!(session.wait_idle(LIMIT));
  let model = session.model().unwrap();
  assert!(
    model.bodies().is_empty(),
    "the body step is suppressed in the newest document"
  );
  assert_eq!(session.name_of(&BODY).as_deref(), Some("Two"));
}

#[test]
fn loading_a_document_resets_history_and_view() {
  let session = block_session();
  session.rename(&BODY, "Plate").unwrap();
  session.set_focus(Some(RowKey::Parameter("spare".into())));
  session.load_document(Document::new());
  assert!(!session.can_undo() && session.model().is_none());
  assert_eq!(session.view().focus, None);
  assert!(session.wait_idle(LIMIT));
  assert!(session.model().is_some_and(|model| model.bodies().is_empty()));
}

#[test]
fn observers_may_read_the_session() {
  let session = block_session();
  let seen = Rc::new(Cell::new(0));
  let counter = Rc::clone(&seen);
  session.connect(move |session, _| counter.set(counter.get() + session.document().bodies().len()));
  session.set_visible(&BODY, false);
  assert_eq!(seen.get(), 1);
}

fn solids_session() -> Rc<Session> {
  let (model, engine) = build_demo_with_engine("solids").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  session
}

fn names(session: &Session) -> Vec<String> {
  session
    .document()
    .timeline()
    .iter()
    .map(|step| step.name.clone())
    .collect()
}

#[test]
fn the_rollback_marker_is_an_undoable_edit_that_rebuilds_up_to_it() {
  let session = block_session();
  let sketch = step_id(&session, "Block sketch");
  assert_eq!(session.rollback(), None);
  session.set_rollback(None).unwrap();
  assert!(!session.can_undo(), "the marker is already at the end");
  session.set_rollback(Some(sketch)).unwrap();
  assert_eq!(session.rollback(), Some(sketch));
  assert_eq!(session.undo_label().as_deref(), Some("Roll back to 'Block sketch'"));
  assert!(session.wait_idle(LIMIT));
  assert!(session.model().is_some_and(|model| model.bodies().is_empty()));
  session.set_rollback(None).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Roll forward to the end"));
  assert!(session.wait_idle(LIMIT));
  assert_eq!(session.model().map(|model| model.bodies().len()), Some(1));
  session.undo();
  assert_eq!(session.rollback(), Some(sketch));
  assert!(session.set_rollback(Some(StepId(999))).is_err());
  session.set_rollback(None).unwrap();
  let extrude = step_id(&session, "Block extrude");
  let entries = session.undo_label();
  session.set_rollback(Some(extrude)).unwrap();
  assert_eq!(session.rollback(), None, "the marker on the last step is the end");
  assert_eq!(session.undo_label(), entries, "and makes no undo entry");
}

#[test]
fn a_step_is_moved_where_its_dependencies_allow() {
  let session = solids_session();
  let before = names(&session);
  let (base, plane, top) = (
    step_id(&session, "Base sketch"),
    step_id(&session, "Top plane"),
    step_id(&session, "Top sketch"),
  );
  let error = session.check_move(top, 4).unwrap_err();
  assert!(error.contains("Top plane"), "{error}");
  assert!(session.move_step(top, 4).is_err());
  assert_eq!(names(&session), before);
  assert!(!session.can_undo());
  session.move_step(plane, 4).unwrap();
  assert!(!session.can_undo(), "moving a step where it is changes nothing");
  assert!(session.check_move(base, 3).is_ok());
  session.move_step(base, 3).unwrap();
  assert_eq!(names(&session)[3], "Base sketch");
  assert_eq!(session.undo_label().as_deref(), Some("Move 'Base sketch'"));
  session.undo();
  assert_eq!(names(&session), before);
  assert!(session.move_step(StepId(999), 0).is_err());
}

#[test]
fn editing_the_parameters_is_one_undo_step() {
  use crate::parameters::draft;
  let session = block_session();
  let before = session.document().parameters().to_vec();
  let mut drafts = draft::drafts_of(&session.document());
  drafts.push(draft::Draft::blank());
  drafts[0].expression = "7 mm".into();
  let last = drafts.len() - 1;
  drafts[last].name = "extra".into();
  drafts[last].expression = "2 * 3 mm".into();
  session
    .edit("Edit parameters", |document| draft::apply(document, &drafts))
    .unwrap();
  assert_eq!(session.document().parameters().len(), before.len() + 1);
  assert_eq!(session.undo_label().as_deref(), Some("Edit parameters"));
  session.undo();
  assert_eq!(session.document().parameters(), before);
  assert!(!session.can_undo());
  session.redo();
  assert_eq!(session.document().parameters().len(), before.len() + 1);
}

/// A document that imports the STEP file stored as `asset`, and the store holding `bytes` under that name.
fn import_of(asset: &str, bytes: Vec<u8>) -> (Document, AssetStore) {
  let mut document = Document::new();
  document.import_step_body("Imported", asset.to_string()).unwrap();
  let assets = AssetStore::new();
  assets.insert(asset, bytes);
  (document, assets)
}

#[test]
fn loading_a_project_replaces_the_engine_and_the_assets_and_resets_the_history() {
  let step = b"not read by this test".to_vec();
  let (document, assets) = import_of("part.step", step.clone());
  let session = block_session();
  session.rename(&BODY, "Plate").unwrap();
  assert!(session.is_dirty() && session.can_undo());
  session.load_project(document.clone(), assets, false);
  assert!(
    !session.is_dirty() && !session.can_undo(),
    "a loaded project is clean and has no history"
  );
  assert_eq!(session.assets().get("part.step"), Some(step));
  assert!(session.wait_idle(LIMIT), "the rebuild runs with the new engine");
  session.load_project(Document::new(), AssetStore::new(), false);
  assert!(session.assets().get("part.step").is_none(), "the old assets are gone");
}

#[test]
fn a_recovered_project_is_loaded_as_unsaved() {
  let session = block_session();
  session.load_project(Document::new(), AssetStore::new(), true);
  assert!(session.is_dirty());
  assert!(!session.can_undo(), "there is nothing to undo in a loaded copy");
  session.mark_saved();
  assert!(!session.is_dirty());
}

#[test]
fn saving_marks_the_document_clean_and_tells_the_observers() {
  let session = block_session();
  session.rename(&BODY, "Plate").unwrap();
  assert!(session.is_dirty());
  let changes = recorded(&session);
  session.mark_saved();
  assert!(!session.is_dirty());
  assert!(session.can_undo(), "saving keeps the history");
  assert!(changes.borrow().contains(&Change::Saved));
}

#[test]
fn only_a_finished_rebuild_of_the_current_document_gives_a_model_to_save() {
  let session = block_session();
  assert!(session.current_model().is_some(), "a built document");
  session.rename(&BODY, "One").unwrap();
  session.rename(&BODY, "Two").unwrap();
  assert!(session.current_model().is_none(), "a rebuild runs or waits");
  session.cancel_rebuild();
  while session.is_rebuilding() {
    session.poll();
    std::thread::sleep(Duration::from_millis(5));
  }
  assert!(session.is_cancelled());
  assert!(
    session.current_model().is_none(),
    "a cancelled rebuild leaves the old model out of date"
  );
  session.retry();
  assert!(session.wait_idle(LIMIT));
  assert!(session.current_model().is_some());
  session.load_document(Document::new());
  assert!(
    session.current_model().is_none(),
    "the model of the previous document is gone"
  );
}

#[test]
fn stopping_the_workers_ends_the_running_rebuild_and_the_replaced_ones() {
  let session = block_session();
  // An edit starts a rebuild; replacing the document at once retires it (its thread may still be running).
  session.rename(&BODY, "Plate").unwrap();
  let (model, _engine) = build_demo_with_engine("block").unwrap();
  session.load_project(
    daidalos_model::document::Document::clone(model.document()),
    daidalos_io::import::AssetStore::new(),
    false,
  );
  assert!(session.is_rebuilding());
  let waited = session.stop_workers();
  assert!(waited >= 1, "the rebuild of the loaded project was waited for");
  assert!(!session.is_rebuilding(), "nothing is running or waiting afterwards");
  assert_eq!(session.stop_workers(), 0, "a second call finds nothing to wait for");
}

#[test]
fn the_serial_moves_with_edits_but_not_with_stored_states() {
  let session = block_session();
  let before = session.serial();
  session.rename(&BODY, "Plate").unwrap();
  assert_eq!(session.serial(), before + 1);
  assert!(session.wait_idle(LIMIT));
  assert_eq!(
    session.serial(),
    before + 1,
    "a finished rebuild does not count as an edit"
  );
}

#[test]
fn a_demo_does_not_inherit_the_files_of_the_previous_project() {
  let session = block_session();
  session.assets().insert("old.stl", vec![1, 2, 3]);
  let (model, engine) = build_demo_with_engine("block").unwrap();
  session.load_built(engine, model);
  assert!(session.assets().is_empty());
}

#[test]
fn hiding_a_body_while_an_import_is_prepared_is_not_silently_reverted() {
  let session = block_session();
  let started = session.serial();
  session.set_visible(&BODY, false);
  assert_ne!(
    session.serial(),
    started,
    "a visibility edit counts as a change of the document"
  );
  assert!(session.wait_idle(LIMIT));
  assert!(
    session.model().is_some_and(|model| model.is_complete()),
    "the model is still adopted"
  );
}
