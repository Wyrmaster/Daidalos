//! The launch check (`--smoke-launch`): the window as the normal `activate()` leaves it, with no smoke driver holding
//! the shell. Actions that hold only weak references to the tool UI do nothing when the shell was dropped (the Create
//! menu once did nothing for this reason), so this run drives the window through its action group only and reads the
//! result from the widget tree.

use std::time::Duration;

use adw::prelude::*;
use gtk::gio::prelude::ActionGroupExt;

use crate::smoke::{SmokeReport, mark_failed};

/// How long the window gets to settle before the actions are activated.
const SETTLE: Duration = Duration::from_millis(1000);

/// The first visible widget with the CSS class `class` below `root`.
fn find_visible(root: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
  if root.is_visible() && root.has_css_class(class) {
    return Some(root.clone());
  }
  let mut child = root.first_child();
  while let Some(widget) = child {
    if let Some(found) = find_visible(&widget, class) {
      return Some(found);
    }
    child = widget.next_sibling();
  }
  None
}

fn hint_text(window: &gtk::ApplicationWindow) -> Option<String> {
  let hint = find_visible(window.upcast_ref(), "daidalos-hint")?;
  hint.downcast_ref::<gtk::Label>().map(|label| label.text().to_string())
}

fn measure_is_on(window: &gtk::ApplicationWindow) -> bool {
  window
    .action_state("measure")
    .and_then(|state| state.get::<bool>())
    .unwrap_or(false)
}

fn check(app: &adw::Application) -> SmokeReport {
  let mut report = SmokeReport::default();
  let Some(window) = app.active_window().and_downcast::<gtk::ApplicationWindow>() else {
    report.check("launch: the application has a window", false);
    return report;
  };
  ActionGroupExt::activate_action(&window, "tool-sketch", None);
  let hint = hint_text(&window);
  report.check(
    "launch: the Create menu's New Sketch shows the plane hint",
    hint.is_some_and(|text| text.contains("plane")),
  );
  report.check(
    "launch: New Sketch shows the plane palette",
    find_visible(window.upcast_ref(), "daidalos-palette").is_some(),
  );
  ActionGroupExt::activate_action(&window, "measure", None);
  report.check(
    "launch: the Measure action switches the measure tool on",
    measure_is_on(&window),
  );
  report
}

/// Checks the launched window after `SETTLE` and quits the application.
pub fn start(app: &adw::Application) {
  let app = app.clone();
  glib::timeout_add_local_once(SETTLE, move || {
    let report = check(&app);
    print!("{}", report.render());
    if !report.passed() {
      mark_failed();
    }
    app.quit();
  });
}
