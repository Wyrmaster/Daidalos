//! Grouping of bodies for export. There is no mesh boolean: a group is a list of meshes, and merging only appends
//! them.

use std::sync::Arc;

use super::data::{MAX_MESH_TRIANGLES, MAX_MESH_VERTICES, MeshData, MeshError, MeshResult};
use crate::document::{BodyId, Document};

/// The bodies chosen for one export, in the order they are written.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportGroup {
  /// The bodies.
  pub bodies: Vec<BodyId>,
}

impl ExportGroup {
  /// A group of the given bodies.
  pub fn new(bodies: Vec<BodyId>) -> Self {
    Self { bodies }
  }

  /// All visible bodies of the document, in document order.
  pub fn visible(document: &Document) -> Self {
    Self {
      bodies: document
        .bodies()
        .iter()
        .filter(|body| body.visible)
        .map(|body| body.id)
        .collect(),
    }
  }
}

/// Where the triangles of an export part come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportSource {
  /// A solid, tessellated with a quality preset.
  Solid,
  /// An imported mesh body, exported as it is.
  Mesh,
}

/// One body of an export.
#[derive(Debug, Clone)]
pub struct ExportPart {
  /// The body.
  pub body: BodyId,
  /// The name of the body (for the object name in 3MF).
  pub name: String,
  /// Solid or mesh body.
  pub source: ExportSource,
  /// The triangles in mm.
  pub mesh: Arc<MeshData>,
}

/// The meshes of an export group, one part per body.
#[derive(Debug, Clone, Default)]
pub struct ExportList {
  /// The parts in the order of the group.
  pub parts: Vec<ExportPart>,
}

impl ExportList {
  /// The total number of triangles.
  pub fn triangle_count(&self) -> usize {
    self.parts.iter().map(|part| part.mesh.triangle_count()).sum()
  }

  /// The names of the parts that are not closed (open or non-manifold edges): the export dialog warns about them
  /// (AC-7.3).
  pub fn open_parts(&self) -> Vec<&str> {
    self
      .parts
      .iter()
      .filter(|part| !part.mesh.topology().is_watertight())
      .map(|part| part.name.as_str())
      .collect()
  }

  /// All parts appended into one mesh (for a format with a single object such as STL). Nothing is joined: the
  /// parts keep their own vertices. Fails above the mesh limits.
  pub fn merged(&self) -> MeshResult<MeshData> {
    let vertices: usize = self.parts.iter().map(|part| part.mesh.vertex_count()).sum();
    if vertices > MAX_MESH_VERTICES {
      return Err(MeshError::TooManyVertices {
        count: vertices,
        limit: MAX_MESH_VERTICES,
      });
    }
    if self.triangle_count() > MAX_MESH_TRIANGLES {
      return Err(MeshError::TooManyTriangles {
        count: self.triangle_count(),
        limit: MAX_MESH_TRIANGLES,
      });
    }
    let mut positions = Vec::with_capacity(vertices);
    let mut indices = Vec::with_capacity(self.triangle_count() * 3);
    for part in &self.parts {
      let offset = positions.len() as u32;
      positions.extend_from_slice(part.mesh.positions());
      indices.extend(part.mesh.indices().iter().map(|index| index + offset));
    }
    MeshData::new(positions, indices)
  }
}
