//! Smoke mode (`--smoke`): drives the real window for about 30 seconds, checks the layout actions, light/dark switching, the
//! about dialog, the shortcuts window and the breakpoints, then the viewport, panels, tools, sketch and constraint parts, prints a report and exits.
//! Real pointer and key input is blocked meanwhile (`block_real_input`), and camera animations and frame read-backs do not
//! wait for the compositor (`Viewport::settle_camera`, `Viewport::capture`), so the run does not depend on the window being
//! visible or focused; one transition still runs on the real frame clock and is skipped when no frames arrive.

use crate::{
  about, smoke_constraints, smoke_edit, smoke_gl, smoke_panels, smoke_sketch, smoke_tools, style, window::Shell,
};
use adw::prelude::*;
use gtk::gio::prelude::ActionGroupExt;
use gtk::glib;
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Window width in pixels below which both panels must be collapsed.
const NARROW_LIMIT: i32 = 700;
/// The run is killed with exit code 2 after this long (the integration test has its own, longer limit).
const WATCHDOG: Duration = Duration::from_secs(150);

static FAILED: AtomicBool = AtomicBool::new(false);

/// Result of a smoke run: one line per check.
#[derive(Default)]
pub struct SmokeReport {
  checks: Vec<(String, bool)>,
  notes: Vec<String>,
}

impl SmokeReport {
  /// A line that is printed but is neither a pass nor a failure (a skipped part of the run).
  pub fn note(&mut self, text: &str) {
    self.notes.push(text.to_string());
  }

  pub fn check(&mut self, name: &str, passed: bool) {
    self.checks.push((name.to_string(), passed));
  }

  pub fn passed(&self) -> bool {
    !self.checks.is_empty() && self.checks.iter().all(|(_, ok)| *ok)
  }

  pub fn render(&self) -> String {
    let mut text = String::new();
    for (name, ok) in &self.checks {
      text.push_str(&format!("{} {name}\n", if *ok { "ok  " } else { "FAIL" }));
    }
    for note in &self.notes {
      text.push_str(&format!("{note}\n"));
    }
    text.push_str(if self.passed() {
      "smoke: PASSED\n"
    } else {
      "smoke: FAILED\n"
    });
    text
  }
}

/// Makes the process exit with code 1 (a benchmark found a problem).
pub fn mark_failed() {
  FAILED.store(true, Ordering::SeqCst);
}

/// Exit code of the process: non-zero when a smoke check failed.
pub fn exit_code(code: glib::ExitCode) -> ExitCode {
  if FAILED.load(Ordering::SeqCst) {
    ExitCode::from(1)
  } else {
    ExitCode::from(code.get())
  }
}

pub type Report = Rc<RefCell<SmokeReport>>;

fn panel_state(shell: &Shell, action: &str) -> Option<bool> {
  shell.window.action_state(action).and_then(|state| state.get::<bool>())
}

fn check_toggles(shell: &Shell, report: &Report) {
  let mut report = report.borrow_mut();
  report.check("window is visible", shell.window.is_visible());
  report.check("viewport is mapped", shell.viewport.widget.is_mapped());
  report.check(
    "both panels visible at start",
    shell.browser.shows_sidebar() && shell.properties.shows_sidebar(),
  );
  ActionGroupExt::activate_action(&shell.window, "toggle-browser", None);
  ActionGroupExt::activate_action(&shell.window, "toggle-properties", None);
  report.check(
    "toggle actions hide both panels",
    !shell.browser.shows_sidebar()
      && !shell.properties.shows_sidebar()
      && panel_state(shell, "toggle-browser") == Some(false)
      && panel_state(shell, "toggle-properties") == Some(false),
  );
  let layout = shell.keeper.current();
  report.check(
    "hidden panels are remembered",
    !layout.browser_visible && !layout.properties_visible,
  );
  ActionGroupExt::activate_action(&shell.window, "toggle-browser", None);
  ActionGroupExt::activate_action(&shell.window, "toggle-properties", None);
  report.check(
    "toggle actions show both panels",
    shell.browser.shows_sidebar() && shell.properties.shows_sidebar(),
  );
  shell.keeper.flush();
  report.check(
    "layout round-trips through the store",
    shell.keeper.stored() == shell.keeper.current(),
  );
}

fn open_about(shell: &Shell) {
  if let Some(app) = shell.window.application() {
    ActionGroupExt::activate_action(&app, "about", None);
  }
}

