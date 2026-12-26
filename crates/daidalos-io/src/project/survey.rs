//! A first look at the zip before anything is decompressed: entry count, names, kinds, sizes, ratios.

use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};

use zip::CompressionMethod;
use zip::ZipArchive;

use super::error::ProjectError;
use super::layout::{Entry, check_path, classify};
use super::limits::Limits;

const EOCD_SIGNATURE: &[u8] = b"PK\x05\x06";
const EOCD_LEN: usize = 22;
const ZIP64_LOCATOR_SIGNATURE: &[u8] = b"PK\x06\x07";
const ZIP64_LOCATOR_LEN: usize = 20;
const MAX_COMMENT: usize = 65_535;
const SYMLINK_MODE: u32 = 0o120_000;
const FILE_TYPE_MASK: u32 = 0o170_000;

/// A known entry that passed the checks.
#[derive(Debug)]
pub struct Found {
  pub index: usize,
  pub entry: Entry,
  /// The declared uncompressed size.
  pub size: u64,
}

/// What the zip holds.
#[derive(Debug)]
pub struct Survey {
  pub found: Vec<Found>,
  /// The first entry with a safe name that this version does not know (refused after the version check, so a newer
  /// file is reported as newer).
  pub unknown: Option<String>,
}

/// Reads the end of the file and refuses what the zip reader must not be asked to parse: no end record, zip64 (never
/// written by this program), or more entries than allowed. The zip reader builds a list of all entries in memory, so
/// the count is checked first.
pub fn precheck<R: Read + Seek>(reader: &mut R, length: u64, limits: &Limits) -> Result<usize, ProjectError> {
  let tail_len = length.min((MAX_COMMENT + EOCD_LEN + ZIP64_LOCATOR_LEN) as u64);
  let mut tail = vec![0_u8; tail_len as usize];
  reader
    .seek(SeekFrom::Start(length - tail_len))
    .and_then(|_| reader.read_exact(&mut tail))
    .map_err(|error| ProjectError::NotAProject(format!("the file cannot be read ({error})")))?;
  let position = end_record_position(&tail)
    .ok_or_else(|| ProjectError::NotAProject("it is not a zip archive (or it is cut off)".into()))?;
  let count = check_end_record(&tail, position, limits)?;
  reader
    .seek(SeekFrom::Start(0))
    .map_err(|error| ProjectError::NotAProject(format!("the file cannot be read ({error})")))?;
  Ok(count)
}

/// The end record must end exactly at the end of the file, so no bytes hide behind it.
fn end_record_position(tail: &[u8]) -> Option<usize> {
  let last = tail.len().checked_sub(EOCD_LEN)?;
  (0..=last).rev().find(|&at| {
    tail[at..].starts_with(EOCD_SIGNATURE) && {
      let comment = usize::from(u16::from_le_bytes([tail[at + 20], tail[at + 21]]));
      at + EOCD_LEN + comment == tail.len()
    }
  })
}

fn check_end_record(tail: &[u8], at: usize, limits: &Limits) -> Result<usize, ProjectError> {
  if at >= ZIP64_LOCATOR_LEN && tail[at - ZIP64_LOCATOR_LEN..].starts_with(ZIP64_LOCATOR_SIGNATURE) {
    return Err(ProjectError::Limit("zip64 archives are not accepted".into()));
  }
  let count = usize::from(u16::from_le_bytes([tail[at + 10], tail[at + 11]]));
  if count > limits.max_entries {
    return Err(ProjectError::Limit(format!(
      "{count} entries (at most {} are accepted)",
      limits.max_entries
    )));
  }
  Ok(count)
}

/// What the central directory says about one entry.
pub(crate) struct Facts {
  pub(crate) name: String,
  pub(crate) size: u64,
  pub(crate) packed: u64,
  pub(crate) encrypted: bool,
  pub(crate) method: CompressionMethod,
  pub(crate) mode: Option<u32>,
}

pub(crate) fn facts<R: Read + Seek>(archive: &mut ZipArchive<R>, index: usize) -> Result<Facts, ProjectError> {
  let file = archive.by_index_raw(index).map_err(ProjectError::corrupt)?;
  Ok(Facts {
    name: file
      .name()
      .map_err(|_| ProjectError::UnsafeEntry("a name that is not valid text".into()))?
      .into_owned(),
    size: file.size(),
    packed: file.compressed_size(),
    encrypted: file.encrypted(),
    method: file.compression(),
    mode: file.unix_mode(),
  })
}

