//! T-24: the export pipeline against real models: sizes, round trips, watertightness, units, skipping, cancel.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use daidalos_kernel::{BoundingBox, Kernel, MeshQuality};
use daidalos_model::document::{BodyId, Document};
use daidalos_model::expr::Unit;
use daidalos_model::mesh::{ExportGroup, ExportSource, MeshData};
use daidalos_model::rebuild::{Engine, Model};

use super::export_support::*;
use super::support::{TempDir, cube_mesh, plate};
use crate::export::{
  CUSTOM_ANGLE_RANGE, ExportError, ExportFormat, ExportHooks, ExportOptions, ExportPreset, ExportProgress,
  ExportQuality, SkipReason, export_to_bytes, export_to_file, prepare_export,
};
use crate::project::Assets;
use crate::stl::read_stl;
use crate::threemf::{ThreeMfOptions, ThreeMfUnit, read_3mf};

fn close(actual: f64, expected: f64, relative: f64) {
  assert!(
    (actual - expected).abs() <= relative * expected.abs().max(1.0),
    "{actual} is not within {relative} of {expected}"
  );
}

fn plate_model() -> (Document, BodyId, std::sync::Arc<Model>) {
  let (document, body) = plate();
  let model = rebuild_with(&Assets::new(), &document);
  (document, body, model)
}

fn options(format: ExportFormat) -> ExportOptions {
  ExportOptions::new(format)
}

fn group(bodies: &[BodyId]) -> ExportGroup {
  ExportGroup::new(bodies.to_vec())
}

fn export(model: &Model, bodies: &[BodyId], options: &ExportOptions) -> (Vec<u8>, crate::export::ExportReport) {
  export_to_bytes(model, &group(bodies), options, &mut ExportHooks::none()).unwrap()
}

fn assert_box_bounds(bounds: BoundingBox, size: [f64; 3], tolerance: f64) {
  for (axis, expected) in size.iter().enumerate() {
    close(bounds.max[axis] - bounds.min[axis], *expected, tolerance);
  }
}

#[test]
fn a_binary_stl_of_a_plate_has_the_measured_size_volume_and_area() {
  let (_, body, model) = plate_model();
  let (bytes, report) = export(&model, &[body], &options(ExportFormat::StlBinary));
  let mesh = read_stl(&bytes).unwrap();
  let measure = model.measure(&Kernel::lock(), body).unwrap();
  assert_eq!(mesh.bounds(), measure.bounds);
  close(mesh.signed_volume(), measure.volume.unwrap(), 1e-6);
  close(mesh.surface_area(), measure.area, 1e-6);
  assert!(mesh.measure().topology.is_oriented());
  assert!(report.is_watertight() && report.warnings().is_empty());
  assert_eq!(report.size_mm(), [40.0, 20.0, 10.0]);
  assert_eq!(report.size_in_unit(), report.size_mm());
  assert_eq!(report.parts.len(), 1);
  assert_eq!(report.triangles(), 12);
}

#[test]
fn an_ascii_stl_reads_back_the_same() {
  let (_, body, model) = plate_model();
  let (binary, _) = export(&model, &[body], &options(ExportFormat::StlBinary));
  let (text, _) = export(&model, &[body], &options(ExportFormat::StlAscii));
  assert!(text.starts_with(b"solid"));
  assert_eq!(read_stl(&text).unwrap(), read_stl(&binary).unwrap());
}

#[test]
fn a_3mf_of_a_plate_reads_back_with_the_object_name_and_size() {
  let (_, body, model) = plate_model();
  let (bytes, _) = export(&model, &[body], &options(ExportFormat::ThreeMf));
  let imported = read_3mf(&bytes, &ThreeMfOptions::default()).unwrap();
  assert_eq!(imported.unit, ThreeMfUnit::Millimeter);
  assert_eq!(imported.parts.len(), 1);
  let part = &imported.parts[0];
  let measure = model.measure(&Kernel::lock(), body).unwrap();
  assert_eq!(part.mesh.bounds(), measure.bounds);
  close(part.mesh.signed_volume(), 8000.0, 1e-6);
  close(part.mesh.surface_area(), measure.area, 1e-6);
  assert!(!part.name.is_empty());
}

