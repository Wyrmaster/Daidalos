//! The autosaver the application calls on a timer.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use daidalos_model::document::Document;

use super::dir::{FILE_MODE, ensure_private_dir};
use super::error::RecoveryError;
use super::meta::{self, Meta};
use super::names::{file_name, label, sidecar_name};
use super::scan::{remove_if_present, session_files, sweep_temp_files};
use super::session::{SessionLock, new_session_id};
use crate::project::{Assets, Project, write_project_with_mode};

/// How often and how much the autosaver writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutosaveConfig {
  /// The shortest time between two recovery copies.
  pub interval: Duration,
  /// How many recovery copies of the session are kept (the newest).
  pub keep: usize,
  /// The version of the program, stored in the copy and its note (at most 64 printable characters).
  pub app_version: Option<String>,
}

impl Default for AutosaveConfig {
  fn default() -> Self {
    Self {
      interval: Duration::from_secs(60),
      keep: 3,
      app_version: None,
    }
  }
}

/// What a call of [`Autosaver::tick`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TickOutcome {
  /// Nothing to do: the document is clean or the last copy is younger than the interval.
  Skipped,
  /// A recovery copy was written.
  Written(PathBuf),
}

/// Writes recovery copies of one document of one running session. Call [`Autosaver::tick`] on a timer,
/// [`Autosaver::discard`] after a clean save and when the document is closed cleanly. Dropping it releases the
/// session; copies that were not discarded then count as left by a crash.
#[derive(Debug)]
pub struct Autosaver {
  dir: PathBuf,
  session: String,
  config: AutosaveConfig,
  original: Option<PathBuf>,
  last_attempt: Option<Instant>,
  number: u64,
  lock: SessionLock,
}

impl Autosaver {
  /// Starts a session in `dir` (made private, 0700) with its lock file.
  pub fn new(dir: &Path, config: AutosaveConfig) -> Result<Self, RecoveryError> {
    ensure_private_dir(dir)?;
    sweep_temp_files(dir);
    let session = new_session_id();
    let lock = SessionLock::acquire(dir, &session)?;
    Ok(Self {
      dir: dir.to_path_buf(),
      session,
      config,
      original: None,
      last_attempt: None,
      number: 0,
      lock,
    })
  }

  /// Ends the session as a crash does: the OS lock is gone, the files stay.
  #[cfg(test)]
  pub(crate) fn abandon(self) {
    self.lock.abandon();
  }

  /// The id of this session (part of every file name).
  pub fn session(&self) -> &str {
    &self.session
  }

  /// Tells where the document is saved (shown when offering the copy, and part of the file name); `None` for a
  /// document that was never saved.
  pub fn set_original(&mut self, path: Option<PathBuf>) {
    self.original = path;
  }

  /// Writes a recovery copy when the document is `dirty` and the last attempt is at least the interval ago (the first
  /// dirty call writes at once). A failed attempt counts for the interval too, so a full disk is not hit every second;
  /// the error is returned and the older copies stay as they are. `now` is the clock, a parameter for tests.
  pub fn tick(
    &mut self,
    document: &Document,
    assets: &Assets,
    dirty: bool,
    now: Instant,
  ) -> Result<TickOutcome, RecoveryError> {
    if !dirty || !self.due(now) {
      return Ok(TickOutcome::Skipped);
    }
    self.last_attempt = Some(now);
    self.write(document, assets).map(TickOutcome::Written)
  }

  fn due(&self, now: Instant) -> bool {
    self
      .last_attempt
      .is_none_or(|last| now.saturating_duration_since(last) >= self.config.interval)
  }

  fn write(&mut self, document: &Document, assets: &Assets) -> Result<PathBuf, RecoveryError> {
    ensure_private_dir(&self.dir)?;
    self.lock.ensure()?;
    self.number += 1;
    let name = file_name(&self.session, self.number, &label(self.original.as_deref()));
    let path = self.dir.join(&name);
    let project = Project {
      app_version: self.config.app_version.clone(),
      assets: assets.clone(),
      ..Project::new(document.clone())
    };
    write_project_with_mode(&path, &project, Some(FILE_MODE))?;
    self.prune();
    self.write_note(&name)?;
    Ok(path)
  }

  fn write_note(&self, name: &str) -> Result<(), RecoveryError> {
    let saved_at = SystemTime::now()
      .duration_since(UNIX_EPOCH)
      .ok()
      .map(|time| time.as_secs());
    let note = Meta {
      original_path: self.original.as_ref().map(|path| path.to_string_lossy().into_owned()),
      saved_at,
      app_version: self.config.app_version.clone(),
    };
    meta::write(&self.dir.join(sidecar_name(name)), &note)
  }

  /// Removes the oldest copies of this session beyond `keep` (the newest one is always kept), with their notes.
  fn prune(&self) {
    let files = session_files(&self.dir, &self.session);
    let surplus = files.len().saturating_sub(self.config.keep.max(1));
    for (_, path) in files.into_iter().take(surplus) {
      self.remove_with_note(&path);
    }
  }

  fn remove_with_note(&self, path: &Path) -> Option<RecoveryError> {
    let note = path
      .file_name()
      .and_then(|name| name.to_str())
      .map(|name| self.dir.join(sidecar_name(name)));
    let first = remove_if_present(path).err();
    let second = note.and_then(|note| remove_if_present(&note).err());
    first.or(second)
  }

  /// Removes every recovery copy of this session (after a clean save or close). Tries all files and returns the first
  /// error.
  pub fn discard(&mut self) -> Result<(), RecoveryError> {
    let mut first = None;
    for (_, path) in session_files(&self.dir, &self.session) {
      first = first.or(self.remove_with_note(&path));
    }
    first.map_or(Ok(()), Err)
  }
}
