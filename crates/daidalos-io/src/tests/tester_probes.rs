//! Tester probes (T-42, T-43, T-52 review): hostile files, special files, odd values.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use super::support::{TempDir, plate, zip_with};
use crate::export::ExportFormat;
use crate::import::{ImportOptions, analyze_import, analyze_import_file};
use crate::project::{Project, read_project, read_project_bytes, write_project, write_project_bytes};
use crate::threemf::{ThreeMfOptions, read_3mf};

const CORE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
const RELS: &str = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
const TYPES: &str =
  "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>";
const CUBE: &str = "<mesh><vertices>\
<vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"1\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/>\
<vertex x=\"0\" y=\"0\" z=\"1\"/><vertex x=\"1\" y=\"0\" z=\"1\"/><vertex x=\"1\" y=\"1\" z=\"1\"/><vertex x=\"0\" y=\"1\" z=\"1\"/>\
</vertices><triangles>\
<triangle v1=\"0\" v2=\"2\" v3=\"1\"/><triangle v1=\"0\" v2=\"3\" v3=\"2\"/><triangle v1=\"4\" v2=\"5\" v3=\"6\"/><triangle v1=\"4\" v2=\"6\" v3=\"7\"/>\
<triangle v1=\"0\" v2=\"1\" v3=\"5\"/><triangle v1=\"0\" v2=\"5\" v3=\"4\"/><triangle v1=\"3\" v2=\"7\" v3=\"6\"/><triangle v1=\"3\" v2=\"6\" v3=\"2\"/>\
<triangle v1=\"0\" v2=\"4\" v3=\"7\"/><triangle v1=\"0\" v2=\"7\" v3=\"3\"/><triangle v1=\"1\" v2=\"2\" v3=\"6\"/><triangle v1=\"1\" v2=\"6\" v3=\"5\"/>\
</triangles></mesh>";

fn threemf(attributes: &str, build: &str) -> Vec<u8> {
  let model = format!(
    "<?xml version=\"1.0\"?><model {attributes} xmlns=\"{CORE}\"><resources><object id=\"1\" type=\"model\">{CUBE}</object></resources><build>{build}</build></model>"
  );
  zip_with(&[
    ("[Content_Types].xml", TYPES.as_bytes()),
    ("_rels/.rels", RELS.as_bytes()),
    ("3D/3dmodel.model", model.as_bytes()),
  ])
}

fn fifo(path: &Path) {
  let name = CString::new(path.as_os_str().as_bytes()).unwrap();
  assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
}

/// Runs `work` on a thread; true when it ended within `limit`. A writer is attached to the fifo afterwards so the
/// thread can end and the test does not leak it.
fn ends_within(path: &Path, limit: Duration, work: impl FnOnce() + Send + 'static) -> bool {
  let (sender, receiver) = mpsc::channel();
  std::thread::spawn(move || {
    work();
    let _ = sender.send(());
  });
  let ended = receiver.recv_timeout(limit).is_ok();
  if !ended {
    drop(std::fs::OpenOptions::new().write(true).open(path));
    let _ = receiver.recv_timeout(Duration::from_secs(5));
  }
  ended
}

// ----- special files -----

/// F-1: a named pipe is refused as a project without waiting for a writer.
#[test]
fn a_fifo_is_not_waited_for_as_a_project() {
  let dir = TempDir::new();
  let path = dir.file("pipe.daidalos");
  fifo(&path);
  let target = path.clone();
  assert!(ends_within(&path, Duration::from_secs(2), move || {
    let _ = read_project(&target);
  }));
}

/// F-1: the same for the import file.
#[test]
fn a_fifo_is_not_waited_for_as_an_import() {
  let dir = TempDir::new();
  let path = dir.file("pipe.stl");
  fifo(&path);
  let target = path.clone();
  assert!(ends_within(&path, Duration::from_secs(2), move || {
    let _ = analyze_import_file(&target, &ImportOptions::default());
  }));
}

#[test]
fn a_dev_zero_or_folder_is_no_project_and_no_import() {
  assert!(read_project(Path::new("/dev/zero")).is_err());
  assert!(analyze_import_file(Path::new("/dev/zero"), &ImportOptions::default()).is_err());
  assert!(read_project(Path::new("/")).is_err());
  assert!(analyze_import_file(Path::new("/"), &ImportOptions::default()).is_err());
}

#[test]
fn a_project_cannot_be_written_over_a_folder_and_keeps_the_folder() {
  let dir = TempDir::new();
  let target = dir.file("folder.daidalos");
  std::fs::create_dir(&target).unwrap();
  let (document, _) = plate();
  assert!(write_project(&target, &Project::new(document)).is_err());
  assert!(target.is_dir());
  assert_eq!(dir.names(), ["folder.daidalos"], "no temporary file is left");
}