#[test]
fn a_step_export_reads_back_with_the_same_volume() {
  let (_, body, model) = plate_model();
  let (bytes, report) = export(&model, &[body], &options(ExportFormat::Step));
  let solids = Kernel::lock().read_step_bytes_unsandboxed(&bytes).unwrap();
  assert_eq!(solids.len(), 1);
  close(Kernel::lock().volume(&solids[0]).unwrap(), 8000.0, 1e-6);
  assert_eq!(report.triangles(), 0);
  assert!(report.parts[0].check.is_none());
  assert_eq!(report.size_mm(), [40.0, 20.0, 10.0]);
  assert_eq!(report.unit, Unit::Mm);
}

#[test]
fn the_bracket_is_watertight_through_the_pipeline_and_through_export_list() {
  let (document, body, assets) = bracket_document();
  let model = rebuild_with(&assets, &document);
  for quality in [MeshQuality::Coarse, MeshQuality::Normal, MeshQuality::Fine] {
    let list = model.export_list(&Kernel::lock(), &group(&[body]), quality).unwrap();
    assert!(list.open_parts().is_empty(), "{quality:?} export_list is open");
  }
  for preset in ExportPreset::ALL {
    let mut options = options(ExportFormat::StlBinary);
    options.quality = ExportQuality::Preset(preset);
    let (_, report) = export(&model, &[body], &options);
    assert!(report.is_watertight(), "{preset:?}: {:?}", report.warnings());
    let check = report.parts[0].check.unwrap();
    assert!(check.is_oriented() && check.problem().is_none(), "{check:?}");
  }
}

#[test]
fn the_bracket_mesh_has_the_size_and_volume_the_measure_tool_shows() {
  let (document, body, assets) = bracket_document();
  let model = rebuild_with(&assets, &document);
  let measure = model.measure(&Kernel::lock(), body).unwrap();
  close(measure.volume.unwrap(), bracket_volume(), 1e-6);
  for preset in ExportPreset::ALL {
    let mut options = options(ExportFormat::StlBinary);
    options.quality = ExportQuality::Preset(preset);
    let (bytes, _) = export(&model, &[body], &options);
    let mesh = read_stl(&bytes).unwrap();
    let bounds = mesh.bounds();
    for axis in 0..3 {
      // The corners of the plate are on the mesh; only rounded parts lie inside by up to the deviation.
      assert!((bounds.min[axis] - measure.bounds.min[axis]).abs() <= preset.deviation() + 1e-6);
      assert!((bounds.max[axis] - measure.bounds.max[axis]).abs() <= preset.deviation() + 1e-6);
    }
    // Inscribed polygons are off a little (holes get smaller, rounds bigger); at most deviation times surface.
    let loss = measure.volume.unwrap() - mesh.signed_volume();
    assert!(loss.abs() <= preset.deviation() * measure.area, "{preset:?}: {loss}");
  }
}

#[test]
fn units_scale_stl_and_declare_the_unit_in_3mf() {
  let (_, body, model) = plate_model();
  let mut inch = options(ExportFormat::StlBinary);
  inch.unit = Unit::In;
  let (bytes, report) = export(&model, &[body], &inch);
  let mesh = read_stl(&bytes).unwrap();
  assert_box_bounds(mesh.bounds(), [40.0 / 25.4, 20.0 / 25.4, 10.0 / 25.4], 1e-6);
  close(report.size_in_unit()[0], 40.0 / 25.4, 1e-9);
  assert_eq!(report.size_mm(), [40.0, 20.0, 10.0]);

  inch.format = ExportFormat::ThreeMf;
  let (bytes, _) = export(&model, &[body], &inch);
  let imported = read_3mf(&bytes, &ThreeMfOptions::default()).unwrap();
  assert_eq!(imported.unit, ThreeMfUnit::Inch);
  assert_box_bounds(imported.parts[0].mesh.bounds(), [40.0, 20.0, 10.0], 1e-5);

  for (unit, text) in [
    (Unit::Cm, ThreeMfUnit::Centimeter),
    (Unit::M, ThreeMfUnit::Meter),
    (Unit::Ft, ThreeMfUnit::Foot),
  ] {
    let mut options = options(ExportFormat::ThreeMf);
    options.unit = unit;
    let (bytes, _) = export(&model, &[body], &options);
    assert_eq!(read_3mf(&bytes, &ThreeMfOptions::default()).unwrap().unit, text);
  }
}

