//! Writing a project file: deterministic (sorted entries, fixed timestamps and permissions) and atomic.

use std::collections::BTreeSet;
use std::fs::Permissions;
use std::io::{BufWriter, Cursor, Seek, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use daidalos_model::document::{BodyKind, Document, StepKind, to_json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use super::Project;
use super::atomic::write_atomically;
use super::error::ProjectError;
use super::layout::{
  COMMENT_PREFIX, DOCUMENT_ENTRY, MAX_THUMBNAIL_SIDE, MAX_VERSION_CHARS, MODEL_STEP_ENTRY, THUMBNAIL_ENTRY,
  import_entry, is_thumbnail,
};
use super::limits::Limits;

const COMPRESSION_LEVEL: i64 = 6;
const FILE_MODE: u32 = 0o644;

/// Writes the project to `path` atomically: the old file stays whole until the new one is complete and flushed.
pub fn write_project(path: &Path, project: &Project) -> Result<(), ProjectError> {
  write_project_with_mode(path, project, None)
}

/// [`write_project`] where the new file gets `mode` (instead of 0644 minus the umask) when given; used for the
/// private recovery copies.
pub(crate) fn write_project_with_mode(path: &Path, project: &Project, mode: Option<u32>) -> Result<(), ProjectError> {
  let json = checked_json(project)?;
  write_atomically(path, |file| {
    if let Some(mode) = mode {
      file
        .set_permissions(Permissions::from_mode(mode))
        .map_err(|error| ProjectError::io("cannot set the permissions", error))?;
    }
    let mut buffered = BufWriter::new(file);
    write_archive(&mut buffered, project, &json)?;
    buffered
      .flush()
      .map_err(|error| ProjectError::io("cannot write the project", error))
  })
}

/// The project file as bytes (the same bytes [`write_project`] stores).
pub fn write_project_bytes(project: &Project) -> Result<Vec<u8>, ProjectError> {
  let json = checked_json(project)?;
  write_archive(Cursor::new(Vec::new()), project, &json).map(Cursor::into_inner)
}

/// Every asset the document refers to (imported steps and mesh bodies).
fn referenced_assets(document: &Document) -> BTreeSet<&str> {
  let steps = document.timeline().iter().filter_map(|step| match &step.kind {
    StepKind::Imported(imported) => Some(imported.asset.as_str()),
    _ => None,
  });
  let meshes = document.bodies().iter().filter_map(|body| match &body.kind {
    BodyKind::Mesh { mesh } => Some(mesh.asset.as_str()),
    _ => None,
  });
  steps.chain(meshes).collect()
}

fn checked_json(project: &Project) -> Result<String, ProjectError> {
  let limits = Limits::default();
  let json = to_json(&project.document)?;
  check_len("the document", json.len() as u64, limits.max_json_bytes)?;
  check_parts(project, &limits)?;
  check_assets(project, &limits)?;
  Ok(json)
}

fn check_len(what: &str, length: u64, limit: u64) -> Result<(), ProjectError> {
  if length > limit {
    Err(ProjectError::Invalid(format!(
      "{what} is {length} bytes (at most {limit})"
    )))
  } else {
    Ok(())
  }
}

fn check_parts(project: &Project, limits: &Limits) -> Result<(), ProjectError> {
  if let Some(thumbnail) = &project.thumbnail {
    if !is_thumbnail(thumbnail) {
      return Err(ProjectError::Invalid(format!(
        "the thumbnail is not a PNG image of 1 to {MAX_THUMBNAIL_SIDE} pixels per side"
      )));
    }
    check_len("the thumbnail", thumbnail.len() as u64, limits.max_thumbnail_bytes)?;
  }
  if let Some(step) = &project.model_step {
    check_len("the STEP of the model", step.len() as u64, limits.max_entry_bytes)?;
  }
  if let Some(version) = &project.app_version {
    let plain = !version.is_empty()
      && version.chars().count() <= MAX_VERSION_CHARS
      && version.chars().all(|c| c.is_ascii_graphic());
    if !plain {
      return Err(ProjectError::Invalid(
        "the program version is not short plain text".into(),
      ));
    }
  }
  Ok(())
}

fn check_assets(project: &Project, limits: &Limits) -> Result<(), ProjectError> {
  for (name, bytes) in project.assets.iter() {
    daidalos_model::document::check_asset_name(name)
      .map_err(|error| ProjectError::Invalid(format!("embedded file name: {error}")))?;
    check_len(
      &format!("the embedded file '{name}'"),
      bytes.len() as u64,
      limits.max_entry_bytes,
    )?;
  }
  if let Some(missing) = referenced_assets(&project.document)
    .into_iter()
    .find(|name| project.assets.get(name).is_none())
  {
    return Err(ProjectError::MissingAsset(missing.to_string()));
  }
  let total = project.assets.total_bytes()
    + project.model_step.as_ref().map_or(0, |step| step.len() as u64)
    + project.thumbnail.as_ref().map_or(0, |png| png.len() as u64);
  check_len("the project", total, limits.max_total_bytes)?;
  check_len(
    "the number of embedded files",
    project.assets.len() as u64,
    limits.max_entries as u64 - 3,
  )
}

fn options(method: CompressionMethod) -> SimpleFileOptions {
  let options = SimpleFileOptions::default()
    .compression_method(method)
    .last_modified_time(DateTime::default())
    .unix_permissions(FILE_MODE);
  match method {
    CompressionMethod::Deflated => options.compression_level(Some(COMPRESSION_LEVEL)),
    _ => options,
  }
}

fn add<W: Write + Seek>(
  zip: &mut ZipWriter<W>,
  name: &str,
  bytes: &[u8],
  method: CompressionMethod,
) -> Result<(), ProjectError> {
  zip
    .start_file(name, options(method))
    .map_err(|error| ProjectError::Invalid(format!("cannot add '{name}': {error}")))?;
  zip
    .write_all(bytes)
    .map_err(|error| ProjectError::io(format!("cannot write '{name}'"), error))
}

fn add_optional<W: Write + Seek>(
  zip: &mut ZipWriter<W>,
  name: &str,
  bytes: Option<&[u8]>,
  method: CompressionMethod,
) -> Result<(), ProjectError> {
  bytes.map_or(Ok(()), |bytes| add(zip, name, bytes, method))
}

fn write_archive<W: Write + Seek>(writer: W, project: &Project, json: &str) -> Result<W, ProjectError> {
  let mut zip = ZipWriter::new(writer);
  let comment = match &project.app_version {
    Some(version) => format!("{COMMENT_PREFIX}{version}"),
    None => COMMENT_PREFIX.trim_end().to_string(),
  };
  zip
    .set_comment(comment)
    .map_err(|error| ProjectError::Invalid(format!("cannot set the comment: {error}")))?;
  add(&mut zip, DOCUMENT_ENTRY, json.as_bytes(), CompressionMethod::Deflated)?;
  add_optional(
    &mut zip,
    MODEL_STEP_ENTRY,
    project.model_step.as_deref(),
    CompressionMethod::Deflated,
  )?;
  add_optional(
    &mut zip,
    THUMBNAIL_ENTRY,
    project.thumbnail.as_deref(),
    CompressionMethod::Stored,
  )?;
  for (name, bytes) in project.assets.iter() {
    add(&mut zip, &import_entry(name), bytes, CompressionMethod::Deflated)?;
  }
  zip
    .finish()
    .map_err(|error| ProjectError::Invalid(format!("cannot finish the archive: {error}")))
}
