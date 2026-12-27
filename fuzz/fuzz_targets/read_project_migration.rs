#![no_main]

//! The JSON layer of a project file: the input is the content of `project.json` inside a well-formed zip, read with a
//! migration from the fake version 0, so parsing, migration and validation of the document are exercised.

use std::io::{Cursor, Write};

use daidalos_io::{Migrations, ProjectReader};
use libfuzzer_sys::fuzz_target;
use serde_json::Value;
use zip::write::SimpleFileOptions;

/// Version 0 called the parameters `params`.
fn rename_params(mut value: Value) -> Result<Value, String> {
  let fields = value["document"].as_object_mut().ok_or("no document")?;
  let params = fields.remove("params").ok_or("no params")?;
  fields.insert("parameters".into(), params);
  Ok(value)
}

fn archive(json: &[u8]) -> Option<Vec<u8>> {
  let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
  let options = SimpleFileOptions::default();
  zip.start_file("project.json", options).ok()?;
  zip.write_all(json).ok()?;
  Some(zip.finish().ok()?.into_inner())
}

fuzz_target!(|data: &[u8]| {
  let reader = ProjectReader {
    migrations: Migrations::new().with(0, rename_params),
    ..ProjectReader::default()
  };
  if let Some(bytes) = archive(data) {
    drop(reader.read_bytes(&bytes));
  }
});
