//! Save and load: same document, same assets, same rebuild.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use daidalos_kernel::Kernel;
use daidalos_model::document::{BodyId, Document};
use daidalos_model::rebuild::{AssetSource, Engine, Model};
use zip::ZipArchive;

use super::support::{TempDir, plate, png, png_of, small_bytes, small_project, zip_with};
use crate::project::{
  PROJECT_EXTENSION, Project, ProjectError, model_step_bytes, read_project, read_project_bytes, write_project,
  write_project_bytes,
};

fn rebuild(engine: &Engine, document: &Document) -> Arc<Model> {
  daidalos_kernel::ensure_test_worker().unwrap();
  engine.rebuild_blocking(Arc::new(document.clone()), &AtomicBool::new(false), &mut |_| {})
}

fn volume(model: &Model, body: BodyId) -> f64 {
  Kernel::lock()
    .volume(model.body(body).expect("the body was built"))
    .unwrap()
}

#[test]
fn the_extension_is_daidalos() {
  assert_eq!(PROJECT_EXTENSION, "daidalos");
}

#[test]
fn every_part_survives_a_round_trip_through_a_file() {
  let dir = TempDir::new();
  let path = dir.file("small.daidalos");
  let project = small_project();
  write_project(&path, &project).unwrap();
  assert_eq!(read_project(&path).unwrap(), project);
  assert_eq!(dir.names(), ["small.daidalos"], "no temporary file is left");
}

#[test]
fn a_project_without_optional_parts_round_trips() {
  let project = Project::new(Document::new());
  let loaded = read_project_bytes(&write_project_bytes(&project).unwrap()).unwrap();
  assert_eq!(loaded, project);
}

#[test]
fn the_same_project_gives_the_same_bytes() {
  assert_eq!(small_bytes(), small_bytes());
}

#[test]
fn entries_are_sorted_and_have_fixed_attributes() {
  let mut project = small_project();
  project.assets.insert("a.step", b"ISO-10303-21;".to_vec());
  project.document.add_imported_step(None, "a.step".into()).unwrap();
  let bytes = write_project_bytes(&project).unwrap();
  let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
  let mut names = Vec::new();
  for index in 0..archive.len() {
    let file = archive.by_index_raw(index).unwrap();
    assert_eq!(file.unix_mode().map(|mode| mode & 0o777), Some(0o644));
    assert_eq!(file.last_modified().map(|time| time.year()), Some(1980));
    names.push(file.name().unwrap().into_owned());
  }
  let expected = [
    "project.json",
    "model.step",
    "thumbnail.png",
    "imports/a.step",
    "imports/part.step",
    "imports/part.stl",
  ];
  assert_eq!(names, expected);
}

#[test]
fn the_file_is_a_zip_with_the_document_first() {
  let bytes = small_bytes();
  assert_eq!(&bytes[..4], b"PK\x03\x04");
  assert_eq!(&bytes[30..42], b"project.json");
}

#[test]
fn a_saved_plate_rebuilds_to_the_same_volume_and_carries_its_step() {
  let (document, body) = plate();
  let engine = Engine::new();
  let model = rebuild(&engine, &document);
  let mut project = Project::new(document.clone());
  project.model_step = model_step_bytes(&document, &model).unwrap();
  assert!(project.model_step.is_some());

  let dir = TempDir::new();
  let path = dir.file("plate.daidalos");
  write_project(&path, &project).unwrap();
  let loaded = read_project(&path).unwrap();
  assert_eq!(loaded.document, document);

  let fresh = rebuild(&engine, &loaded.document);
  assert_eq!(volume(&fresh, body), volume(&model, body));
  assert!((volume(&fresh, body) - 8000.0).abs() < 1e-6);

  let kernel = Kernel::lock();
  let solids = kernel
    .read_step_bytes_unsandboxed(loaded.model_step.as_ref().unwrap())
    .unwrap();
  assert_eq!(solids.len(), 1);
  assert!((kernel.volume(&solids[0]).unwrap() - 8000.0).abs() < 1e-3);
}

#[test]
fn a_model_without_bodies_has_no_step() {
  let document = Document::new();
  let model = rebuild(&Engine::new(), &document);
  assert!(model_step_bytes(&document, &model).unwrap().is_none());
}

