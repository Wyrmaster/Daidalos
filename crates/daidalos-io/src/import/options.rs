//! What the import dialog chooses, and the limits.

use daidalos_model::expr::{Dimension, Unit};

use super::error::ImportError;

/// The largest file read (the project file limit).
pub const MAX_IMPORT_FILE_BYTES: u64 = 512 * 1024 * 1024;
/// The most bodies one file may make.
pub const MAX_IMPORT_BODIES: usize = 256;

/// Limits of an import. The readers have their own (STL, 3MF and STEP limits apply as well).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportLimits {
  /// The largest file in bytes; a file is checked before it is read.
  pub max_file_bytes: u64,
  /// The most bodies one file may make (solids of a STEP file, objects of a 3MF file).
  pub max_bodies: usize,
}

impl Default for ImportLimits {
  fn default() -> Self {
    Self {
      max_file_bytes: MAX_IMPORT_FILE_BYTES,
      max_bodies: MAX_IMPORT_BODIES,
    }
  }
}

/// What the import dialog chooses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImportOptions {
  /// The unit of the numbers in the file: mm, cm, m, in or ft. STL has no unit, so this is what the numbers mean
  /// (default mm). A STEP file declares its unit and the kernel converts to mm; choosing another unit than mm here
  /// reads the converted numbers as that unit (for a file that says mm but was drawn in inches). 3MF declares its unit
  /// and ignores this.
  pub unit: Unit,
  /// The limits.
  pub limits: ImportLimits,
}

impl Default for ImportOptions {
  fn default() -> Self {
    Self {
      unit: Unit::Mm,
      limits: ImportLimits::default(),
    }
  }
}

impl ImportOptions {
  pub(super) fn check(&self) -> Result<(), ImportError> {
    check_unit(self.unit)
  }
}

/// A unit the dialog may offer: a length.
pub(super) fn check_unit(unit: Unit) -> Result<(), ImportError> {
  if unit.dimension() == Dimension::LENGTH {
    Ok(())
  } else {
    Err(ImportError::BadUnit(unit))
  }
}
