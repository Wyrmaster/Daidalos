//! Errors of the import.

use daidalos_model::document::DocumentError;
use daidalos_model::expr::Unit;
use daidalos_model::mesh::MeshError;

use crate::stl::StlError;
use crate::threemf::ThreeMfError;

/// Why an import failed. Every message is meant to be shown to the user; a failed import never changes the document.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
  /// The file has no bytes.
  #[error("the file is empty")]
  Empty,
  /// The file is larger than accepted.
  #[error("the file is {size} bytes, more than the limit of {limit}")]
  TooLarge {
    /// The size of the file.
    size: u64,
    /// The limit.
    limit: u64,
  },
  /// The content is no STEP, STL or 3MF file.
  #[error("this is not a STEP, STL or 3MF file: {0}")]
  UnknownFormat(String),
  /// The STEP reader of the kernel refused the file.
  #[error("cannot read the STEP file: {0}")]
  Step(String),
  /// The STL reader refused the file.
  #[error("cannot read the STL file: {0}")]
  Stl(#[from] StlError),
  /// The 3MF reader refused the file.
  #[error("cannot read the 3MF file: {0}")]
  ThreeMf(#[from] ThreeMfError),
  /// A mesh was refused (too large after scaling, ...).
  #[error("{0}")]
  Mesh(#[from] MeshError),
  /// The file holds more bodies than accepted.
  #[error("the file holds {count} bodies, more than the limit of {limit}")]
  TooManyBodies {
    /// What the file holds.
    count: usize,
    /// The limit.
    limit: usize,
  },
  /// The unit is not a length.
  #[error("'{}' is not a unit of length", .0.name())]
  BadUnit(Unit),
  /// An embedded file of the same name but other content exists (a hash collision, in practice never).
  #[error("the project already holds a different file named '{0}'")]
  AssetCollision(String),
  /// The kernel could not scale or write a solid.
  #[error("{0}")]
  Kernel(String),
  /// The document refused the new bodies.
  #[error(transparent)]
  Document(#[from] DocumentError),
  /// The file could not be read.
  #[error("cannot read {path}: {message}")]
  Io {
    /// The file.
    path: String,
    /// What the system said.
    message: String,
  },
}
