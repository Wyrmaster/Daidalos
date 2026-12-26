#include "daidalos-kernel/src/bridge.h"

#include <cmath>
#include <stdexcept>
#include <string>

#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <Standard_DomainError.hxx>
#include <Standard_Failure.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

// Runs `body`; a Standard_Failure becomes a std::runtime_error carrying the OCCT class name and message.
template <typename Body> auto guarded(Body body) -> decltype(body()) {
  try {
    return body();
  } catch (const Standard_Failure &failure) {
    std::string message = failure.DynamicType()->Name();
    if (failure.GetMessageString() != nullptr && failure.GetMessageString()[0] != '\0') {
      message += ": ";
      message += failure.GetMessageString();
    }
    throw std::runtime_error(message);
  } catch (const std::exception &) {
    throw; // cxx turns std::exception into a Rust Err
  } catch (...) {
    throw std::runtime_error("unknown C++ exception");
  }
}

// Size limits of primitives in mm, mirrored by MIN_SIZE and MAX_SIZE in Rust. They keep OCCT clear of degenerate and
// overflowing geometry.
constexpr double kMinSize = 1e-6;
constexpr double kMaxSize = 1e9;

void require_positive(double value, const char *name) {
  if (!std::isfinite(value) || value < kMinSize || value > kMaxSize) {
    throw std::invalid_argument(std::string(name) + " must be between 1e-6 and 1e9");
  }
}

// Returns the result of an OCCT builder, or throws when the builder reports failure.
template <typename Maker> const TopoDS_Shape &finished(Maker &maker, const char *what) {
  const TopoDS_Shape &shape = maker.Shape(); // builds lazily, so IsDone is only meaningful afterwards
  if (!maker.IsDone()) {
    throw std::runtime_error(std::string("OpenCascade could not build the ") + what);
  }
  return shape;
}

std::unique_ptr<OcctShape> wrap(const TopoDS_Shape &shape) {
  if (shape.IsNull()) {
    throw std::runtime_error("OpenCascade produced an empty shape");
  }
  return std::make_unique<OcctShape>(OcctShape{shape});
}

} // namespace

std::unique_ptr<OcctShape> make_box(double dx, double dy, double dz) {
  return guarded([&] {
    require_positive(dx, "box width");
    require_positive(dy, "box depth");
    require_positive(dz, "box height");
    BRepPrimAPI_MakeBox maker(dx, dy, dz);
    return wrap(finished(maker, "box"));
  });
}

std::unique_ptr<OcctShape> make_cylinder(double radius, double height) {
  return guarded([&] {
    require_positive(radius, "cylinder radius");
    require_positive(height, "cylinder height");
    BRepPrimAPI_MakeCylinder maker(radius, height);
    return wrap(finished(maker, "cylinder"));
  });
}

double shape_volume(const OcctShape &shape) {
  return guarded([&] {
    if (shape.shape.IsNull()) {
      throw std::runtime_error("shape is empty");
    }
    GProp_GProps properties;
    BRepGProp::VolumeProperties(shape.shape, properties);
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

extern "C" const char *daidalos_test_hook(int kind) {
  thread_local std::string message;
  try {
    daidalos::guarded([kind] {
      if (kind == 0) {
        throw Standard_DomainError("deliberate OCCT failure");
      }
      if (kind == 1) {
        throw std::logic_error("deliberate std failure");
      }
      throw 42;
    });
  } catch (const std::exception &error) {
    message = error.what();
  }
  return message.c_str();
}
