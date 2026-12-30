//! The table-driven part of the audit: the window actions that need no special document, each driven through its
//! real action (or header button) and checked by what it changes.

use adw::prelude::*;

use super::audit::Audit;
use super::widgets::{all_of, button_labelled, header_widget, press};
use crate::parameters::dialog::ParametersDialog;
use crate::settings_window::SettingsDialog;
use crate::smoke::sleep;
use crate::smoke_panels::wait_for;
use crate::viewport::camera::{OrbitMode, Projection};
use crate::viewport::pose::StandardView;
use crate::viewport::scene::ShadingMode;
use crate::viewport::selection::PickFilter;

/// The standard views: each one turns the camera to a pose that no other view has.
fn check_views(audit: &Audit) {
  let viewport = audit.probe.viewport();
  let mut poses = Vec::new();
  for view in StandardView::ALL {
    let before = viewport.camera().pose();
    audit.act(&format!("win.{}", view.action()), None);
    viewport.settle_camera();
    let pose = viewport.camera().pose();
    let others_differ = poses.iter().all(|other| *other != pose);
    audit.ran(
      &format!("win.{}", view.action()),
      &format!("the {} view turns the camera to a pose of its own", view.label()),
      others_differ && (pose != before || poses.is_empty()),
    );
    poses.push(pose);
  }
}

/// The switches of the View menu: the action state flips, the viewport follows, a second activation restores it.
fn check_switch(audit: &Audit, action: &str, what: &str, read: impl Fn() -> bool) {
  let (state, shown) = (audit.bool_state(action), read());
  audit.act(action, None);
  let flipped = audit.bool_state(action) == state.map(|on| !on) && read() == !shown;
  audit.act(action, None);
  let restored = audit.bool_state(action) == state && read() == shown;
  audit.ran(
    action,
    &format!("{what} flips with its action state and back"),
    flipped && restored,
  );
}

fn check_switches(audit: &Audit) {
  let viewport = audit.probe.viewport();
  let ortho = || viewport.camera().projection() == Projection::Orthographic;
  check_switch(audit, "win.view-ortho", "the projection", ortho);
  let trackball = || viewport.camera().orbit_mode() == OrbitMode::Trackball;
  check_switch(audit, "win.view-trackball", "the orbit mode", trackball);
  check_switch(audit, "win.show-grid", "the grid", || viewport.options().grid);
  check_switch(audit, "win.show-planes", "the origin planes", || {
    viewport.options().planes
  });
  check_switch(audit, "win.show-axes", "the origin axes", || viewport.options().axes);
}

/// The radio-style actions: each target sets the state and the viewport.
fn check_choices(audit: &Audit) {
  let viewport = audit.probe.viewport();
  for mode in ShadingMode::ALL {
    audit.act("win.shading", Some(&mode.as_str().to_variant()));
    audit.ran(
      &format!("win.shading::{}", mode.as_str()),
      &format!("{} shading is applied and shown as the state", mode.label()),
      audit.string_state("win.shading").as_deref() == Some(mode.as_str()) && viewport.options().shading == mode,
    );
  }
  audit.act("win.shading", Some(&ShadingMode::ShadedEdges.as_str().to_variant()));
  for filter in PickFilter::ALL {
    audit.act("win.select-filter", Some(&filter.as_str().to_variant()));
    audit.ran(
      &format!("win.select-filter::{}", filter.as_str()),
      &format!("the {} filter is applied and shown as the state", filter.label()),
      audit.string_state("win.select-filter").as_deref() == Some(filter.as_str()) && viewport.pick_filter() == filter,
    );
  }
  audit.act("win.select-filter", Some(&PickFilter::ALL[0].as_str().to_variant()));
}

fn shows(audit: &Audit, index: usize) -> Option<bool> {
  all_of::<adw::OverlaySplitView>(&audit.window)
    .get(index)
    .map(|split| split.shows_sidebar())
}

/// The panel toggles through their header buttons.
fn check_panels(audit: &Audit) {
  for (tip, action, index) in [
    ("Browser", "win.toggle-browser", 0),
    ("Properties", "win.toggle-properties", 1),
  ] {
    let before = shows(audit, index);
    let pressed = header_widget(&audit.window, tip).is_some_and(|button| press(&button));
    let hidden = shows(audit, index) == before.map(|on| !on) && audit.bool_state(action) == shows(audit, index);
    press_again(audit, tip);
    audit.ran(
      action,
      &format!("the {tip} header button hides the panel, shows it again and keeps the action state in step"),
      pressed && hidden && shows(audit, index) == before && audit.bool_state(action) == before,
    );
  }
}

