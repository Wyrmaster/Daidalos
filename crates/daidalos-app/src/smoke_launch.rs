//! The launch audit (`--smoke-launch`): the window as the normal `activate()` leaves it, with nothing holding the shell
//! or any widget but the application and its widget tree. Actions that hold only weak references to the tool UI do
//! nothing when the shell was dropped (the Create menu once did nothing for this reason), so every function is driven
//! through the window's action group, its header and palette buttons, its dialogs and the key controllers, and the
//! effect is read from the widget tree and from weak handles (`Probe`).
//!
//! - `static_checks`: menus, header buttons, accelerators and the shortcuts window name real actions.
//! - `table`: the window actions that need no special document.
//! - `sketch`: New Sketch, drawing, constraints and every palette function.
//! - `scenario`: the end-to-end run from New to Export and Import.

mod audit;
mod drive;
mod menus;
mod more;
mod scenario;
mod sketch;
mod states;
mod static_checks;
mod table;
mod widgets;

use std::sync::Once;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use adw::prelude::*;

use crate::smoke::mark_failed;
use crate::smoke_panels::wait_for;
use audit::Audit;
pub use audit::Probe;

/// The whole audit may take this long (seconds) before the process is killed with exit code 2.
const WATCHDOG: u64 = 360;

/// GTK and Adwaita log messages about a missing or too small window minimum size seen so far.
static SIZE_WARNINGS: AtomicUsize = AtomicUsize::new(0);

/// Counts the size messages and passes every message on to the default writer.
pub fn watch_size_warnings() {
  static INSTALLED: Once = Once::new();
  INSTALLED.call_once(|| {
    glib::log_set_writer_func(|level, fields| {
      let size_message = fields.iter().any(|field| {
        field.key() == "MESSAGE"
          && field.value_str().is_some_and(|text| {
            text.contains("does not have a minimum size") || text.contains("exceeds AdwApplicationWindow")
          })
      });
      if size_message {
        SIZE_WARNINGS.fetch_add(1, Ordering::Relaxed);
      }
      glib::log_writer_default(level, fields)
    });
  });
}

async fn audit(app: adw::Application, probe: Probe) {
  let Some(window) = app.active_window().and_downcast::<adw::ApplicationWindow>() else {
    println!("FAIL launch: the application has a window\nsmoke: FAILED");
    mark_failed();
    app.quit();
    return;
  };
  wait_for(|| window.is_mapped()).await;
  let audit = Audit::new(&app, window, probe);
  audit.ran(
    "launch",
    "the shell is alive after activate() returned",
    audit.probe.alive(),
  );
  if audit.probe.alive() {
    static_checks::run(&audit);
    table::run(&audit).await;
    scenario::run(&audit).await;
    scenario::coverage(&audit);
    audit.ran(
      "log.window-size",
      "no warning about a missing or too small window minimum size was logged",
      SIZE_WARNINGS.load(Ordering::Relaxed) == 0,
    );
    more::quit(&audit);
  }
  print!("{}", audit.render());
  if !audit.passed() {
    mark_failed();
  }
  app.quit();
}

/// Runs the audit on the main loop once the window is up.
pub fn start(app: &adw::Application, probe: Probe) {
  let app = app.clone();
  glib::spawn_future_local(audit(app, probe));
  glib::timeout_add_local_once(Duration::from_secs(WATCHDOG), || std::process::exit(2));
}
