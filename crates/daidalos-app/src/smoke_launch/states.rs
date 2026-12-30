//! Stuck states: what happens to an open dialog or sketch when something else is started or the document changes
//! under it. Each check ends with the window back in the plain state (no tool, no form, nothing left on the viewport).

use adw::prelude::*;

use super::audit::Audit;
use super::drive::{idle, labelled};
use super::table::{ask_and_answer, press_in_dialog};
use super::widgets::{header_widget, press};
use crate::forms::extrude::DISTANCE;
use crate::smoke::sleep;
use crate::smoke_panels::wait_for;
use crate::viewport::controls::ViewportMode;
use crate::viewport::selection::SelectionItem;

/// The window is plain again: no tool, no dialog in the panel, the viewport picks.
pub fn plain(audit: &Audit) -> bool {
  let (tools, viewport) = (audit.probe.tools(), audit.probe.viewport());
  tools.active_tool().is_none()
    && tools.form_panel().is_none()
    && tools.palette_buttons().is_none()
    && !audit.probe.properties().has_form()
    && viewport.mode() == ViewportMode::Select
}

async fn open_extrude(audit: &Audit) -> bool {
  let tools = audit.probe.tools();
  audit.act("win.tool-extrude", None);
  let opened = wait_for(|| tools.form().is_some()).await;
  sleep(150).await;
  opened
}

/// Cancel in the open tool dialog; a dialog that has changes asks "Discard changes?" first, which is answered Discard.
async fn close_dialog(audit: &Audit) {
  labelled(audit, "Cancel");
  wait_for(|| {
    if audit.window.visible_dialog().is_some() {
      press_in_dialog(audit, "Discard");
    }
    audit.probe.tools().active_tool().is_none()
  })
  .await;
  wait_for(|| audit.window.visible_dialog().is_none()).await;
  idle(audit).await;
}

/// Undo while a dialog is open closes the dialog (it was made from the document that undo changes).
async fn undo_under_dialog(audit: &Audit) {
  let opened = open_extrude(audit).await;
  let before = audit.probe.session().document();
  let pressed = header_widget(&audit.window, "Undo").is_some_and(|button| press(&button));
  let closed = wait_for(|| audit.probe.tools().active_tool().is_none()).await;
  idle(audit).await;
  let changed = !std::sync::Arc::ptr_eq(&before, &audit.probe.session().document());
  if let Some(button) = header_widget(&audit.window, "Redo") {
    press(&button);
  }
  idle(audit).await;
  audit.ran(
    "state.undo-under-dialog",
    "Undo while the Extrude dialog is open closes the dialog and leaves the window plain",
    opened && pressed && changed && closed && plain(audit),
  );
}

/// Starting another tool while a changed dialog is open asks; Keep Editing stays, Discard switches.
async fn switch_tool(audit: &Audit) {
  let tools = audit.probe.tools();
  let opened = open_extrude(audit).await;
  if let Some(form) = tools.form() {
    form.set_text(DISTANCE, "7 mm");
  }
  let (asked, kept) = ask_and_answer(audit, "win.tool-fillet", "Keep Editing").await;
  let stayed = tools.active_tool() == Some("extrude");
  let (_, discarded) = ask_and_answer(audit, "win.tool-fillet", "Discard").await;
  let switched = wait_for(|| tools.active_tool() == Some("fillet")).await;
  sleep(150).await;
  close_dialog(audit).await;
  audit.ran(
    "state.switch-tool",
    "a changed dialog asks before another tool starts: Keep Editing stays, Discard switches",
    opened && asked && kept && stayed && discarded && switched && plain(audit),
  );
}

/// Measure and a tool exclude each other, and neither is left half on.
async fn measure_and_tool(audit: &Audit) {
  let (measure, tools) = (audit.probe.measure(), audit.probe.tools());
  audit.act("win.measure", None);
  let on = measure.is_active();
  let opened = open_extrude(audit).await;
  let off = !measure.is_active() && audit.bool_state("win.measure") == Some(false);
  audit.act("win.measure", None);
  let cancelled = wait_for(|| tools.active_tool().is_none()).await && measure.is_active();
  audit.act("win.measure", None);
  idle(audit).await;
  audit.ran(
    "state.measure-and-tool",
    "starting a tool switches Measure off, switching Measure on cancels the tool",
    on && opened && off && cancelled && !measure.is_active() && plain(audit),
  );
}