#[test]
fn step_ignores_the_unit_and_stays_in_mm() {
  let (_, body, model) = plate_model();
  let mut options = options(ExportFormat::Step);
  options.unit = Unit::In;
  let (bytes, report) = export(&model, &[body], &options);
  assert_eq!(report.unit, Unit::Mm);
  let kernel = Kernel::lock();
  let solids = kernel.read_step_bytes_unsandboxed(&bytes).unwrap();
  close(kernel.volume(&solids[0]).unwrap(), 8000.0, 1e-6);
}

#[test]
fn a_unit_that_is_not_a_length_is_refused() {
  let (_, body, model) = plate_model();
  let mut options = options(ExportFormat::StlBinary);
  options.unit = Unit::Deg;
  let result = export_to_bytes(&model, &group(&[body]), &options, &mut ExportHooks::none());
  assert!(matches!(result, Err(ExportError::BadUnit(Unit::Deg))));
}

#[test]
fn custom_quality_is_checked_and_changes_the_triangle_count() {
  let (document, body, assets) = bracket_document();
  let model = rebuild_with(&assets, &document);
  let custom = |deviation, angle| {
    let mut options = options(ExportFormat::StlBinary);
    options.quality = ExportQuality::Custom { deviation, angle };
    options
  };
  let coarse = export(&model, &[body], &custom(0.5, 1.0)).1.triangles();
  let fine = export(&model, &[body], &custom(0.005, 0.1)).1.triangles();
  assert!(fine > 2 * coarse, "{fine} vs {coarse}");
  for (deviation, angle) in [
    (0.0, 0.3),
    (f64::NAN, 0.3),
    (100.0, 0.3),
    (0.1, 0.0),
    (0.1, *CUSTOM_ANGLE_RANGE.end() + 1.0),
    (0.1, f64::INFINITY),
  ] {
    let result = export_to_bytes(
      &model,
      &group(&[body]),
      &custom(deviation, angle),
      &mut ExportHooks::none(),
    );
    assert!(matches!(result, Err(ExportError::BadQuality(_))), "{deviation} {angle}");
  }
}

#[test]
fn presets_have_names_and_the_kernel_numbers() {
  assert_eq!(ExportPreset::default(), ExportPreset::Normal);
  let labels: Vec<&str> = ExportPreset::ALL.iter().map(|preset| preset.label()).collect();
  assert_eq!(labels, ["Coarse", "Normal", "Fine"]);
  assert_eq!(ExportPreset::Normal.deviation(), daidalos_kernel::NORMAL_DEVIATION);
  assert_eq!(ExportPreset::Fine.angle(), daidalos_kernel::FINE_ANGLE);
  assert_eq!(ExportPreset::Coarse.quality(), MeshQuality::Coarse);
  assert!(ExportPreset::Normal.description().starts_with("Normal (0.05 mm"));
  assert!(ExportPreset::Coarse.deviation() > ExportPreset::Fine.deviation());
  assert_eq!(ExportQuality::default(), ExportQuality::Preset(ExportPreset::Normal));
}

