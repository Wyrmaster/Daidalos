//! Tests of the form framework: field checks, dirty state, preview scheduling with a fake clock and a fake backend,
//! the scratch document, and the Extrude form against the real kernel.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use daidalos_kernel::Kernel;
use daidalos_model::document::{Document, StepKind};
use daidalos_model::rebuild::{Engine, Model};

use super::extrude::{DISTANCE, ExtrudeEditor, FLIP, OPERATION, PROFILE, SYMMETRIC, TARGET};
use super::field::RefValue;
use super::preview::{DEBOUNCE_MS, EnginePreview, PreviewStatus};
use super::profiles::profiles_of;
use super::session::{FieldStatus, FormMode, FormSession};
use crate::session::Session;
use crate::tools::tool::fake::{FakeBackend, FakeJobState};
use crate::viewport::demo::{build_demo, build_demo_with_engine};

fn sketch_document() -> Arc<Document> {
  Arc::clone(build_demo("sketch").unwrap().document())
}

fn fake_form() -> (Rc<FormSession>, Rc<FakeBackend>) {
  let backend = Rc::new(FakeBackend::default());
  let form = FormSession::new(
    Rc::new(ExtrudeEditor),
    sketch_document(),
    FormMode::Create,
    Rc::clone(&backend) as Rc<dyn super::preview::PreviewBackend>,
  )
  .unwrap();
  (form, backend)
}

fn status_of(form: &FormSession, id: &str) -> FieldStatus {
  form
    .view()
    .fields
    .into_iter()
    .find(|field| field.id == id)
    .unwrap()
    .status
}

// ----- the fields -----

#[test]
fn a_new_extrude_form_starts_valid_with_the_only_profile_selected() {
  let (form, _) = fake_form();
  let view = form.view();
  assert!(view.can_confirm, "{view:?}");
  assert_eq!(status_of(&form, DISTANCE), FieldStatus::Value("10 mm".into()));
  assert_eq!(form.values().refs(PROFILE).len(), 1);
  assert!(!form.is_dirty());
}

#[test]
fn the_fields_report_their_problems_and_confirm_needs_none() {
  let (form, _) = fake_form();
  form.set_text(DISTANCE, "");
  assert!(matches!(status_of(&form, DISTANCE), FieldStatus::Missing(_)));
  assert!(!form.view().can_confirm);
  form.set_text(DISTANCE, "5 +");
  assert!(matches!(
    status_of(&form, DISTANCE),
    FieldStatus::Error { span: Some(_), .. }
  ));
  form.set_text(DISTANCE, "depth");
  assert!(matches!(&status_of(&form, DISTANCE), FieldStatus::Error { message, .. } if message.contains("depth")));
  form.set_text(DISTANCE, "height * 2");
  assert_eq!(status_of(&form, DISTANCE), FieldStatus::Value("10 mm".into()));
  assert!(form.view().can_confirm);
  assert!(form.confirm().is_ok());
  form.set_refs(PROFILE, Vec::new());
  assert!(matches!(status_of(&form, PROFILE), FieldStatus::Missing(text) if text.contains("profile")));
  assert!(form.confirm().is_err());
}

#[test]
fn the_target_body_is_only_asked_for_when_the_operation_needs_one() {
  let (form, _) = fake_form();
  let visible = |form: &FormSession| {
    form
      .view()
      .fields
      .iter()
      .find(|field| field.id == TARGET)
      .unwrap()
      .visible
  };
  assert!(!visible(&form));
  form.set_choice(OPERATION, 2);
  assert!(visible(&form));
  assert!(matches!(status_of(&form, TARGET), FieldStatus::Missing(_)));
  assert!(!form.view().can_confirm);
  form.set_choice(OPERATION, 0);
  assert!(form.view().can_confirm);
}

#[test]
fn dirty_state_follows_the_values() {
  let (form, _) = fake_form();
  form.set_text(DISTANCE, "12 mm");
  assert!(form.is_dirty());
  form.set_text(DISTANCE, "10 mm");
  assert!(!form.is_dirty());
  form.set_bool(SYMMETRIC, true);
  assert!(form.is_dirty());
}

