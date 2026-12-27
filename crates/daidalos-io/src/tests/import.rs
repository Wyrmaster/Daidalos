//! T-25: the import pipeline against real files: STEP solids, STL and 3MF meshes, units, hostile input, undo and redo,
//! saving and loading.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use daidalos_kernel::{Kernel, ensure_test_worker};
use daidalos_model::document::{BodyId, BodyKind, Document, MoveStep, StepKind, StepState};
use daidalos_model::expr::Unit;
use daidalos_model::history::History;
use daidalos_model::mesh::{ExportSource, MeshData};
use daidalos_model::parameters::Parameter;
use daidalos_model::rebuild::{AssetSource, Engine, Model, StepStatus};

use super::export_support::*;
use super::support::{TempDir, cube_mesh, sphere_mesh, zip_with};
use crate::import::{
  AssetStore, ImportError, ImportFormat, ImportLimits, ImportOptions, ImportPreview, analyze_import,
  analyze_import_file, detect_import_format, read_mesh_asset,
};
use crate::project::{Assets, Project, read_project_bytes, write_project_bytes};
use crate::stl::{read_stl, stl_binary_bytes, write_stl_ascii};
use crate::threemf::{ThreeMfLimits, ThreeMfPart, ThreeMfUnit, write_3mf_bytes, write_3mf_in_unit};

fn close(actual: f64, expected: f64, relative: f64) {
  assert!(
    (actual - expected).abs() <= relative * expected.abs().max(1.0),
    "{actual} is not within {relative} of {expected}"
  );
}

fn rebuild(store: &AssetStore, document: &Document) -> Arc<Model> {
  ensure_test_worker().unwrap();
  let engine = Engine::with_assets(Arc::new(store.clone()));
  engine.rebuild_blocking(Arc::new(document.clone()), &AtomicBool::new(false), &mut |_| {})
}

fn analyze(bytes: &[u8], name: &str) -> ImportPreview {
  ensure_test_worker().unwrap();
  analyze_import(bytes, Some(name), &ImportOptions::default()).unwrap()
}

fn analyze_in(bytes: &[u8], name: &str, unit: Unit) -> ImportPreview {
  ensure_test_worker().unwrap();
  let options = ImportOptions {
    unit,
    ..ImportOptions::default()
  };
  analyze_import(bytes, Some(name), &options).unwrap()
}

fn stl_of(mesh: &MeshData) -> Vec<u8> {
  stl_binary_bytes(mesh).unwrap()
}

fn volume_of(model: &Model, body: BodyId) -> f64 {
  model.measure(&Kernel::lock(), body).unwrap().volume.unwrap()
}

fn two_box_step() -> Vec<u8> {
  let kernel = Kernel::lock();
  let a = kernel.make_box(10.0, 10.0, 10.0).unwrap();
  let b = kernel.make_box(5.0, 6.0, 7.0).unwrap();
  let b = kernel.move_shape(&b, [50.0, 0.0, 0.0], None).unwrap();
  kernel.write_step_bytes(&[&a, &b]).unwrap()
}

fn box_step(x: f64, y: f64, z: f64) -> Vec<u8> {
  let kernel = Kernel::lock();
  let shape = kernel.make_box(x, y, z).unwrap();
  kernel.write_step_bytes(&[&shape]).unwrap()
}

fn import(preview: &ImportPreview, document: &mut Document, store: &AssetStore) -> crate::import::ImportReport {
  preview.apply(document, store).unwrap()
}

#[test]
fn a_step_box_becomes_an_imported_step_that_rebuilds_to_its_volume() {
  let bytes = box_step(20.0, 30.0, 40.0);
  let preview = analyze(&bytes, "Box part.step");
  assert_eq!(preview.format(), ImportFormat::Step);
  assert_eq!(preview.label(), "Box part");
  assert!(!preview.items().is_empty() && preview.warnings().is_empty());
  let detected = preview.detected();
  assert_eq!(detected.unit_name, "mm");
  for (size, expected) in detected.size_mm.iter().zip([20.0, 30.0, 40.0]) {
    close(*size, expected, 1e-9);
  }
  close(preview.items()[0].volume_mm3.unwrap(), 24_000.0, 1e-9);

  let (mut document, store) = (Document::new(), AssetStore::new());
  let report = import(&preview, &mut document, &store);
  assert_eq!(report.bodies.len(), 1);
  let imported = &report.bodies[0];
  assert_eq!(imported.name, "Box part");
  assert!(imported.step.is_some());
  assert_eq!(document.step(imported.step.unwrap()).unwrap().name, "Import Box part");
  assert_eq!(
    store.get(&imported.asset).unwrap(),
    bytes,
    "one solid at scale 1 keeps the original file"
  );
  let model = rebuild(&store, &document);
  assert!(model.is_complete(), "{:?}", model.reports());
  close(volume_of(&model, imported.body), 24_000.0, 1e-9);
}