#[test]
fn stl_appends_the_bodies_and_3mf_keeps_one_object_each() {
  let (mut document, solid, _) = plate_model();
  let mut assets = Assets::new();
  let cube = add_mesh(&mut document, &mut assets, "Cube", &cube_mesh(10.0, [100.0, 0.0, 0.0]));
  let model = rebuild_with(&assets, &document);
  let (stl, report) = export(&model, &[solid, cube], &options(ExportFormat::StlBinary));
  let mesh = read_stl(&stl).unwrap();
  assert_eq!(mesh.triangle_count(), 24);
  close(mesh.signed_volume(), 9000.0, 1e-6);
  assert_eq!(report.parts.len(), 2);
  assert_eq!(report.parts[1].source, ExportSource::Mesh);
  let merged = model
    .export_list(&Kernel::lock(), &group(&[solid, cube]), MeshQuality::Normal)
    .unwrap()
    .merged()
    .unwrap();
  assert_eq!(merged.triangle_count(), 24);

  let (threemf, _) = export(&model, &[solid, cube], &options(ExportFormat::ThreeMf));
  let imported = read_3mf(&threemf, &ThreeMfOptions::default()).unwrap();
  let names: Vec<&str> = imported.parts.iter().map(|part| part.name.as_str()).collect();
  assert_eq!(names.len(), 2);
  assert_eq!(names[1], "Cube");
  close(imported.parts[1].mesh.signed_volume(), 1000.0, 1e-6);
  assert_eq!(report.bounds.max[0], 110.0);
}

#[test]
fn an_open_mesh_is_reported_and_can_still_be_exported() {
  let (mut document, solid, _) = plate_model();
  let mut assets = Assets::new();
  let open = add_mesh(&mut document, &mut assets, "Open", &open_cube(10.0));
  let flipped = add_mesh(&mut document, &mut assets, "Flipped", &flipped_cube(10.0));
  let model = rebuild_with(&assets, &document);
  let prepared = prepare_export(
    &model,
    &group(&[solid, open, flipped]),
    &options(ExportFormat::StlBinary),
    &mut ExportHooks::none(),
  )
  .unwrap();
  let report = prepared.report();
  assert!(!report.is_watertight());
  let problems: Vec<&str> = report.problem_parts().iter().map(|part| part.name.as_str()).collect();
  assert_eq!(problems, ["Open", "Flipped"]);
  let open_check = report.parts[1].check.unwrap();
  assert_eq!(open_check.open_edges, 3);
  assert!(!open_check.is_watertight());
  let flipped_check = report.parts[2].check.unwrap();
  assert!(flipped_check.is_watertight() && !flipped_check.is_oriented());
  assert!(flipped_check.inconsistent_edges > 0);
  let warnings = report.warnings();
  assert_eq!(warnings.len(), 2, "{warnings:?}");
  assert!(warnings[0].contains("'Open'") && warnings[0].contains("3 open edges"));
  assert!(warnings[1].contains("inconsistent orientation"));
  let bytes = prepared.to_bytes(&mut ExportHooks::none()).unwrap();
  assert_eq!(read_stl(&bytes).unwrap().triangle_count(), 12 + 11 + 12);
}

#[test]
fn degenerate_triangles_are_counted_as_a_warning() {
  let (mut document, _, _) = plate_model();
  let mut assets = Assets::new();
  let cube = cube_mesh(10.0, [0.0; 3]);
  let mut indices = cube.indices().to_vec();
  indices.extend([3, 3, 3]);
  let with_sliver = MeshData::new(cube.positions().to_vec(), indices).unwrap();
  let body = add_mesh(&mut document, &mut assets, "Sliver", &with_sliver);
  let model = rebuild_with(&assets, &document);
  let (_, report) = export(&model, &[body], &options(ExportFormat::StlBinary));
  assert!(report.is_watertight());
  assert_eq!(report.parts[0].check.unwrap().degenerate_triangles, 1);
  assert!(report.warnings()[0].contains("without area"));
}

