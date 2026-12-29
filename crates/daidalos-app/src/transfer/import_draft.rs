//! What the import dialog shows and does, without GTK: the units on offer (AC-10.4), the detected size and the
//! findings of a file that was read, and applying it to the session as one undo step.

use daidalos_io::import::{AssetStore, ImportFormat, ImportPreview, ImportReport};
use daidalos_model::document::Document;
use daidalos_model::expr::Unit;
use daidalos_model::mesh::ExportSource;

use super::text::size_text;
use crate::session::Session;
use crate::session::edit::{EditError, EditResult};

/// The units of the drop-down (AC-10.4).
pub const UNITS: [Unit; 4] = [Unit::Mm, Unit::Cm, Unit::M, Unit::In];

/// The position of `unit` in [`UNITS`] (millimetres when it is not offered).
pub fn unit_index(unit: Unit) -> usize {
  UNITS.iter().position(|candidate| *candidate == unit).unwrap_or(0)
}

/// The unit at drop-down position `index`; anything else gives millimetres.
pub fn unit_at(index: usize) -> Unit {
  UNITS.get(index).copied().unwrap_or(Unit::Mm)
}

/// What the dialog shows about the file in its current unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
  /// The format found by content, for example `STL`.
  pub format: String,
  /// The size of everything in mm: what the model will measure after the import.
  pub size: String,
  /// The size in the unit of the file when that is not mm, otherwise `None`.
  pub in_unit: Option<String>,
  /// Whether the unit drop-down applies (3MF declares its own unit).
  pub unit_applies: bool,
  /// One line per body.
  pub bodies: Vec<String>,
  /// What the user should know before accepting.
  pub warnings: Vec<String>,
}

fn body_line(item: &daidalos_io::import::ItemInfo) -> String {
  let size = size_text(item.bounds_mm.size(), "mm");
  match item.source {
    ExportSource::Solid => format!("{}: solid, {size}", item.name),
    ExportSource::Mesh => format!("{}: mesh with {} triangles, {size}", item.name, item.triangles),
  }
}

/// The texts of the dialog for a file read with the unit that is set in `preview`.
pub fn summarize(preview: &ImportPreview) -> Summary {
  let detected = preview.detected();
  let in_unit = (detected.unit_name != Unit::Mm.name()).then(|| {
    format!(
      "{} (as the file counts: {})",
      size_text(detected.size_in_unit, detected.unit_name),
      detected.unit_name
    )
  });
  Summary {
    format: preview.format().label().to_string(),
    size: size_text(detected.size_mm, "mm"),
    in_unit,
    unit_applies: preview.unit_applies(),
    bodies: preview.items().iter().map(body_line).collect(),
    warnings: preview.warnings(),
  }
}

/// What a 3MF file says about the unit drop-down, shown instead of it.
pub fn declared_unit_note(preview: &ImportPreview) -> Option<String> {
  (!preview.unit_applies() && preview.format() == ImportFormat::ThreeMf)
    .then(|| format!("The file declares its unit ({}).", preview.detected().unit_name))
}

/// An import made on a copy of the document, ready to be swapped in.
pub struct Prepared {
  label: String,
  document: Document,
  report: ImportReport,
}

/// Does the heavy part of the import (kernel scaling and writing of STEP files, mesh files) on a copy of `base`, and
/// stores the embedded files in `store`; `base` and the session stay untouched, so this may run on a worker thread.
/// On an error the copy is dropped (files already stored are harmless orphans, see `ImportPreview::apply`).
pub fn prepare(base: &Document, store: &AssetStore, preview: &ImportPreview) -> Result<Prepared, EditError> {
  let mut document = base.clone();
  let report = preview
    .apply(&mut document, store)
    .map_err(|error| EditError(error.to_string()))?;
  Ok(Prepared {
    label: preview.label().to_string(),
    document,
    report,
  })
}

