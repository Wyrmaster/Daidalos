//! Reading binary STL: an 80-byte header, a `u32` triangle count and 50 bytes per triangle (normal, three corners,
//! two attribute bytes). The stored normals are ignored: the model computes them from the winding.

use daidalos_model::mesh::MeshData;

use super::error::StlError;
use super::limits::{BINARY_HEADER, BINARY_TRIANGLE, StlLimits};
use super::weld::{Welder, coordinate_problem};

/// The triangle count of the header, if the file is long enough to have one.
pub(super) fn header_count(bytes: &[u8]) -> Option<u32> {
  let count = bytes.get(80..BINARY_HEADER)?;
  Some(u32::from_le_bytes([count[0], count[1], count[2], count[3]]))
}

/// Checks the announced count against the limit and the real length, before anything is allocated.
fn checked_count(bytes: &[u8], limits: &StlLimits) -> Result<usize, StlError> {
  let count = header_count(bytes)
    .ok_or_else(|| StlError::NotStl(format!("{} bytes are too few for a binary STL header", bytes.len())))?;
  if count as usize > limits.max_triangles {
    return Err(StlError::TooManyTriangles {
      count: u64::from(count),
      limit: limits.max_triangles,
    });
  }
  let expected = BINARY_HEADER as u64 + BINARY_TRIANGLE as u64 * u64::from(count);
  if expected != bytes.len() as u64 {
    return Err(StlError::LengthMismatch {
      count: u64::from(count),
      expected,
      actual: bytes.len(),
    });
  }
  Ok(count as usize)
}

fn float_at(record: &[u8], at: usize) -> f32 {
  f32::from_le_bytes([record[at], record[at + 1], record[at + 2], record[at + 3]])
}

fn corner_at(record: &[u8], corner: usize) -> [f32; 3] {
  let at = 12 + corner * 12;
  [float_at(record, at), float_at(record, at + 4), float_at(record, at + 8)]
}

/// Reads a binary STL file.
pub(super) fn read_binary(bytes: &[u8], limits: &StlLimits) -> Result<MeshData, StlError> {
  let count = checked_count(bytes, limits)?;
  let mut welder = Welder::new(count)?;
  for (triangle, record) in bytes[BINARY_HEADER..]
    .as_chunks::<BINARY_TRIANGLE>()
    .0
    .iter()
    .enumerate()
  {
    for corner in 0..3 {
      let position = corner_at(record, corner);
      if let Some(problem) = coordinate_problem(position) {
        return Err(StlError::BadCoordinate(format!("triangle {}: {problem}", triangle + 1)));
      }
      welder.add(position)?;
    }
  }
  welder.finish()
}