#[test]
fn bodies_that_were_not_built_are_skipped_with_a_reason() {
  let (mut document, solid, _) = plate_model();
  let mut assets = Assets::new();
  let cube = add_mesh(&mut document, &mut assets, "Cube", &cube_mesh(10.0, [0.0; 3]));
  // A mesh body whose file is missing does not load.
  let missing = document
    .import_mesh_body(
      "Missing",
      daidalos_model::document::MeshBody {
        asset: "missing.stl".into(),
        vertices: 8,
        triangles: 12,
        unit: Unit::Mm,
        hash: 0,
      },
    )
    .unwrap();
  let model = rebuild_with(&assets, &document);
  let result = export_to_bytes(
    &model,
    &group(&[solid, missing, BodyId(999), cube, solid]),
    &options(ExportFormat::StlBinary),
    &mut ExportHooks::none(),
  )
  .unwrap();
  let report = result.1;
  assert_eq!(report.parts.len(), 2, "a body named twice is written once");
  let skipped: Vec<(&str, SkipReason)> = report
    .skipped
    .iter()
    .map(|skip| (skip.name.as_str(), skip.reason))
    .collect();
  assert_eq!(
    skipped,
    [("Missing", SkipReason::NotBuilt), ("body 999", SkipReason::Unknown)]
  );
  assert_eq!(report.warnings().len(), 2);
  assert!(report.warnings()[0].contains("not built"));
}

#[test]
fn nothing_to_export_is_an_error_naming_the_reasons() {
  let (_, _, model) = plate_model();
  let none = export_to_bytes(
    &model,
    &ExportGroup::default(),
    &options(ExportFormat::StlBinary),
    &mut ExportHooks::none(),
  );
  assert!(matches!(none, Err(ExportError::NothingToExport(_))));
  let unknown = export_to_bytes(
    &model,
    &group(&[BodyId(5)]),
    &options(ExportFormat::ThreeMf),
    &mut ExportHooks::none(),
  );
  let message = unknown.unwrap_err().to_string();
  assert!(
    message.contains("body 5") && message.contains("does not exist"),
    "{message}"
  );
}

#[test]
fn a_mesh_body_is_skipped_in_step_but_solids_go_through() {
  let (mut document, solid, _) = plate_model();
  let mut assets = Assets::new();
  let cube = add_mesh(&mut document, &mut assets, "Cube", &cube_mesh(10.0, [0.0; 3]));
  let model = rebuild_with(&assets, &document);
  let (bytes, report) = export(&model, &[solid, cube], &options(ExportFormat::Step));
  assert_eq!(report.parts.len(), 1);
  assert_eq!(report.skipped[0].reason, SkipReason::MeshInStep);
  assert_eq!(Kernel::lock().read_step_bytes_unsandboxed(&bytes).unwrap().len(), 1);
  let only_mesh = export_to_bytes(
    &model,
    &group(&[cube]),
    &options(ExportFormat::Step),
    &mut ExportHooks::none(),
  );
  assert!(matches!(only_mesh, Err(ExportError::NothingToExport(_))));
}

#[test]
fn a_failed_step_elsewhere_does_not_block_the_bodies_that_built() {
  let (mut document, solid, _) = plate_model();
  // A second imported step whose file does not exist fails; the plate still builds.
  let (_, broken) = document.import_step_body("Broken", "gone.step".into()).unwrap();
  let engine = Engine::with_assets(std::sync::Arc::new(Assets::new()));
  let model = engine.rebuild_blocking(std::sync::Arc::new(document), &AtomicBool::new(false), &mut |_| {});
  assert!(!model.is_complete());
  let (_, report) = export(&model, &[solid, broken], &options(ExportFormat::StlBinary));
  assert_eq!(report.parts.len(), 1);
  assert_eq!(report.skipped[0].reason, SkipReason::NotBuilt);
}

#[test]
fn writing_a_file_is_atomic_and_leaves_no_temporary_file() {
  let (_, body, model) = plate_model();
  let dir = TempDir::new();
  let path = dir.file("plate.stl");
  std::fs::write(&path, b"old").unwrap();
  let report = export_to_file(
    &model,
    &group(&[body]),
    &options(ExportFormat::StlBinary),
    &path,
    &mut ExportHooks::none(),
  )
  .unwrap();
  assert_eq!(report.triangles(), 12);
  assert_eq!(dir.names(), ["plate.stl"]);
  assert_eq!(read_stl(&std::fs::read(&path).unwrap()).unwrap().triangle_count(), 12);
  for format in [ExportFormat::ThreeMf, ExportFormat::Step, ExportFormat::StlAscii] {
    let target = dir.file(format!("plate.{}", format.extension()));
    export_to_file(
      &model,
      &group(&[body]),
      &options(format),
      &target,
      &mut ExportHooks::none(),
    )
    .unwrap();
    assert!(std::fs::metadata(&target).unwrap().len() > 100);
  }
  assert_eq!(dir.names(), ["plate.3mf", "plate.step", "plate.stl"]);
}

