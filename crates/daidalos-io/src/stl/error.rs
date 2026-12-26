//! Errors of reading and writing STL files.

use daidalos_model::mesh::MeshError;

/// Why an STL file could not be read or written. Every message is meant to be shown to the user.
#[derive(Debug, thiserror::Error)]
pub enum StlError {
  /// The file has no bytes.
  #[error("the STL file is empty")]
  Empty,
  /// The file is larger than accepted.
  #[error("the STL file is {size} bytes, more than the limit of {limit}")]
  FileTooLarge {
    /// The size of the file.
    size: usize,
    /// The limit.
    limit: usize,
  },
  /// The file is neither a binary nor an ASCII STL file.
  #[error("this is not an STL file: {0}")]
  NotStl(String),
  /// A binary file announces more triangles than accepted.
  #[error("the file announces {count} triangles, more than the limit of {limit}")]
  TooManyTriangles {
    /// What the file or the mesh holds.
    count: u64,
    /// The limit.
    limit: usize,
  },
  /// The length of a binary file does not fit its triangle count (cut off, or with extra bytes).
  #[error("the binary STL announces {count} triangles, which is {expected} bytes, but the file has {actual} bytes")]
  LengthMismatch {
    /// The triangle count of the header.
    count: u64,
    /// The size that count needs.
    expected: u64,
    /// The size of the file.
    actual: usize,
  },
  /// A coordinate is not a finite number or too large.
  #[error("{0}")]
  BadCoordinate(String),
  /// The ASCII text is malformed.
  #[error("line {line}, column {column}: {message}")]
  Malformed {
    /// The line, counted from 1.
    line: usize,
    /// The column in bytes, counted from 1.
    column: usize,
    /// What is wrong.
    message: String,
  },
  /// The memory for the mesh could not be reserved.
  #[error("the file does not fit in memory")]
  OutOfMemory,
  /// The welded mesh is refused by the model.
  #[error("the triangles do not make a valid mesh: {0}")]
  Mesh(#[from] MeshError),
  /// Nothing to write.
  #[error("there is no mesh to write")]
  NothingToWrite,
  /// The destination failed.
  #[error("cannot write the STL file: {0}")]
  Io(#[from] std::io::Error),
}
