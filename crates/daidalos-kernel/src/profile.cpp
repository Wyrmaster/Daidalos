// Planar profile curves, wires and faces.
#include "daidalos-kernel/src/internal.h"

#include <algorithm>
#include <vector>

#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Circle.hxx>
#include <Geom2d_Ellipse.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <GeomAPI.hxx>
#include <GCE2d_MakeArcOfCircle.hxx>
#include <GCE2d_MakeSegment.hxx>
#include <gp_Ax2d.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>
#include <BRepLib.hxx>
#include <GProp_GProps.hxx>
#include <ShapeAnalysis.hxx>
#include <TColgp_Array1OfPnt2d.hxx>
#include <TColgp_HArray1OfPnt2d.hxx>
#include <TColStd_Array1OfInteger.hxx>
#include <TColStd_Array1OfReal.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Wire.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

// Vertices of profile curves are widened to this tolerance (mm) so that the ends of consecutive curves that were
// computed independently (for example by a sketch solver) still join into one wire.
constexpr double kGapTolerance = 1e-6;

// Distance (mm) a wire may deviate from its plane.
constexpr double kPlaneTolerance = 1e-6;

// Points checked on every edge when testing that a wire lies on a plane.
constexpr int kPlaneSamples = 16;

// Largest number of points of one spline, mirrored by MAX_SPLINE_POINTS in Rust.
constexpr std::size_t kMaxSplinePoints = 100000;

// Largest B-spline degree OCCT supports.
constexpr std::uint32_t kMaxDegree = 25;

// Relative size of the cross product below which three points count as collinear.
constexpr double kCollinearTolerance = 1e-9;

constexpr double kQuarterTurn = kFullTurn / 4.0;

void require_count(const rust::Vec<double> &values, std::size_t expected, const char *name) {
  if (values.size() != expected) {
    throw std::invalid_argument(std::string(name) + " has the wrong number of values");
  }
}

gp_Pnt2d point_at(const CurveSpec &spec, std::size_t index) {
  const double x = spec.points[2 * index];
  const double y = spec.points[2 * index + 1];
  require_coordinate(x, "profile coordinate");
  require_coordinate(y, "profile coordinate");
  return gp_Pnt2d(x, y);
}

gp_Pln to_plane(const PlaneSpec &spec) {
  const gp_Pnt origin = to_point(spec.origin, "plane origin");
  const gp_Dir normal = to_direction(spec.normal, "plane normal");
  const gp_Dir x_dir = to_direction(spec.x_dir, "plane x direction");
  if (normal.IsParallel(x_dir, kAngularTolerance)) {
    throw std::invalid_argument("plane x direction must not be parallel to its normal");
  }
  return gp_Pln(gp_Ax3(origin, normal, x_dir));
}

Handle(Geom2d_Curve) line_curve(const CurveSpec &spec) {
  require_count(spec.points, 4, "line");
  const gp_Pnt2d start = point_at(spec, 0);
  const gp_Pnt2d end = point_at(spec, 1);
  if (start.Distance(end) < kMinSize) {
    throw std::invalid_argument("line has zero length");
  }
  return GCE2d_MakeSegment(start, end).Value();
}

Handle(Geom2d_Curve) arc_curve(const CurveSpec &spec, double start_angle, double end_angle) {
  require_positive(spec.numbers[0], "circle radius");
  const gp_Ax2d axis(point_at(spec, 0), gp_Dir2d(1.0, 0.0));
  Handle(Geom2d_Circle) circle = new Geom2d_Circle(axis, spec.numbers[0]);
  return new Geom2d_TrimmedCurve(circle, start_angle, end_angle);
}

Handle(Geom2d_Curve) circle_curve(const CurveSpec &spec) {
  require_count(spec.points, 2, "circle centre");
  require_count(spec.numbers, 1, "circle");
  return arc_curve(spec, 0.0, kFullTurn);
}

// Counter-clockwise arc from start to end angle. Equal angles (modulo a full turn) give the full circle.
Handle(Geom2d_Curve) angled_arc_curve(const CurveSpec &spec) {
  require_count(spec.points, 2, "arc centre");
  require_count(spec.numbers, 3, "arc");
  require_finite(spec.numbers[1], "arc start angle");
  require_finite(spec.numbers[2], "arc end angle");
  double sweep = std::fmod(spec.numbers[2] - spec.numbers[1], kFullTurn);
  if (sweep < 0.0) {
    sweep += kFullTurn;
  }
  if (sweep < kAngularTolerance) {
    throw std::invalid_argument("arc has no sweep (start and end angle are equal); use a circle for a full turn");
  }
  return arc_curve(spec, spec.numbers[1], spec.numbers[1] + sweep);
}

