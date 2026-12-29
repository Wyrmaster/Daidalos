//! What the export dialog has chosen, as plain data (no GTK): format, which bodies, mesh quality. Checking it gives
//! the options of the export pipeline or the sentence the dialog shows (AC-7.1, AC-7.2, AC-7.4).

use std::ops::RangeInclusive;
use std::path::Path;

use daidalos_io::export::{
  CUSTOM_ANGLE_RANGE, CUSTOM_DEVIATION_RANGE, ExportFormat, ExportOptions, ExportPreset, ExportQuality, ExportReport,
};
use daidalos_model::document::{BodyId, Document};
use daidalos_model::mesh::ExportGroup;

use super::text::{format_number, size_text};
use crate::viewport::selection::SelectionItem;

/// The formats of the drop-down: binary STL and 3MF for printing, STEP for other CAD tools.
pub const FORMATS: [ExportFormat; 3] = [ExportFormat::StlBinary, ExportFormat::ThreeMf, ExportFormat::Step];

/// The qualities of the drop-down: the three presets and own numbers.
pub const QUALITIES: [QualityChoice; 4] = [
  QualityChoice::Preset(ExportPreset::Coarse),
  QualityChoice::Preset(ExportPreset::Normal),
  QualityChoice::Preset(ExportPreset::Fine),
  QualityChoice::Custom,
];

/// Which bodies go into the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
  /// The bodies that are selected (or that own a selected face, edge or vertex).
  Selected,
  /// Every body that is shown.
  Visible,
}

/// A preset or the numbers the user types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualityChoice {
  Preset(ExportPreset),
  Custom,
}

impl QualityChoice {
  /// The text of the drop-down entry; a preset names its numbers.
  pub fn label(self) -> String {
    match self {
      Self::Preset(preset) => preset.description(),
      Self::Custom => "Custom".to_string(),
    }
  }
}

/// What the export dialog hands over: the choices and the bodies that were selected when the dialog opened (the
/// selection may change while the file chooser and the export run; the export is of what the user saw).
#[derive(Clone, Debug, PartialEq)]
pub struct ExportRequest {
  pub draft: ExportDraft,
  pub selected: Vec<BodyId>,
}

impl ExportRequest {
  /// The group of bodies of the export in `document`.
  pub fn group(&self, document: &Document) -> ExportGroup {
    self.draft.group(document, &self.selected)
  }
}

/// The bodies the selection touches, each once, in selection order.
pub fn selected_bodies(items: &[SelectionItem]) -> Vec<BodyId> {
  let mut bodies: Vec<BodyId> = Vec::new();
  for body in items.iter().filter_map(SelectionItem::body) {
    if !bodies.contains(&body) {
      bodies.push(body);
    }
  }
  bodies
}

/// The state of the export dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportDraft {
  pub format: ExportFormat,
  pub scope: Scope,
  pub quality: QualityChoice,
  /// The deviation in mm, as typed (used with [`QualityChoice::Custom`]).
  pub deviation: String,
  /// The angle in degrees, as typed (used with [`QualityChoice::Custom`]).
  pub angle: String,
}

impl ExportDraft {
  /// The defaults: binary STL, normal quality; the selected bodies when there are some, else everything shown.
  pub fn new(has_selection: bool) -> Self {
    let normal = ExportPreset::Normal;
    Self {
      format: ExportFormat::StlBinary,
      scope: if has_selection { Scope::Selected } else { Scope::Visible },
      quality: QualityChoice::Preset(normal),
      deviation: format_number(normal.deviation()),
      angle: format_number(normal.angle().to_degrees()),
    }
  }

  /// Whether quality applies to the format (STEP holds the exact solids).
  pub fn uses_quality(&self) -> bool {
    self.format.is_mesh()
  }

  /// Whether the numbers are typed (not a preset).
  pub fn is_custom(&self) -> bool {
    self.uses_quality() && self.quality == QualityChoice::Custom
  }

  /// The bodies of the export: the chosen scope, in document order.
  pub fn bodies(&self, document: &Document, selected: &[BodyId]) -> Vec<BodyId> {
    match self.scope {
      Scope::Selected => document
        .bodies()
        .iter()
        .map(|body| body.id)
        .filter(|id| selected.contains(id))
        .collect(),
      Scope::Visible => ExportGroup::visible(document).bodies,
    }
  }

  /// The group of bodies the pipeline exports.
  pub fn group(&self, document: &Document, selected: &[BodyId]) -> ExportGroup {
    ExportGroup::new(self.bodies(document, selected))
  }

