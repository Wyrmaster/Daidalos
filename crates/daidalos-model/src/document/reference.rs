//! References from a step to the things it works on. Face and edge references are placeholders until T-15 fills in
//! the matching rules; their stored form is final enough for files.

use serde::{Deserialize, Serialize};

use super::ids::StepId;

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

/// What to compare when the key of a face or edge stops matching: where it is and how big it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeometryHint {
  /// Centroid in mm.
  pub centroid: [f64; 3],
  /// Area (faces, mm squared) or length (edges, mm).
  pub measure: f64,
  /// Normal of a planar face.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub normal: Option<[f64; 3]>,
}

/// A face of the result of a step: the creating step and its key, with the geometry to fall back on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceRef {
  /// The step whose result the face belongs to.
  pub step: StepId,
  /// The step-local key (T-15 defines how it is made).
  pub key: String,
  /// The fallback used when the key no longer matches.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub hint: Option<GeometryHint>,
}

/// An edge; same shape as [`FaceRef`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeRef {
  /// The step whose result the edge belongs to.
  pub step: StepId,
  /// The step-local key.
  pub key: String,
  /// The fallback used when the key no longer matches.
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
