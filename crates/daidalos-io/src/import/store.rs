//! The embedded files of the open project, shared between the app, the rebuild engine and the importers.

use std::sync::{Arc, PoisonError, RwLock};

use daidalos_model::document::Document;
use daidalos_model::mesh::MeshData;
use daidalos_model::rebuild::AssetSource;

use super::asset::read_mesh_asset;
use crate::project::Assets;

/// The embedded files of the open project, behind a shared handle: cloning shares the store. Give a clone to
/// `Engine::with_assets` and keep one for importing; an import adds its files here, **before** the document that needs
/// them is committed, so a rebuild, an undo or a redo always finds them. Nothing is removed while the program runs
/// (an undone import keeps its file for the redo); [`AssetStore::for_document`] gives only what a document needs, for
/// saving, which is where orphaned files are dropped.
#[derive(Debug, Clone, Default)]
pub struct AssetStore {
  files: Arc<RwLock<Assets>>,
}

impl AssetStore {
  /// An empty store.
  pub fn new() -> Self {
    Self::default()
  }

  /// A store holding the files of a loaded project.
  pub fn from_assets(assets: Assets) -> Self {
    Self {
      files: Arc::new(RwLock::new(assets)),
    }
  }

  /// All files (shares the bytes).
  pub fn snapshot(&self) -> Assets {
    self.files.read().unwrap_or_else(PoisonError::into_inner).clone()
  }

  /// A file's content (copied).
  pub fn get(&self, name: &str) -> Option<Vec<u8>> {
    self
      .files
      .read()
      .unwrap_or_else(PoisonError::into_inner)
      .get(name)
      .map(<[u8]>::to_vec)
  }

  /// Adds or replaces a file.
  pub fn insert(&self, name: impl Into<String>, bytes: Vec<u8>) {
    self
      .files
      .write()
      .unwrap_or_else(PoisonError::into_inner)
      .insert(name, bytes);
  }

  /// Adds a file unless one of that name exists; `false` when a file of that name has other content (nothing changes).
  /// One write lock, no copy of the stored bytes.
  pub fn insert_if_absent_or_equal(&self, name: &str, bytes: Vec<u8>) -> bool {
    let mut files = self.files.write().unwrap_or_else(PoisonError::into_inner);
    match files.get(name) {
      Some(existing) => existing == bytes.as_slice(),
      None => {
        files.insert(name, bytes);
        true
      }
    }
  }

  /// Whether a file of that name exists with exactly this content.
  pub fn holds(&self, name: &str, bytes: &[u8]) -> Option<bool> {
    let files = self.files.read().unwrap_or_else(PoisonError::into_inner);
    files.get(name).map(|existing| existing == bytes)
  }

  /// The number of files.
  pub fn len(&self) -> usize {
    self.files.read().unwrap_or_else(PoisonError::into_inner).len()
  }

  /// Whether there are no files.
  pub fn is_empty(&self) -> bool {
    self.len() == 0
  }

  /// The files `document` refers to (for `Project::assets` when saving; the bytes are shared, not copied); files it does not need are left out, and a
  /// file it needs but the store lacks is simply absent (the writer reports it).
  pub fn for_document(&self, document: &Document) -> Assets {
    let all = self.snapshot();
    let mut needed = Assets::new();
    for name in document.referenced_assets() {
      if let Some(bytes) = all.share(name) {
        needed.insert_shared(name, bytes);
      }
    }
    needed
  }
}

impl AssetSource for AssetStore {
  fn read(&self, name: &str) -> Result<Vec<u8>, String> {
    self
      .get(name)
      .ok_or_else(|| format!("the project has no embedded file '{name}'"))
  }

  /// Parses outside the lock, so a long parse never blocks an import.
  fn read_mesh(&self, name: &str) -> Result<MeshData, String> {
    let bytes = self.read(name)?;
    read_mesh_asset(name, &bytes)
  }
}
