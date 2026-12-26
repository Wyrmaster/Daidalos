#include "daidalos-kernel/src/internal.h"

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

void require_positive(double value, const char *name) {
  if (!std::isfinite(value) || value < kMinSize || value > kMaxSize) {
    throw std::invalid_argument(std::string(name) + " must be between 1e-6 and 1e9");
  }
}

void require_coordinate(double value, const char *name) {
  if (!std::isfinite(value) || std::fabs(value) > kMaxSize) {
    throw std::invalid_argument(std::string(name) + " must be a finite number of at most 1e9 in magnitude");
  }
}

void require_finite(double value, const char *name) {
  if (!std::isfinite(value)) {
    throw std::invalid_argument(std::string(name) + " must be a finite number");
  }
}

gp_Pnt to_point(const std::array<double, 3> &coordinates, const char *name) {
  for (double value : coordinates) {
    require_coordinate(value, name);
  }
  return gp_Pnt(coordinates[0], coordinates[1], coordinates[2]);
}

gp_Dir to_direction(const std::array<double, 3> &components, const char *name) {
  for (double value : components) {
    require_coordinate(value, name);
  }
  const double length = std::sqrt(components[0] * components[0] + components[1] * components[1] +
                                  components[2] * components[2]);
  if (length < kMinSize) {
    throw std::invalid_argument(std::string(name) + " must not be the zero vector");
  }
  return gp_Dir(components[0], components[1], components[2]);
}

std::unique_ptr<OcctShape> wrap(const TopoDS_Shape &shape) {
  if (shape.IsNull()) {
    throw std::runtime_error("OpenCascade produced an empty shape");
  }
  return std::make_unique<OcctShape>(OcctShape{shape});
}

TopoDS_Face require_face(const OcctShape &shape, const char *name) {
  if (shape.shape.IsNull() || shape.shape.ShapeType() != TopAbs_FACE) {
    throw std::invalid_argument(std::string(name) + " must be a face");
  }
  return TopoDS::Face(shape.shape);
}

void require_solid(const TopoDS_Shape &shape, const char *message) {
  if (shape.IsNull() || !TopExp_Explorer(shape, TopAbs_SOLID).More()) {
    throw std::runtime_error(message);
  }
}

void require_sound_result(const TopoDS_Shape &shape, const char *what) {
  if (!BRepCheck_Analyzer(shape).IsValid()) {
    throw std::runtime_error(std::string("the result of the ") + what + " is not a valid solid");
  }
  GProp_GProps properties;
  BRepGProp::VolumeProperties(shape, properties);
  if (!(properties.Mass() >= kMinSize * kMinSize * kMinSize)) {
    throw std::runtime_error(std::string("the result of the ") + what + " has no volume (or is too small)");
  }
}

} // namespace daidalos
