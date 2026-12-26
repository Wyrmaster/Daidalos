//! The entries of a project file and the rules for their names.

use daidalos_model::document::check_asset_name;

use super::error::ProjectError;

/// The document: the model's JSON with its format version.
pub const DOCUMENT_ENTRY: &str = "project.json";
/// The B-rep result as STEP.
pub const MODEL_STEP_ENTRY: &str = "model.step";
/// The thumbnail.
pub const THUMBNAIL_ENTRY: &str = "thumbnail.png";
/// The folder of the embedded originals.
pub const IMPORTS_PREFIX: &str = "imports/";
/// The start of every PNG file.
pub const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The start of the zip comment that names the program version.
pub const COMMENT_PREFIX: &str = "Daidalos ";
/// The longest version text.
pub const MAX_VERSION_CHARS: usize = 64;

/// The largest width or height of a thumbnail in pixels.
pub const MAX_THUMBNAIL_SIDE: u32 = 4096;

const MAX_NAME_BYTES: usize = 200;

/// A known entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
  Document,
  ModelStep,
  Thumbnail,
  Import(String),
}

/// Refuses names that could escape a folder or confuse a message: only plain printable ASCII, `/` as separator, no
/// empty, `.` or `..` parts, no leading or trailing `/`, no backslash, drive letter or control character.
pub fn check_path(name: &str) -> Result<(), ProjectError> {
  let reason = character_problem(name).or_else(|| shape_problem(name));
  reason.map_or(Ok(()), |why| Err(ProjectError::unsafe_entry(name, why)))
}

fn character_problem(name: &str) -> Option<&'static str> {
  if name.is_empty() {
    Some("empty name")
  } else if name.len() > MAX_NAME_BYTES {
    Some("name too long")
  } else if !name.chars().all(|c| c.is_ascii_graphic()) {
    Some("blanks, control or non-ASCII characters")
  } else if name.contains('\\') {
    Some("backslash")
  } else if name.contains(':') {
    Some("drive or stream marker")
  } else {
    None
  }
}

pub(crate) fn shape_problem(name: &str) -> Option<&'static str> {
  if name.starts_with('/') || name.ends_with('/') {
    Some("absolute path or folder entry")
  } else if name
    .split('/')
    .any(|part| part.is_empty() || part == "." || part == "..")
  {
    Some("empty or relative path part")
  } else {
    None
  }
}

/// The kind of a (path-safe) name; `None` for a name this version does not know.
pub fn classify(name: &str) -> Result<Option<Entry>, ProjectError> {
  match name {
    DOCUMENT_ENTRY => Ok(Some(Entry::Document)),
    MODEL_STEP_ENTRY => Ok(Some(Entry::ModelStep)),
    THUMBNAIL_ENTRY => Ok(Some(Entry::Thumbnail)),
    _ => match name.strip_prefix(IMPORTS_PREFIX) {
      Some(asset) => import_of(name, asset).map(Some),
      None => Ok(None),
    },
  }
}

fn import_of(name: &str, asset: &str) -> Result<Entry, ProjectError> {
  check_asset_name(asset).map_err(|_| ProjectError::unsafe_entry(name, "not a valid embedded file name"))?;
  Ok(Entry::Import(asset.to_string()))
}

/// The entry name of an embedded file.
pub fn import_entry(asset: &str) -> String {
  format!("{IMPORTS_PREFIX}{asset}")
}

/// Whether the bytes start like a PNG whose header (IHDR) says 1 to [`MAX_THUMBNAIL_SIDE`] pixels per side. Only the
/// header is looked at; the image is decoded by whoever shows it, so the size check keeps that cheap.
pub fn is_thumbnail(bytes: &[u8]) -> bool {
  let Some(header) = bytes.get(..24) else {
    return false;
  };
  let side = |at: usize| u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
  header.starts_with(PNG_MAGIC)
    && &header[12..16] == b"IHDR"
    && (1..=MAX_THUMBNAIL_SIDE).contains(&side(16))
    && (1..=MAX_THUMBNAIL_SIDE).contains(&side(20))
}
