//! The zip container of a 3MF file, checked before anything is decompressed.
//!
//! The checks are those of the project file reader (`project::survey`): the end record must end the file, no zip64, the
//! entry count is limited before the zip crate builds its list, and from the central directory alone every entry is
//! checked for encryption, links, compression method, declared size, compression ratio (per entry and in total) and
//! duplicate names. Only the names differ: 3MF producers use folders (`3D/`, `Metadata/`) and sometimes spaces or
//! non-ASCII letters, so names must be safe (no `..`, no absolute path, no backslash or drive, no control characters)
//! but need not be plain ASCII. Nothing is ever extracted to disk; a name only selects an entry in memory. Entries the
//! reader does not need (thumbnails, slicer settings, textures) are counted but never decompressed.

use std::collections::HashSet;
use std::io::Cursor;

use zip::ZipArchive;

use super::error::ThreeMfError;
use super::limits::ThreeMfLimits;
use crate::project::ProjectError;
use crate::project::layout::shape_problem;
use crate::project::reader::read_entry_at;
use crate::project::survey::{Facts, check_kind, check_size, check_total_ratio, facts, precheck};

const MAX_NAME_BYTES: usize = 300;

/// An entry that passed the survey.
#[derive(Debug, Clone, Copy)]
pub(super) struct PartRef {
  index: usize,
  size: u64,
}

struct Part {
  name: String,
  at: PartRef,
}

/// A surveyed 3MF zip.
pub(super) struct Package<'a> {
  archive: ZipArchive<Cursor<&'a [u8]>>,
  parts: Vec<Part>,
}

fn name_problem(name: &str) -> Option<&'static str> {
  let name = name.strip_suffix('/').unwrap_or(name);
  if name.len() > MAX_NAME_BYTES {
    Some("name too long")
  } else if name.chars().any(char::is_control) {
    Some("control characters")
  } else if name.contains('\\') || name.contains(':') {
    Some("backslash, drive or stream marker")
  } else {
    shape_problem(name)
  }
}

/// The running state of the survey.
#[derive(Default)]
struct Tally {
  names: HashSet<String>,
  total: u64,
  packed: u64,
}

impl Tally {
  fn add(&mut self, facts: Facts, index: usize, limits: &ThreeMfLimits) -> Result<Option<Part>, ThreeMfError> {
    if let Some(why) = name_problem(&facts.name) {
      return Err(ProjectError::unsafe_entry(&facts.name, why).into());
    }
    if !self.names.insert(facts.name.to_lowercase()) {
      return Err(ProjectError::unsafe_entry(&facts.name, "the name is used twice").into());
    }
    if facts.name.ends_with('/') {
      return Ok(None);
    }
    check_kind(&facts)?;
    check_size(&facts, None, &limits.zip)?;
    if facts.name.to_ascii_lowercase().ends_with(".model") && facts.size > limits.max_model_bytes {
      return Err(ThreeMfError::Limit(format!(
        "the model part is {} bytes uncompressed (at most {})",
        facts.size, limits.max_model_bytes
      )));
    }
    self.total = self.total.saturating_add(facts.size);
    self.packed = self.packed.saturating_add(facts.packed);
    if self.total > limits.zip.max_total_bytes {
      return Err(ThreeMfError::Limit(format!(
        "the entries add up to more than {} bytes",
        limits.zip.max_total_bytes
      )));
    }
    Ok(Some(Part {
      name: facts.name,
      at: PartRef {
        index,
        size: facts.size,
      },
    }))
  }
}

impl<'a> Package<'a> {
  /// Opens and surveys the zip.
  pub(super) fn open(bytes: &'a [u8], limits: &ThreeMfLimits) -> Result<Self, ThreeMfError> {
    if bytes.is_empty() {
      return Err(ThreeMfError::NotA3mf("the file is empty".into()));
    }
    let length = bytes.len() as u64;
    if length > limits.zip.max_file_bytes {
      return Err(ThreeMfError::Limit(format!(
        "the file is {length} bytes (at most {})",
        limits.zip.max_file_bytes
      )));
    }
    let mut cursor = Cursor::new(bytes);
    let declared = precheck(&mut cursor, length, &limits.zip)?;
    let mut archive = ZipArchive::new(cursor)
      .map_err(|error| ThreeMfError::NotA3mf(format!("it is not a readable zip archive ({error})")))?;
    if archive.len() != declared {
      return Err(ThreeMfError::Corrupt(
        "the directory lists entries twice or is inconsistent".into(),
      ));
    }
    let mut tally = Tally::default();
    let mut parts = Vec::new();
    for index in 0..archive.len() {
      parts.extend(tally.add(facts(&mut archive, index)?, index, limits)?);
    }
    check_total_ratio(tally.total, tally.packed, &limits.zip)?;
    Ok(Self { archive, parts })
  }

  /// The entry of that part name (case-insensitive, a leading `/` is ignored).
  pub(super) fn find(&self, name: &str) -> Option<PartRef> {
    let wanted = name.trim_start_matches('/');
    self
      .parts
      .iter()
      .find(|part| part.name.eq_ignore_ascii_case(wanted))
      .map(|part| part.at)
  }

  /// Unpacks an entry; the content must have exactly the declared size.
  pub(super) fn read(&mut self, part: PartRef, max: u64, what: &str) -> Result<Vec<u8>, ThreeMfError> {
    if part.size > max {
      return Err(ThreeMfError::Limit(format!(
        "the {what} is {} bytes (at most {max})",
        part.size
      )));
    }
    read_entry_at(&mut self.archive, part.index, part.size).map_err(ThreeMfError::from)
  }
}
