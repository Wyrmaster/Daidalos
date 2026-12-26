//! Errors of the export.

use daidalos_model::expr::Unit;
use daidalos_model::mesh::MeshError;

use crate::project::ProjectError;
use crate::stl::StlError;
use crate::threemf::ThreeMfError;

/// Why an export failed. Every message is meant to be shown to the user.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
  /// No body is left to write (none chosen, or all were skipped; see the report for the reasons).
  #[error("there is nothing to export: {0}")]
  NothingToExport(String),
  /// The user cancelled.
  #[error("the export was cancelled")]
  Cancelled,
  /// The quality numbers are out of range.
  #[error("the mesh quality is not usable: {0}")]
  BadQuality(String),
  /// The unit is not a length.
  #[error("'{}' is not a unit of length", .0.name())]
  BadUnit(Unit),
  /// A solid could not be tessellated (for example more than five million triangles; choose a coarser quality).
  #[error("cannot make triangles of '{name}': {message}")]
  Tessellation {
    /// The body.
    name: String,
    /// What the kernel said.
    message: String,
  },
  /// A mesh was refused (too large after scaling, ...).
  #[error("{0}")]
  Mesh(#[from] MeshError),
  /// The STL writer failed.
  #[error("{0}")]
  Stl(#[from] StlError),
  /// The 3MF writer failed.
  #[error("{0}")]
  ThreeMf(#[from] ThreeMfError),
  /// The kernel could not write the STEP file.
  #[error("cannot write the STEP file: {0}")]
  Step(String),
  /// The file could not be written.
  #[error(transparent)]
  File(#[from] ProjectError),
}