/// Hiding and showing the Properties panel while a dialog is open keeps the dialog.
async fn hide_properties(audit: &Audit) {
  let opened = open_extrude(audit).await;
  audit.act("win.toggle-properties", None);
  audit.act("win.toggle-properties", None);
  let kept = audit.probe.properties().has_form() && audit.probe.tools().form_panel().is_some();
  close_dialog(audit).await;
  audit.ran(
    "state.hide-properties",
    "hiding and showing the Properties panel keeps an open dialog",
    opened && kept && plain(audit),
  );
}

/// A curved and a flat face of the first body.
fn two_faces(audit: &Audit) -> Option<(SelectionItem, SelectionItem)> {
  let body = audit.probe.session().document().bodies().first()?.id;
  let geometry = audit.probe.viewport().geometry(body)?;
  let face = |wanted: fn(Option<[f32; 3]>) -> bool| {
    let index = geometry.face_marks.iter().position(|mark| wanted(mark.normal))?;
    Some(SelectionItem::Face {
      body,
      index: index as u32,
    })
  };
  Some((
    face(|normal| normal.is_none())?,
    face(|normal| normal.is_some_and(|n| n[2] > 0.99))?,
  ))
}

/// New Sketch with a curved face selected is refused with a message.
async fn curved_face(audit: &Audit, curved: SelectionItem) {
  let (tools, viewport) = (audit.probe.tools(), audit.probe.viewport());
  viewport.selection().set([curved]);
  audit.act("win.tool-sketch", None);
  let told = wait_for(|| super::menus::says(audit, "planar face")).await;
  let refused = tools.sketch_frame().is_none() && viewport.selection().is_empty();
  audit.ran(
    "state.sketch-on-curved-face",
    "New Sketch with a curved face selected says 'A sketch needs a planar face.' and clears the selection",
    told && refused,
  );
  escape_all(audit).await;
}

/// New Sketch with a flat face selected starts on it; Finish Sketch on the empty sketch leaves no stuck mode.
async fn flat_face(audit: &Audit, flat: SelectionItem) {
  let (tools, viewport, session) = (audit.probe.tools(), audit.probe.viewport(), audit.probe.session());
  viewport.selection().set([flat]);
  audit.act("win.tool-sketch", None);
  let started = wait_for(|| tools.sketch_frame().is_some()).await;
  let before = session.document().timeline().len();
  audit.ran(
    "state.sketch-on-face",
    "New Sketch with a flat face selected starts the sketch on that face at once (no plane palette)",
    started && super::drive::hint(audit).is_some_and(|text| !text.contains("plane")),
  );
  labelled(audit, "Finish Sketch");
  wait_for(|| tools.active_tool().is_none()).await;
  idle(audit).await;
  let kept = session.document().timeline().len();
  audit.ran(
    "state.finish-empty-sketch",
    &format!("Finish Sketch on an empty sketch leaves a step or none, never a stuck mode (steps {before} -> {kept})"),
    plain(audit),
  );
  header_widget(&audit.window, "Undo").map(|button| press(&button));
  idle(audit).await;
  viewport.selection().clear();
}

async fn sketch_on_face(audit: &Audit) {
  let Some((curved, flat)) = two_faces(audit) else {
    audit.ran(
      "state.sketch-on-face",
      "the filleted body has a curved and a flat top face",
      false,
    );
    return;
  };
  curved_face(audit, curved).await;
  flat_face(audit, flat).await;
}

/// Escape out of whatever is open: a tool, then the leave question.
async fn escape_all(audit: &Audit) {
  let tools = audit.probe.tools();
  for _ in 0..2 {
    if tools.active_tool().is_some() {
      super::drive::escape(audit);
    }
  }
  wait_for(|| tools.active_tool().is_none()).await;
}

