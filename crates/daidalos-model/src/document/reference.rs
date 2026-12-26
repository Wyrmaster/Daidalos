//! References from a step to the things it works on. A face or edge reference is a step id, a key and a geometric
//! signature; `crate::naming` makes and resolves them.

use serde::{Deserialize, Serialize};

use super::ids::{BodyId, StepId};

/// One of the three planes through the origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginPlane {
  /// The plane of x and y.
  Xy,
  /// The plane of x and z.
  Xz,
  /// The plane of y and z.
  Yz,
}

/// One of the three axes through the origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginAxis {
  /// The x axis.
  X,
  /// The y axis.
  Y,
  /// The z axis.
  Z,
}

/// What kind of surface or curve a face or edge is. Matching never mixes kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeometryKind {
  /// A planar face.
  Plane,
  /// A cylindrical face.
  Cylinder,
  /// A conical face.
  Cone,
  /// A spherical face.
  Sphere,
  /// A toroidal face.
  Torus,
  /// Any other surface.
  Surface,
  /// A straight edge.
  Line,
  /// A curved edge.
  Curve,
}

/// The geometric signature of a face or edge, taken when the reference is made: where it is, how big, which way it
/// points and what kind it is. Resolution compares it with the faces or edges of the current body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeometryHint {
  /// Centroid in mm.
  pub centroid: [f64; 3],
  /// Area (faces, mm squared) or length (edges, mm).
  pub measure: f64,
  /// Unit normal of a planar face, or unit direction (start to end) of an edge that is not closed.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub normal: Option<[f64; 3]>,
  /// The kind of surface or curve; files from before T-15 have none and are matched without it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kind: Option<GeometryKind>,
}

/// A face of a body: the step whose result it belongs to, its key in the numbering of that result and the signature
/// to fall back on (see `crate::naming`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceRef {
  /// The step whose result the face belongs to.
  pub step: StepId,
  /// The key: `f` and the index of the face in the kernel's enumeration of the body (`f0`, `f12`).
  pub key: String,
  /// The body the face belongs to; without it the context decides (the body a feature works on) or all bodies of the
  /// step are searched.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub body: Option<BodyId>,
  /// The signature used to verify the key and as fallback when it no longer matches.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub hint: Option<GeometryHint>,
}

/// An edge; same shape as [`FaceRef`] (the key is `e` and the index).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeRef {
  /// The step whose result the edge belongs to.
  pub step: StepId,
  /// The key: `e` and the index of the edge in the kernel's enumeration of the body.
  pub key: String,
  /// The body the edge belongs to; see [`FaceRef::body`].
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub body: Option<BodyId>,
  /// The signature used to verify the key and as fallback when it no longer matches.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub hint: Option<GeometryHint>,
}

/// A profile of a sketch step, by the stable id the profile finder gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileRef {
  /// The sketch step.
  pub sketch: StepId,
  /// The profile id (`ProfileId::value`).
  pub profile: u64,
}

/// A path of sketch entities of one sketch step (for a sweep).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathRef {
  /// The sketch step.
  pub sketch: StepId,
  /// Entity indices of the curves in order.
  pub entities: Vec<usize>,
}

/// A plane to sketch on or to work from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlaneRef {
  /// An origin plane.
  Origin {
    /// Which one.
    plane: OriginPlane,
  },
  /// The result of a construction plane step.
  Construction {
    /// The step.
    step: StepId,
  },
  /// A planar face.
  Face {
    /// The face.
    face: FaceRef,
  },
}

/// An axis to turn about or to pull along.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AxisRef {
  /// An origin axis.
  Origin {
    /// Which one.
    axis: OriginAxis,
  },
  /// The result of a construction axis step.
  Construction {
    /// The step.
    step: StepId,
  },
  /// A straight edge.
  Edge {
    /// The edge.
    edge: EdgeRef,
  },
  /// A line of a sketch.
  SketchLine {
    /// The sketch step.
    sketch: StepId,
    /// Entity index of the line.
    entity: usize,
  },
}
