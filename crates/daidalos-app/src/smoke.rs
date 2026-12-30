//! Smoke mode (`--smoke`): drives the real window for about 30 seconds, checks the layout actions, light/dark switching, the
//! about dialog, the shortcuts window and the breakpoints, then the viewport, panels, tools, sketch and constraint parts, prints a report and exits.
//! Real pointer and key input is blocked meanwhile (`block_real_input`), and camera animations and frame read-backs do not
//! wait for the compositor (`Viewport::settle_camera`, `Viewport::capture`), so the run does not depend on the window being
//! visible or focused; one transition still runs on the real frame clock and is skipped when no frames arrive.

use crate::settings::work_area::WorkAreaScheme;
use crate::{
  about, smoke_constraints, smoke_edit, smoke_features, smoke_files, smoke_flow, smoke_gl, smoke_manual, smoke_modify,
  smoke_panels, smoke_sketch, smoke_timeline, smoke_tools, smoke_transfer, smoke_tutorial, style, window::Shell,
};
use adw::prelude::*;
use gtk::gio::prelude::ActionGroupExt;
use gtk::glib;
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Window width in pixels below which both panels must be collapsed.
const NARROW_LIMIT: i32 = 760;
/// A single part is killed with exit code 2 after this long (seconds)...
const PART_WATCHDOG: u64 = 120;
/// ...and the whole run after this long. `DAIDALOS_SMOKE_WATCHDOG` (seconds) replaces either; it only changes the limit and
/// never turns a smoke run on.
const RUN_WATCHDOG: u64 = 300;
/// The accepted range of the override: a hostile value is clamped into it, text that is no number is ignored.
const WATCHDOG_RANGE: (u64, u64) = (10, 3600);

/// The parts of the smoke run. Each one starts from a document of its own, so it can run alone (`--smoke-part <name>`);
/// `--smoke` runs them all in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
  Window,
  Viewport,
  Panels,
  Tools,
  Features,
  Sketch,
  Constraints,
  Edit,
  Modify,
  Timeline,
  Files,
  Transfer,
  Manual,
  Tutorial,
  Flow,
}

impl Part {
  pub const ALL: [Self; 15] = [
    Self::Window,
    Self::Viewport,
    Self::Panels,
    Self::Tools,
    Self::Features,
    Self::Sketch,
    Self::Constraints,
    Self::Edit,
    Self::Modify,
    Self::Timeline,
    Self::Files,
    Self::Transfer,
    Self::Manual,
    Self::Tutorial,
    Self::Flow,
  ];

  /// The names in the order of `ALL` (and of the variants).
  const NAMES: [&'static str; 15] = [
    "window",
    "viewport",
    "panels",
    "tools",
    "features",
    "sketch",
    "constraints",
    "edit",
    "modify",
    "timeline",
    "files",
    "transfer",
    "manual",
    "tutorial",
    "flow",
  ];

  pub fn name(self) -> &'static str {
    Self::NAMES[self as usize]
  }

  pub fn parse(name: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|part| part.name() == name)
  }
}

/// The watchdog in seconds: the override from the text (clamped), else `default`.
fn watchdog_seconds(over: Option<&str>, default: u64) -> u64 {
  over
    .and_then(|text| text.trim().parse::<u64>().ok())
    .map_or(default, |seconds| seconds.clamp(WATCHDOG_RANGE.0, WATCHDOG_RANGE.1))
}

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

/// The luminance of a colour (for telling light ink from dark ink).
fn ink_luminance(ink: gtk::gdk::RGBA) -> f32 {
  0.2126 * ink.red() + 0.7152 * ink.green() + 0.0722 * ink.blue()
}

/// FR-22 (AC-22.4): dark app with a light work area, set through the store like the settings window does. The work area
/// is painted light while the window text (header, panels) keeps the light-on-dark ink of the dark app, so it differs
/// from the ink drawn on the work area. The setting goes back to Follow afterwards.
async fn work_area_part(shell: &Rc<Shell>, report: &Report) {
  force_scheme(adw::ColorScheme::ForceDark);
  shell.keeper.set_work_area(WorkAreaScheme::Light);
  sleep(300).await;
  let manager = adw::StyleManager::default();
  let palette = style::current_palette(&manager);
  let work_area = shell.viewport.colors();
  let menu_ink = ink_luminance(shell.window.color());
  {
    let mut report = report.borrow_mut();
    report.check("work area: the app is dark", manager.is_dark());
    report.check(
      "work area: light work area has a light background",
      palette.background[0] > 0.8,
    );
    report.check("work area: the viewport colours are the light ones", !work_area.dark);
    report.check(
      "work area: the menu and panel text stays light on the dark app",
      menu_ink > 0.5,
    );
    report.check(
      "work area: the menu ink differs from the work-area ink",
      (menu_ink - work_area.edge[0]).abs() > 0.5,
    );
  }
  screenshot(shell, report, "shell-dark-app-light-work-area");
  shell.keeper.set_work_area(WorkAreaScheme::Follow);
  force_scheme(adw::ColorScheme::Default);
}

/// The checks of the window itself: panel toggles, about, shortcuts, light and dark.
async fn window_part(shell: &Rc<Shell>, report: &Report) {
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
  work_area_part(shell, report).await;
}

async fn run_part(shell: &Rc<Shell>, report: &Report, part: Part) {
  match part {
    Part::Window => window_part(shell, report).await,
    Part::Viewport => smoke_gl::run(shell, report).await,
    Part::Panels => smoke_panels::run(shell, report).await,
    Part::Tools => smoke_tools::run(shell, report).await,
    Part::Features => smoke_features::run(shell, report).await,
    other => run_sketch_part(shell, report, other).await,
  }
}

