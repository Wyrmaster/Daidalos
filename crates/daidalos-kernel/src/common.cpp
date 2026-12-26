#include "daidalos-kernel/src/internal.h"

#include <set>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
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

const TopoDS_Shape &require_shape(const OcctShape &shape) {
  if (shape.shape.IsNull()) {
    throw std::runtime_error("shape is empty");
  }
  return shape.shape;
}

const TopoDS_Shape &require_body(const OcctShape &shape, const char *message) {
  const TopoDS_Shape &body = require_shape(shape);
  require_solid(body, message);
  return body;
}

TopoDS_Wire require_wire(const OcctShape &shape, const char *name) {
  if (shape.shape.IsNull() || shape.shape.ShapeType() != TopAbs_WIRE) {
    throw std::invalid_argument(std::string(name) + " must be a wire");
  }
  return TopoDS::Wire(shape.shape);
}

TopTools_IndexedMapOfShape indexed_shapes(const TopoDS_Shape &shape, TopAbs_ShapeEnum type) {
  TopTools_IndexedMapOfShape shapes;
  TopExp::MapShapes(shape, type, shapes);
  return shapes;
}

TopTools_ListOfShape all_shapes(const TopoDS_Shape &shape, TopAbs_ShapeEnum type) {
  const TopTools_IndexedMapOfShape shapes = indexed_shapes(shape, type);
  TopTools_ListOfShape list;
  for (int i = 1; i <= shapes.Extent(); ++i) {
    list.Append(shapes.FindKey(i));
  }
  return list;
}

const TopoDS_Shape &shape_at(const TopTools_IndexedMapOfShape &shapes, std::uint32_t index, const char *name) {
  if (index >= static_cast<std::uint32_t>(shapes.Extent())) {
    throw std::invalid_argument(std::string(name) + " " + std::to_string(index) + " does not exist (the shape has " +
                                std::to_string(shapes.Extent()) + ")");
  }
  return shapes.FindKey(static_cast<int>(index) + 1);
}

TopTools_ListOfShape picked_shapes(const TopTools_IndexedMapOfShape &shapes, rust::Slice<const std::uint32_t> indices,
                                   const char *name, bool allow_empty) {
  if (indices.empty() && !allow_empty) {
    throw std::invalid_argument(std::string("select at least one ") + name);
  }
  std::set<std::uint32_t> seen;
  TopTools_ListOfShape picked;
  for (const std::uint32_t index : indices) {
    const TopoDS_Shape &shape = shape_at(shapes, index, name);
    if (seen.insert(index).second) {
      picked.Append(shape);
    }
  }
  return picked;
}

double volume_of(const TopoDS_Shape &shape) {
  GProp_GProps properties;
  BRepGProp::VolumeProperties(shape, properties);
  return properties.Mass();
}

TopoDS_Shape with_positive_volume(const TopoDS_Shape &shape) {
  return volume_of(shape) < 0.0 ? shape.Reversed() : shape;
}

std::unique_ptr<OcctShape> sound_result(const TopoDS_Shape &shape, const char *what, const char *empty_message) {
  require_solid(shape, empty_message);
  require_sound_result(shape, what);
  return wrap(shape);
}

} // namespace daidalos