/// Swaps the prepared document in as one undo step "Import <name>". `started` is [`Session::serial`] from before the
/// copy was made: when the document was edited, undone or replaced since, the result is dropped (it would overwrite
/// that change) and the user is told. The rebuild that follows reads the new files.
pub fn commit(session: &Session, started: u64, prepared: Prepared) -> EditResult<ImportReport> {
  if session.serial() != started {
    return Err(EditError(
      "The document was changed while the file was being imported, so nothing was imported. Import the file again."
        .to_string(),
    ));
  }
  let Prepared {
    label,
    document,
    report,
  } = prepared;
  session.edit(format!("Import {label}"), move |target| {
    *target = document;
    Ok(())
  })?;
  Ok(report)
}

/// The toast after an import.
pub fn done_text(report: &ImportReport) -> String {
  let count = report.bodies.len();
  let what = if count == 1 {
    report
      .bodies
      .first()
      .map_or_else(String::new, |body| format!("\u{201c}{}\u{201d}", body.name))
  } else {
    format!("{count} bodies")
  };
  format!(
    "Imported {what} from {}, {}",
    report.format.label(),
    size_text(report.detected.size_mm, "mm")
  )
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_io::import::{ImportOptions, analyze_import};
  use daidalos_io::stl::stl_binary_bytes;
  use daidalos_io::threemf::{ThreeMfLimits, ThreeMfPart, ThreeMfUnit, write_3mf_in_unit};
  use daidalos_model::mesh::MeshData;
  use std::io::Cursor;

  /// An outward-facing cube with the corner at the origin.
  fn cube(size: f32) -> MeshData {
    let s = size;
    let positions = vec![
      [0.0, 0.0, 0.0],
      [s, 0.0, 0.0],
      [s, s, 0.0],
      [0.0, s, 0.0],
      [0.0, 0.0, s],
      [s, 0.0, s],
      [s, s, s],
      [0.0, s, s],
    ];
    let indices = vec![
      0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5,
    ];
    MeshData::new(positions, indices).unwrap()
  }

  fn stl_preview(size: f32) -> ImportPreview {
    let bytes = stl_binary_bytes(&cube(size)).unwrap();
    analyze_import(&bytes, Some("cube.stl"), &ImportOptions::default()).unwrap()
  }

  /// The two steps of an import the way the window runs them.
  fn import(session: &Session, preview: &ImportPreview) -> EditResult<ImportReport> {
    let started = session.serial();
    let prepared = prepare(&session.document(), &session.assets(), preview)?;
    commit(session, started, prepared)
  }

  #[test]
  fn the_dialog_offers_mm_cm_m_and_in() {
    assert_eq!(UNITS.map(Unit::name), ["mm", "cm", "m", "in"]);
    assert_eq!(unit_at(3), Unit::In);
    assert_eq!(unit_at(9), Unit::Mm);
    assert_eq!(unit_index(Unit::M), 2);
    assert_eq!(unit_index(Unit::Ft), 0);
  }

  #[test]
  fn the_detected_size_follows_the_unit() {
    let mut preview = stl_preview(10.0);
    let summary = summarize(&preview);
    assert_eq!(summary.format, "STL");
    assert_eq!(summary.size, "10 \u{d7} 10 \u{d7} 10 mm");
    assert!(summary.unit_applies && summary.in_unit.is_none());
    assert_eq!(
      summary.bodies,
      ["cube: mesh with 12 triangles, 10 \u{d7} 10 \u{d7} 10 mm"]
    );
    preview.set_unit(unit_at(3)).unwrap();
    let inches = summarize(&preview);
    assert_eq!(inches.size, "254 \u{d7} 254 \u{d7} 254 mm");
    assert_eq!(
      inches.in_unit.as_deref(),
      Some("10 \u{d7} 10 \u{d7} 10 in (as the file counts: in)")
    );
    preview.set_unit(unit_at(1)).unwrap();
    assert_eq!(summarize(&preview).size, "100 \u{d7} 100 \u{d7} 100 mm");
  }

  #[test]
  fn an_implausible_size_warns_that_the_unit_may_be_wrong() {
    let mut preview = stl_preview(10.0);
    assert!(summarize(&preview).warnings.is_empty());
    preview.set_unit(unit_at(2)).unwrap();
    assert!(
      summarize(&preview)
        .warnings
        .iter()
        .any(|line| line.contains("check that the unit"))
    );
  }

  #[test]
  fn a_3mf_file_declares_its_unit_and_the_choice_does_not_apply() {
    let mesh = cube(1.0);
    let part = ThreeMfPart {
      name: "Cube",
      mesh: &mesh,
    };
    let bytes = write_3mf_in_unit(
      &[part],
      Cursor::new(Vec::new()),
      &ThreeMfLimits::default(),
      ThreeMfUnit::Inch,
    )
    .unwrap()
    .into_inner();
    let preview = analyze_import(&bytes, Some("cube.3mf"), &ImportOptions::default()).unwrap();
    let summary = summarize(&preview);
    assert!(!summary.unit_applies);
    assert_eq!(summary.format, "3MF");
    assert!(declared_unit_note(&preview).unwrap().contains("declares its unit"));
    assert!(declared_unit_note(&stl_preview(1.0)).is_none());
  }

  #[test]
  fn applying_is_one_undo_step_with_the_embedded_file() {
    let session = Session::new();
    assert!(!session.can_undo());
    let preview = stl_preview(10.0);
    let report = import(&session, &preview).unwrap();
    assert_eq!(report.bodies.len(), 1);
    assert_eq!(session.document().bodies().len(), 1);
    assert_eq!(session.undo_label().as_deref(), Some("Import cube"));
    assert!(
      session
        .assets()
        .holds(&report.bodies[0].asset, &stl_binary_bytes(&cube(10.0)).unwrap())
        .is_some()
    );
    assert!(done_text(&report).starts_with("Imported \u{201c}cube\u{201d} from STL, 10 \u{d7} 10 \u{d7} 10 mm"));
    assert_eq!(session.undo().as_deref(), Some("Import cube"));
    assert!(session.document().bodies().is_empty());
  }

  #[test]
  fn an_edit_made_while_the_file_was_prepared_is_not_overwritten() {
    let session = Session::new();
    let preview = stl_preview(10.0);
    let started = session.serial();
    let prepared = prepare(&session.document(), &session.assets(), &preview).unwrap();
    // The user imports something else (or edits) before the first import is committed.
    import(&session, &stl_preview(5.0)).unwrap();
    let before = session.document();
    let error = commit(&session, started, prepared).unwrap_err();
    assert!(error.0.contains("changed while the file was being imported"));
    assert_eq!(session.document(), before, "the document is as the other edit left it");
    assert_eq!(session.undo_label().as_deref(), Some("Import cube"));
    assert_eq!(session.document().bodies().len(), 1);
  }

  #[test]
  fn a_failed_import_changes_neither_document_nor_history() {
    let session = Session::new();
    let preview = stl_preview(10.0);
    // Learn the name of the embedded file, then occupy it with other content in a fresh store.
    let learn = AssetStore::new();
    let asset = prepare(&session.document(), &learn, &preview).unwrap().report.bodies[0]
      .asset
      .clone();
    let store = AssetStore::new();
    store.insert(asset, b"something else".to_vec());
    let base = session.document();
    let error = prepare(&base, &store, &preview).err().unwrap();
    assert!(!error.0.is_empty());
    assert_eq!(session.document(), base);
    assert!(!session.can_undo());
  }

  #[test]
  fn importing_twice_makes_unique_names() {
    let session = Session::new();
    let mut preview = stl_preview(10.0);
    import(&session, &preview).unwrap();
    preview.set_unit(Unit::In).unwrap();
    import(&session, &preview).unwrap();
    let names: Vec<String> = session
      .document()
      .bodies()
      .iter()
      .map(|body| body.name.clone())
      .collect();
    assert_eq!(names, ["cube", "cube 2"]);
  }
}
