//! The raw `cxx` bridge to the C++ shim. Private to the crate: use the safe types in `shape` and `lock`.

#[cxx::bridge(namespace = "daidalos")]
pub(crate) mod ffi {
  /// Axis-aligned bounding box as returned by OCCT.
  #[derive(Debug, Clone, Copy)]
  struct Bounds {
    min_x: f64,
    min_y: f64,
    min_z: f64,
    max_x: f64,
    max_y: f64,
    max_z: f64,
  }

  /// A plane: origin, x direction (in the plane) and normal.
  #[derive(Debug, Clone, Copy)]
  struct PlaneSpec {
    origin: [f64; 3],
    x_dir: [f64; 3],
    normal: [f64; 3],
  }

  /// A line (an axis, or the normal line of a mirror plane): a point and a direction.
  #[derive(Debug, Clone, Copy)]
  struct AxisSpec {
    origin: [f64; 3],
    direction: [f64; 3],
  }

  #[derive(Debug, Clone, Copy)]
  enum CurveKind {
    Line,
    Circle,
    Arc,
    ThreePointArc,
    Ellipse,
    FitSpline,
    ControlSpline,
  }

  /// A planar curve in plane coordinates. The meaning of `points` (x, y pairs) and `numbers` depends on `kind`, see
  /// `ProfileCurve::to_spec` in `profile.rs`.
  #[derive(Debug, Clone)]
  struct CurveSpec {
    kind: CurveKind,
    points: Vec<f64>,
    numbers: Vec<f64>,
    knots: Vec<f64>,
    weights: Vec<f64>,
    degree: u32,
    closed: bool,
  }

  #[derive(Debug, Clone, Copy)]
  enum BooleanKind {
    Fuse,
    Cut,
    Common,
  }

  /// A rotation about an axis (skipped when the angle is 0) followed by a translation.
  #[derive(Debug, Clone, Copy)]
  struct MoveSpec {
    translation: [f64; 3],
    rotation_origin: [f64; 3],
    rotation_axis: [f64; 3],
    rotation_angle: f64,
  }

  unsafe extern "C++" {
    include!("daidalos-kernel/src/bridge.h");

    type OcctShape;
    type OcctShapeList;

    fn make_box(dx: f64, dy: f64, dz: f64) -> Result<UniquePtr<OcctShape>>;
    fn make_cylinder(radius: f64, height: f64) -> Result<UniquePtr<OcctShape>>;

    fn shape_volume(shape: &OcctShape) -> Result<f64>;
    fn shape_area(shape: &OcctShape) -> Result<f64>;
    fn shape_bounds(shape: &OcctShape) -> Result<Bounds>;

    fn start_wire(plane: &PlaneSpec, curve: &CurveSpec) -> Result<UniquePtr<OcctShape>>;
    fn extend_wire(plane: &PlaneSpec, wire: &OcctShape, curve: &CurveSpec, number: u32)
    -> Result<UniquePtr<OcctShape>>;
    fn make_face(plane: &PlaneSpec, outer: &OcctShape) -> Result<UniquePtr<OcctShape>>;
    fn add_face_hole(face: &OcctShape, hole: &OcctShape) -> Result<UniquePtr<OcctShape>>;

    fn extrude_face(profile: &OcctShape, distance: f64, symmetric: bool) -> Result<UniquePtr<OcctShape>>;
    fn revolve_face(profile: &OcctShape, axis: &AxisSpec, angle: f64) -> Result<UniquePtr<OcctShape>>;
    fn new_shape_list() -> Result<UniquePtr<OcctShapeList>>;
    fn shape_list_add(list: Pin<&mut OcctShapeList>, shape: &OcctShape) -> Result<()>;
    fn fuse_many(list: &OcctShapeList) -> Result<UniquePtr<OcctShape>>;
    fn combine_shapes(target: &OcctShape, tool: &OcctShape, kind: BooleanKind) -> Result<UniquePtr<OcctShape>>;

    fn move_shape(shape: &OcctShape, movement: &MoveSpec) -> Result<UniquePtr<OcctShape>>;
    fn scale_shape(shape: &OcctShape, cx: f64, cy: f64, cz: f64, factor: f64) -> Result<UniquePtr<OcctShape>>;
    fn mirror_shape(shape: &OcctShape, plane: &AxisSpec) -> Result<UniquePtr<OcctShape>>;
  }
}
