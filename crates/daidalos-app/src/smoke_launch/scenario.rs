//! The end-to-end scenario through the launched window: New, a sketch drawn and constrained, Finish, Extrude, Fillet,
//! undo and redo, the timeline marker, a rename in the browser, Save As, New, Open, Export to STL, 3MF and STEP, Import,
//! Measure and the Parameters dialog. Every step goes through a window action, a button or a dialog of the window.

use daidalos_kernel::Kernel;
use daidalos_model::document::{BodyId, ProfileRef, StepId, StepKind};
use gtk::prelude::*;

use super::audit::Audit;
use super::drive::{idle, labelled};
use super::sketch;
use super::widgets::{header_widget, press};
use crate::forms::dressup;
use crate::forms::extrude::{DISTANCE, PROFILE};
use crate::forms::field::RefValue;
use crate::forms::preview::PreviewStatus;
use crate::session::RowKey;
use crate::smoke::sleep;
use crate::smoke_panels::wait_for;
use crate::timeline::MenuAction;
use crate::tools::tool::ToolState;
use crate::viewport::selection::SelectionItem;

const RING: f64 = 600.0 - 25.0 * std::f64::consts::PI;

/// The full name of a timeline menu action.
fn timeline_id(action: MenuAction) -> String {
  format!("timeline.{}", action.name())
}

pub fn volumes(audit: &Audit) -> Vec<f64> {
  let Some(model) = audit.probe.session().model() else {
    return Vec::new();
  };
  let kernel = Kernel::lock();
  model
    .bodies()
    .keys()
    .filter_map(|id| model.measure(&kernel, *id).ok()?.volume)
    .collect()
}

fn near(volume: Option<&f64>, expected: f64) -> bool {
  volume.is_some_and(|volume| (volume - expected).abs() < 1e-4 * expected.abs().max(1.0))
}

fn first_body(audit: &Audit) -> Option<BodyId> {
  audit.probe.session().document().bodies().first().map(|body| body.id)
}

/// The profile of the finished sketch that has a hole (the ring).
fn ring(audit: &Audit) -> Option<(StepId, u64)> {
  let session = audit.probe.session();
  let step = session
    .document()
    .timeline()
    .iter()
    .find(|step| matches!(step.kind, StepKind::Sketch(_)))?
    .id;
  let output = session.model()?.sketch_output(step).cloned()?;
  let profile = output.profiles.iter().find(|profile| !profile.holes.is_empty())?;
  Some((step, profile.id.value()))
}

/// Waits until the open dialog's preview is ready and its OK button is enabled.
async fn ready(audit: &Audit) -> bool {
  let tools = audit.probe.tools();
  sleep(200).await;
  wait_for(|| {
    tools
      .form()
      .is_some_and(|form| matches!(form.preview_status(), PreviewStatus::Ready))
      && tools.form_panel().is_some_and(|panel| panel.ok_enabled())
  })
  .await
}

async fn press_ok(audit: &Audit, tool: &'static str) -> bool {
  let tools = audit.probe.tools();
  let pressed = labelled(audit, "OK");
  let done = wait_for(|| tools.last_end() == Some((tool, ToolState::Committed))).await;
  idle(audit).await;
  pressed && done
}

/// Extrude: the Cancel button leaves nothing behind, then the real dialog extrudes the ring.
async fn extrude(audit: &Audit) {
  let tools = audit.probe.tools();
  audit.act("win.tool-extrude", None);
  let opened = wait_for(|| tools.form_panel().is_some()).await;
  sleep(150).await;
  let cancelled = labelled(audit, "Cancel");
  let closed = wait_for(|| tools.active_tool().is_none()).await;
  audit.ran(
    "dialog.extrude.cancel",
    "Extrude opens its dialog in the properties panel and Cancel closes it without a change",
    opened && cancelled && closed && audit.probe.session().document().bodies().is_empty(),
  );
  let Some((sketch, profile)) = ring(audit) else {
    audit.ran("tool.extrude", "the finished sketch has a ring profile", false);
    return;
  };
  audit.act("win.tool-extrude", None);
  wait_for(|| tools.form().is_some()).await;
  if let Some(form) = tools.form() {
    form.set_refs(PROFILE, vec![RefValue::Profile(ProfileRef { sketch, profile })]);
    form.set_text(DISTANCE, "5 mm");
  }
  let shown = ready(audit).await;
  let committed = press_ok(audit, "extrude").await;
  let volume = volumes(audit);
  audit.ran(
    "win.tool-extrude",
    "Extrude OK makes the ring body of (600 - 25 pi) x 5 mm3 as one undo step 'Extrude'",
    shown
      && committed
      && near(volume.first(), RING * 5.0)
      && audit.probe.session().undo_label().as_deref() == Some("Extrude"),
  );
}