#[test]
fn a_step_file_with_two_solids_makes_two_bodies() {
  let preview = analyze(&two_box_step(), "pair.stp");
  let names: Vec<String> = preview.items().iter().map(|item| item.name.clone()).collect();
  assert_eq!(names, ["pair 1", "pair 2"]);
  assert!(preview.warnings().iter().any(|w| w.contains("2 bodies")));
  let detected = preview.detected();
  close(detected.size_mm[0], 55.0, 1e-9);
  let (mut document, store) = (Document::new(), AssetStore::new());
  let report = import(&preview, &mut document, &store);
  assert_eq!(report.bodies.len(), 2);
  assert_eq!(document.timeline().len(), 2);
  assert_eq!(store.len(), 2);
  let model = rebuild(&store, &document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let mut volumes: Vec<f64> = report.bodies.iter().map(|body| volume_of(&model, body.body)).collect();
  volumes.sort_by(f64::total_cmp);
  close(volumes[0], 210.0, 1e-9);
  close(volumes[1], 1000.0, 1e-9);
}

#[test]
fn too_many_solids_are_refused_before_anything_changes() {
  ensure_test_worker().unwrap();
  let options = ImportOptions {
    limits: ImportLimits {
      max_bodies: 1,
      ..ImportLimits::default()
    },
    ..ImportOptions::default()
  };
  let result = analyze_import(&two_box_step(), Some("pair.step"), &options);
  assert!(matches!(result, Err(ImportError::TooManyBodies { count: 2, limit: 1 })));
}

#[test]
fn a_step_unit_correction_scales_the_solid_and_the_stored_file() {
  let bytes = box_step(1.0, 2.0, 3.0);
  let mut preview = analyze(&bytes, "inches.step");
  close(preview.detected().size_mm[2], 3.0, 1e-9);
  preview.set_unit(Unit::In).unwrap();
  let detected = preview.detected();
  close(detected.size_mm[2], 3.0 * 25.4, 1e-9);
  close(detected.size_in_unit[2], 3.0, 1e-9);
  assert_eq!(detected.unit_name, "in");
  close(preview.items()[0].volume_mm3.unwrap(), 6.0 * 25.4_f64.powi(3), 1e-9);
  let (mut document, store) = (Document::new(), AssetStore::new());
  let report = import(&preview, &mut document, &store);
  assert_ne!(store.get(&report.bodies[0].asset).unwrap(), bytes);
  let model = rebuild(&store, &document);
  close(volume_of(&model, report.bodies[0].body), 6.0 * 25.4_f64.powi(3), 1e-6);
}

#[test]
fn an_stl_cube_becomes_a_measurable_mesh_body() {
  let cube = cube_mesh(10.0, [0.0; 3]);
  let preview = analyze(&stl_of(&cube), "cube.stl");
  assert_eq!(preview.format(), ImportFormat::Stl);
  assert!(preview.unit_applies());
  let item = &preview.items()[0];
  assert_eq!((item.vertices, item.triangles), (8, 12));
  assert_eq!(item.source, ExportSource::Mesh);
  close(item.volume_mm3.unwrap(), 1000.0, 1e-6);
  assert!(item.check.unwrap().is_oriented());
  assert!(preview.warnings().is_empty());

  let (mut document, store) = (Document::new(), AssetStore::new());
  let report = import(&preview, &mut document, &store);
  let body = report.bodies[0].body;
  assert!(report.bodies[0].step.is_none());
  let BodyKind::Mesh { mesh } = &document.body(body).unwrap().kind else {
    panic!("a mesh body");
  };
  assert_eq!((mesh.vertices, mesh.triangles, mesh.unit), (8, 12, Unit::Mm));
  assert_ne!(mesh.hash, 0);
  assert!(mesh.asset.starts_with("cube-") && mesh.asset.ends_with(".stl"));
  let model = rebuild(&store, &document);
  assert!(
    model.is_complete() && model.mesh_problems().is_empty(),
    "{:?}",
    model.mesh_problems()
  );
  let measure = model.measure(&Kernel::lock(), body).unwrap();
  close(measure.volume.unwrap(), 1000.0, 1e-6);
  close(measure.area, 600.0, 1e-6);
  assert_eq!(measure.bounds.max, [10.0; 3]);
}

#[test]
fn an_stl_in_inches_is_converted_and_the_size_is_shown_in_both_units() {
  let cube = cube_mesh(2.0, [0.0; 3]);
  let mut preview = analyze(&stl_of(&cube), "part.stl");
  close(preview.detected().size_mm[0], 2.0, 1e-9);
  assert!(preview.warnings().is_empty());
  let tiny = analyze(&stl_of(&cube_mesh(0.001, [0.0; 3])), "tiny.stl");
  let huge = analyze(&stl_of(&cube_mesh(20_000.0, [0.0; 3])), "huge.stl");
  for preview in [tiny, huge] {
    assert!(
      preview.warnings().iter().any(|w| w.contains("check that the unit")),
      "{:?}",
      preview.warnings()
    );
  }

  preview.set_unit(Unit::In).unwrap();
  let detected = preview.detected();
  close(detected.size_mm[0], 50.8, 1e-6);
  close(detected.size_in_unit[0], 2.0, 1e-9);
  assert!(preview.warnings().is_empty(), "{:?}", preview.warnings());
  let (mut document, store) = (Document::new(), AssetStore::new());
  let report = import(&preview, &mut document, &store);
  let model = rebuild(&store, &document);
  close(volume_of(&model, report.bodies[0].body), 8.0 * 25.4_f64.powi(3), 1e-5);
  let measure = model.measure(&Kernel::lock(), report.bodies[0].body).unwrap();
  close(measure.bounds.max[0], 50.8, 1e-6);
  assert!(preview.set_unit(Unit::Deg).is_err());
  assert_eq!(preview.unit(), Unit::In);
}

#[test]
fn an_ascii_stl_is_stored_as_binary() {
  let cube = cube_mesh(10.0, [1.0, 2.0, 3.0]);
  let mut text = Vec::new();
  write_stl_ascii(&cube, &mut text).unwrap();
  let preview = analyze(&text, "text.stl");
  let (mut document, store) = (Document::new(), AssetStore::new());
  let report = import(&preview, &mut document, &store);
  let stored = store.get(&report.bodies[0].asset).unwrap();
  assert_eq!(stored.len(), 84 + 50 * 12);
  assert_eq!(read_stl(&stored).unwrap(), read_stl(&text).unwrap());
}

#[test]
fn a_3mf_with_two_objects_makes_two_mesh_bodies() {
  let (left, right) = (cube_mesh(10.0, [0.0; 3]), cube_mesh(4.0, [20.0, 0.0, 0.0]));
  let parts = [
    ThreeMfPart {
      name: "Left",
      mesh: &left,
    },
    ThreeMfPart {
      name: "Right",
      mesh: &right,
    },
  ];
  let bytes = write_3mf_bytes(&parts).unwrap();
  let preview = analyze(&bytes, "pair.3mf");
  assert_eq!(preview.format(), ImportFormat::ThreeMf);
  assert!(!preview.unit_applies());
  let names: Vec<String> = preview.items().iter().map(|item| item.name.clone()).collect();
  assert_eq!(names, ["Left", "Right"]);
  close(preview.detected().size_mm[0], 24.0, 1e-9);
  let (mut document, store) = (Document::new(), AssetStore::new());
  let report = import(&preview, &mut document, &store);
  assert_eq!(report.bodies.len(), 2);
  let model = rebuild(&store, &document);
  assert!(model.is_complete(), "{:?}", model.mesh_problems());
  close(volume_of(&model, report.bodies[0].body), 1000.0, 1e-6);
  close(volume_of(&model, report.bodies[1].body), 64.0, 1e-6);
  assert_eq!(
    model
      .measure(&Kernel::lock(), report.bodies[1].body)
      .unwrap()
      .bounds
      .min[0],
    20.0
  );
}

#[test]
fn a_3mf_declares_its_unit_and_is_converted_to_mm() {
  let cube = cube_mesh(2.0, [0.0; 3]);
  let part = ThreeMfPart {
    name: "Inch cube",
    mesh: &cube,
  };
  let bytes = write_3mf_in_unit(
    &[part],
    std::io::Cursor::new(Vec::new()),
    &ThreeMfLimits::default(),
    ThreeMfUnit::Inch,
  )
  .unwrap()
  .into_inner();
  let mut preview = analyze_in(&bytes, "inch.3mf", Unit::Cm);
  let detected = preview.detected();
  assert_eq!(detected.unit_name, "inch");
  close(detected.size_mm[0], 50.8, 1e-6);
  close(detected.size_in_unit[0], 2.0, 1e-6);
  preview.set_unit(Unit::M).unwrap();
  close(preview.detected().size_mm[0], 50.8, 1e-6);
  let (mut document, store) = (Document::new(), AssetStore::new());
  let report = import(&preview, &mut document, &store);
  let BodyKind::Mesh { mesh } = &document.body(report.bodies[0].body).unwrap().kind else {
    panic!("a mesh body");
  };
  assert_eq!(mesh.unit, Unit::Mm, "the stored mesh is already in mm");
  let model = rebuild(&store, &document);
  close(volume_of(&model, report.bodies[0].body), 8.0 * 25.4_f64.powi(3), 1e-5);
}

#[test]
fn a_3mf_with_an_unsupported_object_reports_the_warning() {
  let cube = cube_mesh(10.0, [0.0; 3]);
  let model_part = |kind: &str| {
    let mut xml = String::from(
      "<?xml version=\"1.0\"?><model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources>",
    );
    for (id, kind) in [(1, "model"), (2, kind)] {
      xml.push_str(&format!("<object id=\"{id}\" type=\"{kind}\"><mesh><vertices>"));
      for [x, y, z] in cube.positions() {
        xml.push_str(&format!("<vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>"));
      }
      xml.push_str("</vertices><triangles>");
      for t in cube.indices().chunks(3) {
        xml.push_str(&format!("<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>", t[0], t[1], t[2]));
      }
      xml.push_str("</triangles></mesh></object>");
    }
    xml.push_str("</resources><build><item objectid=\"1\"/><item objectid=\"2\"/></build></model>");
    xml
  };
  let xml = model_part("support");
  let rels = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"r\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
  let bytes = zip_with(&[("_rels/.rels", rels.as_bytes()), ("3D/3dmodel.model", xml.as_bytes())]);
  let preview = analyze(&bytes, "support.3mf");
  assert_eq!(preview.items().len(), 1);
  assert!(!preview.warnings().is_empty(), "the reader's warning is passed on");
}

#[test]
fn open_and_flipped_meshes_import_with_a_warning() {
  let (mut document, store) = (Document::new(), AssetStore::new());
  let open = analyze(&stl_of(&open_cube(10.0)), "open.stl");
  let report = import(&open, &mut document, &store);
  assert!(
    report.warnings.iter().any(|w| w.contains("3 open edges")),
    "{:?}",
    report.warnings
  );
  assert_eq!(report.bodies[0].info.volume_mm3, None);
  let flipped = analyze(&stl_of(&flipped_cube(10.0)), "flipped.stl");
  assert!(
    flipped
      .warnings()
      .iter()
      .any(|w| w.contains("inconsistent orientation"))
  );
  assert_eq!(document.bodies().len(), 1);
}

#[test]
fn the_format_is_found_by_content_and_a_wrong_extension_only_warns() {
  let step = box_step(10.0, 10.0, 10.0);
  let preview = analyze(&step, "really-step.stl");
  assert_eq!(preview.format(), ImportFormat::Step);
  assert!(
    preview
      .warnings()
      .iter()
      .any(|w| w.contains("file name says STL but the content is STEP"))
  );
  let mut text = Vec::new();
  write_stl_ascii(&cube_mesh(10.0, [0.0; 3]), &mut text).unwrap();
  assert_eq!(analyze(&text, "cube.STEP").format(), ImportFormat::Stl);
  assert_eq!(analyze(&text, "no-extension").format(), ImportFormat::Stl);
  let threemf = write_3mf_bytes(&[ThreeMfPart {
    name: "A",
    mesh: &cube_mesh(5.0, [0.0; 3]),
  }])
  .unwrap();
  assert_eq!(detect_import_format(&threemf).unwrap(), ImportFormat::ThreeMf);
  assert_eq!(analyze(&threemf, "data.bin").format(), ImportFormat::ThreeMf);
  assert_eq!(ImportFormat::from_extension("STP"), Some(ImportFormat::Step));
  assert_eq!(ImportFormat::from_extension("txt"), None);
}

#[test]
fn bodies_are_named_after_the_file_without_folder_and_extension() {
  let cube = stl_of(&cube_mesh(10.0, [0.0; 3]));
  for (file, label) in [
    ("My Part.v2.stl", "My Part.v2"),
    ("/home/user/models/bracket.stl", "bracket"),
    ("C:\\models\\plate.stl", "plate"),
    (".stl", "Import"),
    ("", "Import"),
  ] {
    assert_eq!(analyze(&cube, file).label(), label, "{file}");
  }
  let long = format!("{}.stl", "x".repeat(300));
  let preview = analyze(&cube, &long);
  assert_eq!(preview.label().chars().count(), 80);
  let (mut document, store) = (Document::new(), AssetStore::new());
  import(&preview, &mut document, &store);
  document.validate().unwrap();
  assert!(
    document
      .referenced_assets()
      .iter()
      .all(|name| name.chars().count() <= 128)
  );
}

#[test]
fn the_same_file_twice_shares_one_embedded_file_and_gets_a_new_body_name() {
  let preview = analyze(&stl_of(&cube_mesh(10.0, [0.0; 3])), "cube.stl");
  let (mut document, store) = (Document::new(), AssetStore::new());
  let first = import(&preview, &mut document, &store);
  let second = import(&preview, &mut document, &store);
  assert_eq!(first.bodies[0].asset, second.bodies[0].asset);
  assert_eq!(store.len(), 1);
  assert_eq!(
    (first.bodies[0].name.as_str(), second.bodies[0].name.as_str()),
    ("cube", "cube 2")
  );
  let other = analyze(&stl_of(&cube_mesh(11.0, [0.0; 3])), "cube.stl");
  let third = import(&other, &mut document, &store);
  assert_ne!(third.bodies[0].asset, first.bodies[0].asset);
  assert_eq!(store.len(), 2);
  let moved = analyze_in(&stl_of(&cube_mesh(10.0, [0.0; 3])), "cube.stl", Unit::Cm);
  let fourth = import(&moved, &mut document, &store);
  assert_eq!(
    fourth.bodies[0].asset, first.bodies[0].asset,
    "the unit lives in the record, not in the file"
  );
  assert_eq!(store.len(), 2);
}

#[test]
fn a_failed_import_changes_neither_document_nor_store() {
  let preview = analyze(&stl_of(&cube_mesh(10.0, [0.0; 3])), "cube.stl");
  let (mut document, store) = (Document::new(), AssetStore::new());
  import(&preview, &mut document, &store);
  let other = analyze(&stl_of(&cube_mesh(12.0, [0.0; 3])), "cube.stl");
  let before = (document.clone(), store.snapshot());
  // Another file with the name the new import would use.
  let name = {
    let mut scratch = document.clone();
    let scratch_store = AssetStore::new();
    other.apply(&mut scratch, &scratch_store).unwrap().bodies[0]
      .asset
      .clone()
  };
  store.insert(name, vec![1, 2, 3]);
  let before_store = store.snapshot();
  let result = other.apply(&mut document, &store);
  assert!(matches!(result, Err(ImportError::AssetCollision(_))));
  assert_eq!(document, before.0);
  assert_eq!(store.snapshot(), before_store);
  assert_ne!(before.1, before_store);
}

#[test]
fn a_document_that_refuses_a_body_stays_as_it_was() {
  let mut document = Document::new();
  let store = AssetStore::new();
  let mut builder = document.into_builder();
  for number in 0..daidalos_model::document::MAX_BODIES {
    builder
      .body(
        Some(format!("Mesh {number}")),
        BodyKind::Mesh {
          mesh: daidalos_model::document::MeshBody {
            asset: "x.stl".into(),
            vertices: 1,
            triangles: 1,
            unit: Unit::Mm,
            hash: 0,
          },
        },
      )
      .unwrap();
  }
  document = builder.build().unwrap();
  let preview = analyze(&stl_of(&cube_mesh(10.0, [0.0; 3])), "cube.stl");
  let before = document.clone();
  assert!(matches!(
    preview.apply(&mut document, &store),
    Err(ImportError::Document(_))
  ));
  assert_eq!(document, before);
  assert!(store.is_empty());
}

fn history_with_import() -> (History, AssetStore, BodyId) {
  let store = AssetStore::new();
  let mut history = History::new(Document::new());
  let preview = analyze(&stl_of(&sphere_mesh(10.0)), "ball.stl");
  let report = history
    .edit("Import ball.stl", |document| preview.apply(document, &store))
    .unwrap();
  (history, store, report.bodies[0].body)
}

#[test]
fn undo_and_redo_of_an_import_find_the_embedded_file() {
  let (mut history, store, body) = history_with_import();
  let engine = Engine::with_assets(Arc::new(store.clone()));
  let build =
    |history: &History| engine.rebuild_blocking(Arc::clone(history.document()), &AtomicBool::new(false), &mut |_| {});
  let model = build(&history);
  assert!(model.mesh(body).is_some());
  let volume = volume_of(&model, body);

  assert_eq!(history.undo().as_deref(), Some("Import ball.stl"));
  assert!(history.document().bodies().is_empty());
  assert_eq!(store.len(), 1, "the file stays for a redo");
  assert!(build(&history).meshes().is_empty());

  assert_eq!(history.redo().as_deref(), Some("Import ball.stl"));
  let again = build(&history);
  assert!(again.mesh_problems().is_empty(), "{:?}", again.mesh_problems());
  assert_eq!(volume_of(&again, body), volume);
}

#[test]
fn removing_a_body_flags_its_users_and_saving_drops_the_orphaned_file() {
  let preview = analyze(&stl_of(&cube_mesh(10.0, [0.0; 3])), "cube.stl");
  let (mut document, store) = (Document::new(), AssetStore::new());
  let body = import(&preview, &mut document, &store).bodies[0].body;
  let moved = document
    .add_step(
      None,
      StepKind::Move(MoveStep {
        bodies: vec![body],
        translation: [
          daidalos_model::document::Expression::new("5 mm").unwrap(),
          daidalos_model::document::Expression::new("0 mm").unwrap(),
          daidalos_model::document::Expression::new("0 mm").unwrap(),
        ],
        rotation: None,
        copy: false,
      }),
    )
    .unwrap();
  let model = rebuild(&store, &document);
  assert!(model.is_complete());
  assert_eq!(model.measure(&Kernel::lock(), body).unwrap().bounds.min[0], 5.0);

  let flagged = document.remove_body(body).unwrap();
  assert_eq!(flagged, [moved]);
  assert!(document.step(moved).unwrap().state.is_flagged_deleted());
  let after = rebuild(&store, &document);
  assert!(!after.is_complete());
  assert!(matches!(document.step(moved).unwrap().state, StepState::Error(_)));

  assert_eq!(store.len(), 1);
  let kept = store.for_document(&document);
  assert!(kept.is_empty(), "the removed body's file is an orphan");
  let bytes = write_project_bytes(&Project {
    assets: kept,
    ..Project::new(document.clone())
  })
  .unwrap();
  assert!(read_project_bytes(&bytes).unwrap().assets.is_empty());
}

#[test]
fn a_saved_project_with_every_kind_of_import_rebuilds_to_the_same_result() {
  let store = AssetStore::new();
  let mut document = Document::new();
  document
    .set_parameter(Parameter {
      name: "shift".into(),
      expression: "3 mm".into(),
      unit: Unit::Mm,
      comment: String::new(),
    })
    .unwrap();
  let cube = cube_mesh(10.0, [0.0; 3]);
  let three_mf = write_3mf_bytes(&[
    ThreeMfPart { name: "A", mesh: &cube },
    ThreeMfPart {
      name: "B",
      mesh: &cube_mesh(2.0, [30.0, 0.0, 0.0]),
    },
  ])
  .unwrap();
  let mut bodies = Vec::new();
  for (bytes, name) in [
    (two_box_step(), "boxes.step"),
    (stl_of(&sphere_mesh(7.0)), "ball.stl"),
    (three_mf, "pair.3mf"),
  ] {
    let preview = analyze(&bytes, name);
    bodies.extend(
      import(&preview, &mut document, &store)
        .bodies
        .into_iter()
        .map(|body| body.body),
    );
  }
  let model = rebuild(&store, &document);
  assert!(model.is_complete(), "{:?} {:?}", model.reports(), model.mesh_problems());
  let measures: Vec<_> = bodies
    .iter()
    .map(|body| {
      let measure = model.measure(&Kernel::lock(), *body).unwrap();
      (measure.volume, measure.bounds, measure.area)
    })
    .collect();

  let project = Project {
    assets: store.for_document(&document),
    ..Project::new(document.clone())
  };
  let dir = TempDir::new();
  let path = dir.file("imports.daidalos");
  crate::project::write_project(&path, &project).unwrap();
  let loaded = crate::project::read_project(&path).unwrap();
  assert_eq!(loaded.document, document);
  assert_eq!(loaded.assets.len(), 5);
  let reloaded = rebuild(&AssetStore::from_assets(loaded.assets), &loaded.document);
  assert!(
    reloaded.is_complete(),
    "{:?} {:?}",
    reloaded.reports(),
    reloaded.mesh_problems()
  );
  for (body, expected) in bodies.iter().zip(&measures) {
    let measure = reloaded.measure(&Kernel::lock(), *body).unwrap();
    assert_eq!((measure.volume, measure.bounds, measure.area), *expected);
  }
}

#[test]
fn the_asset_source_parses_stl_and_single_object_3mf_assets() {
  let cube = cube_mesh(10.0, [0.0; 3]);
  let mut assets = Assets::new();
  assets.insert("a.stl", stl_of(&cube));
  assets.insert(
    "b.3mf",
    write_3mf_bytes(&[ThreeMfPart {
      name: "One",
      mesh: &cube,
    }])
    .unwrap(),
  );
  assets.insert(
    "c.3mf",
    write_3mf_bytes(&[
      ThreeMfPart {
        name: "One",
        mesh: &cube,
      },
      ThreeMfPart {
        name: "Two",
        mesh: &cube,
      },
    ])
    .unwrap(),
  );
  assets.insert("d.stl", vec![0; 90]);
  assert_eq!(assets.read_mesh("a.stl").unwrap().triangle_count(), 12);
  assert_eq!(assets.read_mesh("b.3mf").unwrap().triangle_count(), 12);
  assert!(assets.read_mesh("c.3mf").unwrap_err().contains("2 objects"));
  assert!(assets.read_mesh("d.stl").is_err());
  assert!(assets.read_mesh("missing.stl").unwrap_err().contains("missing.stl"));
  let store = AssetStore::from_assets(assets);
  assert_eq!(store.read_mesh("a.stl").unwrap().triangle_count(), 12);
  assert!(store.read("nothing").unwrap_err().contains("nothing"));
  assert!(read_mesh_asset("x", b"").is_err());
}

fn assert_refused(bytes: &[u8], name: &str) -> ImportError {
  ensure_test_worker().unwrap();
  match analyze_import(bytes, Some(name), &ImportOptions::default()) {
    Ok(_) => panic!("{name}: {} bytes were accepted", bytes.len()),
    Err(error) => {
      assert!(!error.to_string().is_empty());
      error
    }
  }
}

#[test]
fn garbage_is_refused_with_every_extension() {
  let garbage: Vec<Vec<u8>> = vec![
    Vec::new(),
    vec![0],
    vec![0xff; 1000],
    (0..5000_u32)
      .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
      .collect(),
    b"hello world, this is plain text and no model".repeat(10),
    b"PK\x03\x04 not really a zip file at all".to_vec(),
    b"ISO-10303-21; garbage after the header".to_vec(),
    b"solid x\nfacet normal 0 0 0\n".to_vec(),
  ];
  for name in ["a.stl", "a.step", "a.stp", "a.3mf", "a.bin", "a"] {
    for bytes in &garbage {
      assert_refused(bytes, name);
    }
  }
  assert!(matches!(assert_refused(&[], "x.stl"), ImportError::Empty));
  let unknown = assert_refused(&[0xff; 1000], "x.step");
  assert!(matches!(unknown, ImportError::UnknownFormat(_)), "{unknown}");
}

#[test]
fn files_cut_off_at_any_length_are_refused_without_a_panic() {
  ensure_test_worker().unwrap();
  let step = box_step(10.0, 20.0, 30.0);
  for length in (0..step.len()).step_by(step.len() / 40 + 1) {
    let _ = analyze_import(&step[..length], Some("cut.step"), &ImportOptions::default());
  }
  assert_refused(&step[..step.len() / 2], "cut.step");
  assert_refused(&step[..step.len() - 40], "cut.step");

  let stl = stl_of(&cube_mesh(10.0, [0.0; 3]));
  for length in 0..stl.len() {
    assert!(
      analyze_import(&stl[..length], Some("cut.stl"), &ImportOptions::default()).is_err(),
      "{length}"
    );
  }
  let threemf = write_3mf_bytes(&[ThreeMfPart {
    name: "A",
    mesh: &cube_mesh(10.0, [0.0; 3]),
  }])
  .unwrap();
  for length in (0..threemf.len()).step_by(7) {
    assert!(
      analyze_import(&threemf[..length], Some("cut.3mf"), &ImportOptions::default()).is_err(),
      "{length}"
    );
  }
}

#[test]
fn an_stl_that_announces_billions_of_triangles_is_a_one_line_error() {
  let mut bytes = vec![0_u8; 84];
  bytes[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
  let error = assert_refused(&bytes, "huge.stl");
  assert!(matches!(error, ImportError::Stl(_)), "{error}");
  assert!(error.to_string().contains("triangles"), "{error}");
  let again = assert_refused(&bytes, "huge.bin");
  assert!(matches!(again, ImportError::UnknownFormat(_)), "{again}");
}

#[test]
fn a_zip_that_is_no_3mf_or_is_a_project_is_refused() {
  let zip = zip_with(&[("readme.txt", b"hello")]);
  assert!(matches!(assert_refused(&zip, "x.3mf"), ImportError::ThreeMf(_)));
  let project = write_project_bytes(&Project::new(Document::new())).unwrap();
  assert!(matches!(
    assert_refused(&project, "x.daidalos"),
    ImportError::ThreeMf(_)
  ));
  let bomb = {
    let big = vec![0_u8; 8 * 1024 * 1024];
    zip_with(&[("3D/3dmodel.model", &big)])
  };
  assert!(matches!(assert_refused(&bomb, "bomb.3mf"), ImportError::ThreeMf(_)));
}

#[test]
fn the_size_limit_is_checked_before_the_file_is_read() {
  let dir = TempDir::new();
  let path = dir.file("big.stl");
  let file = std::fs::File::create(&path).unwrap();
  file.set_len(10_000_000).unwrap();
  drop(file);
  let options = ImportOptions {
    limits: ImportLimits {
      max_file_bytes: 1_000_000,
      ..ImportLimits::default()
    },
    ..ImportOptions::default()
  };
  assert!(matches!(
    analyze_import_file(&path, &options),
    Err(ImportError::TooLarge {
      size: 10_000_000,
      limit: 1_000_000
    })
  ));
  assert!(matches!(
    analyze_import(&vec![0; 2_000_000], Some("a.stl"), &options),
    Err(ImportError::TooLarge { .. })
  ));
  assert!(matches!(
    analyze_import_file(dir.path(), &options),
    Err(ImportError::Io { .. })
  ));
  assert!(matches!(
    analyze_import_file(&dir.file("none.stl"), &options),
    Err(ImportError::Io { .. })
  ));
}

#[test]
fn a_file_on_disk_is_read_and_named_after_its_file_name() {
  let dir = TempDir::new();
  let path = dir.file("plate.stl");
  std::fs::write(&path, stl_of(&cube_mesh(10.0, [0.0; 3]))).unwrap();
  let preview = analyze_import_file(&path, &ImportOptions::default()).unwrap();
  assert_eq!((preview.label(), preview.format()), ("plate", ImportFormat::Stl));
}

#[test]
fn a_unit_that_is_not_a_length_is_refused_up_front() {
  let options = ImportOptions {
    unit: Unit::Rad,
    ..ImportOptions::default()
  };
  let result = analyze_import(&stl_of(&cube_mesh(10.0, [0.0; 3])), Some("a.stl"), &options);
  assert!(matches!(result, Err(ImportError::BadUnit(Unit::Rad))));
}

#[test]
fn a_mesh_with_a_huge_coordinate_is_refused_by_the_mesh_limits() {
  let mut bytes = stl_of(&cube_mesh(10.0, [0.0; 3]));
  bytes[84 + 12..84 + 16].copy_from_slice(&1.0e20_f32.to_le_bytes());
  assert!(matches!(assert_refused(&bytes, "far.stl"), ImportError::Stl(_)));
  let mut nan = stl_of(&cube_mesh(10.0, [0.0; 3]));
  nan[84 + 12..84 + 16].copy_from_slice(&f32::NAN.to_le_bytes());
  assert_refused(&nan, "nan.stl");
}

#[test]
fn a_step_file_declaring_metres_is_read_as_mm_numbers() {
  let text = String::from_utf8(box_step(10.0, 20.0, 30.0)).unwrap();
  assert!(text.contains(".MILLI.,.METRE."), "the kernel writes millimetres");
  let in_metres = text.replace("SI_UNIT(.MILLI.,.METRE.)", "SI_UNIT($,.METRE.)");
  assert_ne!(in_metres, text);
  let preview = analyze(in_metres.as_bytes(), "metres.step");
  let size = preview.detected().size_mm;
  close(size[0], 10_000.0, 1e-9);
  close(size[1], 20_000.0, 1e-9);
  close(size[2], 30_000.0, 1e-9);
  // The unit named in the dialog is the chosen one (a correction), not the declared one.
  assert_eq!(preview.detected().unit_name, "mm");
}

/// A valid STEP file whose third `DIRECTION` has a non-ASCII byte instead of its opening quote: OpenCascade 7.9.3
/// crashes with SIGSEGV on it (`StepToGeom::MakeDirection`). Only the STEP worker may read it.
fn crashing_step() -> Vec<u8> {
  let mut bytes = box_step(10.0, 20.0, 30.0);
  let at = bytes
    .windows(11)
    .enumerate()
    .filter(|(_, window)| *window == b"DIRECTION('")
    .map(|(position, _)| position)
    .nth(2)
    .unwrap();
  bytes[at + 10] = 0xE9;
  bytes
}

#[test]
fn the_import_dialog_refuses_the_crashing_step_file_and_survives() {
  ensure_test_worker().unwrap();
  let result = analyze_import(&crashing_step(), Some("bad.step"), &ImportOptions::default());
  match result {
    Err(ImportError::Step(message)) => assert!(message.contains("crashed the reader"), "{message}"),
    other => panic!("expected a refused STEP file, got {:?}", other.map(|_| ())),
  }
}

#[test]
fn a_project_with_the_crashing_step_asset_loads_and_rebuilds_to_a_failed_step() {
  ensure_test_worker().unwrap();
  let mut document = Document::new();
  let (step, _body) = document.import_step_body("Hostile", "hostile.step".into()).unwrap();
  let mut project = Project::new(document);
  project.assets.insert("hostile.step", crashing_step());
  let loaded = read_project_bytes(&write_project_bytes(&project).unwrap()).unwrap();

  let store = AssetStore::from_assets(loaded.assets);
  let model = rebuild(&store, &loaded.document);
  assert!(!model.is_complete());
  match &model.report(step).unwrap().status {
    StepStatus::Failed(message) => assert!(message.contains("crashed the reader"), "{message}"),
    other => panic!("expected a failed step, got {other:?}"),
  }
}
