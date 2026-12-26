#include "daidalos-kernel/src/internal.h"

#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

// Largest deviation (mm) at which BRepExtrema accepts a closest point as exact.
constexpr double kDistanceDeflection = 1e-9;

std::array<double, 3> coordinates_of(const gp_Pnt &point) {
  return {point.X(), point.Y(), point.Z()};
}

DistanceData closest_points(const TopoDS_Shape &first, const TopoDS_Shape &second) {
  BRepExtrema_DistShapeShape extrema(first, second, kDistanceDeflection, Extrema_ExtFlag_MIN);
  if (!extrema.IsDone() || extrema.NbSolution() < 1) {
    throw std::runtime_error("OpenCascade could not compute the distance of the shapes");
  }
  DistanceData data{};
  data.distance = extrema.Value();
  data.point_a = coordinates_of(extrema.PointOnShape1(1));
  data.point_b = coordinates_of(extrema.PointOnShape2(1));
  return data;
}

} // namespace

double shape_volume(const OcctShape &shape) {
  return guarded([&] {
    require_shape(shape);
    GProp_GProps properties;
    BRepGProp::VolumeProperties(shape.shape, properties);
    return properties.Mass();
  });
}

double shape_area(const OcctShape &shape) {
  return guarded([&] {
    require_shape(shape);
    GProp_GProps properties;
    BRepGProp::SurfaceProperties(shape.shape, properties);
    return properties.Mass();
  });
}

Bounds shape_bounds(const OcctShape &shape) {
  return guarded([&] {
    Bnd_Box box;
    BRepBndLib::AddOptimal(shape.shape, box, false, false);
    if (box.IsVoid()) {
      throw std::runtime_error("shape has no bounding box");
    }
    Bounds bounds{};
    box.Get(bounds.min_x, bounds.min_y, bounds.min_z, bounds.max_x, bounds.max_y, bounds.max_z);
    return bounds;
  });
}

DistanceData shape_distance(const OcctShape &first, const OcctShape &second) {
  return guarded([&] { return closest_points(require_shape(first), require_shape(second)); });
}

DistanceData point_distance(const OcctShape &shape, std::array<double, 3> point) {
  return guarded([&] {
    BRepBuilderAPI_MakeVertex vertex(to_point(point, "point"));
    return closest_points(require_shape(shape), vertex.Vertex());
  });
}

} // namespace daidalos
