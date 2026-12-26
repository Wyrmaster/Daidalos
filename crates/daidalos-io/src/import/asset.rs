//! Embedded mesh files: reading them back for the rebuild, and naming them.

use daidalos_model::mesh::MeshData;

use crate::stl::read_stl;
use crate::threemf::{ThreeMfOptions, read_3mf};

/// The first bytes of a zip file (a 3MF package).
pub(crate) const ZIP_SIGNATURE: &[u8] = b"PK";

/// Whether the bytes look like a zip archive.
pub(crate) fn is_zip(bytes: &[u8]) -> bool {
  bytes.starts_with(ZIP_SIGNATURE)
}

/// Parses an embedded mesh asset by its content: a zip is read as 3MF (one object, already in mm), anything else as
/// STL (in the unit of the file). Importing writes STL assets only; the 3MF branch is for projects made by hand or by
/// other tools.
pub fn read_mesh_asset(name: &str, bytes: &[u8]) -> Result<MeshData, String> {
  if is_zip(bytes) {
    let mut imported = read_3mf(bytes, &ThreeMfOptions::default())
      .map_err(|error| format!("'{name}' is not a usable 3MF file: {error}"))?;
    return match imported.parts.len() {
      1 => Ok(imported.parts.remove(0).mesh),
      count => Err(format!(
        "'{name}' is a 3MF file with {count} objects; an embedded mesh must hold exactly one"
      )),
    };
  }
  read_stl(bytes).map_err(|error| format!("'{name}' is not a usable STL file: {error}"))
}