#[test]
fn observers_hear_about_changes_but_not_about_nothing() {
  let (form, _) = fake_form();
  let heard = Rc::new(std::cell::Cell::new(0));
  let counter = Rc::clone(&heard);
  form.connect(move || counter.set(counter.get() + 1));
  form.set_text(DISTANCE, "11 mm");
  form.set_text(DISTANCE, "11 mm");
  assert_eq!(heard.get(), 1);
}

// ----- the preview schedule -----

#[test]
fn the_first_preview_starts_at_once_and_later_edits_wait_for_the_pause() {
  let (form, backend) = fake_form();
  form.tick(DEBOUNCE_MS);
  assert_eq!(backend.started.borrow().len(), 1);
  assert_eq!(form.preview_status(), PreviewStatus::Running);
  form.set_text(DISTANCE, "11 mm");
  form.tick(DEBOUNCE_MS + 100);
  assert_eq!(backend.started.borrow().len(), 1, "still inside the pause");
  form.tick(DEBOUNCE_MS + 149);
  assert_eq!(backend.started.borrow().len(), 1);
  form.tick(DEBOUNCE_MS + 150);
  assert_eq!(backend.started.borrow().len(), 2);
}

#[test]
fn a_newer_edit_supersedes_the_running_preview_and_a_burst_makes_one_rebuild() {
  let (form, backend) = fake_form();
  form.tick(200);
  let first = Rc::clone(&backend.started.borrow()[0]);
  form.set_text(DISTANCE, "11 mm");
  assert_eq!(first.get(), FakeJobState::Cancelled);
  for (now, text) in [(210, "12 mm"), (230, "13 mm"), (250, "14 mm")] {
    form.tick(now);
    form.set_text(DISTANCE, text);
  }
  form.tick(399);
  assert_eq!(backend.started.borrow().len(), 1);
  form.tick(400);
  assert_eq!(backend.started.borrow().len(), 2);
  assert_eq!(form.preview_counts(), (2, 1));
}

#[test]
fn a_finished_preview_marks_the_form_ready_and_an_invalid_form_has_no_preview() {
  let (form, backend) = fake_form();
  form.tick(200);
  backend.started.borrow()[0].set(FakeJobState::Finished);
  assert!(form.tick(210));
  assert_eq!(form.preview_status(), PreviewStatus::Ready);
  form.set_text(DISTANCE, "");
  form.tick(500);
  assert_eq!(form.preview_status(), PreviewStatus::Idle);
  assert_eq!(backend.started.borrow().len(), 1, "no rebuild for an invalid form");
}

#[test]
fn a_closed_form_ignores_edits_and_the_clock() {
  let (form, backend) = fake_form();
  form.tick(200);
  form.close();
  form.set_text(DISTANCE, "99 mm");
  assert!(!form.tick(1000));
  assert_eq!(backend.started.borrow().len(), 1);
  assert_eq!(backend.started.borrow()[0].get(), FakeJobState::Cancelled);
  assert!(!form.view().can_confirm);
}

// ----- the real kernel -----

fn wait_for_preview(form: &FormSession) {
  let started = Instant::now();
  let mut now = 1000;
  while !matches!(form.preview_status(), PreviewStatus::Ready | PreviewStatus::Failed(_)) {
    assert!(
      started.elapsed() < Duration::from_secs(60),
      "the preview did not finish"
    );
    form.tick(now);
    now += 20;
    std::thread::sleep(Duration::from_millis(5));
  }
}

fn volume(model: &Model, id: daidalos_model::document::BodyId) -> f64 {
  let kernel = Kernel::lock();
  model.measure(&kernel, id).unwrap().volume.unwrap()
}

fn real_form(document: Arc<Document>, mode: FormMode) -> Rc<FormSession> {
  let backend = Rc::new(EnginePreview::new(Engine::new()));
  FormSession::new(Rc::new(ExtrudeEditor), document, mode, backend).unwrap()
}

