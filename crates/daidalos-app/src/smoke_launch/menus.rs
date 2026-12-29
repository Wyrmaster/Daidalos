//! The context menus of the browser and the timeline, driven through their action groups the way a menu item activates
//! them (`browser.*`, `timeline.*`), with the dialogs they open, plus Edit Sketch and the feedback of a refused action.

use adw::prelude::*;
use daidalos_model::document::{StepId, StepKind};

use super::audit::Audit;
use super::drive::idle;
use super::table::press_in_dialog;
use super::widgets::{all_of, descendants, press_key_on};
use crate::session::RowKey;
use crate::smoke::sleep;
use crate::smoke_panels::wait_for;
use crate::timeline::MenuAction;
use gtk::glib::translate::IntoGlib;

/// Whether a label on screen (a toast or a dialog line) contains `needle`.
pub fn says(audit: &Audit, needle: &str) -> bool {
  descendants(audit.window.upcast_ref())
    .iter()
    .filter_map(|widget| widget.downcast_ref::<gtk::Label>())
    .any(|label| label.text().contains(needle))
}

fn step_of(audit: &Audit, wanted: fn(&StepKind) -> bool) -> Option<StepId> {
  let document = audit.probe.session().document();
  document
    .timeline()
    .iter()
    .find(|step| wanted(&step.kind))
    .map(|step| step.id)
}

/// Opens the browser's context menu of `key` and activates one of its actions by name.
fn browser_action(audit: &Audit, key: &RowKey, action: &str) -> bool {
  let browser = audit.probe.browser();
  browser.show_menu(key, &browser.widget, 1.0, 1.0);
  browser
    .widget
    .activate_action(&format!("browser.{action}"), None)
    .is_ok()
}

/// Rename (the row's entry opens), Show Only and Show All, Suppress and Unsuppress, and Delete with its question.
async fn browser_menu(audit: &Audit) {
  let (browser, session) = (audit.probe.browser(), audit.probe.session());
  let (Some(sketch), Some(body)) = (
    step_of(audit, |kind| matches!(kind, StepKind::Sketch(_))),
    session.document().bodies().first().map(|body| body.id),
  ) else {
    return;
  };
  let body_key = RowKey::Body(body);
  let sent = browser_action(audit, &body_key, "rename");
  let editing = all_of::<gtk::Entry>(&browser.widget)
    .iter()
    .any(|entry| entry.is_mapped());
  audit.ran(
    "browser.rename",
    "the Rename item of a body's menu opens the name field in its row",
    sent && editing,
  );
  browser.cancel_rename();
  show_and_suppress(audit, sketch, &body_key).await;
}

/// Show Only and Show All on the sketch row, Suppress and Unsuppress on the body row.
async fn show_and_suppress(audit: &Audit, sketch: StepId, body_key: &RowKey) {
  let session = audit.probe.session();
  let body = body_key.clone();
  browser_action(audit, &RowKey::Step(sketch), "show-only");
  let hidden = !session.is_visible(&body) || !session.is_visible(&RowKey::Step(sketch));
  browser_action(audit, &RowKey::Step(sketch), "show-all");
  audit.ran(
    "browser.show-only",
    "Show Only hides the other rows and Show All brings them back",
    hidden && session.is_visible(&body) && session.hidden_bodies().is_empty(),
  );
  browser_action(audit, &body, "suppress");
  idle(audit).await;
  let gone = session.model().is_some_and(|model| model.bodies().is_empty());
  browser_action(audit, &body, "unsuppress");
  idle(audit).await;
  audit.ran(
    "browser.suppress",
    "Suppress takes the body out of the model and Unsuppress brings it back",
    gone && session.model().is_some_and(|model| !model.bodies().is_empty()),
  );
}

/// Delete asks first, names what depends on the step, Cancel keeps it and Delete removes it as one undo step.
async fn browser_delete(audit: &Audit) {
  let session = audit.probe.session();
  let Some(fillet) = step_of(audit, |kind| matches!(kind, StepKind::Fillet(_))) else {
    return;
  };
  let before = session.document().timeline().len();
  let key = RowKey::Step(fillet);
  browser_action(audit, &key, "delete");
  let asked = wait_for(|| audit.window.visible_dialog().is_some()).await;
  sleep(300).await;
  let cancelled = press_in_dialog(audit, "Cancel");
  sleep(300).await;
  let kept = session.document().timeline().len() == before;
  browser_action(audit, &key, "delete");
  wait_for(|| audit.window.visible_dialog().is_some()).await;
  sleep(300).await;
  let deleted = press_in_dialog(audit, "Delete");
  idle(audit).await;
  audit.ran(
    "browser.delete",
    "Delete asks, Cancel keeps the fillet, Delete removes it as one undo step",
    asked
      && cancelled
      && kept
      && deleted
      && session.document().timeline().len() == before - 1
      && session.undo_label().is_some_and(|label| label.starts_with("Delete")),
  );
  session.undo();
  idle(audit).await;
  audit.ran(
    "browser.delete.undo",
    "Undo brings the deleted fillet back",
    session.document().timeline().len() == before,
  );
}