fn top_face(audit: &Audit) -> Option<SelectionItem> {
  let body = first_body(audit)?;
  let geometry = audit.probe.viewport().geometry(body)?;
  let index = geometry
    .face_marks
    .iter()
    .position(|mark| mark.normal.is_some_and(|normal| normal[2] > 0.99))?;
  Some(SelectionItem::Face {
    body,
    index: index as u32,
  })
}

/// Fillet through its dialog: select mode takes the edges of a picked face, OK commits.
async fn fillet(audit: &Audit) {
  let tools = audit.probe.tools();
  audit.act("win.tool-fillet", None);
  wait_for(|| tools.form_panel().is_some()).await;
  let (Some(panel), Some(form), Some(face)) = (tools.form_panel(), tools.form(), top_face(audit)) else {
    audit.ran("win.tool-fillet", "the Fillet dialog opens", false);
    return;
  };
  panel.set_select(dressup::EDGES, true);
  sleep(200).await;
  audit.probe.viewport().selection().set([face]);
  let chips = wait_for(|| form.values().refs(dressup::EDGES).len() >= 4).await;
  form.set_text(dressup::SIZE, "1 mm");
  let shown = ready(audit).await;
  let committed = press_ok(audit, "fillet").await;
  let volume = volumes(audit);
  audit.ran(
    "win.tool-fillet",
    "Fillet takes the edges of a picked face, previews, and OK rounds the body (one undo step 'Fillet')",
    chips
      && shown
      && committed
      && volume.first().is_some_and(|volume| *volume < RING * 5.0 - 1.0)
      && audit.probe.session().undo_label().as_deref() == Some("Fillet"),
  );
}

/// Undo and Redo through the header buttons: the fillet goes and comes back.
async fn history(audit: &Audit) {
  let filleted = volumes(audit);
  let undo = header_widget(&audit.window, "Undo").is_some_and(|button| press(&button));
  idle(audit).await;
  audit.ran(
    "win.undo",
    "the Undo header button takes the fillet away and enables Redo",
    undo && near(volumes(audit).first(), RING * 5.0) && audit.is_enabled("win.redo"),
  );
  let redo = header_widget(&audit.window, "Redo").is_some_and(|button| press(&button));
  idle(audit).await;
  audit.ran(
    "win.redo",
    "the Redo header button brings the fillet back and disables itself",
    redo && volumes(audit) == filleted && !audit.is_enabled("win.redo"),
  );
}

/// The context menu of the timeline: roll back to the sketch, roll forward again, then suppress and unsuppress.
async fn timeline(audit: &Audit) {
  let timeline = audit.probe.timeline();
  let session = audit.probe.session();
  let Some(sketch) = session.document().timeline().first().map(|step| step.id) else {
    return;
  };
  let menu = timeline.menu_of(sketch);
  timeline.open_menu(sketch, None);
  let names: Vec<&str> = menu.iter().map(|action| action.name()).collect();
  audit.ran(
    "menu.timeline",
    &format!("the step menu offers its actions ({names:?})"),
    names.contains(&MenuAction::RollbackHere.name()) && names.contains(&MenuAction::Rename.name()),
  );
  let _ = timeline
    .widget
    .activate_action(&timeline_id(MenuAction::RollbackHere), None);
  idle(audit).await;
  audit.ran(
    &timeline_id(MenuAction::RollbackHere),
    "Roll Back Here puts the marker on the sketch and the model has no body",
    session.rollback() == Some(sketch) && session.model().is_some_and(|model| model.bodies().is_empty()),
  );
  timeline.open_menu(sketch, None);
  let _ = timeline
    .widget
    .activate_action(&timeline_id(MenuAction::RollForward), None);
  idle(audit).await;
  audit.ran(
    &timeline_id(MenuAction::RollForward),
    "Roll Forward removes the marker and the body is back",
    session.rollback().is_none() && !volumes(audit).is_empty(),
  );
  suppress_step(audit).await;
}

/// Suppress and Unsuppress on the extrusion step through the step menu.
async fn suppress_step(audit: &Audit) {
  let (timeline, session) = (audit.probe.timeline(), audit.probe.session());
  let body_step = session.document().timeline().get(1).map(|step| step.id);
  if let Some(step) = body_step {
    timeline.open_menu(step, None);
    let _ = timeline
      .widget
      .activate_action(&timeline_id(MenuAction::Suppress), None);
    idle(audit).await;
    let suppressed = volumes(audit).is_empty() || session.is_suppressed(&RowKey::Step(step));
    timeline.open_menu(step, None);
    let _ = timeline
      .widget
      .activate_action(&timeline_id(MenuAction::Unsuppress), None);
    idle(audit).await;
    audit.ran(
      &timeline_id(MenuAction::Suppress),
      "Suppress and Unsuppress on the extrusion step take the body away and bring it back",
      suppressed && !session.is_suppressed(&RowKey::Step(step)) && !volumes(audit).is_empty(),
    );
  }
}

