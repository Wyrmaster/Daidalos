//! Finding, reading and deleting recovery files. Nothing in the directory is trusted: files are only looked at when
//! their name has the expected form, they are plain files owned like the directory, and their session is gone; the
//! content goes through the limited project reader.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::dir::{euid, open_private};
use super::error::RecoveryError;
use super::meta::{self, Meta};
use super::names::{Parsed, parse, parse_temp, sidecar_name};
use super::session::{is_alive, remove_stale_lock};
use crate::project::{Project, ProjectReader};

/// The most directory entries looked at; a folder with more is cut, not followed.
pub const MAX_SCANNED_ENTRIES: usize = 5000;
/// The most recovery files listed (the newest).
pub const MAX_LISTED: usize = 100;

/// A recovery file of a session that is gone. The metadata comes from the sidecar and the file system and is a hint
/// only; the file is not opened until [`recover`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoverableFile {
  /// The recovery file.
  pub path: PathBuf,
  /// The session that wrote it.
  pub session: String,
  /// The project file the document came from; `None` for a document never saved.
  pub original_path: Option<String>,
  /// When the copy was made (from the note, else the file's time).
  pub saved_at: Option<SystemTime>,
  /// The version of the program that wrote it.
  pub app_version: Option<String>,
  /// The size of the file in bytes.
  pub size: u64,
  number: u64,
}

fn describe(path: PathBuf, parsed: Parsed, metadata: &fs::Metadata) -> RecoverableFile {
  let note = path
    .file_name()
    .and_then(|name| name.to_str())
    .map(|name| meta::read(&path.with_file_name(sidecar_name(name))))
    .unwrap_or_default();
  let Meta {
    original_path,
    saved_at,
    app_version,
  } = note;
  let saved_at = saved_at
    .map(|secs| UNIX_EPOCH + Duration::from_secs(secs))
    .or_else(|| metadata.modified().ok());
  RecoverableFile {
    path,
    session: parsed.session,
    original_path,
    saved_at,
    app_version,
    size: metadata.len(),
    number: parsed.number,
  }
}

/// The recovery files in `dir` whose session is no longer running, newest first (at most [`MAX_LISTED`]; at most
/// [`MAX_SCANNED_ENTRIES`] entries are looked at). A missing directory is an empty list. Files of running sessions
/// (also of this process), foreign names, links and files of other users are skipped.
pub fn find_recoverable(dir: &Path) -> Result<Vec<RecoverableFile>, RecoveryError> {
  sweep_temp_files(dir);
  let entries = match fs::read_dir(dir) {
    Ok(entries) => entries,
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
    Err(error) => return Err(RecoveryError::io(format!("cannot read {}", dir.display()), error)),
  };
  let mut alive: HashMap<String, bool> = HashMap::new();
  let mut found = Vec::new();
  for entry in entries.take(MAX_SCANNED_ENTRIES).flatten() {
    let Some(parsed) = parse(&entry.file_name()) else {
      continue;
    };
    let Some((_, metadata)) = open_private(&entry.path()) else {
      continue;
    };
    if *alive
      .entry(parsed.session.clone())
      .or_insert_with(|| is_alive(dir, &parsed.session))
    {
      continue;
    }
    found.push(describe(entry.path(), parsed, &metadata));
  }
  found.sort_by(|a, b| (b.saved_at, b.number, &b.path).cmp(&(a.saved_at, a.number, &a.path)));
  found.truncate(MAX_LISTED);
  Ok(found)
}

/// Opens `path` as a recovery file of a session that is gone: the name has the exact form, the open handle is a
/// private regular file (no link followed), and the session is not running. Returns the folder, the name parts, the
/// handle and its length; everything is read from the handle.
fn checked(path: &Path) -> Result<(PathBuf, Parsed, fs::File, u64), RecoveryError> {
  let not_recovery = || RecoveryError::NotRecoveryFile(path.display().to_string());
  let parsed = path.file_name().and_then(parse).ok_or_else(not_recovery)?;
  let dir = path.parent().map(Path::to_path_buf).ok_or_else(not_recovery)?;
  let dir = if dir.as_os_str().is_empty() {
    PathBuf::from(".")
  } else {
    dir
  };
  let (file, metadata) = open_private(path).ok_or_else(not_recovery)?;
  if is_alive(&dir, &parsed.session) {
    return Err(RecoveryError::SessionAlive(parsed.session));
  }
  Ok((dir, parsed, file, metadata.len()))
}

/// Reads the recovery file with the limited project reader (a damaged or hostile file is an error). Refuses files
/// that are not recovery files and those of a running session.
pub fn recover(path: &Path) -> Result<Project, RecoveryError> {
  let (_, _, mut file, length) = checked(path)?;
  Ok(ProjectReader::default().read(&mut file, length)?)
}

/// Deletes the recovery file and its note, and the lock of its session when that session is gone and has no other
/// files. Refuses files that are not recovery files and those of a running session.
pub fn delete_recovery(path: &Path) -> Result<(), RecoveryError> {
  let (dir, parsed, _, _) = checked(path)?;
  remove_if_present(path)?;
  if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
    remove_if_present(&dir.join(sidecar_name(name)))?;
  }
  if !session_has_files(&dir, &parsed.session) {
    remove_stale_lock(&dir, &parsed.session);
  }
  Ok(())
}

pub(super) fn remove_if_present(path: &Path) -> Result<(), RecoveryError> {
  match fs::remove_file(path) {
    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
      Err(RecoveryError::io(format!("cannot remove {}", path.display()), error))
    }
    _ => Ok(()),
  }
}

/// The recovery files of one session, oldest first (the sidecars are not listed). Every name in the folder is looked
/// at but only the session's own are kept, so a folder full of foreign files cannot hide them.
pub(super) fn session_files(dir: &Path, session: &str) -> Vec<(u64, PathBuf)> {
  let Ok(entries) = fs::read_dir(dir) else {
    return Vec::new();
  };
  let mut files: Vec<(u64, PathBuf)> = entries
    .flatten()
    .filter_map(|entry| {
      let parsed = parse(&entry.file_name())?;
      (parsed.session == session).then(|| (parsed.number, entry.path()))
    })
    .collect();
  files.sort();
  files
}

fn session_has_files(dir: &Path, session: &str) -> bool {
  !session_files(dir, session).is_empty()
}

/// Removes the temporary files of the atomic writer that a crash left behind (`.<recovery name>.<pid>.<n>.tmp`) when
/// their session is gone. Only plain files of this user with exactly that name pattern are touched; at most
/// [`MAX_SCANNED_ENTRIES`] entries are looked at.
pub(super) fn sweep_temp_files(dir: &Path) {
  let Ok(entries) = fs::read_dir(dir) else {
    return;
  };
  let mut alive: HashMap<String, bool> = HashMap::new();
  for entry in entries.take(MAX_SCANNED_ENTRIES).flatten() {
    let Some(session) = parse_temp(&entry.file_name()) else {
      continue;
    };
    let ours = fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_file() && m.uid() == euid());
    if ours && !*alive.entry(session.clone()).or_insert_with(|| is_alive(dir, &session)) {
      drop(fs::remove_file(entry.path()));
    }
  }
}
