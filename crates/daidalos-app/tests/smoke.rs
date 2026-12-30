//! Starts the real binary in smoke mode, one part after the other (`--smoke-part <name>`), each as its own process
//! with its own limit, so a slow machine fails one named part and not the whole run. Skipped unless
//! `DAIDALOS_GUI_TESTS=1` is set (and a display exists); CI does not run it.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Exit code of the binary when no display could be opened.
const EXIT_NO_DISPLAY: i32 = 77;
/// The most one part may take (the binary has its own watchdog of 120 s inside).
const LIMIT: Duration = Duration::from_secs(150);
/// The parts of the smoke run, in the order `--smoke` runs them (`smoke::Part::ALL`).
const PARTS: [&str; 15] = [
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
/// The most the launch audit may take: it drives about 180 functions through one window (about 60 s on a laptop, about
/// 150 s on a 2-vCPU runner with software GL); the binary has its own watchdog of 360 s inside.
const LAUNCH_LIMIT: Duration = Duration::from_secs(400);
/// The benchmark builds a plate with 133 holes first.
const BENCH_LIMIT: Duration = Duration::from_secs(120);

/// The runs open windows on the same display and a popover only maps in the active window, so two of them at once (the test
/// harness runs tests in parallel) take the focus from each other: one run at a time.
static ONE_WINDOW_AT_A_TIME: Mutex<()> = Mutex::new(());

fn has_display() -> bool {
  ["WAYLAND_DISPLAY", "DISPLAY"]
    .iter()
    .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// The GUI tests run only on request: `DAIDALOS_GUI_TESTS=1 cargo test -p daidalos-app --test smoke` (or
/// `packaging/ci/check.sh --gui`) on a machine with a display. CI does not run them. When they are skipped this says so
/// on the terminal itself (stderr written directly, because the test harness hides the output of passing tests).
fn gui_enabled() -> bool {
  use std::io::Write;
  let requested = std::env::var("DAIDALOS_GUI_TESTS").is_ok_and(|value| value == "1");
  let reason = if !requested {
    "SKIPPED (GUI test): set DAIDALOS_GUI_TESTS=1 (only the value 1 counts) to run it (needs a display; CI does not run it)"
  } else if !has_display() {
    "SKIPPED (GUI test): DAIDALOS_GUI_TESTS=1 is set but there is no WAYLAND_DISPLAY or DISPLAY"
  } else {
    return true;
  };
  let _ = writeln!(std::io::stderr(), "{reason}");
  false
}

fn schema_compiler_exists() -> bool {
  Command::new("glib-compile-schemas")
    .arg("--version")
    .stdout(Stdio::null())
    .status()
    .is_ok_and(|status| status.success())
}

/// Waits for the child; kills it when it runs longer than `LIMIT`. Returns the exit code (`None` when killed).
fn wait_with_watchdog(child: Child, limit: Duration) -> (Option<i32>, String) {
  let child = Arc::new(Mutex::new(child));
  let mut stdout = child.lock().unwrap().stdout.take().expect("stdout is piped");
  let reader = std::thread::spawn(move || {
    let mut text = String::new();
    let _ = stdout.read_to_string(&mut text);
    text
  });
  let started = Instant::now();
  let code = loop {
    if let Some(status) = child.lock().unwrap().try_wait().expect("child can be polled") {
      break status.code();
    }
    if started.elapsed() > limit {
      let _ = child.lock().unwrap().kill();
      let _ = child.lock().unwrap().wait();
      break None;
    }
    std::thread::sleep(Duration::from_millis(50));
  };
  (code, reader.join().unwrap_or_default())
}

/// The lines of a smoke report that failed, for the top of a panic message (the whole report is long).
fn failures(stdout: &str) -> String {
  let lines: Vec<&str> = stdout.lines().filter(|line| line.starts_with("FAIL")).collect();
  if lines.is_empty() {
    "no FAIL line".to_string()
  } else {
    lines.join("\n")
  }
}

/// The viewport part either ran completely (demo drawn, frames read back, no GL errors) or said why it was skipped
/// (no GL context); in both cases nothing failed.
fn assert_viewport(stdout: &str) {
  if let Some(line) = stdout.lines().find(|line| line.starts_with("viewport: SKIPPED")) {
    eprintln!("{line}");
    return;
  }
  for needed in [
    "ok   viewport: the demo model arrives within 15 s",
    "ok   viewport-shaded-edges-dark: shaded pixels exist and vary",
    "ok   viewport-wireframe-light: edge pixels exist",
    "ok   viewport: a click on the view cube picks a view",
  ] {
    assert!(stdout.contains(needed), "missing '{needed}':\n{stdout}");
  }
}

fn assert_panels(stdout: &str) {
  for needed in [
    "ok   browser: renaming a body through the field changes the row and the document",
    "ok   browser: the widget of the row shows the new name",
    "ok   browser: picking a row selects the body in the viewport",
    "ok   properties: the volume equals the analytic 17887.78 mm3 (within 0.05 %)",
    "ok   measure: the faces of the 14 mm block are 14 mm apart",
    "ok   measure: two solid bodies are 10 mm apart (the kernel's distance, exact)",
    "ok   browser: the eye hides the body in the viewport scene",
    "ok   session: suppressing a sketch rebuilds and the browser row gets a badge",
  ] {
    assert!(stdout.contains(needed), "missing '{needed}':\n{stdout}");
  }
}

/// Runs one part; `None` when the display could not be opened (the test is skipped then).
fn run_part(part: &str) -> Option<String> {
  let child = Command::new(env!("CARGO_BIN_EXE_daidalos"))
    .args(["--smoke-part", part])
    .stdout(Stdio::piped())
    .spawn()
    .expect("the binary can be started");
  let (code, stdout) = wait_with_watchdog(child, LIMIT);
  if code == Some(EXIT_NO_DISPLAY) {
    return None;
  }
  assert_eq!(
    code,
    Some(0),
    "smoke part '{part}' failed or timed out; failed checks:\n{}\n\nreport:\n{stdout}",
    failures(&stdout)
  );
  assert!(
    stdout.contains("smoke: PASSED") && !stdout.contains("FAIL"),
    "smoke part '{part}': failed checks:\n{}\n\n{stdout}",
    failures(&stdout)
  );
  if schema_compiler_exists() {
    assert!(
      stdout.contains("settings: gsettings"),
      "the schema was not found:\n{stdout}"
    );
  }
  Some(stdout)
}

#[test]
fn smoke_parts_pass_one_after_the_other() {
  if !gui_enabled() {
    return;
  }
  let _alone = ONE_WINDOW_AT_A_TIME
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner());
  for part in PARTS {
    let Some(stdout) = run_part(part) else {
      eprintln!("skipped: the display could not be opened");
      return;
    };
    match part {
      "viewport" => assert_viewport(&stdout),
      "panels" => assert_panels(&stdout),
      _ => {}
    }
  }
}

/// The window as a normal launch leaves it (no smoke driver owns the shell): the launch audit drives every action, button,
/// menu, dialog and key of the window (the Create/Edit menu's New Sketch and the Measure action did nothing when the shell was
/// dropped at the end of `activate()`) and runs New to Export and Import as one scenario.
#[test]
fn launched_window_answers_its_actions() {
  if !gui_enabled() {
    return;
  }
  let _alone = ONE_WINDOW_AT_A_TIME
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner());
  let child = Command::new(env!("CARGO_BIN_EXE_daidalos"))
    .arg("--smoke-launch")
    .stdout(Stdio::piped())
    .spawn()
    .expect("the binary can be started");
  let (code, stdout) = wait_with_watchdog(child, LAUNCH_LIMIT);
  if code == Some(EXIT_NO_DISPLAY) {
    eprintln!("skipped: the display could not be opened");
    return;
  }
  assert_eq!(
    code,
    Some(0),
    "launch check failed or timed out; failed checks:\n{}\n\nreport:\n{stdout}",
    failures(&stdout)
  );
  // The audit drove every function through the launched window; it has to have run the whole scenario.
  for line in [
    "ok   launch: the shell is alive after activate() returned",
    "ok   win.tool-sketch: New Sketch asks for a plane",
    "ok   win.tool-extrude: Extrude OK makes the ring body",
    "ok   win.save-as: ",
    "ok   export.step: ",
    "ok   win.import: ",
    "ok   app.quit: ",
  ] {
    assert!(stdout.contains(line), "missing '{line}' in:\n{stdout}");
  }
  assert!(stdout.contains("audit: "), "no audit summary in:\n{stdout}");
}