/// Renames the first body in the browser's row entry (Enter); true when the document has the new name.
pub async fn rename_body(audit: &Audit, name: &str) -> bool {
  let (browser, session) = (audit.probe.browser(), audit.probe.session());
  let Some(body) = first_body(audit) else {
    return false;
  };
  let key = RowKey::Body(body);
  browser.begin_rename(&key);
  let entry = super::widgets::all_of::<gtk::Entry>(&browser.widget)
    .into_iter()
    .find(|entry| entry.is_mapped());
  if let Some(entry) = &entry {
    entry.set_text(name);
    entry.emit_activate();
  }
  idle(audit).await;
  entry.is_some() && session.name_of(&key).as_deref() == Some(name) && browser.titles().iter().any(|t| t == name)
}

/// The browser: Rename in the row, the eye.
async fn browser(audit: &Audit) {
  let (browser, session) = (audit.probe.browser(), audit.probe.session());
  let Some(body) = first_body(audit) else {
    return;
  };
  let key = RowKey::Body(body);
  audit.ran(
    "browser.rename",
    "renaming a body in its row's entry (Enter) changes its name in the document and the list",
    rename_body(audit, "Bracket").await,
  );
  browser.pick_row(&key);
  browser.toggle_eye(&key);
  audit.ran(
    "browser.eye",
    "the eye of a body row hides it and shows it again",
    !session.is_visible(&key) && {
      browser.toggle_eye(&key);
      session.is_visible(&key)
    },
  );
}

/// Save As (through the dialog-free entry the chooser ends in), then New, then Open and the recent entry.
async fn files(audit: &Audit) -> Option<std::path::PathBuf> {
  let files = audit.probe.files();
  let session = audit.probe.session();
  let saved = session.document();
  let target = std::env::temp_dir().join(format!("daidalos-audit-{}.daidalos", std::process::id()));
  let written = files.write_to(&target).await;
  audit.ran(
    "win.save-as",
    "Save As writes the project, names the document after it and clears the unsaved mark",
    written && target.exists() && !session.is_dirty() && files.path().as_deref() == Some(target.as_path()),
  );
  audit.act("win.new", None);
  let empty = wait_for(|| session.document().timeline().is_empty()).await;
  audit.ran(
    "win.new",
    "New on a saved document gives an empty one without asking",
    empty && files.path().is_none(),
  );
  files.open_path(target.clone());
  let same = wait_for(|| *session.document() == *saved).await;
  audit.ran(
    "win.open",
    "Open (the chooser's result) loads the same document, clean, named after the file",
    same && !session.is_dirty() && files.path().as_deref() == Some(target.as_path()),
  );
  audit.act("win.new", None);
  wait_for(|| session.document().timeline().is_empty()).await;
  let uri = gtk::gio::File::for_path(&target).uri();
  audit.act("win.open-recent", Some(&uri.to_string().to_variant()));
  let again = wait_for(|| *session.document() == *saved).await;
  audit.ran(
    "win.open-recent",
    "an entry of the recent list opens the project",
    again,
  );
  idle(audit).await;
  Some(target)
}

/// New Sketch to Finish Sketch: everything in sketch mode. False when the sketch could not be made.
async fn sketching(audit: &Audit) -> bool {
  if !sketch::start(audit).await {
    return false;
  }
  sketch::draw_all(audit).await;
  sketch::finish(audit).await
}

fn measure_switch(audit: &Audit) {
  audit.act("win.measure", None);
  let on = audit.bool_state("win.measure") == Some(true) && audit.probe.measure().is_active();
  audit.act("win.measure", None);
  audit.ran("launch", "the Measure action switches the measure tool on", on);
}

pub async fn run(audit: &Audit) {
  measure_switch(audit);
  if !sketching(audit).await {
    return;
  }
  extrude(audit).await;
  fillet(audit).await;
  history(audit).await;
  timeline(audit).await;
  browser(audit).await;
  let saved = files(audit).await;
  super::more::run(audit, saved).await;
}

pub fn coverage(audit: &Audit) {
  let missing: Vec<String> = audit
    .window_actions()
    .into_iter()
    .filter(|name| !audit.is_covered(name))
    .collect();
  audit.ran(
    "audit",
    &format!("every window action was driven or listed as not drivable (left: {missing:?})"),
    missing.is_empty(),
  );
}
