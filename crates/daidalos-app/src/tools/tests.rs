//! The Extrude tool end to end on the demo document, through the controller with a host that runs commands on a real
//! session (no GTK): open the dialog, edit, preview, confirm, undo; cancel; a step the kernel refuses.

use std::rc::Rc;
use std::time::{Duration, Instant};

use daidalos_kernel::Kernel;
use daidalos_model::document::StepState;

use super::builtin::extrude_tool;
use super::event::{Modifiers, ToolEvent, ToolKey};
use super::failure::FailureWatcher;
use super::tool::fake::FakeHost;
use super::tool::{ToolController, ToolState};
use crate::forms::extrude::{DISTANCE, SYMMETRIC};
use crate::forms::preview::{EnginePreview, PreviewStatus};
use crate::forms::session::{FormSession, Request};
use crate::session::Session;
use crate::viewport::demo::build_demo_with_engine;

struct Rig {
  session: Rc<Session>,
  host: FakeHost,
  controller: ToolController,
  now: u64,
}

impl Rig {
  fn new() -> Self {
    let (model, engine) = build_demo_with_engine("sketch").unwrap();
    let session = Session::new();
    session.load_built(engine, model);
    let mut host = FakeHost::new(daidalos_model::document::Document::new());
    host.session = Some(Rc::clone(&session));
    Self {
      session,
      host,
      controller: ToolController::new(),
      now: 1000,
    }
  }

  fn form(&self) -> Rc<FormSession> {
    Rc::clone(self.host.form.as_ref().expect("the form is open"))
  }

  fn tick(&mut self) {
    self.now += 20;
    self.controller.tick(self.now, &mut self.host);
  }

  /// Ticks until the preview has an answer.
  fn wait_for_preview(&mut self) {
    let started = Instant::now();
    let form = self.form();
    while !matches!(form.preview_status(), PreviewStatus::Ready | PreviewStatus::Failed(_)) {
      assert!(started.elapsed() < Duration::from_secs(60), "no preview");
      self.tick();
      std::thread::sleep(Duration::from_millis(5));
    }
    self.tick();
  }

  fn wait_idle(&self) {
    let started = Instant::now();
    while self.session.poll() {
      assert!(started.elapsed() < Duration::from_secs(60), "no rebuild");
      std::thread::sleep(Duration::from_millis(5));
    }
  }

  fn key(&mut self, key: ToolKey) {
    let event = ToolEvent::Key {
      key,
      modifiers: Modifiers::default(),
    };
    self.controller.event(&event, &mut self.host);
  }
}

fn volume_of_only_body(session: &Session) -> f64 {
  let model = session.model().unwrap();
  let id = *model.bodies().keys().next().expect("a body");
  let kernel = Kernel::lock();
  model.measure(&kernel, id).unwrap().volume.unwrap()
}

#[test]
fn open_edit_preview_ok_undo_on_the_demo() {
  let mut rig = Rig::new();
  rig.host.backend_override = Some(Rc::new(EnginePreview::new(daidalos_model::rebuild::Engine::new())));
  rig.controller.start(extrude_tool(), &mut rig.host);
  assert_eq!(rig.controller.active_id(), Some("extrude"));
  assert!(rig.host.form.is_some(), "the dialog is open");
  assert_eq!(
    rig.host.hints.last().map(|hint| hint.starts_with("Extrude")),
    Some(true)
  );
  assert!(rig.session.model().unwrap().bodies().is_empty());
  let form = rig.form();
  form.set_text(DISTANCE, "height * 3");
  rig.wait_for_preview();
  assert_eq!(rig.controller.state(), Some(ToolState::Previewing));
  assert_eq!(rig.host.shown.last(), Some(&true), "the preview model is shown");
  assert!(!rig.session.can_undo(), "nothing committed yet");
  form.request(Request::Confirm);
  rig.tick();
  assert_eq!(rig.controller.last_end(), Some(("extrude", ToolState::Committed)));
  assert!(rig.host.form.is_none(), "the dialog closed");
  rig.wait_idle();
  assert!((volume_of_only_body(&rig.session) - 40.0 * 20.0 * 15.0).abs() < 1e-3);
  assert_eq!(rig.session.undo_label().as_deref(), Some("Extrude"));
  rig.session.undo();
  rig.wait_idle();
  assert!(rig.session.model().unwrap().bodies().is_empty());
  assert!(rig.session.document().bodies().is_empty());
}