Handle(Geom2d_Curve) three_point_arc_curve(const CurveSpec &spec) {
  require_count(spec.points, 6, "three-point arc");
  const gp_Pnt2d start = point_at(spec, 0);
  const gp_Pnt2d mid = point_at(spec, 1);
  const gp_Pnt2d end = point_at(spec, 2);
  const gp_Vec2d first(start, mid);
  const gp_Vec2d second(start, end);
  if (std::fabs(first.Crossed(second)) <= kCollinearTolerance * first.Magnitude() * second.Magnitude()) {
    throw std::invalid_argument("the three points of the arc are collinear or coincide");
  }
  GCE2d_MakeArcOfCircle maker(start, mid, end);
  if (!maker.IsDone()) {
    throw std::invalid_argument("the three points of the arc are collinear or coincide");
  }
  return maker.Value();
}

Handle(Geom2d_Curve) ellipse_curve(const CurveSpec &spec) {
  require_count(spec.points, 2, "ellipse centre");
  require_count(spec.numbers, 3, "ellipse");
  double major = spec.numbers[0];
  double minor = spec.numbers[1];
  double rotation = spec.numbers[2];
  require_positive(major, "ellipse major radius");
  require_positive(minor, "ellipse minor radius");
  require_finite(rotation, "ellipse rotation");
  if (minor > major) { // OCCT wants the major axis first: swap the radii and turn the ellipse a quarter
    std::swap(major, minor);
    rotation += kQuarterTurn;
  }
  const gp_Ax2d axis(point_at(spec, 0), gp_Dir2d(std::cos(rotation), std::sin(rotation)));
  Handle(Geom2d_Ellipse) ellipse = new Geom2d_Ellipse(axis, major, minor);
  return new Geom2d_TrimmedCurve(ellipse, 0.0, kFullTurn);
}

void require_spline_size(std::size_t points) {
  if (points > kMaxSplinePoints) {
    throw std::invalid_argument("a spline may have at most 100000 points");
  }
}

Handle(Geom2d_Curve) fit_spline_curve(const CurveSpec &spec) {
  const std::size_t count = spec.points.size() / 2;
  if (spec.points.size() % 2 != 0 || count < 2) {
    throw std::invalid_argument("a fit-point spline needs at least two points");
  }
  require_spline_size(count);
  Handle(TColgp_HArray1OfPnt2d) points = new TColgp_HArray1OfPnt2d(1, static_cast<int>(count));
  for (std::size_t i = 0; i < count; ++i) {
    points->SetValue(static_cast<int>(i) + 1, point_at(spec, i));
    if (i > 0 && point_at(spec, i - 1).Distance(point_at(spec, i)) < kGapTolerance) {
      throw std::invalid_argument("two consecutive spline points coincide");
    }
  }
  Geom2dAPI_Interpolate interpolation(points, spec.closed, kGapTolerance);
  interpolation.Perform();
  if (!interpolation.IsDone()) {
    throw std::invalid_argument("the spline cannot pass through these points (duplicate or too close points?)");
  }
  return interpolation.Curve();
}

// Knot vector of a clamped uniform B-spline (full vector, with repeated knots).
std::vector<double> uniform_knots(std::size_t poles, std::size_t degree) {
  std::vector<double> knots(degree + 1, 0.0);
  for (std::size_t i = 1; i + degree < poles; ++i) {
    knots.push_back(static_cast<double>(i));
  }
  knots.insert(knots.end(), degree + 1, static_cast<double>(poles - degree));
  return knots;
}

struct KnotArrays {
  std::vector<double> values;
  std::vector<int> multiplicities;
};

void require_clamped(const KnotArrays &arrays, std::size_t degree) {
  const int ends = static_cast<int>(degree) + 1;
  if (arrays.values.size() < 2 || arrays.multiplicities.front() != ends || arrays.multiplicities.back() != ends) {
    throw std::invalid_argument("the knot vector must be clamped (first and last knot repeated degree + 1 times)");
  }
}

// Turns a full knot vector into distinct knots with multiplicities; throws when it is not a clamped, non-decreasing
// vector of the right length.
KnotArrays compress_knots(const std::vector<double> &knots, std::size_t poles, std::size_t degree) {
  if (knots.size() != poles + degree + 1) {
    throw std::invalid_argument("the knot vector must have poles + degree + 1 values");
  }
  KnotArrays arrays;
  for (std::size_t i = 0; i < knots.size(); ++i) {
    require_finite(knots[i], "knot");
    if (i > 0 && knots[i] < knots[i - 1]) {
      throw std::invalid_argument("the knot vector must not decrease");
    }
    if (i > 0 && knots[i] - arrays.values.back() < 1e-12) {
      ++arrays.multiplicities.back();
    } else {
      arrays.values.push_back(knots[i]);
      arrays.multiplicities.push_back(1);
    }
  }
  require_clamped(arrays, degree);
  return arrays;
}