#[test]
fn a_link_to_dev_full_is_replaced_not_followed() {
  // /dev/full accepts the open and fails every write; place the temp file there is impossible, so write through a
  // symlinked target name instead: the link is replaced, never followed.
  let dir = TempDir::new();
  let link = dir.file("link.daidalos");
  std::os::unix::fs::symlink("/dev/full", &link).unwrap();
  let (document, _) = plate();
  write_project(&link, &Project::new(document)).unwrap();
  assert!(!link.is_symlink(), "the link itself is replaced");
  assert!(read_project(&link).is_ok());
  assert!(Path::new("/dev/full").exists());
}

#[test]
fn saving_over_a_symlink_to_another_file_leaves_that_file_alone() {
  let dir = TempDir::new();
  let victim = dir.file("victim.txt");
  std::fs::write(&victim, b"precious").unwrap();
  let link = dir.file("p.daidalos");
  std::os::unix::fs::symlink(&victim, &link).unwrap();
  let (document, _) = plate();
  write_project(&link, &Project::new(document)).unwrap();
  assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
}

// ----- project values -----

fn plate_with_depth(text: &str) -> Option<crate::project::Project> {
  let (mut document, _) = plate();
  let parameter = daidalos_model::parameters::Parameter {
    name: "depth".into(),
    expression: text.into(),
    unit: daidalos_model::expr::Unit::Mm,
    comment: String::new(),
  };
  document.set_parameter(parameter).ok()?;
  Some(Project::new(document))
}

#[test]
fn odd_parameter_values_save_and_read_back_identically() {
  for text in [
    "1e300 mm",
    "1e-300 mm",
    "0 mm",
    "-5 mm",
    "0/0",
    "1e999",
    "9".repeat(5000).as_str(),
  ] {
    let Some(project) = plate_with_depth(text) else {
      continue; // refused when typed
    };
    let Ok(bytes) = write_project_bytes(&project) else {
      continue; // refused at save: fine, nothing is written
    };
    let read =
      read_project_bytes(&bytes).unwrap_or_else(|error| panic!("saved but unreadable for {text:.20}: {error}"));
    assert_eq!(read.document, project.document, "{text:.20}");
  }
}

#[test]
fn odd_parameter_values_rebuild_without_crashing() {
  use daidalos_kernel::ensure_test_worker;
  use daidalos_model::rebuild::Engine;
  use std::sync::Arc;
  use std::sync::atomic::AtomicBool;
  ensure_test_worker().unwrap();
  for text in ["1e300 mm", "1e-300 mm", "0 mm", "-5 mm", "0/0", "1e154 mm", "1e9 mm"] {
    let Some(project) = plate_with_depth(text) else {
      continue;
    };
    let engine = Engine::new();
    let model = engine.rebuild_blocking(Arc::new(project.document.clone()), &AtomicBool::new(false), &mut |_| {});
    let _ = model; // reaching here means the kernel survived
  }
}

// ----- 3MF and STL values -----

fn analyze_3mf(attributes: &str, build: &str) -> Result<crate::import::ImportPreview, crate::import::ImportError> {
  analyze_import(&threemf(attributes, build), Some("x.3mf"), &ImportOptions::default())
}

#[test]
fn transforms_and_units_that_overflow_are_refused_or_finite() {
  let big = "1e30";
  for (attributes, build) in [
    (
      "unit=\"meter\"",
      format!("<item objectid=\"1\" transform=\"{big} 0 0 0 {big} 0 0 0 {big} 0 0 0\"/>"),
    ),
    (
      "unit=\"meter\"",
      "<item objectid=\"1\" transform=\"1e38 0 0 0 1e38 0 0 0 1e38 1e38 1e38 1e38\"/>".to_string(),
    ),
    (
      "unit=\"meter\"",
      "<item objectid=\"1\" transform=\"0 0 0 0 0 0 0 0 0 0 0 0\"/>".to_string(),
    ),
    (
      "unit=\"meter\"",
      "<item objectid=\"1\" transform=\"nan 0 0 0 1 0 0 0 1 0 0 0\"/>".to_string(),
    ),
    (
      "unit=\"meter\"",
      "<item objectid=\"1\" transform=\"inf 0 0 0 1 0 0 0 1 0 0 0\"/>".to_string(),
    ),
    (
      "unit=\"micron\"",
      "<item objectid=\"1\" transform=\"-1 0 0 0 -1 0 0 0 -1 0 0 0\"/>".to_string(),
    ),
    ("unit=\"parsec\"", String::new()),
    ("unit=\"MILLIMETER\"", String::new()),
    ("unit=\"\"", String::new()),
  ] {
    match analyze_3mf(attributes, &build) {
      Err(_) => {}
      Ok(preview) => {
        let detected = preview.detected();
        assert!(
          detected.size_mm.iter().all(|v| v.is_finite()),
          "{attributes} {build}: {detected:?}"
        );
        for item in preview.items() {
          assert!(
            item
              .bounds_mm
              .min
              .iter()
              .chain(&item.bounds_mm.max)
              .all(|v| v.is_finite()),
            "{build}"
          );
          assert!(item.volume_mm3.is_none_or(f64::is_finite), "{attributes} {build}");
        }
      }
    }
  }
}

