//! The migration framework, with fake versions (format version 1 is the first real one).

use daidalos_model::document::{DocumentError, FORMAT_VERSION, from_json};
use serde_json::{Value, json};

use super::support::{document_json, small_project, zip_with};
use crate::project::{Migrations, ProjectError, ProjectReader, write_project_bytes};

fn trace(mut value: Value, mark: &str) -> Result<Value, String> {
  let text = value["trace"].as_str().unwrap_or("").to_string();
  value["trace"] = Value::from(format!("{text}{mark}"));
  Ok(value)
}

fn one_to_two(value: Value) -> Result<Value, String> {
  trace(value, "a")
}

fn two_to_three(value: Value) -> Result<Value, String> {
  trace(value, "b")
}

fn failing(_: Value) -> Result<Value, String> {
  Err("the old field is missing".into())
}

/// Version 0 called the parameters `params`.
fn rename_params(mut value: Value) -> Result<Value, String> {
  let fields = value["document"].as_object_mut().ok_or("no document")?;
  let params = fields.remove("params").ok_or("no params")?;
  fields.insert("parameters".into(), params);
  Ok(value)
}

fn version_zero_json() -> String {
  let mut value: Value = serde_json::from_str(&document_json()).unwrap();
  value["format_version"] = json!(0);
  let fields = value["document"].as_object_mut().unwrap();
  let parameters = fields.remove("parameters").unwrap();
  fields.insert("params".into(), parameters);
  value.to_string()
}

fn archive_with(json: &str) -> Vec<u8> {
  zip_with(&[
    ("project.json", json.as_bytes()),
    ("imports/part.step", b"x"),
    ("imports/part.stl", b"x"),
  ])
}

#[test]
fn steps_run_in_order_and_set_the_version() {
  let migrations = Migrations::new().with(1, one_to_two).with(2, two_to_three);
  let out = migrations.apply(1, 3, json!({ "format_version": 1 })).unwrap();
  assert_eq!(out["trace"], "ab");
  assert_eq!(out["format_version"], 3);
  let partly = migrations.apply(2, 3, json!({ "format_version": 2 })).unwrap();
  assert_eq!(partly["trace"], "b");
}

#[test]
fn a_current_file_needs_no_step() {
  let value = json!({ "format_version": 3 });
  assert_eq!(Migrations::new().apply(3, 3, value.clone()).unwrap(), value);
}

#[test]
fn a_gap_in_the_chain_is_too_old() {
  let migrations = Migrations::new().with(1, one_to_two).with(3, two_to_three);
  assert_eq!(
    migrations.apply(1, 4, json!({})).unwrap_err(),
    DocumentError::TooOld { found: 1 }
  );
}

#[test]
fn a_failing_step_is_reported_with_its_versions() {
  let error = Migrations::new().with(1, failing).apply(1, 2, json!({})).unwrap_err();
  let text = error.to_string();
  assert!(text.contains("version 1 to 2") && text.contains("old field"), "{text}");
}

#[test]
fn the_standard_registry_has_no_migrations_yet() {
  assert_eq!(FORMAT_VERSION, 1);
  let error = ProjectReader::default()
    .read_bytes(&archive_with(&version_zero_json()))
    .unwrap_err();
  assert!(
    matches!(error, ProjectError::Document(DocumentError::TooOld { found: 0 })),
    "{error}"
  );
}

#[test]
fn an_older_file_is_migrated_when_it_is_read() {
  let reader = ProjectReader {
    migrations: Migrations::new().with(0, rename_params),
    ..ProjectReader::default()
  };
  let loaded = reader.read_bytes(&archive_with(&version_zero_json())).unwrap();
  assert_eq!(loaded.document, small_project().document);
}

#[test]
fn a_migration_that_breaks_the_document_is_an_error() {
  let reader = ProjectReader {
    migrations: Migrations::new().with(0, failing),
    ..ProjectReader::default()
  };
  let error = reader.read_bytes(&archive_with(&version_zero_json())).unwrap_err();
  assert!(
    matches!(error, ProjectError::Document(DocumentError::Corrupt(_))),
    "{error}"
  );
}

#[test]
fn a_newer_file_is_refused_with_a_clear_message() {
  let json = document_json().replace("\"format_version\": 1", "\"format_version\": 99");
  assert!(from_json(&json).is_err());
  let error = ProjectReader::default().read_bytes(&archive_with(&json)).unwrap_err();
  assert!(
    matches!(error, ProjectError::Document(DocumentError::TooNew { found: 99, .. })),
    "{error}"
  );
  let text = error.to_string();
  assert!(text.contains("99") && text.contains("update"), "{text}");
}

#[test]
fn a_newer_file_with_entries_this_version_does_not_know_is_still_reported_as_newer() {
  let json = document_json().replace("\"format_version\": 1", "\"format_version\": 2");
  let bytes = zip_with(&[("project.json", json.as_bytes()), ("future/extra.bin", b"x")]);
  let error = ProjectReader::default().read_bytes(&bytes).unwrap_err();
  assert!(
    matches!(error, ProjectError::Document(DocumentError::TooNew { found: 2, .. })),
    "{error}"
  );
}

#[test]
fn a_file_written_now_has_the_current_version() {
  let bytes = write_project_bytes(&small_project()).unwrap();
  assert!(ProjectReader::default().read_bytes(&bytes).is_ok());
}

fn panicking(_: Value) -> Result<Value, String> {
  let steps: Vec<Value> = Vec::new();
  Ok(steps[std::hint::black_box(3)].clone())
}

fn too_deep(_: Value) -> Result<Value, String> {
  let mut value = json!(1);
  for _ in 0..1000 {
    value = json!([value]);
  }
  Ok(value)
}

fn too_big(_: Value) -> Result<Value, String> {
  Ok(Value::String("x".repeat(daidalos_model::document::MAX_JSON_BYTES + 1)))
}

#[test]
fn a_step_that_panics_is_an_error() {
  let error = Migrations::new().with(0, panicking).apply(0, 1, json!({})).unwrap_err();
  assert!(
    matches!(&error, DocumentError::Corrupt(text) if text.contains("version 0 to 1")),
    "{error}"
  );
}

#[test]
fn a_step_cannot_return_a_too_deep_or_too_big_document() {
  for step in [too_deep as fn(Value) -> Result<Value, String>, too_big] {
    let error = Migrations::new().with(0, step).apply(0, 1, json!({})).unwrap_err();
    assert!(matches!(error, DocumentError::Corrupt(_)), "{error}");
  }
}

#[test]
fn a_newer_file_that_breaks_this_versions_rules_is_still_reported_as_newer() {
  let json = document_json().replace("\"format_version\": 1", "\"format_version\": 7");
  let bytes = zip_with(&[("project.json", json.as_bytes()), ("imports/bad name.bin", b"x")]);
  let error = ProjectReader::default().read_bytes(&bytes).unwrap_err();
  assert!(
    matches!(error, ProjectError::Document(DocumentError::TooNew { found: 7, .. })),
    "{error}"
  );
  let bytes = zip_with(&[("project.json", json.as_bytes()), ("imports/big.bin", &[0_u8; 100])]);
  let limits = crate::project::Limits {
    max_entry_bytes: 10,
    ..crate::project::Limits::default()
  };
  let reader = ProjectReader {
    limits,
    ..ProjectReader::default()
  };
  assert!(matches!(
    reader.read_bytes(&bytes),
    Err(ProjectError::Document(DocumentError::TooNew { found: 7, .. }))
  ));
}