pub(crate) fn check_kind(facts: &Facts) -> Result<(), ProjectError> {
  let name = &facts.name;
  if facts.encrypted {
    Err(ProjectError::unsafe_entry(name, "encrypted"))
  } else if !matches!(facts.method, CompressionMethod::Stored | CompressionMethod::Deflated) {
    Err(ProjectError::unsafe_entry(name, "unsupported compression"))
  } else if facts.mode.is_some_and(|mode| mode & FILE_TYPE_MASK == SYMLINK_MODE) {
    Err(ProjectError::unsafe_entry(name, "symbolic link"))
  } else if facts
    .mode
    .is_some_and(|mode| mode & FILE_TYPE_MASK != 0 && mode & FILE_TYPE_MASK != 0o100_000)
  {
    Err(ProjectError::unsafe_entry(name, "not a regular file"))
  } else {
    Ok(())
  }
}

fn entry_limit(entry: Option<&Entry>, limits: &Limits) -> u64 {
  match entry {
    Some(Entry::Document) => limits.max_json_bytes,
    Some(Entry::Thumbnail) => limits.max_thumbnail_bytes,
    _ => limits.max_entry_bytes,
  }
}

pub(crate) fn check_size(facts: &Facts, entry: Option<&Entry>, limits: &Limits) -> Result<(), ProjectError> {
  let allowed = entry_limit(entry, limits);
  if facts.size > allowed {
    return Err(ProjectError::Limit(format!(
      "'{}' is {} bytes uncompressed (at most {allowed})",
      facts.name, facts.size
    )));
  }
  let packed = facts.packed.max(1);
  if facts.size > limits.ratio_free_bytes && facts.size / packed > limits.max_ratio {
    return Err(ProjectError::Limit(format!(
      "'{}' is compressed {} to 1 (at most {} to 1); it looks like a zip bomb",
      facts.name,
      facts.size / packed,
      limits.max_ratio
    )));
  }
  Ok(())
}

/// The running state of a survey.
struct Tally {
  names: HashSet<String>,
  total: u64,
  packed: u64,
  result: Survey,
}

impl Tally {
  fn add(&mut self, facts: Facts, index: usize, limits: &Limits) -> Result<(), ProjectError> {
    check_path(&facts.name)?;
    if !self.names.insert(facts.name.to_ascii_lowercase()) {
      return Err(ProjectError::unsafe_entry(&facts.name, "the name is used twice"));
    }
    check_kind(&facts)?;
    let entry = classify(&facts.name)?;
    check_size(&facts, entry.as_ref(), limits)?;
    self.total = self.total.saturating_add(facts.size);
    self.packed = self.packed.saturating_add(facts.packed);
    if self.total > limits.max_total_bytes {
      return Err(ProjectError::Limit(format!(
        "the entries add up to more than {} bytes",
        limits.max_total_bytes
      )));
    }
    match entry {
      Some(entry) => self.result.found.push(Found {
        index,
        entry,
        size: facts.size,
      }),
      None => {
        self.result.unknown.get_or_insert(facts.name);
      }
    }
    Ok(())
  }
}

impl Tally {
  /// Many entries just under the per-entry ratio exemption add up: the whole must not be a bomb either.
  fn check_ratio(&self, limits: &Limits) -> Result<(), ProjectError> {
    check_total_ratio(self.total, self.packed, limits)
  }
}

/// The compression ratio of all entries together (`total` uncompressed, `packed` compressed bytes).
pub(crate) fn check_total_ratio(total: u64, packed: u64, limits: &Limits) -> Result<(), ProjectError> {
  let ratio = total / packed.max(1);
  if total > limits.ratio_free_bytes && ratio > limits.max_ratio {
    return Err(ProjectError::Limit(format!(
      "the entries are compressed {ratio} to 1 together (at most {} to 1); it looks like a zip bomb",
      limits.max_ratio
    )));
  }
  Ok(())
}

/// Checks every entry and lists the known ones. `declared` is the entry count of the end record.
pub fn survey<R: Read + Seek>(
  archive: &mut ZipArchive<R>,
  declared: usize,
  limits: &Limits,
) -> Result<Survey, ProjectError> {
  if archive.len() > limits.max_entries {
    return Err(ProjectError::Limit(format!("{} entries", archive.len())));
  }
  // The zip reader drops entries whose name it has seen before; the directory must not hide any.
  if archive.len() != declared {
    return Err(ProjectError::Corrupt(
      "the directory lists entries twice or is inconsistent".into(),
    ));
  }
  let mut tally = Tally {
    names: HashSet::new(),
    total: 0,
    packed: 0,
    result: Survey {
      found: Vec::new(),
      unknown: None,
    },
  };
  for index in 0..archive.len() {
    tally.add(facts(archive, index)?, index, limits)?;
  }
  tally.check_ratio(limits)?;
  Ok(tally.result)
}