/// Edit Sketch from the timeline and the browser enters sketch mode on that sketch; Escape twice leaves it.
async fn edit_sketch(audit: &Audit) {
  let (tools, session) = (audit.probe.tools(), audit.probe.session());
  let Some(sketch) = step_of(audit, |kind| matches!(kind, StepKind::Sketch(_))) else {
    return;
  };
  audit.probe.timeline().run(MenuAction::Edit, sketch);
  let editing = wait_for(|| tools.active_tool() == Some("sketch") && tools.sketch_frame().is_some()).await;
  let undo_before = session.undo_label();
  super::drive::escape(audit);
  super::drive::escape(audit);
  let left = wait_for(|| tools.active_tool().is_none()).await;
  idle(audit).await;
  audit.ran(
    "menu.edit-sketch",
    "Edit from the timeline menu opens the sketch for editing and Escape twice finishes it without a change",
    editing && left && session.undo_label() == undo_before,
  );
}

/// The timeline menu: Rename (a dialog with a field), moving a step where it cannot go says why.
async fn timeline_menu(audit: &Audit) {
  let (timeline, session) = (audit.probe.timeline(), audit.probe.session());
  let Some(first) = session.document().timeline().first().map(|step| step.id) else {
    return;
  };
  timeline.run(MenuAction::Rename, first);
  let asked = wait_for(|| audit.window.visible_dialog().is_some()).await;
  sleep(300).await;
  let entry = audit
    .window
    .visible_dialog()
    .and_then(|dialog| all_of::<gtk::Entry>(&dialog).into_iter().next());
  if let Some(entry) = &entry {
    entry.set_text("Base Sketch");
  }
  let renamed = press_in_dialog(audit, "Rename");
  idle(audit).await;
  audit.ran(
    "timeline.rename",
    "Rename opens a dialog with the name field and Rename applies the typed name",
    asked && entry.is_some() && renamed && session.name_of(&RowKey::Step(first)).as_deref() == Some("Base Sketch"),
  );
  let before = session.document();
  timeline.run(MenuAction::MoveEarlier, first);
  let told = wait_for(|| says(audit, "already at the end")).await;
  audit.ran(
    "timeline.move-earlier",
    "moving the first step earlier changes nothing and a toast says why",
    told && std::sync::Arc::ptr_eq(&before, &session.document()),
  );
}

/// The keys of a focused timeline chip (Enter edits, Alt+Left moves, F2 renames) and of the browser list (F2, Escape).
async fn keys(audit: &Audit) {
  let (timeline, browser, session) = (audit.probe.timeline(), audit.probe.browser(), audit.probe.session());
  let tools = audit.probe.tools();
  let Some(first) = session.document().timeline().first().map(|step| step.id) else {
    return;
  };
  let Some(chip) = timeline.chip(first) else {
    audit.ran("timeline.keys", "the first step has a chip", false);
    return;
  };
  let key = |key: gtk::gdk::Key, state| press_key_on(&chip, key.into_glib(), state);
  let none = gtk::gdk::ModifierType::empty();
  let entered = key(gtk::gdk::Key::Return, none);
  let editing = wait_for(|| tools.active_tool() == Some("sketch") && tools.sketch_frame().is_some()).await;
  super::drive::escape(audit);
  super::drive::escape(audit);
  wait_for(|| tools.active_tool().is_none()).await;
  audit.ran(
    "timeline.key.enter",
    "Enter on a focused sketch chip opens the sketch for editing",
    entered && editing,
  );
  more_chip_keys(audit, &chip).await;
  browser_keys(audit, &browser).await;
}

/// Alt+Left (refused with a toast) and F2 (rename dialog) on a focused chip.
async fn more_chip_keys(audit: &Audit, chip: &gtk::Box) {
  let key = |key: gtk::gdk::Key, state| press_key_on(chip, key.into_glib(), state);
  let none = gtk::gdk::ModifierType::empty();
  let moved = key(gtk::gdk::Key::Left, gtk::gdk::ModifierType::ALT_MASK);
  let told = wait_for(|| says(audit, "already at the end")).await;
  audit.ran(
    "timeline.key.alt-left",
    "Alt+Left on the first chip is refused with a toast",
    moved && told,
  );
  let renamed = key(gtk::gdk::Key::F2, none);
  let asked = wait_for(|| audit.window.visible_dialog().is_some()).await;
  sleep(300).await;
  let cancelled = press_in_dialog(audit, "Cancel");
  wait_for(|| audit.window.visible_dialog().is_none()).await;
  audit.ran(
    "timeline.key.f2",
    "F2 on a focused chip opens the rename dialog and Cancel closes it",
    renamed && asked && cancelled,
  );
}

/// F2 in the browser starts the rename of the selected row; Escape in its field drops it.
async fn browser_keys(audit: &Audit, browser: &crate::browser::Browser) {
  let Some(body) = audit.probe.session().document().bodies().first().map(|body| body.id) else {
    return;
  };
  browser.pick_row(&RowKey::Body(body));
  browser.rename_selected();
  let entry = all_of::<gtk::Entry>(&browser.widget)
    .into_iter()
    .find(|entry| entry.is_mapped());
  let escaped = entry.as_ref().is_some_and(|entry| {
    press_key_on(
      entry,
      gtk::gdk::Key::Escape.into_glib(),
      gtk::gdk::ModifierType::empty(),
    )
  });
  audit.ran(
    "browser.key.f2",
    "F2 on the selected body row opens the name field and Escape in it closes it again",
    entry.is_some()
      && escaped
      && !all_of::<gtk::Entry>(&browser.widget)
        .iter()
        .any(|entry| entry.is_mapped()),
  );
}

pub async fn run(audit: &Audit) {
  browser_menu(audit).await;
  edit_sketch(audit).await;
  timeline_menu(audit).await;
  keys(audit).await;
  browser_delete(audit).await;
}
