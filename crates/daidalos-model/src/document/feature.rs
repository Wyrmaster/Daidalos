//! The inputs of every kind of step. Numbers are expressions (see [`Expression`]) so a parameter can drive them;
//! the types hold no kernel handles and are read and written as JSON.

use serde::{Deserialize, Serialize};

use daidalos_sketch::SketchData;

use super::expression::Expression;
use super::ids::{BodyId, StepId};
use super::reference::{AxisRef, EdgeRef, FaceRef, PathRef, PlaneRef, ProfileRef};

/// What a feature does with the body it makes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Operation {
  /// The result is a body of its own.
  NewBody,
  /// Join the result to the target.
  Join {
    /// The target body.
    target: BodyId,
  },
  /// Cut the result out of the target.
  Cut {
    /// The target body.
    target: BodyId,
  },
  /// Keep the common part of the result and the target.
  Intersect {
    /// The target body.
    target: BodyId,
  },
}

/// A boolean operation of two bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BooleanOp {
  /// Union.
  Join,
  /// Target minus tools.
  Cut,
  /// Common part.
  Intersect,
}

/// How far an extrusion reaches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Extent {
  /// A distance along the profile normal.
  Distance {
    /// The distance (negative goes against the normal).
    distance: Expression,
  },
  /// Through everything.
  ThroughAll,
  /// Up to a face, a plane or a body.
  ToObject {
    /// What the extrusion ends at.
    target: ExtentTarget,
  },
}

/// What an extrusion can end at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExtentTarget {
  /// A face.
  Face {
    /// The face.
    face: FaceRef,
  },
  /// A plane.
  Plane {
    /// The plane.
    plane: PlaneRef,
  },
  /// A body.
  Body {
    /// The body.
    body: BodyId,
  },
}

/// How a sweep orients the profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SweepFrame {
  /// Frenet frame.
  Frenet,
  /// Corrected Frenet frame (the usual choice).
  CorrectedFrenet,
  /// The profile keeps its orientation.
  Fixed,
}

/// Smooth or ruled loft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoftMode {
  /// A smooth surface through the profiles.
  Smooth,
  /// Straight surfaces between neighbours.
  Ruled,
}

/// The head of a hole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HoleKind {
  /// A plain hole.
  Simple,
  /// A flat-bottomed widening.
  Counterbore {
    /// Diameter of the head.
    head_diameter: Expression,
    /// Depth of the head.
    head_depth: Expression,
  },
  /// A cone.
  Countersink {
    /// Diameter at the surface.
    head_diameter: Expression,
    /// Full cone angle.
    angle: Expression,
  },
}

/// How deep a hole goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HoleDepth {
  /// A distance from the surface.
  Distance {
    /// The depth.
    depth: Expression,
  },
  /// Through everything.
  Through,
}

/// A pattern of bodies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PatternKind {
  /// Copies along one or two directions.
  Rectangular {
    /// First direction.
    direction_a: AxisRef,
    /// Copies along it.
    count_a: Expression,
    /// Spacing along it.
    spacing_a: Expression,
    /// Second direction, if any.
    direction_b: Option<AxisRef>,
    /// Copies along it.
    count_b: Expression,
    /// Spacing along it.
    spacing_b: Expression,
  },
  /// Copies along a path of sketch curves.
  AlongPath {
    /// The path.
    path: PathRef,
    /// Number of copies.
    count: Expression,
    /// Length of the path the copies are spread over (the whole path when empty).
    distance: Option<Expression>,
  },
  /// Copies about an axis.
  Circular {
    /// The axis.
    axis: AxisRef,
    /// Number of copies.
    count: Expression,
    /// Angle they are spread over.
    angle: Expression,
  },
}

/// A construction plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlaneDefinition {
  /// Parallel to a plane at a distance.
  Offset {
    /// The base plane.
    base: PlaneRef,
    /// The distance along its normal.
    distance: Expression,
  },
  /// A plane turned about an axis.
  Angled {
    /// The base plane.
    base: PlaneRef,
    /// The axis.
    axis: AxisRef,
    /// The angle.
    angle: Expression,
  },
  /// Through three points.
  ThroughPoints {
    /// The points (x, y, z each).
    points: [[Expression; 3]; 3],
  },
}

/// A construction axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AxisDefinition {
  /// Through two points.
  ThroughPoints {
    /// The points (x, y, z each).
    points: [[Expression; 3]; 2],
  },
  /// Along a straight edge.
  Edge {
    /// The edge.
    edge: EdgeRef,
  },
}

/// A dimension of a sketch driven by an expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DimensionBinding {
  /// Index of the constraint in the sketch.
  pub constraint: usize,
  /// The expression that gives its value.
  pub expression: Expression,
}

/// A sketch on a plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchStep {
  /// The plane it lies on.
  pub plane: PlaneRef,
  /// The geometry and constraints.
  pub sketch: SketchData,
  /// Dimensions driven by expressions.
  #[serde(default)]
  pub bindings: Vec<DimensionBinding>,
  /// Edges of existing bodies projected into the sketch.
  #[serde(default)]
  pub projected_edges: Vec<EdgeRef>,
}

/// Extrude profiles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtrudeStep {
  /// The profiles.
  pub profiles: Vec<ProfileRef>,
  /// How far.
  pub extent: Extent,
  /// Half to each side.
  #[serde(default)]
  pub symmetric: bool,
  /// Against the profile normal (the sign of a distance is flipped); written only when set.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub reverse: bool,
  /// What to do with the result.
  pub operation: Operation,
}

