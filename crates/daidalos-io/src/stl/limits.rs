//! What the STL reader accepts and the writer produces.

use daidalos_model::mesh::MAX_MESH_TRIANGLES;

/// Bytes of the binary header plus the triangle count.
pub(super) const BINARY_HEADER: usize = 84;
/// Bytes of one binary triangle.
pub(super) const BINARY_TRIANGLE: usize = 50;

/// Limits of STL files. The defaults are the model's mesh limits; tests and special callers can lower them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StlLimits {
  /// The most triangles read or written.
  pub max_triangles: usize,
  /// The largest file in bytes.
  pub max_file_bytes: usize,
  /// The longest token of an ASCII file (keywords and numbers) and the longest name line, in bytes.
  pub max_token_bytes: usize,
}

impl Default for StlLimits {
  fn default() -> Self {
    Self {
      max_triangles: MAX_MESH_TRIANGLES,
      // A binary file of the most triangles is the largest legal file; ASCII triangles are larger (about 250
      // bytes), so an ASCII file reaches this size at about 1 million triangles.
      max_file_bytes: BINARY_HEADER + BINARY_TRIANGLE * MAX_MESH_TRIANGLES + 1024,
      max_token_bytes: 64,
    }
  }
}
