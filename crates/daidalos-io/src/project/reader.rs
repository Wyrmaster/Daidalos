//! Reading a project file.

use std::fs::{File, OpenOptions};
use std::io::{Cursor, Read, Seek};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use daidalos_model::document::{Document, DocumentError, FORMAT_VERSION, from_json_with, peek_version};
use zip::ZipArchive;

use super::assets::Assets;
use super::error::ProjectError;
use super::layout::{COMMENT_PREFIX, Entry, MAX_VERSION_CHARS, is_thumbnail};
use super::limits::Limits;
use super::migrate::Migrations;
use super::survey::{Found, Survey, precheck, survey};
use super::{Project, layout};

/// A reader with its limits and migrations. [`read_project`] uses the defaults.
#[derive(Debug, Clone, Default)]
pub struct ProjectReader {
  /// What is accepted.
  pub limits: Limits,
  /// How older files are brought to the current version.
  pub migrations: Migrations,
}

/// Opens `path` for reading and returns the file with its length. A file that is not a regular file (a named pipe, a
/// device, a folder) is refused with an error; the file is opened without waiting for a writer (`O_NONBLOCK`), so a
/// pipe cannot hang the caller.
pub(crate) fn open_regular(path: &Path) -> std::io::Result<(File, u64)> {
  let file = OpenOptions::new()
    .read(true)
    .custom_flags(libc::O_NONBLOCK)
    .open(path)?;
  let metadata = file.metadata()?;
  if !metadata.is_file() {
    return Err(std::io::Error::new(
      std::io::ErrorKind::InvalidInput,
      "it is not a regular file",
    ));
  }
  Ok((file, metadata.len()))
}

/// Reads a project file with the default limits and migrations.
pub fn read_project(path: &Path) -> Result<Project, ProjectError> {
  ProjectReader::default().read_path(path)
}

/// Reads a project from memory with the default limits and migrations.
pub fn read_project_bytes(bytes: &[u8]) -> Result<Project, ProjectError> {
  ProjectReader::default().read_bytes(bytes)
}

impl ProjectReader {
  /// Reads the file at `path`. Never panics on a bad file; every problem is a [`ProjectError`].
  pub fn read_path(&self, path: &Path) -> Result<Project, ProjectError> {
    let (mut file, length) =
      open_regular(path).map_err(|error| ProjectError::io(format!("cannot open {}", path.display()), error))?;
    self.read(&mut file, length)
  }

  /// Reads a project held in memory.
  pub fn read_bytes(&self, bytes: &[u8]) -> Result<Project, ProjectError> {
    self.read(&mut Cursor::new(bytes), bytes.len() as u64)
  }

  /// Reads a project from a seekable source of known length.
  pub fn read<R: Read + Seek>(&self, reader: &mut R, length: u64) -> Result<Project, ProjectError> {
    if length == 0 {
      return Err(ProjectError::NotAProject("the file is empty".into()));
    }
    if length > self.limits.max_file_bytes {
      return Err(ProjectError::Limit(format!(
        "the file is {length} bytes (at most {})",
        self.limits.max_file_bytes
      )));
    }
    let declared = precheck(reader, length, &self.limits)?;
    let mut archive = ZipArchive::new(reader)
      .map_err(|error| ProjectError::NotAProject(format!("it is not a readable zip archive ({error})")))?;
    match survey(&mut archive, declared, &self.limits) {
      Ok(found) => self.assemble(&mut archive, found),
      Err(error) => Err(self.newer_version(&mut archive).unwrap_or(error)),
    }
  }

  /// A file of a newer version may break rules this version made (names, limits); say that it is newer, if the
  /// document is plainly readable.
  fn newer_version<R: Read + Seek>(&self, archive: &mut ZipArchive<R>) -> Option<ProjectError> {
    let index = archive.index_for_name(layout::DOCUMENT_ENTRY)?;
    let size = archive.by_index_raw(index).ok()?.size();
    let plain = size <= self.limits.max_json_bytes.min(self.limits.ratio_free_bytes);
    let item = Found {
      index,
      entry: Entry::Document,
      size,
    };
    let text = String::from_utf8(read_entry(archive, &item).ok().filter(|_| plain)?).ok()?;
    let found = peek_version(&text).ok()?;
    (found > u64::from(FORMAT_VERSION)).then_some({
      ProjectError::Document(DocumentError::TooNew {
        found,
        supported: FORMAT_VERSION,
      })
    })
  }