/// The parts that came with the sketch tools and the dialogs after them.
async fn run_sketch_part(shell: &Rc<Shell>, report: &Report, part: Part) {
  match part {
    Part::Sketch => smoke_sketch::run(shell, report).await,
    Part::Constraints => smoke_constraints::run(shell, report).await,
    Part::Edit => smoke_edit::run(shell, report).await,
    Part::Modify => smoke_modify::run(shell, report).await,
    Part::Timeline => smoke_timeline::run(shell, report).await,
    other => run_file_part(shell, report, other).await,
  }
}

/// The parts about files, export and the manual.
async fn run_file_part(shell: &Rc<Shell>, report: &Report, part: Part) {
  match part {
    Part::Files => smoke_files::run(shell, report).await,
    Part::Transfer => smoke_transfer::run(shell, report).await,
    Part::Manual => smoke_manual::run(shell, report).await,
    Part::Tutorial => smoke_tutorial::run(shell, report).await,
    Part::Flow => smoke_flow::run(shell, report).await,
    _ => {}
  }
}

/// The parts in order; the narrow window check closes a run that includes the window part.
async fn sequence(shell: &Rc<Shell>, report: &Report, parts: &[Part]) {
  sleep(300).await;
  for part in parts {
    run_part(shell, report, *part).await;
  }
  if parts.contains(&Part::Window) {
    shell.window.unmaximize();
    shell.window.set_default_size(640, 500);
    sleep(500).await;
    check_narrow(shell, report);
  }
}

/// Stops the pointer, keys and scrolling of the real user (or a pointer that rests where the window opens) from reaching
/// the window: the run feeds its tools with events of its own, and a stray motion event between two of them moves the tool's
/// pointer somewhere else (the cause of the flaky marker check). Actions and calls are not input events and still work.
pub(crate) fn block_real_input(window: &adw::ApplicationWindow) {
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

/// The parts a `--smoke-part` value names: one, or several separated by commas (run in the order given); `Err` is the
/// first name that is no part.
fn parse_parts(value: &str) -> Result<Vec<Part>, &str> {
  value
    .split(',')
    .map(|name| Part::parse(name.trim()).ok_or(name))
    .collect()
}

/// Schedules the smoke run (one part, or all) on the main loop.
pub fn start(app: &adw::Application, shell: Shell, part: Option<&str>) {
  let parts = match part.map(parse_parts) {
    None => Part::ALL.to_vec(),
    Some(Ok(parts)) => parts,
    Some(Err(name)) => {
      let names: Vec<&str> = Part::ALL.iter().map(|part| part.name()).collect();
      println!(
        "smoke: unknown part '{name}' (available: {})\nsmoke: FAILED",
        names.join(", ")
      );
      std::process::exit(2);
    }
  };
  // A run with real input needs the events the block would swallow (its private compositor has no other user).
  if !crate::smoke_input::requested() {
    block_real_input(&shell.window);
  }
  let report: Report = Rc::default();
  let shell = Rc::new(shell);
  let app = app.clone();
  let default = if part.is_some() { PART_WATCHDOG } else { RUN_WATCHDOG };
  let seconds = watchdog_seconds(std::env::var("DAIDALOS_SMOKE_WATCHDOG").ok().as_deref(), default);
  glib::spawn_future_local(async move {
    sequence(&shell, &report, &parts).await;
    finish(&app, &shell, &report);
  });
  glib::timeout_add_local_once(Duration::from_secs(seconds), || std::process::exit(2));
}

/// Loads a demo and waits until the session has built it (the `sketch` demo: one step), so a part does not depend on what
/// an earlier part left behind.
pub async fn fresh_demo(shell: &Shell, name: &str) -> bool {
  let before = shell.session.document();
  crate::session::drive::load_demo(&shell.session, name);
  // The demo is built on a worker thread; waiting for a new document keeps an old, equal one from passing the check.
  smoke_panels::wait_for(|| {
    let document = shell.session.document();
    !Arc::ptr_eq(&before, &document)
      && document.timeline().len() == 1
      && shell.session.model().is_some_and(|model| model.is_complete())
  })
  .await
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parts_are_found_by_name_and_all_of_them_are_listed() {
    for part in Part::ALL {
      assert_eq!(Part::parse(part.name()), Some(part));
    }
    assert_eq!(Part::parse("nope"), None);
    assert_eq!(parse_parts("window, edit"), Ok(vec![Part::Window, Part::Edit]));
    assert_eq!(parse_parts("edit,nope"), Err("nope"));
    assert_eq!(Part::ALL.len(), 15);
  }

  #[test]
  fn the_watchdog_override_is_clamped_and_bad_text_is_ignored() {
    assert_eq!(watchdog_seconds(None, 120), 120);
    assert_eq!(watchdog_seconds(Some("45"), 120), 45);
    assert_eq!(watchdog_seconds(Some(" 45 "), 120), 45);
    assert_eq!(watchdog_seconds(Some("0"), 120), 10);
    assert_eq!(watchdog_seconds(Some("99999999999"), 120), 3600);
    assert_eq!(watchdog_seconds(Some("-5"), 120), 120);
    assert_eq!(watchdog_seconds(Some("soon"), 120), 120);
    assert_eq!(watchdog_seconds(Some("1e9"), 120), 120);
  }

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