/// Revolve profiles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevolveStep {
  /// The profiles.
  pub profiles: Vec<ProfileRef>,
  /// The axis.
  pub axis: AxisRef,
  /// The angle.
  pub angle: Expression,
  /// What to do with the result.
  pub operation: Operation,
}

/// Sweep a profile along a path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepStep {
  /// The profile.
  pub profile: ProfileRef,
  /// The path.
  pub path: PathRef,
  /// The orientation of the profile.
  pub frame: SweepFrame,
  /// What to do with the result.
  pub operation: Operation,
}

/// Loft through profiles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoftStep {
  /// The profiles in order.
  pub profiles: Vec<ProfileRef>,
  /// Smooth or ruled.
  pub mode: LoftMode,
  /// What to do with the result.
  pub operation: Operation,
}

/// Round or bevel edges (fillet and chamfer share the shape; the kind says which).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeDressUp {
  /// The body.
  pub body: BodyId,
  /// The edges.
  pub edges: Vec<EdgeRef>,
  /// Radius (fillet) or distance (chamfer).
  pub size: Expression,
}

/// Hollow out a body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShellStep {
  /// The body.
  pub body: BodyId,
  /// The faces that are removed.
  pub open_faces: Vec<FaceRef>,
  /// The wall thickness.
  pub thickness: Expression,
}

/// Holes on a face.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoleStep {
  /// The body.
  pub body: BodyId,
  /// The face the holes start on.
  pub face: FaceRef,
  /// Centres in the plane of the face (x, y).
  pub centers: Vec<[Expression; 2]>,
  /// Shaft diameter.
  pub diameter: Expression,
  /// The head. (Not called `kind`: that is the tag of the step.)
  pub head: HoleKind,
  /// The depth.
  pub depth: HoleDepth,
}

/// Tilt faces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftStep {
  /// The body.
  pub body: BodyId,
  /// The faces.
  pub faces: Vec<FaceRef>,
  /// The direction the body is pulled out of its mould.
  pub pull: AxisRef,
  /// The neutral plane.
  pub neutral_plane: PlaneRef,
  /// The draft angle.
  pub angle: Expression,
}

/// Mirror bodies about a plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MirrorStep {
  /// The bodies.
  pub bodies: Vec<BodyId>,
  /// Earlier feature steps that are mirrored (their result, not the body).
  #[serde(default)]
  pub features: Vec<StepId>,
  /// The mirror plane.
  pub plane: PlaneRef,
}

/// Repeat bodies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternStep {
  /// The bodies.
  pub bodies: Vec<BodyId>,
  /// Earlier feature steps that are repeated (their result, not the body).
  #[serde(default)]
  pub features: Vec<StepId>,
  /// The pattern.
  pub pattern: PatternKind,
}

/// Move and rotate bodies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveStep {
  /// The bodies.
  pub bodies: Vec<BodyId>,
  /// Translation (x, y, z).
  pub translation: [Expression; 3],
  /// Rotation about an axis, if any.
  pub rotation: Option<RotationSpec>,
  /// Make a copy instead of moving the original.
  #[serde(default)]
  pub copy: bool,
}

/// A rotation of a [`MoveStep`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotationSpec {
  /// The axis.
  pub axis: AxisRef,
  /// The angle.
  pub angle: Expression,
}

/// The point a [`ScaleStep`] keeps fixed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ScaleCentre {
  /// The coordinate origin (what steps from before this option did).
  #[default]
  Origin,
  /// The centre of the common bounding box of all bodies of the step.
  BodyCentre,
  /// The centre of a face.
  Face {
    /// The face.
    face: FaceRef,
  },
  /// A point (x, y, z), such as a vertex.
  Point {
    /// The coordinates.
    point: [Expression; 3],
  },
}

impl ScaleCentre {
  /// Whether this is the origin (not written to files, so old steps stay as they were).
  pub fn is_origin(&self) -> bool {
    matches!(self, Self::Origin)
  }
}

/// Scale bodies about a fixed point, by one factor or by one factor per axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScaleStep {
  /// The bodies.
  pub bodies: Vec<BodyId>,
  /// The factor (used when `factors` is `None`).
  pub factor: Expression,
  /// The point that stays where it is; a step from before this option loads as the origin.
  #[serde(default, skip_serializing_if = "ScaleCentre::is_origin")]
  pub centre: ScaleCentre,
  /// One factor for each of x, y and z; `None` is a uniform scale by `factor`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub factors: Option<[Expression; 3]>,
}

/// Combine bodies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CombineStep {
  /// The body that is kept.
  pub target: BodyId,
  /// The bodies combined into it.
  pub tools: Vec<BodyId>,
  /// How.
  pub operation: BooleanOp,
  /// Keep the tools as bodies.
  #[serde(default)]
  pub keep_tools: bool,
}

/// A construction plane step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionPlaneStep {
  /// How the plane is defined.
  pub definition: PlaneDefinition,
}

/// A construction axis step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionAxisStep {
  /// How the axis is defined.
  pub definition: AxisDefinition,
}

/// An imported STEP solid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportedStep {
  /// The name of the embedded file (`imports/<asset>`).
  pub asset: String,
  /// The body it makes.
  pub body: BodyId,
}