fn check_about(shell: &Shell, report: &Report) {
  let dialog = shell.window.visible_dialog();
  report.borrow_mut().check("about dialog opens", dialog.is_some());
  if let Some(dialog) = dialog.and_then(|dialog| dialog.downcast::<adw::AboutDialog>().ok()) {
    let version = dialog.version();
    report.borrow_mut().check(
      "about dialog shows version without build number",
      version == about::app_version() && about::is_plain_version(&version),
    );
    dialog.close();
  }
}

fn check_scheme(shell: &Shell, report: &Report, dark: bool) {
  let manager = adw::StyleManager::default();
  let palette = style::current_palette(&manager);
  let background_is_dark = palette.background[0] < 0.5;
  let mut report = report.borrow_mut();
  let name = if dark { "dark" } else { "light" };
  report.check(&format!("style manager reports {name}"), manager.is_dark() == dark);
  report.check(&format!("palette follows {name}"), background_is_dark == dark);
  report.check(&format!("{name} window is mapped"), shell.window.is_mapped());
}

fn force_scheme(scheme: adw::ColorScheme) {
  adw::StyleManager::default().set_color_scheme(scheme);
}

/// Renders the window into a PNG.
fn render_png(window: &adw::ApplicationWindow, path: &std::path::Path) -> Result<(), String> {
  let snapshot = gtk::Snapshot::new();
  gtk::WidgetPaintable::new(Some(window)).snapshot(&snapshot, f64::from(window.width()), f64::from(window.height()));
  let node = snapshot.to_node().ok_or("nothing to render")?;
  let renderer = window
    .native()
    .and_then(|native| native.renderer())
    .ok_or("window has no renderer")?;
  renderer
    .render_texture(node, None)
    .save_to_png(path)
    .map_err(|error| error.to_string())
}

/// The directory of `DAIDALOS_SCREENSHOT_DIR`, when set.
pub fn screenshot_dir() -> Option<std::path::PathBuf> {
  std::env::var_os("DAIDALOS_SCREENSHOT_DIR").map(std::path::PathBuf::from)
}

fn write_png(shell: &Shell, dir: &std::path::Path, name: &str) -> Result<(), String> {
  std::fs::create_dir_all(dir)
    .map_err(|error| error.to_string())
    .and_then(|()| render_png(&shell.window, &dir.join(format!("{name}.png"))))
}

fn note_screenshot(report: &Report, name: &str, result: &Result<(), String>) {
  if let Err(error) = result {
    eprintln!("warning: screenshot {name} failed: {error}");
  }
  report
    .borrow_mut()
    .check(&format!("screenshot {name} written"), result.is_ok());
}

/// Writes `<DAIDALOS_SCREENSHOT_DIR>/<name>.png` when that variable is set; a failure makes the run fail.
pub fn screenshot(shell: &Shell, report: &Report, name: &str) {
  let Some(dir) = screenshot_dir() else {
    return;
  };
  note_screenshot(report, name, &write_png(shell, &dir, name));
}

/// Like `screenshot`, for a window that a busy or covered desktop does not repaint at once: presents the window and tries
/// again a few times before it gives up.
pub async fn screenshot_retry(shell: &Shell, report: &Report, name: &str) {
  let Some(dir) = screenshot_dir() else {
    return;
  };
  let mut result = write_png(shell, &dir, name);
  for _ in 0..8 {
    if result.is_ok() {
      break;
    }
    shell.window.present();
    sleep(400).await;
    result = write_png(shell, &dir, name);
  }
  note_screenshot(report, name, &result);
}

fn check_narrow(shell: &Shell, report: &Report) {
  let mut report = report.borrow_mut();
  if shell.window.width() >= NARROW_LIMIT {
    report.check("narrow window checks skipped (the window did not shrink)", true);
    return;
  }
  report.check("narrow window collapses the browser", shell.browser.is_collapsed());
  report.check(
    "narrow window collapses the properties panel",
    shell.properties.is_collapsed(),
  );
}

fn finish(app: &adw::Application, shell: &Shell, report: &Report) {
  let persistent = shell.keeper.is_persistent();
  let report = report.borrow();
  println!("daidalos smoke run, version {}", about::app_version());
  println!(
    "settings: {}",
    if persistent {
      "gsettings (memory backend)"
    } else {
      "memory only (schema not found)"
    }
  );
  print!("{}", report.render());
  if !report.passed() {
    FAILED.store(true, Ordering::SeqCst);
  }
  app.quit();
}

