//! The launch audit (`--smoke-launch`): the window as the normal `activate()` leaves it, with nothing holding the shell
//! or any widget but the application and its widget tree. Actions that hold only weak references to the tool UI do
//! nothing when the shell was dropped (the Create/Edit menu once did nothing for this reason), so every function is driven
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

/// Whether a log text is about a missing minimum size ("... does not have a minimum size ...") or a content wider or
/// taller than its Adw window or dialog ("... exceeds AdwWindow width: requested N px, M px available").
fn is_size_message(text: &str) -> bool {
  text.contains("does not have a minimum size")
    || text.contains(" exceeds Adw") && (text.contains(" width:") || text.contains(" height:"))
}

/// Counts the size messages and passes every message on to the default writer.
pub fn watch_size_warnings() {
  static INSTALLED: Once = Once::new();
  INSTALLED.call_once(|| {
    glib::log_set_writer_func(|level, fields| {
      let size_message = fields
        .iter()
        .any(|field| field.key() == "MESSAGE" && field.value_str().is_some_and(is_size_message));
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

#[cfg(test)]
mod tests {
  use super::*;

  /// The writer is process-wide and can be installed only once; this is the only test that installs it.
  #[test]
  fn the_size_watcher_counts_only_minimum_size_messages_and_survives_a_second_install() {
    watch_size_warnings();
    watch_size_warnings();
    let count = || SIZE_WARNINGS.load(Ordering::Relaxed);
    let start = count();
    glib::g_warning!(
      "Adwaita",
      "AdwApplicationWindow 0x1 does not have a minimum size, set the 'width-request' property"
    );
    assert_eq!(count(), start + 1);
    glib::g_warning!(
      "Adwaita",
      "AdwDialog 0x2 exceeds AdwApplicationWindow width: requested 800 px, 720 px available"
    );
    assert_eq!(count(), start + 2);
    glib::g_warning!(
      "Adwaita",
      "AdwWindow 0x3 exceeds AdwWindow width: requested 900 px, 560 px available"
    );
    glib::g_warning!(
      "Adwaita",
      "AdwDialog 0x4 exceeds AdwDialog height: requested 900 px, 500 px available"
    );
    assert_eq!(count(), start + 4);
    glib::g_warning!("Adwaita", "AdwBin 0x5 exceeds nothing in particular");
    assert_eq!(count(), start + 4);
    glib::g_warning!("Gtk", "some unrelated warning about a minimum of something");
    glib::g_message!("Gtk", "does not have a minimum size is only a message about a file");
    assert_eq!(
      count(),
      start + 5,
      "a message with the text counts whatever its level (documented behaviour)"
    );
  }
}