TColStd_Array1OfReal real_array(const std::vector<double> &values) {
  TColStd_Array1OfReal array(1, static_cast<int>(values.size()));
  for (std::size_t i = 0; i < values.size(); ++i) {
    array.SetValue(static_cast<int>(i) + 1, values[i]);
  }
  return array;
}

TColStd_Array1OfInteger integer_array(const std::vector<int> &values) {
  TColStd_Array1OfInteger array(1, static_cast<int>(values.size()));
  for (std::size_t i = 0; i < values.size(); ++i) {
    array.SetValue(static_cast<int>(i) + 1, values[i]);
  }
  return array;
}

std::vector<double> weights_of(const CurveSpec &spec, std::size_t poles) {
  if (spec.weights.empty()) {
    return {};
  }
  if (spec.weights.size() != poles) {
    throw std::invalid_argument("a weight is needed for every control point");
  }
  std::vector<double> weights(spec.weights.begin(), spec.weights.end());
  for (double weight : weights) {
    require_positive(weight, "spline weight");
  }
  return weights;
}

Handle(Geom2d_Curve) control_spline_curve(const CurveSpec &spec) {
  const std::size_t poles = spec.points.size() / 2;
  const std::size_t degree = spec.degree;
  require_spline_size(poles);
  if (spec.points.size() % 2 != 0 || degree < 1 || degree > kMaxDegree || poles < degree + 1) {
    throw std::invalid_argument("a spline of degree d (1 to 25) needs at least d + 1 control points");
  }
  TColgp_Array1OfPnt2d pole_array(1, static_cast<int>(poles));
  for (std::size_t i = 0; i < poles; ++i) {
    pole_array.SetValue(static_cast<int>(i) + 1, point_at(spec, i));
  }
  const std::vector<double> given(spec.knots.begin(), spec.knots.end());
  const KnotArrays knots = compress_knots(given.empty() ? uniform_knots(poles, degree) : given, poles, degree);
  const TColStd_Array1OfReal knot_values = real_array(knots.values);
  const TColStd_Array1OfInteger knot_mults = integer_array(knots.multiplicities);
  const std::vector<double> weights = weights_of(spec, poles);
  if (weights.empty()) {
    return new Geom2d_BSplineCurve(pole_array, knot_values, knot_mults, static_cast<int>(degree));
  }
  return new Geom2d_BSplineCurve(pole_array, real_array(weights), knot_values, knot_mults, static_cast<int>(degree));
}

Handle(Geom2d_Curve) make_curve(const CurveSpec &spec) {
  switch (spec.kind) {
  case CurveKind::Line:
    return line_curve(spec);
  case CurveKind::Circle:
    return circle_curve(spec);
  case CurveKind::Arc:
    return angled_arc_curve(spec);
  case CurveKind::ThreePointArc:
    return three_point_arc_curve(spec);
  case CurveKind::Ellipse:
    return ellipse_curve(spec);
  case CurveKind::FitSpline:
    return fit_spline_curve(spec);
  case CurveKind::ControlSpline:
    return control_spline_curve(spec);
  default:
    throw std::invalid_argument("unknown curve kind");
  }
}

void widen_vertices(const TopoDS_Edge &edge) {
  BRep_Builder builder;
  for (TopExp_Explorer vertices(edge, TopAbs_VERTEX); vertices.More(); vertices.Next()) {
    builder.UpdateVertex(TopoDS::Vertex(vertices.Current()), kGapTolerance);
  }
}

TopoDS_Edge make_edge(const gp_Pln &plane, const CurveSpec &spec) {
  const Handle(Geom_Curve) curve = GeomAPI::To3d(make_curve(spec), plane);
  BRepBuilderAPI_MakeEdge maker(curve, curve->FirstParameter(), curve->LastParameter());
  TopoDS_Edge edge = TopoDS::Edge(finished(maker, "edge"));
  widen_vertices(edge);
  return edge;
}

std::string failure_of(BRepBuilderAPI_WireError error) {
  switch (error) {
  case BRepBuilderAPI_DisconnectedWire:
    return "does not connect to the previous curves (gap larger than 1e-6 mm, or the curves are out of order)";
  case BRepBuilderAPI_NonManifoldWire:
    return "meets the previous curves at a point where the outline would branch";
  default:
    return "cannot be added to the wire";
  }
}

void require_closed(const TopoDS_Wire &wire, const char *name) {
  if (!BRep_Tool::IsClosed(wire)) {
    throw std::runtime_error(std::string(name) + " is open: its curves do not form a closed loop");
  }
}

// True when `point` is within kPlaneTolerance of `plane`.
bool on_plane(const gp_Pln &plane, const gp_Pnt &point) {
  return plane.Distance(point) <= kPlaneTolerance;
}