/// Waits on the main loop (other tasks and the GL area keep running).
pub async fn sleep(ms: u64) {
  glib::timeout_future(Duration::from_millis(ms)).await;
}

/// The parts of the smoke run that use the tool framework: dialogs, sketch mode, constraints.
async fn tool_parts(shell: &Rc<Shell>, report: &Report) {
  smoke_tools::run(shell, report).await;
  smoke_sketch::run(shell, report).await;
  smoke_constraints::run(shell, report).await;
  smoke_edit::run(shell, report).await;
}

/// The whole smoke run: window checks, then the viewport checks, then the narrow window.
/// The shortcuts window (`GtkShortcutsWindow`: libadwaita's dialog needs 1.8) opens and closes.
async fn check_shortcuts(shell: &Shell, report: &Report) {
  if let Some(app) = shell.window.application() {
    ActionGroupExt::activate_action(&app, "shortcuts", None);
  }
  sleep(300).await;
  let window = gtk::Window::list_toplevels()
    .into_iter()
    .find_map(|window| window.downcast::<gtk::ShortcutsWindow>().ok());
  report.borrow_mut().check("shortcuts window opens", window.is_some());
  if let Some(window) = window {
    window.close();
  }
}

async fn sequence(shell: &Rc<Shell>, report: &Report) {
  sleep(300).await;
  check_toggles(shell, report);
  open_about(shell);
  sleep(300).await;
  check_about(shell, report);
  check_shortcuts(shell, report).await;
  force_scheme(adw::ColorScheme::ForceDark);
  sleep(300).await;
  check_scheme(shell, report, true);
  screenshot(shell, report, "shell-dark");
  force_scheme(adw::ColorScheme::ForceLight);
  sleep(300).await;
  check_scheme(shell, report, false);
  screenshot(shell, report, "shell-light");
  force_scheme(adw::ColorScheme::Default);
  smoke_gl::run(shell, report).await;
  smoke_panels::run(shell, report).await;
  tool_parts(shell, report).await;
  shell.window.unmaximize();
  shell.window.set_default_size(640, 500);
  sleep(500).await;
  check_narrow(shell, report);
}

/// Stops the pointer, keys and scrolling of the real user (or a pointer that rests where the window opens) from reaching
/// the window: the run feeds its tools with events of its own, and a stray motion event between two of them moves the tool's
/// pointer somewhere else (the cause of the flaky marker check). Actions and calls are not input events and still work.
fn block_real_input(window: &adw::ApplicationWindow) {
  use gtk::gdk::EventType;
  let legacy = gtk::EventControllerLegacy::new();
  legacy.set_propagation_phase(gtk::PropagationPhase::Capture);
  legacy.connect_event(|_, event| {
    let input = matches!(
      event.event_type(),
      EventType::MotionNotify
        | EventType::ButtonPress
        | EventType::ButtonRelease
        | EventType::KeyPress
        | EventType::KeyRelease
        | EventType::Scroll
        | EventType::TouchBegin
        | EventType::TouchUpdate
        | EventType::TouchEnd
        | EventType::TouchpadSwipe
        | EventType::TouchpadPinch
    );
    glib::Propagation::from(input)
  });
  window.add_controller(legacy);
}

/// Schedules the whole smoke run on the main loop.
pub fn start(app: &adw::Application, shell: Shell) {
  block_real_input(&shell.window);
  let report: Report = Rc::default();
  let shell = Rc::new(shell);
  let app = app.clone();
  glib::spawn_future_local(async move {
    sequence(&shell, &report).await;
    finish(&app, &shell, &report);
  });
  glib::timeout_add_local_once(WATCHDOG, || std::process::exit(2));
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn empty_report_does_not_pass() {
    assert!(!SmokeReport::default().passed());
  }

  #[test]
  fn report_fails_when_one_check_fails() {
    let mut report = SmokeReport::default();
    report.check("a", true);
    assert!(report.passed());
    report.check("b", false);
    assert!(!report.passed());
    let text = report.render();
    assert!(text.contains("ok   a") && text.contains("FAIL b") && text.ends_with("smoke: FAILED\n"));
  }

  #[test]
  fn notes_are_printed_before_the_verdict_and_do_not_fail_the_run() {
    let mut report = SmokeReport::default();
    report.check("a", true);
    report.note("viewport: SKIPPED (no GL)");
    let text = report.render();
    assert!(report.passed());
    assert!(text.contains("viewport: SKIPPED (no GL)\nsmoke: PASSED"));
  }
}
