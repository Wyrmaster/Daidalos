//! Errors of reading and writing 3MF files.

use daidalos_model::mesh::MeshError;

use crate::project::ProjectError;

/// Why a 3MF file could not be read or written. Every message is meant to be shown to the user.
#[derive(Debug, thiserror::Error)]
pub enum ThreeMfError {
  /// The file is not a 3MF file (not a zip, no model part).
  #[error("this is not a 3MF file: {0}")]
  NotA3mf(String),
  /// The zip is damaged.
  #[error("the 3MF file is damaged: {0}")]
  Corrupt(String),
  /// The file is larger or more complex than the reader accepts.
  #[error("the 3MF file is refused because it exceeds a limit: {0}")]
  Limit(String),
  /// An entry name is not safe (path tricks, duplicates, links, unusual characters).
  #[error("the 3MF file contains an unsafe entry ({0})")]
  UnsafeEntry(String),
  /// The XML is not well-formed.
  #[error("the XML of the 3MF file is malformed: {0}")]
  Xml(String),
  /// The file uses something that is refused or not supported (a DTD, files split over several parts, a unit).
  #[error("the 3MF file uses something that is not supported: {0}")]
  Unsupported(String),
  /// The XML is well-formed but its content is not a valid 3MF model.
  #[error("the 3MF model is not valid: {0}")]
  Model(String),
  /// A mesh built from the file is refused by the model.
  #[error("the part '{part}' is not a valid mesh: {source}")]
  Mesh {
    /// The name of the part.
    part: String,
    /// What is wrong.
    source: MeshError,
  },
  /// Nothing to write.
  #[error("there is no mesh to write")]
  NothingToWrite,
  /// Something given to the writer cannot be stored.
  #[error("cannot write the 3MF file: {0}")]
  Invalid(String),
  /// The destination failed.
  #[error("cannot write the 3MF file: {0}")]
  Io(#[from] std::io::Error),
}

impl ThreeMfError {
  /// Adds the byte offset in the XML to the messages that describe content.
  pub(super) fn at(self, offset: u64) -> Self {
    match self {
      Self::Model(text) => Self::Model(format!("{text} (near byte {offset})")),
      Self::Limit(text) => Self::Limit(format!("{text} (near byte {offset})")),
      Self::Unsupported(text) => Self::Unsupported(format!("{text} (near byte {offset})")),
      other => other,
    }
  }
}

impl From<ProjectError> for ThreeMfError {
  fn from(error: ProjectError) -> Self {
    match error {
      ProjectError::NotAProject(text) => Self::NotA3mf(text),
      ProjectError::Limit(text) => Self::Limit(text),
      ProjectError::UnsafeEntry(text) => Self::UnsafeEntry(text),
      other => Self::Corrupt(other.to_string()),
    }
  }
}