/// The benchmark prints its numbers and passes without looking at them: machines differ, so nothing here depends on a
/// frame rate. It checks that frames were drawn without GL errors and that every part of the report is there.
#[test]
fn bench_run_reports_numbers() {
  if !gui_enabled() {
    return;
  }
  let _alone = ONE_WINDOW_AT_A_TIME
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner());
  let child = Command::new(env!("CARGO_BIN_EXE_daidalos"))
    .args(["--bench", "--bench-frames", "30"])
    .stdout(Stdio::piped())
    .spawn()
    .expect("the binary can be started");
  let (code, stdout) = wait_with_watchdog(child, BENCH_LIMIT);
  if code == Some(EXIT_NO_DISPLAY) || stdout.contains("bench: SKIPPED") {
    eprintln!("skipped: the display or the GL context is not available");
    return;
  }
  assert_eq!(code, Some(0), "bench run failed or timed out:\n{stdout}");
  for needed in [
    "bench: DONE",
    "orbit phase",
    "wireframe, grid/planes/axes, selection+hover",
    "pick (id pass + readbacks)",
    "model update (one body replaced)",
    "memory (RSS)",
  ] {
    assert!(stdout.contains(needed), "missing '{needed}':\n{stdout}");
  }
  assert!(
    !stdout.contains("FAIL"),
    "failed checks:\n{}\n\nreport:\n{stdout}",
    failures(&stdout)
  );
}