#[test]
fn the_preview_of_the_extrude_has_the_analytic_volume_and_leaves_the_real_document_alone() {
  let (model, engine) = build_demo_with_engine("sketch").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let before = session.document();
  let form = real_form(session.document(), FormMode::Create);
  form.set_text(DISTANCE, "7 mm");
  wait_for_preview(&form);
  let preview = form.preview_model().expect("a preview model");
  assert_eq!(preview.bodies().len(), 1);
  let id = *preview.bodies().keys().next().unwrap();
  assert!((volume(&preview, id) - 40.0 * 20.0 * 7.0).abs() < 1e-3);
  assert!(
    Arc::ptr_eq(&before, &session.document()),
    "the document is the same one"
  );
  assert!(!session.can_undo() && !session.is_dirty(), "the history is untouched");
  assert!(
    session.model().unwrap().bodies().is_empty(),
    "the real model has no body"
  );
  form.close();
  assert!(Arc::ptr_eq(&before, &session.document()));
}

#[test]
fn a_kernel_error_in_the_preview_is_shown_in_the_form_and_blocks_ok() {
  let form = real_form(sketch_document(), FormMode::Create);
  form.set_text(DISTANCE, "0 mm");
  wait_for_preview(&form);
  assert!(matches!(form.preview_status(), PreviewStatus::Failed(message) if !message.is_empty()));
  assert!(form.preview_model().is_none());
  assert!(!form.view().can_confirm);
  form.set_text(DISTANCE, "3 mm");
  wait_for_preview(&form);
  assert!(form.view().can_confirm);
}

#[test]
fn ok_commits_one_undo_step_and_undo_removes_the_body() {
  let (model, engine) = build_demo_with_engine("sketch").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let form = real_form(session.document(), FormMode::Create);
  form.set_text(DISTANCE, "height * 2");
  form.set_bool(SYMMETRIC, true);
  let command = form.confirm().unwrap();
  assert_eq!(command.label(), "Extrude");
  command.execute(&session).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Extrude"));
  assert_eq!(session.document().bodies().len(), 1);
  wait_idle(&session);
  let committed = session.model().unwrap();
  let id = *committed.bodies().keys().next().unwrap();
  assert!((volume(&committed, id) - 40.0 * 20.0 * 10.0).abs() < 1e-3);
  assert_eq!(session.document().timeline().len(), 2);
  session.undo();
  wait_idle(&session);
  assert!(session.document().bodies().is_empty());
  assert_eq!(session.document().timeline().len(), 1);
  assert!(session.model().unwrap().bodies().is_empty());
}

fn wait_idle(session: &Session) {
  let started = Instant::now();
  while session.poll() {
    assert!(
      started.elapsed() < Duration::from_secs(60),
      "the rebuild did not finish"
    );
    std::thread::sleep(Duration::from_millis(5));
  }
}

#[test]
fn editing_a_step_loads_its_values_and_replaces_its_inputs() {
  let (model, engine) = build_demo_with_engine("block").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let step = session
    .document()
    .timeline()
    .iter()
    .find(|step| matches!(step.kind, StepKind::Extrude(_)))
    .unwrap()
    .id;
  let form = real_form(session.document(), FormMode::Edit(step));
  assert_eq!(form.values().text(DISTANCE), "height");
  assert!(!form.values().flag(FLIP));
  form.set_text(DISTANCE, "9 mm");
  form.set_bool(FLIP, true);
  form.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Edit Extrude"));
  let edited = FormSession::new(
    Rc::new(ExtrudeEditor),
    session.document(),
    FormMode::Edit(step),
    Rc::new(EnginePreview::new(Engine::new())),
  )
  .unwrap();
  assert_eq!(edited.values().text(DISTANCE), "9 mm");
  assert!(edited.values().flag(FLIP), "a flipped distance loads as the toggle");
}

#[test]
fn an_extrusion_cannot_change_between_new_body_and_join_while_editing() {
  let (model, engine) = build_demo_with_engine("block").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let step = session.document().timeline().last().unwrap().id;
  let form = real_form(session.document(), FormMode::Edit(step));
  form.set_choice(OPERATION, 1);
  form.set_refs(TARGET, vec![RefValue::Body(session.document().bodies()[0].id)]);
  let error = form.confirm().unwrap().execute(&session).unwrap_err();
  assert!(error.0.contains("Delete the feature"), "{error}");
  assert!(!session.can_undo());
}

