//! Mesh bodies (T-18): triangle meshes without B-rep, from imported STL and 3MF files.
//!
//! - [`MeshData`]: validated positions and indices (always in mm inside the model), normals on demand.
//! - `measure`: bounding box, surface area, signed volume (divergence theorem) and the edge check that finds open and
//!   non-manifold edges ([`MeshMeasure`], [`MeshTopology`]).
//! - `transform`: move, rotate, scale and unit conversion; every result is validated again.
//! - `export`: [`ExportGroup`] and [`ExportList`], the grouping of bodies for export. There is no mesh boolean: a
//!   group is only a list of meshes (and [`ExportList::merged`] appends them into one).

mod data;
mod export;
mod measure;
mod transform;

pub use data::{MAX_COORDINATE, MAX_MESH_TRIANGLES, MAX_MESH_VERTICES, MeshData, MeshError, MeshResult};
pub use export::{ExportGroup, ExportList, ExportPart, ExportSource};
pub use measure::{MeshMeasure, MeshTopology};