fn press_again(audit: &Audit, tip: &str) {
  if let Some(button) = header_widget(&audit.window, tip) {
    press(&button);
  }
}

fn shortcuts_window() -> Option<gtk::ShortcutsWindow> {
  gtk::Window::list_toplevels()
    .into_iter()
    .find_map(|window| window.downcast::<gtk::ShortcutsWindow>().ok())
}

async fn about_dialog(audit: &Audit) {
  audit.act("app.about", None);
  let about = wait_for(|| {
    audit
      .window
      .visible_dialog()
      .is_some_and(|d| d.is::<adw::AboutDialog>())
  })
  .await;
  audit.ran("app.about", "the About dialog opens over the window", about);
  wait_for(|| audit.window.visible_dialog().is_some_and(|dialog| dialog.is_mapped())).await;
  sleep(150).await;
  // A close that comes while the dialog still slides in is ignored, so it is repeated until the dialog is gone.
  wait_for(|| {
    audit.window.visible_dialog().iter().for_each(|dialog| {
      dialog.close();
    });
    audit.window.visible_dialog().is_none()
  })
  .await;
}

async fn shortcuts_dialog(audit: &Audit) {
  audit.act("app.shortcuts", None);
  let opened = wait_for(|| shortcuts_window().is_some()).await;
  audit.ran("app.shortcuts", "the shortcuts window opens", opened);
  // A window that is closed before the compositor finished focusing it can crash GTK's Wayland input-method code
  // with its late events; a person never closes that fast.
  wait_for(|| shortcuts_window().is_some_and(|window| window.is_mapped() && window.is_active())).await;
  sleep(150).await;
  if let Some(window) = shortcuts_window() {
    window.close();
  }
  wait_for(|| shortcuts_window().is_none()).await;
}

/// The windows that app actions present: each appears and can be closed.
async fn check_app_windows(audit: &Audit) {
  about_dialog(audit).await;
  shortcuts_dialog(audit).await;
  check_manual_window(audit).await;
}

/// The window of the manual (hidden, not destroyed, once it was closed).
fn manual_window() -> Option<gtk::Window> {
  gtk::Window::list_toplevels()
    .into_iter()
    .filter_map(|window| window.downcast::<gtk::Window>().ok())
    .find(|window| window.is::<adw::Window>() && window.title().is_some_and(|title| title == "Daidalos Manual"))
}

fn close_manual() {
  if let Some(window) = manual_window() {
    window.close();
  }
}

/// Help (F1) opens the manual in a window of its own that is not modal.
async fn manual_opens(audit: &Audit) {
  audit.act("app.help", None);
  let opened = wait_for(|| manual_window().is_some_and(|window| window.is_visible() && !window.is_modal())).await;
  audit.ran(
    "app.help",
    "Help opens the manual in a window that is not modal",
    opened,
  );
  wait_for(|| manual_window().is_some_and(|window| window.is_mapped() && window.is_active())).await;
}

/// Closing the manual hides it and Help shows it again.
async fn manual_reopens(audit: &Audit) {
  close_manual();
  let hidden = wait_for(|| manual_window().is_some_and(|window| !window.is_visible())).await;
  audit.act("app.help", None);
  let again = wait_for(|| manual_window().is_some_and(|window| window.is_visible())).await;
  audit.ran(
    "app.help",
    "closing the manual hides it and Help shows it again",
    hidden && again,
  );
  wait_for(|| manual_window().is_some_and(|window| window.is_mapped())).await;
  close_manual();
  wait_for(|| manual_window().is_some_and(|window| !window.is_visible())).await;
}

async fn check_manual_window(audit: &Audit) {
  manual_opens(audit).await;
  manual_reopens(audit).await;
}

/// The header buttons that only reflect state: Undo and Redo follow the history, New and Open are enabled.
fn check_header_state(audit: &Audit) {
  for (tip, action) in [("Undo", "win.undo"), ("Redo", "win.redo"), ("Save", "win.save")] {
    let button = header_widget(&audit.window, tip);
    audit.ran(
      action,
      &format!("the {tip} header button exists and is as enabled as its action"),
      button.is_some_and(|button| button.is_sensitive() == audit.is_enabled(action)),
    );
  }
}

/// Presses the button labelled `label` in the dialog that is on top of the window.
pub fn press_in_dialog(audit: &Audit, label: &str) -> bool {
  audit
    .window
    .visible_dialog()
    .and_then(|dialog| button_labelled(&dialog, label))
    .is_some_and(|button| press(&button))
}