/// The open dialog is mapped and the Properties panel that holds it is shown.
fn dialog_on_screen(audit: &Audit) -> bool {
  let splits = super::widgets::all_of::<adw::OverlaySplitView>(&audit.window);
  audit
    .probe
    .tools()
    .form_panel()
    .is_some_and(|panel| panel.widget.is_mapped())
    && splits.get(1).is_some_and(|split| split.shows_sidebar())
}

/// Shrinks the window until the panels collapse into overlays; false when the compositor keeps it large.
async fn shrink(audit: &Audit) -> bool {
  audit.window.unmaximize();
  wait_for(|| !audit.window.is_maximized() && !audit.window.is_fullscreen()).await;
  // Asks for 640x500; the window clamps to its 720 px minimum, which is still below the 760 sp collapse width.
  audit.window.set_default_size(640, 500);
  wait_for(|| collapsed_splits(audit, true)).await
}

fn collapsed_splits(audit: &Audit, collapsed: bool) -> bool {
  super::widgets::all_of::<adw::OverlaySplitView>(&audit.window)
    .iter()
    .all(|split| split.is_collapsed() == collapsed)
}

/// In the narrow window every button of the Create/Edit bar is mapped, the bar lies inside the viewport and stays clear of
/// the view cube (AC-20.2; the bar scrolls instead of reaching it).
async fn small_window_bar(audit: &Audit) {
  let viewport = audit.probe.viewport();
  let buttons: Vec<gtk::Button> = super::widgets::all_of::<gtk::Button>(&audit.window)
    .into_iter()
    .filter(|button| button.widget_name().starts_with("edit-bar-"))
    .collect();
  let wanted = crate::tools::builtin::registry().bar_defs().count();
  let scroll = buttons
    .first()
    .and_then(|button| button.ancestor(gtk::ScrolledWindow::static_type()));
  let bounds = scroll
    .as_ref()
    .and_then(|scroll| scroll.compute_bounds(&viewport.widget));
  let width = viewport.widget.width() as f32;
  let (cube, _) = crate::viewport::cube::cube_rect(glam::Vec2::new(width, viewport.widget.height() as f32));
  let clear = bounds.is_some_and(|rect| rect.x() >= 0.0 && rect.x() + rect.width() <= cube.x && rect.y() >= 0.0);
  audit.ran(
    "state.narrow-bar",
    "in a narrow window all bar buttons are mapped and the bar lies inside the viewport, clear of the view cube",
    buttons.len() == wanted && buttons.iter().all(|button| button.is_mapped()) && clear,
  );
}

/// A narrow window (the panels become overlays): a dialog that is started is still shown, and closing it hides the overlay.
async fn narrow_window(audit: &Audit) {
  let tools = audit.probe.tools();
  let (width, height) = (audit.window.width(), audit.window.height());
  if !shrink(audit).await {
    // A compositor that keeps the window large (tiled, or a fixed size) cannot show the narrow layout.
    let size = format!("{}x{}", audit.window.width(), audit.window.height());
    audit.cannot(
      "state.narrow-window",
      &format!("the compositor kept the window at {size}"),
    );
    return;
  }
  small_window_bar(audit).await;
  audit.act("win.tool-extrude", None);
  let opened = wait_for(|| tools.form_panel().is_some()).await;
  let shown = wait_for(|| dialog_on_screen(audit)).await;
  close_dialog(audit).await;
  audit.window.set_default_size(width.max(900), height.max(600));
  wait_for(|| collapsed_splits(audit, false)).await;
  audit.ran(
    "state.narrow-window",
    "in a narrow window (overlay panels) starting Extrude shows its dialog on screen",
    opened && shown && plain(audit),
  );
}

pub async fn run(audit: &Audit) {
  narrow_window(audit).await;
  sketch_on_face(audit).await;
  undo_under_dialog(audit).await;
  switch_tool(audit).await;
  measure_and_tool(audit).await;
  hide_properties(audit).await;
}
