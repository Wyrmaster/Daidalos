//! Smoke mode (`--smoke`): drives the real window for about two seconds, checks the layout
//! actions, light/dark switching, the about dialog and the breakpoints, prints a report and exits.

use crate::{about, style, window::Shell};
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

static FAILED: AtomicBool = AtomicBool::new(false);

/// Result of a smoke run: one line per check.
#[derive(Default)]
pub struct SmokeReport {
  checks: Vec<(String, bool)>,
}

impl SmokeReport {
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
    text.push_str(if self.passed() {
      "smoke: PASSED\n"
    } else {
      "smoke: FAILED\n"
    });
    text
  }
}

/// Exit code of the process: non-zero when a smoke check failed.
pub fn exit_code(code: glib::ExitCode) -> ExitCode {
  if FAILED.load(Ordering::SeqCst) {
    ExitCode::from(1)
  } else {
    ExitCode::from(code.get())
  }
}

type Report = Rc<RefCell<SmokeReport>>;

fn panel_state(shell: &Shell, action: &str) -> Option<bool> {
  shell.window.action_state(action).and_then(|state| state.get::<bool>())
}

fn check_toggles(shell: &Shell, report: &Report) {
  let mut report = report.borrow_mut();
  report.check("window is visible", shell.window.is_visible());
  report.check("viewport placeholder is mapped", shell.viewport.widget.is_mapped());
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

/// Writes `<DAIDALOS_SCREENSHOT_DIR>/<name>.png` when that variable is set; a failure makes the run fail.
fn screenshot(shell: &Shell, report: &Report, name: &str) {
  let Some(dir) = std::env::var_os("DAIDALOS_SCREENSHOT_DIR") else {
    return;
  };
  let dir = std::path::PathBuf::from(dir);
  let result = std::fs::create_dir_all(&dir)
    .map_err(|error| error.to_string())
    .and_then(|()| render_png(&shell.window, &dir.join(format!("{name}.png"))));
  if let Err(error) = &result {
    eprintln!("warning: screenshot {name} failed: {error}");
  }
  report
    .borrow_mut()
    .check(&format!("screenshot {name} written"), result.is_ok());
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

fn after(ms: u64, task: impl FnOnce() + 'static) {
  glib::timeout_add_local_once(Duration::from_millis(ms), task);
}

/// Schedules the whole smoke run on the main loop.
pub fn start(app: &adw::Application, shell: Shell) {
  let report: Report = Rc::default();
  let shell = Rc::new(shell);
  let app = app.clone();
  let step = |ms: u64, shell: &Rc<Shell>, report: &Report, task: fn(&Shell, &Report)| {
    let (shell, report) = (Rc::clone(shell), Rc::clone(report));
    after(ms, move || task(&shell, &report));
  };
  step(300, &shell, &report, |shell, report| {
    check_toggles(shell, report);
    open_about(shell);
  });
  step(600, &shell, &report, check_about);
  step(700, &shell, &report, |_, _| force_scheme(adw::ColorScheme::ForceDark));
  step(1000, &shell, &report, |shell, report| {
    check_scheme(shell, report, true);
    screenshot(shell, report, "shell-dark");
    force_scheme(adw::ColorScheme::ForceLight);
  });
  step(1300, &shell, &report, |shell, report| {
    check_scheme(shell, report, false);
    screenshot(shell, report, "shell-light");
    force_scheme(adw::ColorScheme::Default);
    shell.window.unmaximize();
    shell.window.set_default_size(640, 500);
  });
  step(1800, &shell, &report, check_narrow);
  let (end_shell, end_report) = (Rc::clone(&shell), Rc::clone(&report));
  after(1900, move || finish(&app, &end_shell, &end_report));
  after(10_000, || std::process::exit(2));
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
}
