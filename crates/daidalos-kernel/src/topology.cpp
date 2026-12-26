// Topology queries: counts and geometric descriptions of edges and faces, addressed by index.
#include "daidalos-kernel/src/internal.h"

#include <algorithm>
#include <array>
#include <initializer_list>
#include <vector>

#include <BRep_Tool.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepGProp.hxx>
#include <BRepGProp_Face.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopoDS.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

constexpr double kMinNormalLength = 1e-12;

std::array<double, 3> coordinates_of(const gp_Pnt &point) {
  return {point.X(), point.Y(), point.Z()};
}

SurfaceKind surface_kind_of(const TopoDS_Face &face) {
  switch (BRepAdaptor_Surface(face).GetType()) {
  case GeomAbs_Plane:
    return SurfaceKind::Plane;
  case GeomAbs_Cylinder:
    return SurfaceKind::Cylinder;
  case GeomAbs_Cone:
    return SurfaceKind::Cone;
  case GeomAbs_Sphere:
    return SurfaceKind::Sphere;
  case GeomAbs_Torus:
    return SurfaceKind::Torus;
  default:
    return SurfaceKind::Other;
  }
}

// Outward unit normal in the middle of the parameter range of the face.
std::array<double, 3> middle_normal(const TopoDS_Face &face) {
  BRepGProp_Face properties(face);
  double u_min = 0.0;
  double u_max = 0.0;
  double v_min = 0.0;
  double v_max = 0.0;
  properties.Bounds(u_min, u_max, v_min, v_max);
  gp_Pnt point;
  gp_Vec normal;
  properties.Normal((u_min + u_max) / 2.0, (v_min + v_max) / 2.0, point, normal);
  if (normal.Magnitude() < kMinNormalLength) {
    throw std::runtime_error("the face has no defined normal");
  }
  normal.Normalize();
  return {normal.X(), normal.Y(), normal.Z()};
}

} // namespace

std::uint32_t face_count(const OcctShape &shape) {
  return guarded(
      [&] { return static_cast<std::uint32_t>(indexed_shapes(require_shape(shape), TopAbs_FACE).Extent()); });
}

std::uint32_t edge_count(const OcctShape &shape) {
  return guarded(
      [&] { return static_cast<std::uint32_t>(indexed_shapes(require_shape(shape), TopAbs_EDGE).Extent()); });
}

namespace {

FaceInfo describe_face(const TopoDS_Face &face) {
  GProp_GProps properties;
  BRepGProp::SurfaceProperties(face, properties);
  FaceInfo info{};
  info.kind = surface_kind_of(face);
  info.area = properties.Mass();
  info.centroid = coordinates_of(properties.CentreOfMass());
  info.normal = middle_normal(face);
  if (info.kind == SurfaceKind::Plane) {
    const gp_Dir x_dir = BRepAdaptor_Surface(face).Plane().XAxis().Direction();
    info.x_dir = {x_dir.X(), x_dir.Y(), x_dir.Z()};
  }
  return info;
}

// A degenerate edge (the pole of a sphere, say) has no curve: it is described by its single point.
EdgeInfo describe_degenerate_edge(const TopoDS_Edge &edge) {
  const std::array<double, 3> point = coordinates_of(BRep_Tool::Pnt(TopExp::FirstVertex(edge)));
  EdgeInfo info{};
  info.degenerate = true;
  info.centroid = point;
  info.midpoint = point;
  info.start = point;
  info.end = point;
  return info;
}

EdgeInfo describe_edge(const TopoDS_Edge &edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return describe_degenerate_edge(edge);
  }
  GProp_GProps properties;
  BRepGProp::LinearProperties(edge, properties);
  const BRepAdaptor_Curve curve(edge);
  EdgeInfo info{};
  info.length = properties.Mass();
  info.degenerate = info.length < kMinSize;
  info.centroid = coordinates_of(properties.CentreOfMass());
  info.midpoint = coordinates_of(curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0));
  info.start = coordinates_of(curve.Value(curve.FirstParameter()));
  info.end = coordinates_of(curve.Value(curve.LastParameter()));
  return info;
}