#[test]
fn an_imported_step_rebuilds_from_the_embedded_file_of_the_project() {
  let (plate_document, plate_body) = plate();
  let plate_model = rebuild(&Engine::new(), &plate_document);
  let step = model_step_bytes(&plate_document, &plate_model).unwrap().unwrap();

  let mut document = Document::new();
  let (_, body) = document.add_imported_step(None, "plate.step".into()).unwrap();
  let mut project = Project::new(document);
  project.assets.insert("plate.step", step);
  let loaded = read_project_bytes(&write_project_bytes(&project).unwrap()).unwrap();

  let engine = Engine::with_assets(Arc::new(loaded.assets.clone()));
  let model = rebuild(&engine, &loaded.document);
  assert!((volume(&model, body) - volume(&plate_model, plate_body)).abs() < 1e-3);
}

#[test]
fn the_asset_source_reads_by_name() {
  let loaded = read_project_bytes(&small_bytes()).unwrap();
  assert_eq!(loaded.assets.read("part.stl").unwrap(), vec![7; 300]);
  let message = loaded.assets.read("other.stl").unwrap_err();
  assert!(message.contains("other.stl"), "{message}");
  // `part.stl` holds 300 bytes of 7: not an STL file, so the mesh reader of the assets says so.
  let message = loaded.assets.read_mesh("part.stl").unwrap_err();
  assert!(message.contains("STL"), "{message}");
  assert!(loaded.assets.read_mesh("other.stl").unwrap_err().contains("other.stl"));
}

#[test]
fn a_missing_asset_is_refused_when_writing() {
  let mut project = small_project();
  project.assets.remove("part.stl");
  assert!(matches!(
    write_project_bytes(&project),
    Err(ProjectError::MissingAsset(name)) if name == "part.stl"
  ));
}

#[test]
fn unusable_parts_are_refused_when_writing() {
  let mut project = small_project();
  project.thumbnail = Some(b"not a png".to_vec());
  assert!(matches!(write_project_bytes(&project), Err(ProjectError::Invalid(_))));

  let mut project = small_project();
  project.assets.insert("../escape", vec![1]);
  assert!(matches!(write_project_bytes(&project), Err(ProjectError::Invalid(_))));

  let mut project = small_project();
  project.app_version = Some("has blank".into());
  assert!(matches!(write_project_bytes(&project), Err(ProjectError::Invalid(_))));
}

#[test]
fn a_damaged_thumbnail_is_dropped_but_the_project_opens() {
  let json = super::support::document_json();
  let bytes = zip_with(&[
    ("project.json", json.as_bytes()),
    ("thumbnail.png", b"garbage"),
    ("imports/part.step", b"x"),
    ("imports/part.stl", b"x"),
  ]);
  let loaded = read_project_bytes(&bytes).unwrap();
  assert!(loaded.thumbnail.is_none());
  assert_eq!(loaded.assets.len(), 2);
  assert!(png().starts_with(b"\x89PNG"));
}

#[test]
fn thumbnails_with_a_bad_header_or_size_are_refused_on_write_and_dropped_on_read() {
  for (width, height) in [(0, 10), (10, 0), (4097, 10), (10, 4097), (u32::MAX, u32::MAX)] {
    let mut project = small_project();
    project.thumbnail = Some(png_of(width, height));
    assert!(
      matches!(write_project_bytes(&project), Err(ProjectError::Invalid(_))),
      "{width}x{height}"
    );
    let json = super::support::document_json();
    let bad = png_of(width, height);
    let bytes = zip_with(&[
      ("project.json", json.as_bytes()),
      ("thumbnail.png", &bad),
      ("imports/part.step", b"x"),
      ("imports/part.stl", b"x"),
    ]);
    assert!(
      read_project_bytes(&bytes).unwrap().thumbnail.is_none(),
      "{width}x{height}"
    );
  }
  let mut project = small_project();
  project.thumbnail = Some(png_of(4096, 4096));
  assert!(write_project_bytes(&project).is_ok());
  let mut cut = png_of(10, 10);
  cut.truncate(20);
  project.thumbnail = Some(cut);
  assert!(write_project_bytes(&project).is_err());
}