#[test]
fn a_cancel_before_the_start_writes_nothing() {
  let (_, body, model) = plate_model();
  let dir = TempDir::new();
  let path = dir.file("plate.stl");
  std::fs::write(&path, b"old").unwrap();
  let cancel = AtomicBool::new(true);
  let mut hooks = ExportHooks {
    cancel: Some(&cancel),
    progress: None,
  };
  let result = export_to_file(
    &model,
    &group(&[body]),
    &options(ExportFormat::StlBinary),
    &path,
    &mut hooks,
  );
  assert!(matches!(result, Err(ExportError::Cancelled)));
  assert_eq!(std::fs::read(&path).unwrap(), b"old");
  assert_eq!(dir.names(), ["plate.stl"]);
}

#[test]
fn a_cancel_during_tessellation_stops_and_keeps_the_old_file() {
  let (mut document, solid, _) = plate_model();
  let mut assets = Assets::new();
  let cube = add_mesh(&mut document, &mut assets, "Cube", &cube_mesh(10.0, [0.0; 3]));
  let model = rebuild_with(&assets, &document);
  let dir = TempDir::new();
  let path = dir.file("out.3mf");
  std::fs::write(&path, b"old").unwrap();
  let cancel = AtomicBool::new(false);
  let mut seen = Vec::new();
  let mut progress = |message: &ExportProgress| {
    seen.push(message.clone());
    cancel.store(true, Ordering::Relaxed);
  };
  let mut hooks = ExportHooks {
    cancel: Some(&cancel),
    progress: Some(&mut progress),
  };
  let result = export_to_file(
    &model,
    &group(&[solid, cube]),
    &options(ExportFormat::ThreeMf),
    &path,
    &mut hooks,
  );
  assert!(matches!(result, Err(ExportError::Cancelled)));
  assert_eq!(std::fs::read(&path).unwrap(), b"old");
  assert_eq!(seen.len(), 1);
  assert_eq!(seen[0].current, 0);
  assert_eq!(seen[0].total, 2);
}

#[test]
fn progress_names_every_body_and_the_write() {
  let (mut document, solid, _) = plate_model();
  let mut assets = Assets::new();
  let cube = add_mesh(&mut document, &mut assets, "Cube", &cube_mesh(10.0, [0.0; 3]));
  let model = rebuild_with(&assets, &document);
  let mut seen = Vec::new();
  let mut progress =
    |message: &ExportProgress| seen.push((message.stage, message.current, message.total, message.name.clone()));
  let mut hooks = ExportHooks {
    cancel: None,
    progress: Some(&mut progress),
  };
  export_to_bytes(
    &model,
    &group(&[solid, cube]),
    &options(ExportFormat::StlBinary),
    &mut hooks,
  )
  .unwrap();
  let stages: Vec<_> = seen
    .iter()
    .map(|(stage, current, total, _)| (*stage, *current, *total))
    .collect();
  use crate::export::ExportStage::{Tessellate, Write};
  assert_eq!(stages, [(Tessellate, 0, 2), (Tessellate, 1, 2), (Write, 0, 1)]);
  assert_eq!(seen[1].3, "Cube");
}