  fn assemble<R: Read + Seek>(&self, archive: &mut ZipArchive<R>, found: Survey) -> Result<Project, ProjectError> {
    let document_entry = found
      .found
      .iter()
      .find(|item| item.entry == Entry::Document)
      .ok_or_else(|| ProjectError::NotAProject(format!("'{}' is missing", layout::DOCUMENT_ENTRY)))?;
    let document = self.read_document(archive, document_entry)?;
    if let Some(name) = found.unknown {
      return Err(ProjectError::UnknownEntry(format!(
        "'{}'",
        name.chars().take(60).collect::<String>()
      )));
    }
    let mut project = Project::new(document);
    project.app_version = app_version(archive.comment());
    let mut assets = Assets::new();
    for item in &found.found {
      take_entry(archive, item, &mut project, &mut assets)?;
    }
    project.assets = assets;
    Ok(project)
  }

  fn read_document<R: Read + Seek>(&self, archive: &mut ZipArchive<R>, item: &Found) -> Result<Document, ProjectError> {
    let bytes = read_entry(archive, item)?;
    let text = String::from_utf8(bytes).map_err(|_| ProjectError::Corrupt("the document is not UTF-8 text".into()))?;
    let target = u64::from(FORMAT_VERSION);
    from_json_with(&text, &|found, value| self.migrations.apply(found, target, value)).map_err(ProjectError::from)
  }
}

fn take_entry<R: Read + Seek>(
  archive: &mut ZipArchive<R>,
  item: &Found,
  project: &mut Project,
  assets: &mut Assets,
) -> Result<(), ProjectError> {
  match &item.entry {
    Entry::Document => {}
    Entry::ModelStep => project.model_step = Some(read_entry(archive, item)?),
    Entry::Thumbnail => {
      // A damaged thumbnail never costs the user the project.
      let bytes = read_entry(archive, item)?;
      project.thumbnail = is_thumbnail(&bytes).then_some(bytes);
    }
    Entry::Import(name) => assets.insert(name.clone(), read_entry(archive, item)?),
  }
  Ok(())
}

/// Reads one entry; the content must have exactly the declared size (a lying directory is damage).
fn read_entry<R: Read + Seek>(archive: &mut ZipArchive<R>, item: &Found) -> Result<Vec<u8>, ProjectError> {
  read_entry_at(archive, item.index, item.size)
}

/// Reads the entry `index` whose declared size is `size`; the content must have exactly that size.
pub(crate) fn read_entry_at<R: Read + Seek>(
  archive: &mut ZipArchive<R>,
  index: usize,
  size: u64,
) -> Result<Vec<u8>, ProjectError> {
  let file = archive.by_index(index).map_err(ProjectError::corrupt)?;
  let name = file
    .name()
    .map_or_else(|_| "an entry".to_string(), |name| name.into_owned());
  // One allocation of the declared size (already limited), no doubling; a refusal by the allocator is a limit.
  let mut bytes = Vec::new();
  bytes
    .try_reserve_exact(size as usize + 1)
    .map_err(|_| ProjectError::Limit(format!("'{name}' ({size} bytes) does not fit in memory")))?;
  file
    .take(size + 1)
    .read_to_end(&mut bytes)
    .map_err(|error| ProjectError::Corrupt(format!("'{name}' cannot be unpacked ({error})")))?;
  if bytes.len() as u64 == size {
    Ok(bytes)
  } else {
    Err(ProjectError::Corrupt(format!(
      "'{name}' does not have its declared size"
    )))
  }
}

fn app_version(comment: &[u8]) -> Option<String> {
  let text = std::str::from_utf8(comment).ok()?;
  let version = text.strip_prefix(COMMENT_PREFIX)?;
  let plain = !version.is_empty()
    && version.chars().count() <= MAX_VERSION_CHARS
    && version.chars().all(|c| c.is_ascii_graphic());
  plain.then(|| version.to_string())
}
