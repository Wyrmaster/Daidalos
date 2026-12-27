//! Errors of autosave and recovery.

use std::io;

use crate::project::ProjectError;

/// Why a recovery operation failed. Every message is meant to be shown to the user.
#[derive(Debug, thiserror::Error)]
pub enum RecoveryError {
  /// A file system operation failed (disk full, no permission, ...). Existing recovery files are untouched.
  #[error("{context}: {source}")]
  Io {
    /// What was being done.
    context: String,
    /// The operating system's error.
    source: io::Error,
  },
  /// The recovery copy could not be written or read as a project.
  #[error(transparent)]
  Project(#[from] ProjectError),
  /// The path is not a recovery file of this program (wrong name, a link, not a plain file).
  #[error("'{0}' is not a recovery file")]
  NotRecoveryFile(String),
  /// The recovery file belongs to a running session.
  #[error("the recovery file belongs to a running session ({0})")]
  SessionAlive(String),
}

impl RecoveryError {
  pub(crate) fn io(context: impl Into<String>, source: io::Error) -> Self {
    Self::Io {
      context: context.into(),
      source,
    }
  }
}
