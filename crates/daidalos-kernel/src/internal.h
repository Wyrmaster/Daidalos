// Helpers shared by the C++ files of the shim: exception translation, argument validation and result checks.
#pragma once

#include <array>
#include <cmath>
#include <memory>
#include <stdexcept>
#include <string>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

#include "daidalos-kernel/src/bridge.h"

namespace daidalos {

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

// Size limits in mm, mirrored by MIN_SIZE and MAX_SIZE in Rust. They keep OCCT clear of degenerate and overflowing
// geometry. Coordinates and distances are limited to the same magnitude.
constexpr double kMinSize = 1e-6;
constexpr double kMaxSize = 1e9;

// Largest accepted angle of a revolve in radians (a full turn).
constexpr double kFullTurn = 6.283185307179586;

// Tolerance for "same direction" and "perpendicular" tests, in radians.
constexpr double kAngularTolerance = 1e-6;

// Distance (mm) a point may be off a plane or axis and still count as on it.
constexpr double kAxisTolerance = 1e-6;

// Throws unless `value` is finite and within kMinSize..=kMaxSize.
void require_positive(double value, const char *name);

// Throws unless `value` is finite and its magnitude is at most kMaxSize.
void require_coordinate(double value, const char *name);

// Throws unless `value` is finite.
void require_finite(double value, const char *name);

gp_Pnt to_point(const std::array<double, 3> &coordinates, const char *name);

// A unit direction; throws when a component is not finite or the vector is (nearly) zero.
gp_Dir to_direction(const std::array<double, 3> &components, const char *name);

// Wraps a shape for Rust; throws when it is null.
std::unique_ptr<OcctShape> wrap(const TopoDS_Shape &shape);

// Returns the face of `shape`; throws when it is not a face.
TopoDS_Face require_face(const OcctShape &shape, const char *name);

// Throws `message` unless `shape` contains at least one solid.
void require_solid(const TopoDS_Shape &shape, const char *message);

// Throws unless `shape` is a valid solid result (BRepCheck_Analyzer) with a volume of at least kMinSize^3.
// `what` names the operation for the message.
void require_sound_result(const TopoDS_Shape &shape, const char *what);

// Returns the result of an OCCT builder, or throws when the builder reports failure.
template <typename Maker> const TopoDS_Shape &finished(Maker &maker, const char *what) {
  const TopoDS_Shape &shape = maker.Shape(); // builds lazily, so IsDone is only meaningful afterwards
  if (!maker.IsDone()) {
    throw std::runtime_error(std::string("OpenCascade could not build the ") + what);
  }
  return shape;
}

} // namespace daidalos