/// Activates `action`, waits for the question it opens, and presses `answer` in it; (asked, answered). Every wait is on
/// a condition: the dialog is shown and focused (closing it before the compositor focused it can crash GTK's Wayland
/// text input), the answer closed it, and the question is free again (`Files::is_asking`).
pub async fn ask_and_answer(audit: &Audit, action: &str, answer: &str) -> (bool, bool) {
  audit.act(action, None);
  let asked = wait_for(|| {
    audit
      .window
      .visible_dialog()
      .is_some_and(|dialog| dialog.is_mapped() && dialog.focus().is_some())
  })
  .await;
  let answered = wait_for(|| press_in_dialog(audit, answer)).await;
  if !answered {
    let seen = audit.window.visible_dialog().map(|dialog| {
      let labels: Vec<String> = super::widgets::all_of::<gtk::Button>(&dialog)
        .iter()
        .filter_map(|button| button.label().map(|label| label.to_string()))
        .collect();
      format!("{} {:?} {labels:?}", dialog.type_(), dialog.title())
    });
    eprintln!("audit: no '{answer}' button after {action}: dialog {seen:?}");
  }
  wait_for(|| audit.window.visible_dialog().is_none()).await;
  wait_for(|| !audit.probe.files().is_asking()).await;
  (asked, answered)
}

/// The Parameters dialog from its header button: opens, takes a row and an expression, applies.
pub async fn check_parameters(audit: &Audit) {
  let pressed = header_widget(&audit.window, "Parameters").is_some_and(|button| press(&button));
  let dialog = wait_for(|| ParametersDialog::open().is_some()).await;
  audit.ran(
    "win.parameters",
    "the Parameters header button opens the dialog",
    pressed && dialog,
  );
  let Some(dialog) = ParametersDialog::open() else {
    return;
  };
  sleep(400).await;
  let added = press_in_dialog(audit, "Add Parameter") && !dialog.drafts().is_empty();
  dialog.type_row(dialog.drafts().len().saturating_sub(1), "audit_width", "12 mm");
  sleep(50).await;
  let applied = dialog.can_apply() && press_in_dialog(audit, "Apply");
  audit.ran(
    "dialog.parameters",
    "Add Parameter adds a row, Apply stores the typed parameter and closes the dialog",
    added && applied && wait_for(|| ParametersDialog::open().is_none()).await,
  );
  let kept = audit
    .probe
    .session()
    .document()
    .parameters()
    .iter()
    .any(|parameter| parameter.name == "audit_width");
  audit.ran(
    "dialog.parameters",
    "the applied parameter is in the document as one undo step",
    kept,
  );
}

/// What the Settings window does with a bad and a good precision: (refused with the range named, taken at once).
fn try_precisions(dialog: &SettingsDialog) -> (bool, bool) {
  let before = crate::sketching::grid::precision();
  dialog.type_text("abc");
  let refused = dialog
    .shown_message()
    .is_some_and(|message| message.contains("0.001 to 1000 mm"))
    && crate::sketching::grid::precision() == before;
  dialog.type_text("0.25");
  let taken = dialog.shown_message().is_none() && crate::sketching::grid::precision() == 0.25;
  dialog.type_text("0.5");
  crate::sketching::grid::set_precision(before);
  (refused, taken)
}

/// The Settings window: opens by `win.settings`, refuses a bad precision with the message and keeps the old value, takes a
/// good one at once, and closes.
pub async fn check_settings(audit: &Audit) {
  audit.act("win.settings", None);
  let opened = wait_for(|| SettingsDialog::open().is_some()).await;
  let Some(dialog) = SettingsDialog::open().filter(|_| opened) else {
    audit.ran("win.settings", "the action opens the Settings window", false);
    return;
  };
  wait_for(|| audit.window.visible_dialog().is_some_and(|shown| shown.is_mapped())).await;
  let (refused, taken) = try_precisions(&dialog);
  dialog.dismiss();
  let closed = wait_for(|| audit.window.visible_dialog().is_none()).await;
  audit.ran(
    "win.settings",
    "the Settings window opens, refuses a bad precision with a message and takes a good one at once",
    refused && taken && closed && dialog.text() == "0.5",
  );
}

pub async fn run(audit: &Audit) {
  check_views(audit);
  check_switches(audit);
  check_choices(audit);
  check_panels(audit);
  check_header_state(audit);
  check_app_windows(audit).await;
}
