#include "daidalos-kernel/src/internal.h"

#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

void require_not_null(const OcctShape &shape) {
  if (shape.shape.IsNull()) {
    throw std::runtime_error("shape is empty");
  }
}

} // namespace

double shape_volume(const OcctShape &shape) {
  return guarded([&] {
    require_not_null(shape);
    GProp_GProps properties;
    BRepGProp::VolumeProperties(shape.shape, properties);
    return properties.Mass();
  });
}

double shape_area(const OcctShape &shape) {
  return guarded([&] {
    require_not_null(shape);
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

} // namespace daidalos