  fn quality_options(&self) -> Result<ExportQuality, String> {
    match self.quality {
      QualityChoice::Preset(preset) => Ok(ExportQuality::Preset(preset)),
      QualityChoice::Custom => Ok(ExportQuality::Custom {
        deviation: number_in(&self.deviation, &CUSTOM_DEVIATION_RANGE, "deviation", "mm")?,
        angle: angle_in_radians(&self.angle)?,
      }),
    }
  }

  /// The options of the pipeline (millimetres, AC-7.1), or what is wrong with the numbers.
  pub fn options(&self) -> Result<ExportOptions, String> {
    let mut options = ExportOptions::new(self.format);
    if self.uses_quality() {
      options.quality = self.quality_options()?;
    }
    Ok(options)
  }

  /// Whether Export is possible: something to write and usable numbers. The message is what the dialog shows.
  pub fn check(&self, document: &Document, selected: &[BodyId]) -> Result<(), String> {
    if self.bodies(document, selected).is_empty() {
      return Err(match self.scope {
        Scope::Selected => "No body is selected. Select a body, or export all visible bodies.".to_string(),
        Scope::Visible => "No body is shown. Show a body to export it.".to_string(),
      });
    }
    self.options().map(|_| ())
  }
}

/// The name offered in the file chooser: the project's name (or "Untitled") with the extension of the format.
pub fn suggested_name(project: Option<&Path>, format: ExportFormat) -> String {
  let stem = project
    .and_then(Path::file_stem)
    .map_or_else(|| "Untitled".to_string(), |stem| stem.to_string_lossy().into_owned());
  format!("{stem}.{}", format.extension())
}

/// The path with links and `..` resolved; a file that does not exist yet is resolved through its folder.
fn resolved(path: &Path) -> std::path::PathBuf {
  if let Ok(real) = path.canonicalize() {
    return real;
  }
  match (path.parent().and_then(|dir| dir.canonicalize().ok()), path.file_name()) {
    (Some(dir), Some(name)) => dir.join(name),
    _ => path.to_path_buf(),
  }
}

/// Whether `target` is the file `project` (also through links): an export must not overwrite the open project.
pub fn is_same_file(project: &Path, target: &Path) -> bool {
  project == target || resolved(project) == resolved(target)
}

fn parse_number(text: &str, what: &str) -> Result<f64, String> {
  let value: f64 = text
    .trim()
    .replace(',', ".")
    .parse()
    .map_err(|_| format!("The {what} must be a number."))?;
  if value.is_finite() {
    Ok(value)
  } else {
    Err(format!("The {what} must be a number."))
  }
}

fn number_in(text: &str, range: &RangeInclusive<f64>, what: &str, unit: &str) -> Result<f64, String> {
  let value = parse_number(text, what)?;
  if range.contains(&value) {
    Ok(value)
  } else {
    Err(format!(
      "The {what} must be between {} and {} {unit}.",
      format_number(*range.start()),
      format_number(*range.end())
    ))
  }
}

/// The typed angle in degrees as radians, checked against the range of the pipeline.
fn angle_in_radians(text: &str) -> Result<f64, String> {
  let radians = parse_number(text, "angle")?.to_radians();
  if CUSTOM_ANGLE_RANGE.contains(&radians) {
    Ok(radians)
  } else {
    Err(format!(
      "The angle must be between {} and {} degrees.",
      format_number(CUSTOM_ANGLE_RANGE.start().to_degrees()),
      format_number(CUSTOM_ANGLE_RANGE.end().to_degrees())
    ))
  }
}

/// What the toast says after a successful export: how much and how large (AC-7.5: the size the slicer will show).
pub fn done_text(report: &ExportReport, file_name: &str) -> String {
  let count = report.parts.len();
  let bodies = if count == 1 {
    "1 body".to_string()
  } else {
    format!("{count} bodies")
  };
  let size = size_text(report.size_in_unit(), report.unit.name());
  let triangles = if report.format.is_mesh() {
    format!(", {} triangles", report.triangles())
  } else {
    String::new()
  };
  format!("Exported {bodies}{triangles}, {size}, to {file_name}")
}

