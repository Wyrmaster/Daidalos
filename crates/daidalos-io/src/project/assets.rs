//! The embedded originals of a project, shared cheaply and usable as the rebuild's asset source.

use std::collections::BTreeMap;
use std::sync::Arc;

use daidalos_model::mesh::MeshData;
use daidalos_model::rebuild::AssetSource;

use crate::import::read_mesh_asset;

/// Embedded files by name (`imports/<name>` in the file). Cloning shares the bytes; this is the
/// [`AssetSource`] to give to `Engine::with_assets`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Assets {
  files: Arc<BTreeMap<String, Arc<Vec<u8>>>>,
}

impl Assets {
  /// No files.
  pub fn new() -> Self {
    Self::default()
  }

  /// Adds or replaces a file. Names are checked when the project is written.
  pub fn insert(&mut self, name: impl Into<String>, bytes: Vec<u8>) {
    Arc::make_mut(&mut self.files).insert(name.into(), Arc::new(bytes));
  }

  /// Adds a file already held by another `Assets` without copying its bytes.
  pub fn insert_shared(&mut self, name: impl Into<String>, bytes: Arc<Vec<u8>>) {
    Arc::make_mut(&mut self.files).insert(name.into(), bytes);
  }

  /// A file's bytes as a shared handle (no copy).
  pub fn share(&self, name: &str) -> Option<Arc<Vec<u8>>> {
    self.files.get(name).map(Arc::clone)
  }

  /// Removes a file.
  pub fn remove(&mut self, name: &str) -> Option<Vec<u8>> {
    Arc::make_mut(&mut self.files)
      .remove(name)
      .map(|bytes| Arc::try_unwrap(bytes).unwrap_or_else(|shared| (*shared).clone()))
  }

  /// A file's content.
  pub fn get(&self, name: &str) -> Option<&[u8]> {
    self.files.get(name).map(|bytes| bytes.as_slice())
  }

  /// The names in sorted order.
  pub fn names(&self) -> impl Iterator<Item = &str> {
    self.files.keys().map(String::as_str)
  }

  /// The files in name order.
  pub fn iter(&self) -> impl Iterator<Item = (&str, &[u8])> {
    self.files.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
  }

  /// The number of files.
  pub fn len(&self) -> usize {
    self.files.len()
  }

  /// Whether there are no files.
  pub fn is_empty(&self) -> bool {
    self.files.is_empty()
  }

  /// The sum of the sizes.
  pub fn total_bytes(&self) -> u64 {
    self.files.values().map(|bytes| bytes.len() as u64).sum()
  }
}

impl AssetSource for Assets {
  /// The trait returns an owned `Vec`, so this copies the file once per call; use [`Assets::get`] to borrow.
  fn read(&self, name: &str) -> Result<Vec<u8>, String> {
    self
      .get(name)
      .map(<[u8]>::to_vec)
      .ok_or_else(|| format!("the project has no embedded file '{name}'"))
  }

  /// Parses an STL or 3MF asset with the readers (format by content). STL comes back in the unit of the file, 3MF in
  /// mm; the document's mesh record says which unit to apply.
  fn read_mesh(&self, name: &str) -> Result<MeshData, String> {
    let bytes = self
      .get(name)
      .ok_or_else(|| format!("the project has no embedded file '{name}'"))?;
    read_mesh_asset(name, bytes)
  }
}
