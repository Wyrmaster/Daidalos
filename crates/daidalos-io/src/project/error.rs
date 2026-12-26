//! Errors of reading and writing project files.

use std::io;

use daidalos_model::document::DocumentError;

/// Why a project file could not be read or written. Every message is meant to be shown to the user.
#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
  /// A file system operation failed.
  #[error("{context}: {source}")]
  Io {
    /// What was being done.
    context: String,
    /// The operating system's error.
    source: io::Error,
  },
  /// The file is not a project file at all (not a zip, empty, no `project.json`).
  #[error("this is not a Daidalos project file: {0}")]
  NotAProject(String),
  /// The file is a project file that is damaged.
  #[error("the project file is damaged: {0}")]
  Corrupt(String),
  /// The file is larger or more complex than the reader accepts.
  #[error("the project file is refused because it exceeds a limit: {0}")]
  Limit(String),
  /// An entry name is not safe (path tricks, duplicates, links, unusual characters).
  #[error("the project file contains an unsafe entry ({0})")]
  UnsafeEntry(String),
  /// An entry of a name this version does not know.
  #[error("the project file contains an unknown entry {0}")]
  UnknownEntry(String),
  /// The JSON part is refused (newer or too old version, invalid content).
  #[error(transparent)]
  Document(#[from] DocumentError),
  /// The document refers to an embedded file that was not given to the writer.
  #[error("the document refers to the embedded file '{0}', which is missing")]
  MissingAsset(String),
  /// Something given to the writer cannot be stored.
  #[error("cannot save: {0}")]
  Invalid(String),
  /// The STEP of the model could not be made.
  #[error("cannot write the STEP of the model: {0}")]
  Step(String),
}

impl ProjectError {
  pub(crate) fn io(context: impl Into<String>, source: io::Error) -> Self {
    Self::Io {
      context: context.into(),
      source,
    }
  }

  pub(crate) fn corrupt(error: impl std::fmt::Display) -> Self {
    Self::Corrupt(error.to_string())
  }

  /// An entry name for a message: escaped and shortened, so hostile names cannot spoil a dialog.
  pub(crate) fn unsafe_entry(name: &str, why: &str) -> Self {
    let shown: String = name.chars().take(60).flat_map(char::escape_default).collect();
    Self::UnsafeEntry(format!("'{shown}': {why}"))
  }
}
