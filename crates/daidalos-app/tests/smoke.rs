//! Starts the real binary in smoke mode. Skipped without a display; killed by a watchdog after 60 seconds.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Exit code of the binary when no display could be opened.
const EXIT_NO_DISPLAY: i32 = 77;
const LIMIT: Duration = Duration::from_secs(160);
/// The benchmark builds a plate with 133 holes first.
const BENCH_LIMIT: Duration = Duration::from_secs(120);

fn has_display() -> bool {
  ["WAYLAND_DISPLAY", "DISPLAY"]
    .iter()
    .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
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
  assert!(
    !stdout.contains("FAIL"),
    "failed checks:\n{}\n\nreport:\n{stdout}",
    failures(stdout)
  );
}

#[test]
fn smoke_run_passes() {
  if !has_display() {
    eprintln!("skipped: no WAYLAND_DISPLAY or DISPLAY");
    return;
  }
  let child = Command::new(env!("CARGO_BIN_EXE_daidalos"))
    .arg("--smoke")
    .stdout(Stdio::piped())
    .spawn()
    .expect("the binary can be started");
  let (code, stdout) = wait_with_watchdog(child, LIMIT);
  if code == Some(EXIT_NO_DISPLAY) {
    eprintln!("skipped: the display could not be opened");
    return;
  }
  assert_eq!(
    code,
    Some(0),
    "smoke run failed or timed out; failed checks:\n{}\n\nreport:\n{stdout}",
    failures(&stdout)
  );
  assert!(
    stdout.contains("smoke: PASSED"),
    "failed checks:\n{}\n\n{stdout}",
    failures(&stdout)
  );
  assert_viewport(&stdout);
  if schema_compiler_exists() {
    assert!(
      stdout.contains("settings: gsettings"),
      "the schema was not found:\n{stdout}"
    );
  }
}

/// The benchmark prints its numbers and passes without looking at them: machines differ, so nothing here depends on a
/// frame rate. It checks that frames were drawn without GL errors and that every part of the report is there.
#[test]
fn bench_run_reports_numbers() {
  if !has_display() {
    eprintln!("skipped: no WAYLAND_DISPLAY or DISPLAY");
    return;
  }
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
