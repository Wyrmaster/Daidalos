//! The files part of the smoke run (T-42): New on a clean document, Save As to a temporary path through the
//! dialog-free entry point and opening the file again. No dialog is shown: the document is clean all the way, so
//! nothing asks about unsaved changes, and the run does not autosave or touch the recent list.

use std::rc::Rc;

use crate::files::Files;
use daidalos_model::document::Document;
use gtk::gio::prelude::ActionGroupExt;

use crate::smoke::{Report, fresh_demo};
use crate::smoke_panels::wait_for;
use crate::window::Shell;

/// A path in the temporary directory that no other run uses.
fn temp_project() -> std::path::PathBuf {
  std::env::temp_dir().join(format!("daidalos-smoke-files-{}.daidalos", std::process::id()))
}

/// Width and height from the IHDR of a PNG.
fn png_side(png: &[u8]) -> Option<(u32, u32)> {
  let side = |at: usize| {
    png
      .get(at..at + 4)
      .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
  };
  Some((side(16)?, side(20)?))
}

async fn check_new(shell: &Shell, report: &Report) {
  ActionGroupExt::activate_action(&shell.window, "new", None);
  let empty = wait_for(|| *shell.session.document() == Document::new()).await;
  report.borrow_mut().check(
    "files: New on a clean document gives an empty, clean one without a question",
    empty && !shell.session.is_dirty(),
  );
}

fn check_thumbnail(report: &Report, target: &std::path::Path) {
  let thumbnail = daidalos_io::project::read_project(target)
    .ok()
    .and_then(|project| project.thumbnail);
  report.borrow_mut().check(
    "files: the saved project holds a PNG thumbnail of the viewport, at most 256 px",
    thumbnail.is_some_and(|png| png_side(&png).is_some_and(|(w, h)| w.max(h) <= 256 && w.min(h) >= 1)),
  );
}

async fn check_round_trip(shell: &Shell, report: &Report, files: &Rc<Files>) {
  let saved = shell.session.document();
  let target = temp_project();
  let written = files.write_to(&target).await;
  report.borrow_mut().check(
    "files: Save As writes the project and names the document after it",
    written && target.exists() && files.path().as_deref() == Some(target.as_path()) && !shell.session.is_dirty(),
  );
  check_thumbnail(report, &target);
  ActionGroupExt::activate_action(&shell.window, "new", None);
  wait_for(|| *shell.session.document() == Document::new()).await;
  files.open_file(&target).await;
  let same = wait_for(|| *shell.session.document() == *saved).await;
  report.borrow_mut().check(
    "files: opening the saved project gives the same document, clean, and the model is rebuilt",
    same && !shell.session.is_dirty() && files.path().as_deref() == Some(target.as_path()),
  );
  let rebuilt = wait_for(|| shell.session.current_model().is_some_and(|model| model.is_complete())).await;
  report
    .borrow_mut()
    .check("files: the opened project is rebuilt into a model", rebuilt);
  if let Err(error) = std::fs::remove_file(&target) {
    eprintln!("daidalos: smoke file not removed: {error}");
  }
}

pub async fn run(shell: &Shell, report: &Report) {
  let Some(files) = shell.files.clone() else {
    report.borrow_mut().check("files: the window has file handling", false);
    return;
  };
  if !fresh_demo(shell, "sketch").await {
    report.borrow_mut().check("files: the demo loads", false);
    return;
  }
  check_new(shell, report).await;
  fresh_demo(shell, "sketch").await;
  check_round_trip(shell, report, &files).await;
}