#[test]
fn the_kernel_lock_is_free_while_progress_is_reported() {
  let (document, body, assets) = bracket_document();
  let model = rebuild_with(&assets, &document);
  let (sender, receiver) = mpsc::channel();
  std::thread::spawn(move || {
    let mut locked = false;
    let mut progress = |_: &ExportProgress| {
      // The lock is not reentrant: this would block for ever if the export still held it.
      let _kernel = Kernel::lock();
      locked = true;
    };
    let mut hooks = ExportHooks {
      cancel: None,
      progress: Some(&mut progress),
    };
    let result = export_to_bytes(&model, &group(&[body]), &options(ExportFormat::StlBinary), &mut hooks);
    sender.send((result.is_ok(), locked)).unwrap();
  });
  assert_eq!(receiver.recv_timeout(Duration::from_secs(120)).unwrap(), (true, true));
}

#[test]
fn an_unwritable_target_is_an_error_and_the_report_is_still_available_before() {
  let (_, body, model) = plate_model();
  let dir = TempDir::new();
  let prepared = prepare_export(
    &model,
    &group(&[body]),
    &options(ExportFormat::StlBinary),
    &mut ExportHooks::none(),
  )
  .unwrap();
  assert_eq!(prepared.report().parts.len(), 1);
  assert_eq!(prepared.parts().len(), 1);
  let result = prepared.write_file(&dir.file("missing-folder/out.stl"), &mut ExportHooks::none());
  assert!(matches!(result, Err(ExportError::File(_))));
  assert!(dir.names().is_empty());
}

#[test]
fn the_formats_have_labels_and_extensions() {
  let extensions: Vec<&str> = ExportFormat::ALL.iter().map(|format| format.extension()).collect();
  assert_eq!(extensions, ["stl", "stl", "3mf", "step"]);
  assert!(ExportFormat::ALL.iter().all(|format| !format.label().is_empty()));
  assert!(ExportFormat::ThreeMf.is_mesh() && !ExportFormat::Step.is_mesh());
}

#[test]
fn exact_welding_closes_the_tessellation_of_more_kinds_of_solid() {
  use daidalos_kernel::{BooleanOp, HoleDepth, HoleKind, HoleParams};
  let shapes = {
    let kernel = Kernel::lock();
    let block = kernel.make_box(30.0, 30.0, 12.0).unwrap();
    let post = kernel.make_cylinder(5.0, 20.0).unwrap();
    let moved = kernel.move_shape(&post, [15.0, 15.0, 0.0], None).unwrap();
    let joined = kernel.combine(&block, &moved, BooleanOp::Join).unwrap();
    let hole = HoleParams {
      position: [5.0, 5.0, 12.0],
      direction: [0.0, 0.0, -1.0],
      diameter: 3.0,
      kind: HoleKind::Counterbore {
        head_diameter: 6.0,
        head_depth: 2.0,
      },
      depth: HoleDepth::Through,
    };
    let drilled = kernel.hole(&joined, &hole).unwrap();
    let top = kernel
      .face_infos(&block)
      .unwrap()
      .iter()
      .position(|face| face.normal[2] > 0.9)
      .unwrap();
    let shelled = kernel.shell(&block, &[top], 1.5).unwrap();
    vec![joined, drilled, shelled]
  };
  for shape in &shapes {
    let (document, body, assets) = shape_document(shape);
    let model = rebuild_with(&assets, &document);
    for preset in ExportPreset::ALL {
      let mut options = options(ExportFormat::ThreeMf);
      options.quality = ExportQuality::Preset(preset);
      let (_, report) = export(&model, &[body], &options);
      assert!(report.is_watertight(), "{preset:?}: {:?}", report.warnings());
    }
  }
}

fn revolved(kernel: &Kernel, outline: &[daidalos_kernel::ProfileCurve]) -> daidalos_kernel::Shape {
  let face = kernel.build_profile(&daidalos_kernel::Plane::XZ, outline, &[]).unwrap();
  let axis = daidalos_kernel::RevolveParams {
    axis_origin: [0.0; 3],
    axis_direction: [0.0, 0.0, 1.0],
    angle: std::f64::consts::TAU,
  };
  kernel
    .revolve(&face, &axis, daidalos_kernel::BodyOperation::NewBody, None)
    .unwrap()
}

