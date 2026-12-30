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

  /// A scale about a centre with one factor per axis (x, y, z).
  #[derive(Debug, Clone, Copy)]
  struct AxisScaleSpec {
    centre: [f64; 3],
    factors: [f64; 3],
  }

  /// How a sweep orients the profile along the path.
  #[derive(Debug, Clone, Copy)]
  enum SweepFrame {
    Frenet,
    CorrectedFrenet,
    Fixed,
  }

  #[derive(Debug, Clone, Copy)]
  enum HoleKind {
    Simple,
    Counterbore,
    Countersink,
  }

  /// The tool of a hole: axis through `position` along `direction` (into the material), see `hole.rs`.
  #[derive(Debug, Clone, Copy)]
  struct HoleSpec {
    kind: HoleKind,
    position: [f64; 3],
    direction: [f64; 3],
    diameter: f64,
    head_diameter: f64,
    head_depth: f64,
    head_angle: f64,
    depth: f64,
  }

  #[derive(Debug, Clone, Copy)]
  enum SurfaceKind {
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    Other,
  }

  /// Geometric description of a face: surface type, area, centroid, outward normal in the middle of the face and, for
  /// planes, the x direction of the plane.
  #[derive(Debug, Clone, Copy)]
  struct FaceInfo {
    kind: SurfaceKind,
    area: f64,
    centroid: [f64; 3],
    normal: [f64; 3],
    x_dir: [f64; 3],
  }

  /// Geometric description of an edge.
  #[derive(Debug, Clone, Copy)]
  struct EdgeInfo {
    length: f64,
    degenerate: bool,
    centroid: [f64; 3],
    midpoint: [f64; 3],
    start: [f64; 3],
    end: [f64; 3],
  }

  /// Faces of every edge: the faces of edge `i` are `faces[starts[i]..starts[i + 1]]`.
  struct EdgeFaceMap {
    starts: Vec<u32>,
    faces: Vec<u32>,
  }

  /// Result of a distance query: the distance and the closest point on each shape.
  #[derive(Debug, Clone, Copy)]
  struct DistanceData {
    distance: f64,
    point_a: [f64; 3],
    point_b: [f64; 3],
  }

  /// Flat tessellation. `face_starts` has one more entry than there are faces (offsets into `indices`);
  /// `edge_starts` has one more entry than there are edges (offsets into the points of `edge_points`, 3 floats each).
  #[derive(Debug, Clone, Default)]
  struct MeshData {
    positions: Vec<f32>,
    normals: Vec<f32>,
    indices: Vec<u32>,
    face_starts: Vec<u32>,
    edge_points: Vec<f32>,
    edge_starts: Vec<u32>,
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

    fn shape_distance(first: &OcctShape, second: &OcctShape) -> Result<DistanceData>;
    fn point_distance(shape: &OcctShape, point: [f64; 3]) -> Result<DistanceData>;

    fn face_count(shape: &OcctShape) -> Result<u32>;
    fn edge_count(shape: &OcctShape) -> Result<u32>;
    fn face_info(shape: &OcctShape, index: u32) -> Result<FaceInfo>;
    fn edge_info(shape: &OcctShape, index: u32) -> Result<EdgeInfo>;
    fn edge_faces(shape: &OcctShape, index: u32) -> Result<Vec<u32>>;
    /// Flat records of `FACE_INFO_STRIDE` numbers (see `topology.rs`); a shared struct in a `Vec` trips a compiler
    /// warning in the generated code.
    fn face_infos(shape: &OcctShape) -> Result<Vec<f64>>;
    /// Flat records of `EDGE_INFO_STRIDE` numbers (see `topology.rs`).
    fn edge_infos(shape: &OcctShape) -> Result<Vec<f64>>;
    fn edge_face_map(shape: &OcctShape) -> Result<EdgeFaceMap>;

    fn sweep_profile(profile: &OcctShape, path: &OcctShape, frame: SweepFrame) -> Result<UniquePtr<OcctShape>>;
    fn loft_profiles(profiles: &OcctShapeList, ruled: bool) -> Result<UniquePtr<OcctShape>>;

    fn fillet_edges(shape: &OcctShape, edges: &[u32], radius: f64) -> Result<UniquePtr<OcctShape>>;
    fn chamfer_edges(shape: &OcctShape, edges: &[u32], distance: f64) -> Result<UniquePtr<OcctShape>>;
    fn shell_solid(shape: &OcctShape, faces: &[u32], thickness: f64) -> Result<UniquePtr<OcctShape>>;
    fn draft_faces(
      shape: &OcctShape,
      faces: &[u32],
      pull_direction: [f64; 3],
      angle: f64,
      neutral_origin: [f64; 3],
      neutral_normal: [f64; 3],
    ) -> Result<UniquePtr<OcctShape>>;
    fn make_hole_tool(spec: &HoleSpec) -> Result<UniquePtr<OcctShape>>;

    fn tessellate(shape: &OcctShape, deviation: f64, angle: f64) -> Result<MeshData>;

    fn shape_list_size(list: &OcctShapeList) -> usize;
    fn shape_list_get(list: &OcctShapeList, index: usize) -> Result<UniquePtr<OcctShape>>;
    fn read_step_file(path: &str) -> Result<UniquePtr<OcctShapeList>>;
    fn write_step_file(path: &str, shapes: &OcctShapeList) -> Result<()>;

    fn move_shape(shape: &OcctShape, movement: &MoveSpec) -> Result<UniquePtr<OcctShape>>;
    fn scale_shape(shape: &OcctShape, cx: f64, cy: f64, cz: f64, factor: f64) -> Result<UniquePtr<OcctShape>>;
    fn scale_axes_shape(shape: &OcctShape, scale: &AxisScaleSpec) -> Result<UniquePtr<OcctShape>>;
    fn mirror_shape(shape: &OcctShape, plane: &AxisSpec) -> Result<UniquePtr<OcctShape>>;
  }
}