// Indices (0-based, in `faces`) of the faces that contain the edge, without duplicates (a seam edge lists its face
// once).
std::vector<std::uint32_t> faces_of_edge(const TopTools_IndexedDataMapOfShapeListOfShape &ancestors,
                                         const TopTools_IndexedMapOfShape &faces, const TopoDS_Shape &edge) {
  std::vector<std::uint32_t> result;
  for (const TopoDS_Shape &face : ancestors.FindFromKey(edge)) {
    const std::uint32_t face_index = static_cast<std::uint32_t>(faces.FindIndex(face) - 1);
    if (std::find(result.begin(), result.end(), face_index) == result.end()) {
      result.push_back(face_index);
    }
  }
  return result;
}

TopTools_IndexedDataMapOfShapeListOfShape edge_ancestors(const TopoDS_Shape &body) {
  TopTools_IndexedDataMapOfShapeListOfShape ancestors;
  TopExp::MapShapesAndAncestors(body, TopAbs_EDGE, TopAbs_FACE, ancestors);
  return ancestors;
}

void push_numbers(rust::Vec<double> &target, std::initializer_list<double> values) {
  for (const double value : values) {
    target.push_back(value);
  }
}

void push_numbers(rust::Vec<double> &target, const std::array<double, 3> &values) {
  push_numbers(target, {values[0], values[1], values[2]});
}

} // namespace

FaceInfo face_info(const OcctShape &shape, std::uint32_t index) {
  return guarded([&] {
    const TopTools_IndexedMapOfShape faces = indexed_shapes(require_shape(shape), TopAbs_FACE);
    return describe_face(TopoDS::Face(shape_at(faces, index, "face")));
  });
}

EdgeInfo edge_info(const OcctShape &shape, std::uint32_t index) {
  return guarded([&] {
    const TopTools_IndexedMapOfShape edges = indexed_shapes(require_shape(shape), TopAbs_EDGE);
    return describe_edge(TopoDS::Edge(shape_at(edges, index, "edge")));
  });
}

// Record layout: kind, area, centroid (3), normal (3), x direction (3).
rust::Vec<double> face_infos(const OcctShape &shape) {
  return guarded([&] {
    rust::Vec<double> result;
    for (const TopoDS_Shape &face : all_shapes(require_shape(shape), TopAbs_FACE)) {
      const FaceInfo info = describe_face(TopoDS::Face(face));
      push_numbers(result, {static_cast<double>(info.kind), info.area});
      push_numbers(result, info.centroid);
      push_numbers(result, info.normal);
      push_numbers(result, info.x_dir);
    }
    return result;
  });
}

// Record layout: length, degenerate (0 or 1), centroid (3), midpoint (3), start (3), end (3).
rust::Vec<double> edge_infos(const OcctShape &shape) {
  return guarded([&] {
    rust::Vec<double> result;
    for (const TopoDS_Shape &edge : all_shapes(require_shape(shape), TopAbs_EDGE)) {
      const EdgeInfo info = describe_edge(TopoDS::Edge(edge));
      push_numbers(result, {info.length, info.degenerate ? 1.0 : 0.0});
      push_numbers(result, info.centroid);
      push_numbers(result, info.midpoint);
      push_numbers(result, info.start);
      push_numbers(result, info.end);
    }
    return result;
  });
}

rust::Vec<std::uint32_t> edge_faces(const OcctShape &shape, std::uint32_t index) {
  return guarded([&] {
    const TopoDS_Shape &body = require_shape(shape);
    const TopTools_IndexedMapOfShape edges = indexed_shapes(body, TopAbs_EDGE);
    const TopTools_IndexedMapOfShape faces = indexed_shapes(body, TopAbs_FACE);
    const TopoDS_Shape &edge = shape_at(edges, index, "edge");
    rust::Vec<std::uint32_t> result;
    for (const std::uint32_t face : faces_of_edge(edge_ancestors(body), faces, edge)) {
      result.push_back(face);
    }
    return result;
  });
}

EdgeFaceMap edge_face_map(const OcctShape &shape) {
  return guarded([&] {
    const TopoDS_Shape &body = require_shape(shape);
    const TopTools_IndexedMapOfShape faces = indexed_shapes(body, TopAbs_FACE);
    const TopTools_IndexedDataMapOfShapeListOfShape ancestors = edge_ancestors(body);
    EdgeFaceMap map;
    map.starts.push_back(0);
    for (const TopoDS_Shape &edge : all_shapes(body, TopAbs_EDGE)) {
      for (const std::uint32_t face : faces_of_edge(ancestors, faces, edge)) {
        map.faces.push_back(face);
      }
      map.starts.push_back(static_cast<std::uint32_t>(map.faces.size()));
    }
    return map;
  });
}

} // namespace daidalos