bool edge_on_plane(const gp_Pln &plane, const TopoDS_Edge &edge) {
  BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  for (int i = 0; i <= kPlaneSamples; ++i) {
    const double parameter = first + (last - first) * i / kPlaneSamples;
    if (!on_plane(plane, curve.Value(parameter))) {
      return false;
    }
  }
  return true;
}

void require_on_plane(const gp_Pln &plane, const TopoDS_Wire &wire, const char *name) {
  for (TopExp_Explorer edges(wire, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (!edge_on_plane(plane, TopoDS::Edge(edges.Current()))) {
      throw std::invalid_argument(std::string(name) + " is not planar or does not lie on the sketch plane");
    }
  }
}

TopoDS_Wire require_wire(const OcctShape &shape, const char *name) {
  if (shape.shape.IsNull() || shape.shape.ShapeType() != TopAbs_WIRE) {
    throw std::invalid_argument(std::string(name) + " must be a wire");
  }
  return TopoDS::Wire(shape.shape);
}

// Verifies a finished face: valid topology (no self-intersection, holes inside the outline) and a real area.
TopoDS_Face checked_face(const TopoDS_Face &face) {
  if (!BRepCheck_Analyzer(face).IsValid()) {
    throw std::runtime_error("the profile is invalid: its curves intersect themselves or each other, or a hole "
                             "is not inside the outline");
  }
  GProp_GProps properties;
  BRepGProp::SurfaceProperties(face, properties);
  if (properties.Mass() < kMinSize * kMinSize) {
    throw std::runtime_error("the profile has no area");
  }
  return face;
}

// The hole wire with the winding that cuts a hole (clockwise seen against the plane normal).
TopoDS_Wire wound_as_hole(const gp_Pln &plane, const TopoDS_Wire &wire) {
  const TopoDS_Face probe = BRepBuilderAPI_MakeFace(plane, wire, false).Face();
  return ShapeAnalysis::IsOuterBound(probe) ? TopoDS::Wire(wire.Reversed()) : wire;
}

// Adds curve number `number` (1-based, for messages) to the wire being built.
void add_curve(BRepBuilderAPI_MakeWire &maker, const gp_Pln &plane, const CurveSpec &curve, std::uint32_t number) {
  try {
    maker.Add(make_edge(plane, curve));
  } catch (const std::invalid_argument &error) {
    throw std::invalid_argument("curve " + std::to_string(number) + ": " + error.what());
  }
  if (!maker.IsDone()) {
    throw std::runtime_error("curve " + std::to_string(number) + " " + failure_of(maker.Error()));
  }
}

} // namespace

std::unique_ptr<OcctShape> start_wire(const PlaneSpec &plane_spec, const CurveSpec &curve) {
  return guarded([&] {
    BRepBuilderAPI_MakeWire maker;
    add_curve(maker, to_plane(plane_spec), curve, 1);
    return wrap(finished(maker, "wire"));
  });
}

std::unique_ptr<OcctShape> extend_wire(const PlaneSpec &plane_spec, const OcctShape &wire, const CurveSpec &curve,
                                       std::uint32_t number) {
  return guarded([&] {
    BRepBuilderAPI_MakeWire maker(require_wire(wire, "the wire"));
    add_curve(maker, to_plane(plane_spec), curve, number);
    return wrap(finished(maker, "wire"));
  });
}

std::unique_ptr<OcctShape> make_face(const PlaneSpec &plane_spec, const OcctShape &outer) {
  return guarded([&] {
    const gp_Pln plane = to_plane(plane_spec);
    const TopoDS_Wire wire = require_wire(outer, "the outline");
    require_closed(wire, "the outline");
    require_on_plane(plane, wire, "the outline");
    BRepBuilderAPI_MakeFace maker(plane, wire, true);
    return wrap(checked_face(TopoDS::Face(finished(maker, "face"))));
  });
}

std::unique_ptr<OcctShape> add_face_hole(const OcctShape &face, const OcctShape &hole) {
  return guarded([&] {
    const TopoDS_Face base = require_face(face, "the profile");
    const TopoDS_Wire wire = require_wire(hole, "a hole");
    require_closed(wire, "a hole");
    require_on_plane(BRepAdaptor_Surface(base).Plane(), wire, "a hole");
    BRepBuilderAPI_MakeFace maker(base);
    maker.Add(wound_as_hole(BRepAdaptor_Surface(base).Plane(), wire));
    const TopoDS_Face extended = TopoDS::Face(finished(maker, "face with hole"));
    for (TopExp_Explorer edges(wire, TopAbs_EDGE); edges.More(); edges.Next()) {
      BRepLib::BuildPCurveForEdgeOnPlane(TopoDS::Edge(edges.Current()), extended);
    }
    return wrap(checked_face(extended));
  });
}

} // namespace daidalos
