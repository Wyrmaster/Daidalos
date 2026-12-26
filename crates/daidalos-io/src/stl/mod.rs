//! STL files (T-22): reading binary and ASCII with limits, writing binary and ASCII as a stream.
//!
//! STL has no units: the reader gives the numbers as they are, the caller decides what they mean (the import dialog
//! offers millimetres by default and converts with `MeshData::to_mm`).

mod ascii;
mod binary;
mod error;
mod limits;
mod weld;
mod writer;

pub use error::StlError;
pub use limits::StlLimits;
pub use writer::{stl_binary_bytes, write_stl_ascii, write_stl_ascii_parts, write_stl_binary, write_stl_binary_parts};

use daidalos_model::mesh::MeshData;

/// The two STL encodings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StlFormat {
  /// 80-byte header, triangle count, 50 bytes per triangle.
  Binary,
  /// Text with `solid`, `facet`, `vertex`.
  Ascii,
}

/// How many leading bytes are looked at for a NUL, which text never has and a binary header's count nearly always has.
const SNIFF_BYTES: usize = 1024;

/// Tells binary from ASCII. A binary file may start with `solid` (some programs write it into the header), so the
/// start alone is not enough: text has no NUL bytes, and the count of a binary file (below 2^24) ends in one.
pub fn detect_format(bytes: &[u8]) -> Result<StlFormat, StlError> {
  if bytes.is_empty() {
    return Err(StlError::Empty);
  }
  let start = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
  let text_like = start.len() >= 5
    && start[..5].eq_ignore_ascii_case(b"solid")
    && !bytes[..bytes.len().min(SNIFF_BYTES)].contains(&0);
  if text_like {
    Ok(StlFormat::Ascii)
  } else if bytes.len() >= 84 {
    Ok(StlFormat::Binary)
  } else {
    Err(StlError::NotStl(format!(
      "{} bytes are too few for a binary STL and the text does not start with 'solid'",
      bytes.len()
    )))
  }
}

/// Reads an STL file (binary or ASCII) with the default limits. Never panics on a bad file.
pub fn read_stl(bytes: &[u8]) -> Result<MeshData, StlError> {
  read_stl_with(bytes, &StlLimits::default())
}

/// Reads an STL file with the given limits. The size is checked first, then the format is detected, and a binary
/// file's triangle count is checked against its length before the mesh is allocated.
pub fn read_stl_with(bytes: &[u8], limits: &StlLimits) -> Result<MeshData, StlError> {
  if bytes.len() > limits.max_file_bytes {
    return Err(StlError::FileTooLarge {
      size: bytes.len(),
      limit: limits.max_file_bytes,
    });
  }
  match detect_format(bytes)? {
    StlFormat::Binary => binary::read_binary(bytes, limits),
    StlFormat::Ascii => ascii::read_ascii(bytes, limits),
  }
}
