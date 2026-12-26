//! Bodies of the document.

use serde::{Deserialize, Serialize};

use super::ids::{BodyId, StepId};
use crate::expr::Unit;

/// A body without B-rep that was imported from STL or 3MF; it takes part in view, measure and export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshBody {
  /// The embedded original (`imports/<asset>`).
  pub asset: String,
  /// Number of vertices.
  pub vertices: u64,
  /// Number of triangles.
  pub triangles: u64,
  /// The unit of the file.
  pub unit: Unit,
  /// Hash of the mesh content (`MeshData::content_hash`); 0 when unknown. When set, the rebuild refuses a file whose
  /// content differs, and a re-import under the same name changes the cache key.
  #[serde(default, skip_serializing_if = "is_zero")]
  pub hash: u64,
}

fn is_zero(value: &u64) -> bool {
  *value == 0
}

/// Where a body comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BodyKind {
  /// A solid built by a step.
  Solid {
    /// The step that made it.
    created_by: StepId,
  },
  /// An imported mesh.
  Mesh {
    /// The mesh record.
    mesh: MeshBody,
  },
}

/// A body of the document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
  /// The id.
  pub id: BodyId,
  /// The name; unique among bodies.
  pub name: String,
  /// Where it comes from.
  pub kind: BodyKind,
  /// Whether it is shown.
  #[serde(default = "visible")]
  pub visible: bool,
}

fn visible() -> bool {
  true
}
