// Tessellation of a shape into triangles with normals, plus polylines for the edges.
#include "daidalos-kernel/src/internal.h"

#include <utility>
#include <vector>

#include <BRep_Tool.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <GCPnts_TangentialDeflection.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

// Largest number of triangles of one mesh (a mesh that fine would exhaust memory on the way to the GPU).
constexpr std::size_t kMaxTriangles = 5000000;

// Valid range of the angular deflection in radians.
constexpr double kMinAngle = 0.01;
constexpr double kMaxAngle = 1.5707963267948966;

// Smallest deviation relative to the bounding box diagonal; finer meshes are refused before meshing starts.
constexpr double kMinRelativeDeviation = 1e-5;

// Tolerance of the surface normal evaluation.
constexpr double kNormalResolution = 1e-9;

void push_vector(rust::Vec<float> &target, double x, double y, double z) {
  target.push_back(static_cast<float>(x));
  target.push_back(static_cast<float>(y));
  target.push_back(static_cast<float>(z));
}

// Unit normal of the surface at the parameter, flipped for reversed faces; false when it is not defined there.
bool surface_normal(const BRepAdaptor_Surface &surface, const gp_Pnt2d &uv, bool reversed, gp_Dir &normal) {
  BRepLProp_SLProps properties(surface, uv.X(), uv.Y(), 1, kNormalResolution);
  if (!properties.IsNormalDefined()) {
    return false;
  }
  normal = properties.Normal();
  if (reversed) {
    normal.Reverse();
  }
  return true;
}

// Normal of the triangle (a, b, c) scaled by its area, as the fallback for vertices without a surface normal.
gp_Vec triangle_normal(const gp_Pnt &a, const gp_Pnt &b, const gp_Pnt &c) {
  return gp_Vec(a, b).Crossed(gp_Vec(a, c));
}

struct FaceMesher {
  MeshData &data;
  Handle(Poly_Triangulation) triangulation;
  gp_Trsf transformation;
  BRepAdaptor_Surface surface;
  bool reversed;
  std::uint32_t base;

  FaceMesher(MeshData &mesh, const TopoDS_Face &face, const Handle(Poly_Triangulation) & triangles,
             const TopLoc_Location &location)
      : data(mesh), triangulation(triangles), transformation(location.Transformation()), surface(face, false),
        reversed(face.Orientation() == TopAbs_REVERSED), base(static_cast<std::uint32_t>(mesh.positions.size() / 3)) {}

  // Triangles with the winding flipped for reversed faces; returns the summed area-weighted normals per node.
  std::vector<gp_Vec> add_triangles() {
    std::vector<gp_Vec> fallback(static_cast<std::size_t>(triangulation->NbNodes()));
    for (int i = 1; i <= triangulation->NbTriangles(); ++i) {
      int a = 0;
      int b = 0;
      int c = 0;
      triangulation->Triangle(i).Get(a, b, c);
      const gp_Vec normal = triangle_normal(node(a), node(b), node(c));
      for (const int corner : {a, b, c}) {
        fallback[static_cast<std::size_t>(corner - 1)] += normal;
      }
      if (reversed) {
        std::swap(b, c);
      }
      data.indices.push_back(base + a - 1);
      data.indices.push_back(base + b - 1);
      data.indices.push_back(base + c - 1);
    }
    return fallback;
  }

  gp_Pnt node(int number) const { return triangulation->Node(number).Transformed(transformation); }

  void add_vertices(const std::vector<gp_Vec> &fallback) {
    for (int i = 1; i <= triangulation->NbNodes(); ++i) {
      const gp_Pnt point = node(i);
      push_vector(data.positions, point.X(), point.Y(), point.Z());
      gp_Dir normal;
      const bool analytic =
          triangulation->HasUVNodes() && surface_normal(surface, triangulation->UVNode(i), reversed, normal);
      const gp_Vec chosen = analytic ? gp_Vec(normal) : fallback[static_cast<std::size_t>(i - 1)];
      const double length = chosen.Magnitude();
      const gp_Vec unit = length > 0.0 ? chosen / length : gp_Vec(0.0, 0.0, 1.0);
      push_vector(data.normals, unit.X(), unit.Y(), unit.Z());
    }
  }
};

void add_face(MeshData &data, const TopoDS_Face &face) {
  TopLoc_Location location;
  const Handle(Poly_Triangulation) triangulation = BRep_Tool::Triangulation(face, location);
  if (!triangulation.IsNull()) {
    FaceMesher mesher(data, face, triangulation, location);
    mesher.add_vertices(mesher.add_triangles());
  }
  data.face_starts.push_back(static_cast<std::uint32_t>(data.indices.size()));
}

void add_edge(MeshData &data, const TopoDS_Edge &edge, double deviation, double angle) {
  if (!BRep_Tool::Degenerated(edge)) {
    const BRepAdaptor_Curve curve(edge);
    const GCPnts_TangentialDeflection points(curve, angle, deviation);
    for (int i = 1; i <= points.NbPoints(); ++i) {
      const gp_Pnt point = points.Value(i);
      push_vector(data.edge_points, point.X(), point.Y(), point.Z());
    }
  }
  data.edge_starts.push_back(static_cast<std::uint32_t>(data.edge_points.size() / 3));
}

void require_mesh_parameters(double deviation, double angle) {
  require_positive(deviation, "mesh deviation");
  if (!std::isfinite(angle) || angle < kMinAngle || angle > kMaxAngle) {
    throw std::invalid_argument("mesh angle must be between 0.01 and pi/2 radians");
  }
}

void require_feasible_deviation(const TopoDS_Shape &shape, double deviation) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  if (!box.IsVoid() && deviation < box.CornerMin().Distance(box.CornerMax()) * kMinRelativeDeviation) {
    throw std::invalid_argument(
        "the mesh deviation is too small for the size of the shape: it would need too many triangles");
  }
}

} // namespace

MeshData tessellate(const OcctShape &shape, double deviation, double angle) {
  return guarded([&] {
    require_mesh_parameters(deviation, angle);
    // Meshing attaches triangulations to the shape, so it works on a copy and the original stays unchanged.
    require_feasible_deviation(require_shape(shape), deviation);
    BRepBuilderAPI_Copy copy(require_shape(shape), true, false);
    const TopoDS_Shape &copied = copy.Shape();
    const BRepMesh_IncrementalMesh mesher(copied, deviation, false, angle, false);
    MeshData data;
    data.face_starts.push_back(0);
    data.edge_starts.push_back(0);
    for (const TopoDS_Shape &face : all_shapes(copied, TopAbs_FACE)) {
      add_face(data, TopoDS::Face(face));
      if (data.indices.size() / 3 > kMaxTriangles) {
        throw std::runtime_error("the mesh would have more than 5 million triangles; use a coarser quality");
      }
    }
    if (data.indices.empty()) {
      throw std::runtime_error("the shape has no faces to mesh");
    }
    for (const TopoDS_Shape &edge : all_shapes(copied, TopAbs_EDGE)) {
      add_edge(data, TopoDS::Edge(edge), deviation, angle);
    }
    return data;
  });
}

} // namespace daidalos
