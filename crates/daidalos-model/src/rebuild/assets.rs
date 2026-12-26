//! Where the rebuild gets the files an imported step refers to.

use crate::mesh::MeshData;

/// Gives the bytes of an embedded file (`imports/<asset>` of the project). The project reader of `daidalos-io`
/// implements it; the tests use a map.
pub trait AssetSource: Send + Sync {
  /// The content of the asset, or why it cannot be read.
  fn read(&self, name: &str) -> Result<Vec<u8>, String>;

  /// The triangles of an imported mesh (STL or 3MF) in the unit of the file, already parsed and checked. The reader
  /// crate implements it; the default refuses, so a source that only knows STEP files stays valid.
  fn read_mesh(&self, name: &str) -> Result<MeshData, String> {
    Err(format!("'{name}' cannot be read as a mesh by this asset source"))
  }
}
