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

use std::time::Duration;

use adw::prelude::*;

use crate::smoke::mark_failed;
use crate::smoke_panels::wait_for;
use audit::Audit;
pub use audit::Probe;

/// The whole audit may take this long (seconds) before the process is killed with exit code 2.
const WATCHDOG: u64 = 240;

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