#[test]
fn a_unit_chosen_in_the_dialog_cannot_overflow_a_stl() {
  // 1e30 mm cube read as feet: 3e30 mm, then volume 2.8e91 (finite), size finite.
  let mut text = String::from("solid x\n");
  let vertex = |x: f32, y: f32, z: f32| format!("vertex {x} {y} {z}\n");
  text += "facet normal 0 0 1\nouter loop\n";
  text += &vertex(0.0, 0.0, 0.0);
  text += &vertex(1e30, 0.0, 0.0);
  text += &vertex(0.0, 1e30, 0.0);
  text += "endloop\nendfacet\n";
  text += "endsolid x\n";
  for unit in [
    daidalos_model::expr::Unit::Mm,
    daidalos_model::expr::Unit::M,
    daidalos_model::expr::Unit::In,
  ] {
    let options = ImportOptions {
      unit,
      ..ImportOptions::default()
    };
    if let Ok(preview) = analyze_import(text.as_bytes(), Some("a.stl"), &options) {
      assert!(preview.detected().size_mm.iter().all(|v| v.is_finite()), "{unit:?}");
    }
  }
}

#[test]
fn many_tiny_3mf_objects_and_long_names_are_handled() {
  let model_objects: String = (1..=300)
    .map(|id| {
      format!(
        "<object id=\"{id}\" name=\"{}\" type=\"model\">{CUBE}</object>",
        "é".repeat(300)
      )
    })
    .collect();
  let build: String = (1..=300).map(|id| format!("<item objectid=\"{id}\"/>")).collect();
  let model = format!(
    "<?xml version=\"1.0\"?><model xmlns=\"{CORE}\"><resources>{model_objects}</resources><build>{build}</build></model>"
  );
  let bytes = zip_with(&[
    ("[Content_Types].xml", TYPES.as_bytes()),
    ("_rels/.rels", RELS.as_bytes()),
    ("3D/3dmodel.model", model.as_bytes()),
  ]);
  let result = read_3mf(&bytes, &ThreeMfOptions::default());
  assert!(result.is_err() || result.unwrap().parts.len() <= 300);
  let imported = analyze_import(&bytes, Some("many.3mf"), &ImportOptions::default());
  assert!(imported.is_err() || imported.unwrap().items().len() <= 256);
}

// ----- export -----

#[test]
fn export_targets_that_cannot_be_written_fail_cleanly() {
  use crate::export::{ExportHooks, ExportOptions, prepare_export};
  use daidalos_kernel::ensure_test_worker;
  use daidalos_model::mesh::ExportGroup;
  use daidalos_model::rebuild::Engine;
  use std::sync::Arc;
  use std::sync::atomic::AtomicBool;
  ensure_test_worker().unwrap();
  let (document, body) = plate();
  let model = Engine::new().rebuild_blocking(Arc::new(document), &AtomicBool::new(false), &mut |_| {});
  let dir = TempDir::new();
  for format in [ExportFormat::StlBinary, ExportFormat::ThreeMf, ExportFormat::Step] {
    let prepared = prepare_export(
      &model,
      &ExportGroup::new(vec![body]),
      &ExportOptions::new(format),
      &mut ExportHooks::none(),
    )
    .unwrap();
    // a folder as target
    let folder = dir.file(format!("folder.{}", format.extension()));
    std::fs::create_dir(&folder).unwrap();
    assert!(prepared.write_file(&folder, &mut ExportHooks::none()).is_err());
    // a vanished folder
    let missing = dir.file("gone/x.out");
    assert!(prepared.write_file(&missing, &mut ExportHooks::none()).is_err());
    // very long and unicode names
    let long = dir.file(format!("{}.{}", "ü".repeat(120), format.extension()));
    let _ = prepared.write_file(&long, &mut ExportHooks::none());
    let too_long = dir.file(format!("{}.{}", "a".repeat(300), format.extension()));
    assert!(prepared.write_file(&too_long, &mut ExportHooks::none()).is_err());
  }
  let leftovers: Vec<_> = dir.names().into_iter().filter(|n| n.ends_with(".tmp")).collect();
  assert!(leftovers.is_empty(), "{leftovers:?}");
}

// ----- recovery scan cost (runs on the UI thread at start) -----

#[test]
fn scanning_a_full_recovery_folder_stays_fast() {
  use crate::recovery::find_recoverable;
  use std::os::unix::fs::PermissionsExt;
  let dir = TempDir::new();
  let valid = write_project_bytes(&Project::new(plate().0)).unwrap();
  for n in 0..5000_u32 {
    let session = format!("{n:016x}");
    let name = format!("{session}-000001-part.daidalos");
    let path = dir.file(&name);
    std::fs::write(&path, &valid[..64]).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let note = dir.file(format!("{name}.json"));
    std::fs::write(
      &note,
      format!("{{\"original_path\":\"/x/{}\",\"saved_at\":{n}}}", "y".repeat(2000)),
    )
    .unwrap();
    std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
  }
  let started = std::time::Instant::now();
  let found = find_recoverable(dir.path()).unwrap();
  let took = started.elapsed();
  assert!(found.len() <= 5000, "the listing is bounded by what is in the folder");
  assert!(took < Duration::from_secs(1), "{took:?}");
}
