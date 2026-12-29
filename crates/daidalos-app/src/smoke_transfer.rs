//! The transfer part of the smoke run (T-43): the export dialog (format, bodies, quality, validation) and the export
//! of the `block` demo to STL, 3MF and STEP through the dialog-free steps, then the import dialog with a unit change
//! and the import of the STL as one undo step. The file choosers and the "export anyway" question are not shown: they
//! are modal and only the native choosers and alert dialogs are behind them.

use std::path::{Path, PathBuf};

use daidalos_io::export::ExportFormat;
use daidalos_io::import::AssetStore;
use daidalos_model::document::{BodyId, Document};
use daidalos_model::expr::Unit;

use adw::prelude::*;

use crate::smoke::Report;
use crate::smoke_panels::wait_for;
use crate::transfer::export_dialog::{ExportDialog, PickRow};
use crate::transfer::export_draft::{ExportRequest, QualityChoice, Scope};
use crate::transfer::import_dialog::ImportDialog;
use crate::transfer::{read_import, write};
use crate::viewport::selection::SelectionItem;
use crate::window::Shell;

/// The `block` demo is 40 x 20 x 5 mm.
const BLOCK_SIZE: [f64; 3] = [40.0, 20.0, 5.0];

fn temp_file(extension: &str) -> PathBuf {
  std::env::temp_dir().join(format!("daidalos-smoke-transfer-{}.{extension}", std::process::id()))
}

fn remove(path: &Path) {
  if let Err(error) = std::fs::remove_file(path) {
    eprintln!("daidalos: smoke file not removed: {error}");
  }
}

fn near(size: [f64; 3], expected: [f64; 3]) -> bool {
  size.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-3)
}

/// Loads the `block` demo as a project: a demo comes with an engine that has no asset store, so an import into it could
/// not be rebuilt; a loaded project has its own engine and store (as after New or Open).
async fn load_block(shell: &Shell) -> bool {
  let before = shell.session.document();
  crate::session::drive::load_demo(&shell.session, "block");
  if !wait_for(|| !std::sync::Arc::ptr_eq(&before, &shell.session.document())).await {
    return false;
  }
  let document = shell.session.document();
  shell
    .session
    .load_project(Document::clone(&document), AssetStore::new(), false);
  wait_for(|| shell.session.current_model().is_some_and(|model| model.is_complete())).await
}

fn check_export_rules(dialog: &ExportDialog, report: &Report) {
  let first = dialog.draft();
  report.borrow_mut().check(
    "transfer: the export dialog starts with binary STL, normal quality and all visible bodies",
    first.format == ExportFormat::StlBinary && first.scope == Scope::Visible && dialog.state() == (true, None),
  );
  dialog.pick(PickRow::Scope, 0);
  let (possible, problem) = dialog.state();
  report.borrow_mut().check(
    "transfer: exporting selected bodies with nothing selected is refused with a message",
    !possible && problem.is_some_and(|text| text.contains("No body is selected")),
  );
  dialog.pick(PickRow::Scope, 1);
  dialog.pick(PickRow::Quality, 3);
  dialog.type_deviation("0");
  let (possible, problem) = dialog.state();
  report.borrow_mut().check(
    "transfer: a custom deviation out of range is refused with a message",
    dialog.draft().quality == QualityChoice::Custom
      && dialog.shown() == (true, true)
      && !possible
      && problem.is_some_and(|text| text.contains("deviation must be between")),
  );
  dialog.type_deviation("0.02");
  dialog.pick(PickRow::Format, 2);
  report.borrow_mut().check(
    "transfer: STEP hides the mesh quality and is possible",
    dialog.draft().format == ExportFormat::Step && dialog.shown() == (false, false) && dialog.state().0,
  );
}

async fn check_export_dialog(shell: &Shell, report: &Report) {
  let dialog = ExportDialog::new(shell.transfer.export_inputs(), |_| {});
  dialog.present(&shell.window);
  check_export_rules(&dialog, report);
  dialog.dialog.close();
  let closed = wait_for(|| ExportDialog::open().is_none()).await;
  report
    .borrow_mut()
    .check("transfer: closing the export dialog leaves nothing open", closed);
}

async fn check_selection_scope(shell: &Shell, report: &Report) {
  shell.viewport.selection().set([SelectionItem::Body(BodyId(1))]);
  let inputs = shell.transfer.export_inputs();
  let dialog = ExportDialog::new(inputs, |_| {});
  report.borrow_mut().check(
    "transfer: with a body selected the dialog offers the selected bodies first",
    dialog.draft().scope == Scope::Selected && dialog.state().0,
  );
  shell.viewport.selection().clear();
}