#[test]
fn a_cut_needs_its_target_and_leaves_the_target_in_the_preview() {
  let (model, engine) = build_demo_with_engine("block").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let mut document = Document::clone(&session.document());
  // A second sketch to cut with, drawn like the first.
  let sketch = session.document().timeline()[0].kind.clone();
  document.add_step(Some("Cutter".into()), sketch).unwrap();
  let form = real_form(Arc::new(document.clone()), FormMode::Create);
  let cutter = profiles_of(&document)
    .into_iter()
    .find(|info| info.sketch_name == "Cutter")
    .unwrap();
  form.set_refs(PROFILE, vec![RefValue::Profile(cutter.reference)]);
  form.set_text(DISTANCE, "2 mm");
  form.set_choice(OPERATION, 2);
  assert!(form.confirm().is_err(), "the target is missing");
  form.set_refs(TARGET, vec![RefValue::Body(document.bodies()[0].id)]);
  wait_for_preview(&form);
  let preview = form.preview_model().unwrap();
  assert_eq!(preview.bodies().len(), 1);
  let id = *preview.bodies().keys().next().unwrap();
  assert!((volume(&preview, id) - (40.0 * 20.0 * 5.0 - 40.0 * 20.0 * 2.0)).abs() < 1e-3);
}

#[test]
fn a_form_notices_when_the_document_changed_under_it() {
  let (model, engine) = build_demo_with_engine("sketch").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let form = real_form(session.document(), FormMode::Create);
  assert!(form.is_based_on(&session.document()));
  let key = crate::session::RowKey::Step(session.document().timeline()[0].id);
  session.rename(&key, "Renamed").unwrap();
  assert!(
    !form.is_based_on(&session.document()),
    "an edit makes the open dialog stale"
  );
  let later = real_form(session.document(), FormMode::Create);
  session.undo();
  assert!(
    !later.is_based_on(&session.document()),
    "so does an undo while a dialog is open"
  );
}

#[test]
fn the_operation_is_fixed_while_editing_and_free_when_creating() {
  let (form, _) = fake_form();
  assert_eq!(form.locked(OPERATION), None);
  let block = build_demo("block").unwrap();
  let step = block.document().timeline().last().unwrap().id;
  let editing = FormSession::new(
    Rc::new(ExtrudeEditor),
    Arc::clone(block.document()),
    FormMode::Edit(step),
    Rc::new(FakeBackend::default()),
  )
  .unwrap();
  assert!(editing.locked(OPERATION).is_some());
  assert_eq!(editing.locked(DISTANCE), None);
}

#[test]
fn a_value_outside_the_range_of_the_field_is_an_error() {
  let (form, _) = fake_form();
  form.set_text(DISTANCE, "1000000000000 mm");
  assert!(matches!(status_of(&form, DISTANCE), FieldStatus::Error { message, .. } if message.contains("range")));
  assert!(!form.view().can_confirm);
}

#[test]
fn flip_direction_is_a_field_of_the_step_and_not_part_of_the_expression() {
  let (form, _) = fake_form();
  form.set_bool(FLIP, true);
  let document = {
    let mut document = Document::clone(&sketch_document());
    let command = form.confirm().unwrap();
    command.run_on(&mut document).unwrap();
    document
  };
  let StepKind::Extrude(step) = &document.timeline().last().unwrap().kind else {
    panic!("an extrusion");
  };
  assert!(step.reverse);
  let daidalos_model::document::Extent::Distance { distance } = &step.extent else {
    panic!("a distance");
  };
  assert_eq!(distance.as_str(), "10 mm");
}

#[test]
fn the_first_preview_on_a_fork_of_the_session_engine_runs_only_the_new_step() {
  let (model, engine) = build_demo_with_engine("sketch").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let backend = Rc::new(EnginePreview::new(session.fork_engine()));
  let form = FormSession::new(Rc::new(ExtrudeEditor), session.document(), FormMode::Create, backend).unwrap();
  wait_for_preview(&form);
  let preview = form.preview_model().unwrap();
  assert_eq!(preview.stats().executed.len(), 1, "{:?}", preview.stats());
  assert_eq!(preview.stats().reused, 1, "the sketch came from the session's cache");
}