/// The sentences of the question that follows a report with findings: unclosed meshes, skipped bodies.
pub fn warning_text(report: &ExportReport) -> String {
  report
    .warnings()
    .iter()
    .map(|line| format!("\u{2022} {line}"))
    .collect::<Vec<_>>()
    .join("\n")
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_model::document::MeshBody;
  use daidalos_model::expr::Unit;

  /// Bodies `Part 1`..: ids 1.. ; `shown` says which of them are visible.
  fn document_with(shown: &[bool]) -> Document {
    let mut document = Document::new();
    for index in 0..shown.len() {
      let mesh = MeshBody {
        asset: format!("part{index}.stl"),
        vertices: 8,
        triangles: 12,
        unit: Unit::Mm,
        hash: 0,
      };
      document.import_mesh_body(&format!("Part {}", index + 1), mesh).unwrap();
    }
    for (index, visible) in shown.iter().enumerate() {
      document.set_body_visible(BodyId(index as u64 + 1), *visible).unwrap();
    }
    document
  }

  #[test]
  fn the_selection_names_each_body_once_also_for_its_faces_and_edges() {
    let items = [
      SelectionItem::Body(BodyId(2)),
      SelectionItem::Face {
        body: BodyId(2),
        index: 1,
      },
      SelectionItem::Edge {
        body: BodyId(1),
        index: 0,
      },
      SelectionItem::SketchElement { sketch: 1, element: 1 },
    ];
    assert_eq!(selected_bodies(&items), vec![BodyId(2), BodyId(1)]);
    assert!(selected_bodies(&[]).is_empty());
  }

  #[test]
  fn the_scope_chooses_selected_or_visible_bodies_in_document_order() {
    let document = document_with(&[true, false, true]);
    let mut draft = ExportDraft::new(true);
    assert_eq!(draft.scope, Scope::Selected);
    assert_eq!(
      draft.bodies(&document, &[BodyId(3), BodyId(2), BodyId(9)]),
      vec![BodyId(2), BodyId(3)]
    );
    draft.scope = Scope::Visible;
    assert_eq!(draft.group(&document, &[BodyId(2)]).bodies, vec![BodyId(1), BodyId(3)]);
    assert_eq!(ExportDraft::new(false).scope, Scope::Visible);
  }

  #[test]
  fn the_request_keeps_the_selection_of_the_moment_the_dialog_opened() {
    let document = document_with(&[true, true, true]);
    let mut selection = vec![BodyId(2)];
    let request = ExportRequest {
      draft: ExportDraft::new(true),
      selected: selection.clone(),
    };
    // The user selects something else while the chooser is open.
    selection.push(BodyId(3));
    assert_eq!(request.group(&document).bodies, vec![BodyId(2)]);
    assert_eq!(selection.len(), 2);
  }

  #[test]
  fn nothing_to_export_is_explained() {
    let document = document_with(&[false]);
    let mut draft = ExportDraft::new(true);
    assert!(draft.check(&document, &[]).unwrap_err().contains("No body is selected"));
    draft.scope = Scope::Visible;
    assert!(draft.check(&document, &[]).unwrap_err().contains("No body is shown"));
    assert!(draft.check(&document_with(&[true]), &[]).is_ok());
  }

  #[test]
  fn the_defaults_are_binary_stl_in_millimetres_with_normal_quality() {
    let options = ExportDraft::new(false).options().unwrap();
    assert_eq!(options.format, ExportFormat::StlBinary);
    assert_eq!(options.unit, daidalos_model::expr::Unit::Mm);
    assert_eq!(options.quality, ExportQuality::Preset(ExportPreset::Normal));
  }

  #[test]
  fn every_preset_is_offered_with_its_numbers() {
    let labels: Vec<String> = QUALITIES.iter().map(|quality| quality.label()).collect();
    assert_eq!(labels.len(), 4);
    for (label, preset) in labels.iter().zip(ExportPreset::ALL) {
      assert_eq!(*label, preset.description());
      assert!(label.contains("mm") && label.contains('\u{b0}'));
    }
    assert_eq!(labels[3], "Custom");
    let mut draft = ExportDraft::new(false);
    for (choice, preset) in QUALITIES.iter().zip(ExportPreset::ALL) {
      draft.quality = *choice;
      assert_eq!(draft.options().unwrap().quality, ExportQuality::Preset(preset));
    }
  }

  #[test]
  fn custom_numbers_are_read_in_mm_and_degrees_and_checked() {
    let mut draft = ExportDraft::new(false);
    draft.quality = QualityChoice::Custom;
    draft.deviation = "0,02".into();
    draft.angle = "15".into();
    let ExportQuality::Custom { deviation, angle } = draft.options().unwrap().quality else {
      panic!("custom quality expected");
    };
    assert!((deviation - 0.02).abs() < 1e-12 && (angle - 15f64.to_radians()).abs() < 1e-12);
    for (text, expected) in [
      ("0", "deviation must be between"),
      ("abc", "deviation must be a number"),
      ("NaN", "number"),
    ] {
      draft.deviation = text.into();
      assert!(draft.options().unwrap_err().contains(expected), "{text}");
    }
    draft.deviation = "0.05".into();
    for (text, expected) in [
      ("0", "angle must be between"),
      ("90", "angle must be between"),
      ("", "angle must be a number"),
    ] {
      draft.angle = text.into();
      assert!(draft.options().unwrap_err().contains(expected), "{text}");
    }
  }

  #[test]
  fn step_has_no_quality_and_ignores_bad_numbers() {
    let mut draft = ExportDraft::new(false);
    draft.quality = QualityChoice::Custom;
    draft.deviation = "x".into();
    assert!(draft.is_custom() && draft.options().is_err());
    draft.format = ExportFormat::Step;
    assert!(!draft.uses_quality() && !draft.is_custom());
    assert_eq!(draft.options().unwrap().format, ExportFormat::Step);
  }

  #[test]
  fn the_dialog_offers_binary_stl_3mf_and_step() {
    assert_eq!(FORMATS.map(|format| format.extension()), ["stl", "3mf", "step"]);
    assert_eq!(FORMATS[0], ExportFormat::StlBinary);
  }

  #[test]
  fn the_open_project_is_recognised_as_an_export_target_also_through_a_link() {
    let dir = std::env::temp_dir().join(format!("daidalos-same-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let project = dir.join("part.daidalos");
    std::fs::write(&project, b"x").unwrap();
    let link = dir.join("link.stl");
    std::os::unix::fs::symlink(&project, &link).unwrap();
    assert!(is_same_file(&project, &project));
    assert!(is_same_file(&project, &link));
    assert!(is_same_file(&project, &dir.join(".").join("part.daidalos")));
    assert!(!is_same_file(&project, &dir.join("part.stl")));
    assert!(!is_same_file(&project, &dir.join("missing").join("part.daidalos")));
    std::fs::remove_dir_all(&dir).unwrap();
  }

  #[test]
  fn the_suggested_name_follows_the_project() {
    let project = Path::new("/home/me/Bracket.daidalos");
    assert_eq!(suggested_name(Some(project), ExportFormat::ThreeMf), "Bracket.3mf");
    assert_eq!(suggested_name(None, ExportFormat::Step), "Untitled.step");
    assert_eq!(suggested_name(None, ExportFormat::StlBinary), "Untitled.stl");
  }

  /// The report of exporting the 40 x 20 x 5 mm block demo with `draft`, plus an unknown body 99.
  fn block_report(draft: &ExportDraft) -> ExportReport {
    let (model, _engine) = crate::viewport::demo::build_demo_with_engine("block").unwrap();
    let group = ExportGroup::new(vec![BodyId(1), BodyId(99)]);
    let options = draft.options().unwrap();
    let prepared =
      daidalos_io::export::prepare_export(&model, &group, &options, &mut daidalos_io::export::ExportHooks::none());
    prepared.unwrap().into_report()
  }

  #[test]
  fn the_result_names_bodies_triangles_and_the_size_the_slicer_shows() {
    let report = block_report(&ExportDraft::new(false));
    assert_eq!(
      done_text(&report, "Block.stl"),
      "Exported 1 body, 12 triangles, 40 \u{d7} 20 \u{d7} 5 mm, to Block.stl"
    );
    let mut step = ExportDraft::new(false);
    step.format = ExportFormat::Step;
    assert_eq!(
      done_text(&block_report(&step), "Block.step"),
      "Exported 1 body, 40 \u{d7} 20 \u{d7} 5 mm, to Block.step"
    );
  }

  #[test]
  fn a_skipped_body_is_named_in_the_warnings() {
    let report = block_report(&ExportDraft::new(false));
    assert_eq!(
      warning_text(&report),
      "\u{2022} 'body 99' was not exported: the body does not exist"
    );
    assert!(report.is_watertight());
  }

  #[test]
  fn a_finer_quality_makes_more_triangles_on_a_curved_part() {
    let (model, _engine) = crate::viewport::demo::build_demo_with_engine("bracket").unwrap();
    let group = ExportGroup::visible(model.document());
    let triangles = |preset: ExportPreset| {
      let mut draft = ExportDraft::new(false);
      draft.quality = QualityChoice::Preset(preset);
      let options = draft.options().unwrap();
      let hooks = &mut daidalos_io::export::ExportHooks::none();
      let prepared = daidalos_io::export::prepare_export(&model, &group, &options, hooks).unwrap();
      prepared.into_report().triangles()
    };
    let (coarse, normal, fine) = (
      triangles(ExportPreset::Coarse),
      triangles(ExportPreset::Normal),
      triangles(ExportPreset::Fine),
    );
    assert!(coarse < normal && normal < fine, "{coarse} {normal} {fine}");
  }
}