/// `daidalos --screenshots <dir>` (T-58): the application renders its own widgets to one PNG per state, with the names of
/// the images under `docs/manual/images/`, each within the size budget. The images themselves are not compared with the
/// committed ones (fonts and the renderer differ between machines); CI never regenerates them.
#[test]
fn screenshots_are_rendered_by_the_application_itself() {
  if !gui_enabled() {
    return;
  }
  let _alone = ONE_WINDOW_AT_A_TIME
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner());
  let target = std::env::temp_dir().join(format!("daidalos-screenshots-test-{}", std::process::id()));
  let child = Command::new(env!("CARGO_BIN_EXE_daidalos"))
    .arg("--screenshots")
    .arg(&target)
    .stdout(Stdio::piped())
    .spawn()
    .expect("the binary can be started");
  let (code, stdout) = wait_with_watchdog(child, LIMIT);
  if code == Some(EXIT_NO_DISPLAY) {
    eprintln!("skipped: the display could not be opened");
    return;
  }
  assert_eq!(code, Some(0), "the generator failed:\n{}\n{stdout}", failures(&stdout));
  let names = |dir: &std::path::Path| -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
      .expect("the folder exists")
      .flatten()
      .filter_map(|entry| entry.file_name().into_string().ok())
      .filter(|name| name.ends_with(".png"))
      .collect();
    names.sort();
    names
  };
  let committed = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual/images");
  assert_eq!(
    names(&target),
    names(&committed),
    "the generator and docs/manual/images differ"
  );
  for name in names(&target) {
    let bytes = std::fs::read(target.join(&name)).expect("the image can be read");
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "{name} is no PNG file");
    assert!(bytes.len() <= 150 * 1024, "{name} is {} KB", bytes.len() / 1024);
  }
  let _ = std::fs::remove_dir_all(&target);
}
