//! Mesh bodies in the rebuild: loaded once from the asset source, converted to mm, and passed from step to step so
//! move and scale steps can place them.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::assets::AssetSource;
use crate::document::{BodyId, BodyKind, Document, MeshBody};
use crate::mesh::MeshData;

/// The mesh bodies at one point of the timeline (shared, like [`BodySet`](super::BodySet)).
pub type MeshSet = BTreeMap<BodyId, Arc<MeshData>>;

/// A mesh body that could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshProblem {
  /// The body.
  pub body: BodyId,
  /// What is wrong.
  pub message: String,
}

/// What identifies the meshes of a document: when it changes, the cache is dropped and the meshes are read again.
pub type MeshKey = Vec<(BodyId, MeshBody)>;

/// The mesh bodies as the first step sees them.
#[derive(Debug, Default)]
pub struct MeshSeed {
  /// The meshes that were loaded, in mm.
  pub meshes: MeshSet,
  /// The ones that were not.
  pub problems: Vec<MeshProblem>,
}

/// The mesh records of a document.
pub fn key_of(document: &Document) -> MeshKey {
  document
    .bodies()
    .iter()
    .filter_map(|body| match &body.kind {
      BodyKind::Mesh { mesh } => Some((body.id, mesh.clone())),
      BodyKind::Solid { .. } => None,
    })
    .collect()
}

/// Reads the meshes of the key. A mesh whose counts differ from the record (the file changed behind the document)
/// is a problem, not a silent replacement.
pub fn load(key: &MeshKey, assets: Option<&dyn AssetSource>) -> MeshSeed {
  let mut seed = MeshSeed::default();
  for (body, record) in key {
    match load_one(record, assets) {
      Ok(mesh) => {
        seed.meshes.insert(*body, Arc::new(mesh));
      }
      Err(message) => seed.problems.push(MeshProblem { body: *body, message }),
    }
  }
  seed
}

fn load_one(record: &MeshBody, assets: Option<&dyn AssetSource>) -> Result<MeshData, String> {
  let source = assets.ok_or_else(|| "there is no source for embedded files".to_string())?;
  let mesh = source
    .read_mesh(&record.asset)
    .map_err(|message| format!("cannot read '{}': {message}", record.asset))?;
  if mesh.vertex_count() as u64 != record.vertices || mesh.triangle_count() as u64 != record.triangles {
    return Err(format!(
      "'{}' has {} vertices and {} triangles, the document says {} and {}",
      record.asset,
      mesh.vertex_count(),
      mesh.triangle_count(),
      record.vertices,
      record.triangles
    ));
  }
  if record.hash != 0 && mesh.content_hash() != record.hash {
    return Err(format!(
      "'{}' has other content than when it was imported (hash differs)",
      record.asset
    ));
  }
  mesh.to_mm(record.unit).map_err(|error| error.to_string())
}
