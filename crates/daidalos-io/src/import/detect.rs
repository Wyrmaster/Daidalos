//! Telling the formats apart by content.

use super::asset::is_zip;
use super::error::ImportError;

/// The formats that can be imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
  /// STEP (solids).
  Step,
  /// STL (a triangle mesh without unit).
  Stl,
  /// 3MF (triangle meshes with a unit).
  ThreeMf,
}

impl ImportFormat {
  /// The name shown to the user.
  pub fn label(self) -> &'static str {
    match self {
      Self::Step => "STEP",
      Self::Stl => "STL",
      Self::ThreeMf => "3MF",
    }
  }

  /// The format a file extension suggests (`step`, `stp`, `stl`, `3mf`, any case), if any.
  pub fn from_extension(extension: &str) -> Option<Self> {
    match extension.to_ascii_lowercase().as_str() {
      "step" | "stp" => Some(Self::Step),
      "stl" => Some(Self::Stl),
      "3mf" => Some(Self::ThreeMf),
      _ => None,
    }
  }
}

/// How many bytes at the start are searched for the STEP marker.
const STEP_HEADER_BYTES: usize = 256;

fn is_step(bytes: &[u8]) -> bool {
  let start = &bytes[..bytes.len().min(STEP_HEADER_BYTES)];
  let start = start.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(start);
  start.trim_ascii_start().starts_with(b"ISO-10303-21")
}

/// The format of a file by its content, never by its name: a STEP file starts with `ISO-10303-21`, a 3MF file is a
/// zip, anything else that can be an STL file (text starting with `solid`, or at least 84 bytes) is taken for STL; the
/// STL reader then decides. The caller gives the extension separately to word its errors and warnings.
pub fn detect_import_format(bytes: &[u8]) -> Result<ImportFormat, ImportError> {
  if bytes.is_empty() {
    return Err(ImportError::Empty);
  }
  if is_step(bytes) {
    return Ok(ImportFormat::Step);
  }
  if is_zip(bytes) {
    return Ok(ImportFormat::ThreeMf);
  }
  crate::stl::detect_format(bytes)
    .map(|_| ImportFormat::Stl)
    .map_err(|error| ImportError::UnknownFormat(error.to_string()))
}