#[test]
fn poles_and_apexes_do_not_break_the_edge_check() {
  use daidalos_kernel::{BooleanOp, ProfileCurve};
  let shapes = {
    let kernel = Kernel::lock();
    let block = kernel.make_box(20.0, 20.0, 20.0).unwrap();
    let three: Vec<usize> = (0..3).collect();
    let rounded = kernel.fillet(&block, &three, 3.0).unwrap();
    let every: Vec<usize> = (0..kernel.edge_count(&block).unwrap()).collect();
    let all_rounded = kernel.fillet(&block, &every, 6.0).unwrap();
    let ball = revolved(
      &kernel,
      &[
        ProfileCurve::Arc {
          center: [0.0, 0.0],
          radius: 10.0,
          start_angle: -std::f64::consts::FRAC_PI_2,
          end_angle: std::f64::consts::FRAC_PI_2,
        },
        ProfileCurve::Line {
          start: [0.0, 10.0],
          end: [0.0, -10.0],
        },
      ],
    );
    let cone = revolved(
      &kernel,
      &[
        ProfileCurve::Line {
          start: [0.0, 0.0],
          end: [8.0, 0.0],
        },
        ProfileCurve::Line {
          start: [8.0, 0.0],
          end: [0.0, 15.0],
        },
        ProfileCurve::Line {
          start: [0.0, 15.0],
          end: [0.0, 0.0],
        },
      ],
    );
    let cutter = kernel.make_box(10.0, 10.0, 10.0).unwrap();
    let cut_ball = kernel.combine(&ball, &cutter, BooleanOp::Cut).unwrap();
    vec![ball, cone, cut_ball, rounded, all_rounded]
  };
  for shape in &shapes {
    let (document, body, assets) = shape_document(shape);
    let model = rebuild_with(&assets, &document);
    for preset in ExportPreset::ALL {
      let mut options = options(ExportFormat::StlBinary);
      options.quality = ExportQuality::Preset(preset);
      let (_, report) = export(&model, &[body], &options);
      let check = report.parts[0].check.unwrap();
      assert!(check.is_watertight() && check.is_oriented(), "{preset:?}: {check:?}");
      assert_eq!(check.degenerate_triangles, 0, "{preset:?}");
    }
  }
}

#[test]
fn groups_are_not_exported_and_change_no_byte_of_the_file() {
  use daidalos_model::document::{GroupItem, GroupKind};
  let (plain, body) = plate();
  let mut grouped = plain.clone();
  let outer = grouped.create_group("Outer".into(), GroupKind::Bodies, None).unwrap();
  let inner = grouped
    .create_group("Inner".into(), GroupKind::Bodies, Some(outer))
    .unwrap();
  grouped.move_item(GroupItem::Body(body), Some(inner), None).unwrap();
  let (plain_model, grouped_model) = (
    rebuild_with(&Assets::new(), &plain),
    rebuild_with(&Assets::new(), &grouped),
  );
  for format in [
    ExportFormat::StlBinary,
    ExportFormat::StlAscii,
    ExportFormat::ThreeMf,
    ExportFormat::Step,
  ] {
    let (a, _) = export(&plain_model, &[body], &options(format));
    let (b, _) = export(&grouped_model, &[body], &options(format));
    assert_eq!(without_step_header(&a), without_step_header(&b), "{format:?}");
    assert!(
      !String::from_utf8_lossy(&b).contains("Outer"),
      "the group name is not in the {format:?} file"
    );
  }
}

/// A STEP file without what differs per run: the FILE_NAME entry (name, time stamp) and the lines that carry the
/// translator's running product number. Other formats are returned unchanged.
fn without_step_header(bytes: &[u8]) -> Vec<u8> {
  let text = String::from_utf8_lossy(bytes);
  match (text.find("FILE_NAME("), text.find("FILE_SCHEMA(")) {
    (Some(from), Some(to)) if from < to && text.starts_with("ISO-10303") => {
      let rest = &text[to..];
      let kept: Vec<&str> = rest.lines().filter(|line| !line.contains("STEP translator")).collect();
      kept.join("\n").into_bytes()
    }
    _ => bytes.to_vec(),
  }
}