#[test]
fn escape_cancels_and_leaves_no_trace() {
  let mut rig = Rig::new();
  let before = rig.session.document();
  rig.host.backend_override = Some(Rc::new(EnginePreview::new(daidalos_model::rebuild::Engine::new())));
  rig.controller.start(extrude_tool(), &mut rig.host);
  rig.form().set_text(DISTANCE, "4 mm");
  rig.wait_for_preview();
  assert_eq!(rig.host.shown.last(), Some(&true));
  rig.key(ToolKey::Escape);
  assert_eq!(rig.controller.last_end(), Some(("extrude", ToolState::Cancelled)));
  assert!(rig.host.form.is_none());
  assert_eq!(rig.host.shown.last(), Some(&false), "the real model is shown again");
  assert!(std::sync::Arc::ptr_eq(&before, &rig.session.document()));
  assert!(!rig.session.can_undo() && !rig.session.is_dirty());
  assert!(rig.host.commands.is_empty());
}

#[test]
fn enter_confirms_through_the_controller() {
  let mut rig = Rig::new();
  rig.controller.start(extrude_tool(), &mut rig.host);
  rig.form().set_bool(SYMMETRIC, true);
  rig.key(ToolKey::Enter);
  assert_eq!(rig.controller.last_end(), Some(("extrude", ToolState::Committed)));
  assert_eq!(rig.host.commands, vec!["Extrude"]);
  assert_eq!(rig.session.document().bodies().len(), 1);
}

#[test]
fn enter_with_an_invalid_form_reports_and_keeps_the_dialog() {
  let mut rig = Rig::new();
  rig.controller.start(extrude_tool(), &mut rig.host);
  rig.form().set_text(DISTANCE, "oops");
  rig.key(ToolKey::Enter);
  assert_eq!(rig.controller.state(), Some(ToolState::Active));
  assert_eq!(rig.host.errors, vec!["Distance needs attention."]);
  assert!(rig.session.document().bodies().is_empty());
}

#[test]
fn a_failed_command_is_reported_and_the_document_is_unchanged() {
  let mut rig = Rig::new();
  rig.controller.start(extrude_tool(), &mut rig.host);
  rig.host.fail_commands = true;
  rig.key(ToolKey::Enter);
  assert_eq!(rig.host.errors, vec!["refused"]);
  assert_eq!(rig.controller.state(), Some(ToolState::Active));
  assert!(rig.host.form.is_some());
  assert!(rig.session.document().bodies().is_empty());
}

#[test]
fn a_feature_the_kernel_refuses_keeps_its_error_and_the_model_stays_usable() {
  let mut rig = Rig::new();
  let before = rig.session.model().unwrap();
  rig.controller.start(extrude_tool(), &mut rig.host);
  rig.form().set_text(DISTANCE, "0 mm");
  rig.key(ToolKey::Enter);
  assert_eq!(rig.controller.last_end(), Some(("extrude", ToolState::Committed)));
  let watcher = FailureWatcher::default();
  let step = rig.session.document().timeline().last().unwrap().id;
  watcher.watch(step, Some(&before));
  rig.wait_idle();
  let model = rig.session.model().unwrap();
  let message = watcher.check(&model).expect("the failure is reported");
  assert!(message.contains("failed"), "{message}");
  assert!(matches!(
    rig.session.document().step(step).unwrap().state,
    StepState::Error(_)
  ));
  // The model is usable: the sketch before it is built, and undo brings everything back.
  assert!(!model.is_complete());
  rig.session.undo();
  rig.wait_idle();
  assert!(rig.session.model().unwrap().is_complete());
}

#[test]
fn choosing_another_tool_cancels_the_dialog_cleanly() {
  let mut rig = Rig::new();
  rig.controller.start(extrude_tool(), &mut rig.host);
  rig.form().set_text(DISTANCE, "8 mm");
  rig.controller.start(extrude_tool(), &mut rig.host);
  assert_eq!(rig.controller.active_id(), Some("extrude"));
  assert!(rig.host.form.is_some(), "the new dialog is open");
  assert!(rig.session.document().bodies().is_empty());
  assert!(!rig.session.can_undo());
}
