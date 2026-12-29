//! The tools part of the smoke run (T-34): the Extrude dialog on the `sketch` demo through the window's own action:
//! the dialog opens in the properties panel, an edit makes a preview body (the session untouched), an expression error
//! shows inline, OK commits one undo step with the analytic volume, undo reverts, Escape leaves no trace, a step the
//! kernel refuses keeps its error; screenshots of the dialog with a preview and with an error in light and dark.

use adw::prelude::*;
use daidalos_kernel::Kernel;
use daidalos_model::document::StepState;
use gtk::gio::prelude::ActionGroupExt;

use crate::forms::preview::PreviewStatus;
use crate::forms::session::FormSession;
use crate::forms::widgets::FormPanel;
use crate::session::RowKey;
use crate::smoke::{Report, screenshot_retry, sleep};
use crate::smoke_panels::wait_for;
use crate::tools::event::{Modifiers, ToolEvent, ToolKey};
use crate::tools::tool::ToolState;
use crate::window::Shell;
use std::rc::Rc;

pub fn volume_of_only_body(shell: &Shell) -> Option<f64> {
  let model = shell.session.model()?;
  let id = *model.bodies().keys().next()?;
  let kernel = Kernel::lock();
  model.measure(&kernel, id).ok()?.volume
}

fn panel(shell: &Shell) -> Option<Rc<FormPanel>> {
  shell.tools.form_panel()
}

async fn open_dialog(shell: &Shell) -> Option<(Rc<FormPanel>, Rc<FormSession>)> {
  ActionGroupExt::activate_action(&shell.window, "tool-extrude", None);
  wait_for(|| panel(shell).is_some()).await;
  let panel = panel(shell)?;
  let form = shell.tools.form()?;
  Some((panel, form))
}

pub fn press_escape(shell: &Shell) {
  shell.tools.dispatch(&ToolEvent::Key {
    key: ToolKey::Escape,
    modifiers: Modifiers::default(),
  });
}

pub async fn wait_idle(shell: &Shell) {
  wait_for(|| !shell.session.is_rebuilding()).await;
  sleep(100).await;
}

async fn preview_ready(form: &FormSession) -> bool {
  wait_for(|| matches!(form.preview_status(), PreviewStatus::Ready)).await
}

async fn check_opening(shell: &Shell, report: &Report) -> Option<(Rc<FormPanel>, Rc<FormSession>)> {
  let enabled = shell
    .window
    .lookup_action("tool-extrude")
    .is_some_and(|action| action.is_enabled());
  report
    .borrow_mut()
    .check("tools: Extrude is enabled for a document with a profile", enabled);
  let opened = open_dialog(shell).await;
  report.borrow_mut().check(
    "tools: the Extrude dialog opens in the properties panel",
    opened.is_some() && shell.properties_panel.has_form() && shell.tools.active_tool() == Some("extrude"),
  );
  opened
}

async fn check_preview(shell: &Shell, report: &Report, panel: &FormPanel, form: &FormSession) {
  let entry = panel.entry("distance");
  report
    .borrow_mut()
    .check("tools: the distance field is an expression entry", entry.is_some());
  let Some(entry) = entry else {
    return;
  };
  preview_ready(form).await;
  let started = form.preview_counts().0;
  for text in ["h", "he", "height * 3"] {
    entry.set_text(text);
  }
  let ready = preview_ready(form).await;
  report.borrow_mut().check(
    "tools: a burst of three edits makes one preview rebuild",
    ready && form.preview_counts().0 == started + 1,
  );
  let shown = wait_for(|| shell.viewport.body_count() == 1 && shell.viewport.triangle_count() > 0).await;
  report.borrow_mut().check(
    "tools: the preview body is in the viewport scene, the session is untouched",
    shown
      && shell.session.document().bodies().is_empty()
      && !shell.session.can_undo()
      && shell.session.model().is_some_and(|model| model.bodies().is_empty()),
  );
  report.borrow_mut().check(
    "tools: the dialog is dirty, says the preview is shown, and OK is enabled",
    form.is_dirty() && panel.ok_enabled() && panel.status_text().contains("preview is shown"),
  );
}

