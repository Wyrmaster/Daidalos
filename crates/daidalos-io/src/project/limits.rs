//! What the reader accepts and the writer produces.

use daidalos_model::document::MAX_JSON_BYTES;

const MIB: u64 = 1024 * 1024;

/// Limits of a project file. The defaults are used by [`super::read_project`] and [`super::write_project`]; tests and
/// special callers can lower them with [`super::ProjectReader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
  /// The largest file in bytes.
  pub max_file_bytes: u64,
  /// The most entries.
  pub max_entries: usize,
  /// The largest uncompressed entry (the size of the kernel's STEP limit).
  pub max_entry_bytes: u64,
  /// The largest sum of all uncompressed entries.
  pub max_total_bytes: u64,
  /// The largest `project.json` (the model's limit).
  pub max_json_bytes: u64,
  /// The largest thumbnail.
  pub max_thumbnail_bytes: u64,
  /// The largest ratio of uncompressed to compressed size, checked for entries above `ratio_free_bytes`.
  pub max_ratio: u64,
  /// Entries up to this size are not checked for their ratio (small text compresses very well).
  pub ratio_free_bytes: u64,
}

impl Default for Limits {
  fn default() -> Self {
    Self {
      max_file_bytes: 576 * MIB,
      max_entries: 4096,
      max_entry_bytes: 256 * MIB,
      max_total_bytes: 512 * MIB,
      max_json_bytes: MAX_JSON_BYTES as u64,
      max_thumbnail_bytes: 4 * MIB,
      max_ratio: 200,
      ratio_free_bytes: MIB,
    }
  }
}