async fn export_file(shell: &Shell, report: &Report, format: ExportFormat, extension: &str) -> Option<PathBuf> {
  let mut draft = crate::transfer::export_draft::ExportDraft::new(false);
  draft.format = format;
  let path = temp_file(extension);
  let request = ExportRequest {
    draft,
    selected: Vec::new(),
  };
  let prepared = shell.transfer.prepare(&request).await;
  let written = match prepared {
    Ok(prepared) => write(prepared, &path).await,
    Err(message) => Err(message),
  };
  let name = format!("transfer: the block exports as {extension} with its size and without warnings");
  match written {
    Ok(summary) => {
      let ok = path.exists()
        && summary.parts.len() == 1
        && summary.is_watertight()
        && summary.warnings().is_empty()
        && near(summary.size_mm(), BLOCK_SIZE);
      report.borrow_mut().check(&name, ok);
      Some(path)
    }
    Err(message) => {
      eprintln!("daidalos: smoke export failed: {message}");
      report.borrow_mut().check(&name, false);
      None
    }
  }
}

async fn check_exports(shell: &Shell, report: &Report) -> Option<PathBuf> {
  let stl = export_file(shell, report, ExportFormat::StlBinary, "stl").await;
  let three_mf = export_file(shell, report, ExportFormat::ThreeMf, "3mf").await;
  let step = export_file(shell, report, ExportFormat::Step, "step").await;
  let bytes = |path: &Option<PathBuf>| {
    path
      .as_deref()
      .and_then(|path| std::fs::read(path).ok())
      .unwrap_or_default()
  };
  report.borrow_mut().check(
    "transfer: the files have the formats' signatures (binary STL of 12 triangles, zip, ISO-10303-21)",
    bytes(&stl).len() == 84 + 50 * 12
      && bytes(&three_mf).starts_with(b"PK")
      && bytes(&step).starts_with(b"ISO-10303-21"),
  );
  for path in [&three_mf, &step].into_iter().flatten() {
    remove(path);
  }
  stl
}

/// Opens the import dialog on `stl`, checks the size and the unit, presses Import. False when the file was not read.
async fn import_through_dialog(shell: &Shell, report: &Report, stl: &Path) -> bool {
  let Ok(preview) = read_import(stl, Unit::Mm).await else {
    report
      .borrow_mut()
      .check("transfer: the exported STL is read for import", false);
    return false;
  };
  let transfer = std::rc::Rc::clone(&shell.transfer);
  let dialog = ImportDialog::new(preview, move |preview| transfer.import_later(preview, None));
  dialog.present(&shell.window);
  let in_mm = dialog.size_shown();
  dialog.pick_unit(3);
  let in_inches = dialog.size_shown();
  dialog.pick_unit(0);
  report.borrow_mut().check(
    "transfer: the import dialog shows the detected size and follows the unit",
    dialog.unit_shown()
      && in_mm.starts_with("40 \u{d7} 20 \u{d7} 5 mm")
      && in_inches.starts_with("1016 \u{d7} 508 \u{d7} 127 mm")
      && dialog.summary().is_some_and(|summary| summary.bodies.len() == 1),
  );
  dialog.press_import();
  let closed = wait_for(|| ImportDialog::open().is_none()).await;
  report.borrow_mut().check("transfer: Import closes the dialog", closed);
  true
}

async fn check_imported(shell: &Shell, report: &Report) {
  let imported = wait_for(|| shell.session.document().bodies().len() == 2).await;
  let one_step = shell
    .session
    .undo_label()
    .is_some_and(|label| label.starts_with("Import "));
  report.borrow_mut().check(
    "transfer: Import adds the mesh body as one undo step",
    imported && one_step,
  );
  let measured = wait_for(|| {
    shell
      .session
      .current_model()
      .is_some_and(|model| model.is_complete() && model.mesh(BodyId(2)).is_some_and(|mesh| mesh.triangle_count() == 12))
  })
  .await;
  report.borrow_mut().check(
    "transfer: the imported mesh is rebuilt from the embedded file",
    measured,
  );
}

async fn check_undo(shell: &Shell, report: &Report) {
  // The rebuild the undo starts is left running: the run ends with it in flight, and `workers::shutdown` must stop
  // and join it before the process ends (T-52; before that, the exit crashed with a double free).
  shell.session.undo();
  report.borrow_mut().check(
    "transfer: undo removes the imported body (the run ends with the rebuild in flight)",
    shell.session.document().bodies().len() == 1,
  );
}

async fn check_import(shell: &Shell, report: &Report, stl: &Path) {
  if import_through_dialog(shell, report, stl).await {
    check_imported(shell, report).await;
    check_undo(shell, report).await;
  }
}

pub async fn run(shell: &Shell, report: &Report) {
  if !load_block(shell).await {
    report.borrow_mut().check("transfer: the demo loads", false);
    return;
  }
  check_export_dialog(shell, report).await;
  check_selection_scope(shell, report).await;
  if let Some(stl) = check_exports(shell, report).await {
    check_import(shell, report, &stl).await;
    remove(&stl);
  }
}