async fn shots(shell: &Shell, report: &Report, what: &str) {
  for (scheme, name) in [
    (adw::ColorScheme::ForceDark, "dark"),
    (adw::ColorScheme::ForceLight, "light"),
  ] {
    adw::StyleManager::default().set_color_scheme(scheme);
    sleep(500).await;
    screenshot_retry(shell, report, &format!("tools-extrude-{what}-{name}")).await;
  }
  adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

async fn check_error(shell: &Shell, report: &Report, panel: &FormPanel, form: &FormSession) {
  let Some(entry) = panel.entry("distance") else {
    return;
  };
  entry.set_text("depth * 2 +");
  sleep(300).await;
  report.borrow_mut().check(
    "tools: an expression error disables OK and keeps the dialog open",
    !panel.ok_enabled() && entry.has_css_class("error") && shell.tools.active_tool() == Some("extrude"),
  );
  shots(shell, report, "error").await;
  entry.set_text("height * 3");
  preview_ready(form).await;
}

async fn check_commit(shell: &Shell, report: &Report, panel: &FormPanel) {
  panel.press_ok();
  let done = wait_for(|| shell.tools.last_end() == Some(("extrude", ToolState::Committed))).await;
  wait_idle(shell).await;
  let volume = volume_of_only_body(shell);
  report.borrow_mut().check(
    "tools: OK commits one undo step and the body has the analytic volume (40 x 20 x 15)",
    done
      && shell.session.undo_label().as_deref() == Some("Extrude")
      && volume.is_some_and(|volume| (volume - 12000.0).abs() < 1e-3)
      && !shell.properties_panel.has_form(),
  );
  ActionGroupExt::activate_action(&shell.window, "undo", None);
  wait_idle(shell).await;
  report.borrow_mut().check(
    "tools: undo removes the extrusion",
    shell.session.document().bodies().is_empty()
      && shell.session.model().is_some_and(|model| model.bodies().is_empty()),
  );
}

async fn check_cancel(shell: &Shell, report: &Report) {
  let Some((_, form)) = open_dialog(shell).await else {
    report
      .borrow_mut()
      .check("tools: the dialog opens a second time", false);
    return;
  };
  form.set_text("distance", "4 mm");
  preview_ready(&form).await;
  // The status "ready" comes before the viewport has the body (tessellation runs on a worker): wait for it.
  let had_preview = wait_for(|| shell.viewport.body_count() == 1).await;
  press_escape(shell);
  let cancelled = wait_for(|| shell.tools.last_end() == Some(("extrude", ToolState::Cancelled))).await;
  let gone = wait_for(|| shell.viewport.body_count() == 0).await;
  report.borrow_mut().check(
    "tools: Escape cancels, the preview goes and nothing is left in the history",
    had_preview && cancelled && gone && !shell.session.can_undo() && !shell.properties_panel.has_form(),
  );
}

const DIALOG_ANIMATION_MS: u64 = 600;

async fn check_discard_prompt(shell: &Shell, report: &Report) {
  let Some((_, form)) = open_dialog(shell).await else {
    return;
  };
  form.set_text("distance", "4 mm");
  ActionGroupExt::activate_action(&shell.window, "tool-extrude", None);
  wait_for(|| shell.window.visible_dialog().is_some()).await;
  // libadwaita 1.5 never finishes closing a dialog that is closed before its opening animation is over, and the
  // half-closed dialog keeps the keyboard focus: let the animation run out first.
  sleep(DIALOG_ANIMATION_MS).await;
  let asked = shell.window.visible_dialog();
  report.borrow_mut().check(
    "tools: starting a tool over a dialog with changes asks 'Discard changes?' and keeps the dialog",
    asked.is_some() && shell.tools.form().is_some_and(|open| Rc::ptr_eq(&open, &form)),
  );
  if let Some(dialog) = asked {
    dialog.close();
  }
  // A closing dialog still holds the keyboard focus until its animation is over.
  wait_for(|| shell.window.visible_dialog().is_none()).await;
}

async fn check_stale_dialog(shell: &Shell, report: &Report) {
  let id = shell.session.document().timeline()[0].id;
  let renamed = shell.session.rename(&RowKey::Step(id), "Profile sketch 2").is_ok();
  let closed = wait_for(|| shell.tools.active_tool().is_none() && !shell.properties_panel.has_form()).await;
  report.borrow_mut().check(
    "tools: a change of the document closes the open dialog",
    renamed && closed,
  );
  shell.session.undo();
}

async fn check_measure_switch(shell: &Shell, report: &Report) {
  open_dialog(shell).await;
  ActionGroupExt::activate_action(&shell.window, "measure", None);
  wait_for(|| shell.tools.active_tool().is_none() && shell.measure.is_active()).await;
  report.borrow_mut().check(
    "tools: switching the measure tool on ends the dialog",
    shell.tools.active_tool().is_none() && shell.measure.is_active(),
  );
  ActionGroupExt::activate_action(&shell.window, "measure", None);
  wait_for(|| !shell.measure.is_active()).await;
  open_dialog(shell).await;
  let has_focus = || {
    panel(shell)
      .and_then(|panel| panel.entry("distance"))
      .is_some_and(|entry| entry.focus_child().is_some())
  };
  // The focus moves into the new field on the next frames, later on a slow machine.
  let focused = wait_for(has_focus).await;
  report.borrow_mut().check(
    "tools: starting a tool leaves the measure tool off, and the first field has the focus",
    shell.tools.active_tool() == Some("extrude") && !shell.measure.is_active() && focused,
  );
  press_escape(shell);
  wait_for(|| shell.tools.active_tool().is_none()).await;
}

/// A dialog with changes asks before another tool replaces it, and an edit of the document closes it.
async fn check_guards(shell: &Shell, report: &Report) {
  check_discard_prompt(shell, report).await;
  check_stale_dialog(shell, report).await;
  check_measure_switch(shell, report).await;
}

async fn check_edit_and_failure(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open_dialog(shell).await else {
    return;
  };
  form.set_text("distance", "0 mm");
  panel.press_ok();
  wait_for(|| shell.tools.last_end() == Some(("extrude", ToolState::Committed))).await;
  wait_idle(shell).await;
  let document = shell.session.document();
  let step = document.timeline().last();
  let failed = step.is_some_and(|step| matches!(step.state, StepState::Error(_)));
  report.borrow_mut().check(
    "tools: a step the kernel refuses is kept with its error and the model stays usable (AC-4.10)",
    failed && shell.session.model().is_some_and(|model| !model.is_complete()),
  );
  ActionGroupExt::activate_action(&shell.window, "undo", None);
  wait_idle(shell).await;
  report.borrow_mut().check(
    "tools: undo of the failed step leaves a clean model",
    shell.session.model().is_some_and(|model| model.is_complete()),
  );
}

pub async fn run(shell: &Shell, report: &Report) {
  crate::session::drive::load_demo(&shell.session, "sketch");
  let loaded = wait_for(|| {
    shell.session.document().timeline().len() == 1 && shell.session.model().is_some_and(|model| model.is_complete())
  })
  .await;
  report.borrow_mut().check("tools: the sketch demo is loaded", loaded);
  if !loaded {
    return;
  }
  sleep(300).await;
  let Some((panel, form)) = check_opening(shell, report).await else {
    return;
  };
  check_preview(shell, report, &panel, &form).await;
  shots(shell, report, "preview").await;
  check_error(shell, report, &panel, &form).await;
  check_commit(shell, report, &panel).await;
  later_checks(shell, report).await;
}

async fn later_checks(shell: &Shell, report: &Report) {
  check_cancel(shell, report).await;
  check_guards(shell, report).await;
  check_edit_and_failure(shell, report).await;
}
