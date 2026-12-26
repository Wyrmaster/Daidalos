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
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>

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

// The shape inside `shape`; throws when it is empty.
const TopoDS_Shape &require_shape(const OcctShape &shape);

// Returns `shape` as a solid body for features that need one; throws `message` when it holds no solid.
const TopoDS_Shape &require_body(const OcctShape &shape, const char *message);

// The wire of `shape`; throws when it is not a wire.
TopoDS_Wire require_wire(const OcctShape &shape, const char *name);

// All sub-shapes of `type` in OCCT's deterministic traversal order (the order the Rust side indexes edges and faces
// by).
TopTools_IndexedMapOfShape indexed_shapes(const TopoDS_Shape &shape, TopAbs_ShapeEnum type);

// The same sub-shapes as a list (iterable), in the same order.
TopTools_ListOfShape all_shapes(const TopoDS_Shape &shape, TopAbs_ShapeEnum type);

// The sub-shape with the 0-based `index`; throws when the index is out of range. `name` is "edge" or "face".
const TopoDS_Shape &shape_at(const TopTools_IndexedMapOfShape &shapes, std::uint32_t index, const char *name);

// The sub-shapes with the given 0-based indices (duplicates are dropped, order is kept). Throws on an empty selection
// unless `allow_empty`, and on an out-of-range index.
TopTools_ListOfShape picked_shapes(const TopTools_IndexedMapOfShape &shapes, rust::Slice<const std::uint32_t> indices,
                                   const char *name, bool allow_empty);

// Signed volume of a shape in mm3.
double volume_of(const TopoDS_Shape &shape);

// `shape` with its orientation flipped when OCCT built it inside out (negative volume).
TopoDS_Shape with_positive_volume(const TopoDS_Shape &shape);

// A solid result that passed the checks of `require_solid` and `require_sound_result`, wrapped for Rust.
std::unique_ptr<OcctShape> sound_result(const TopoDS_Shape &shape, const char *what, const char *empty_message);

// Returns the result of an OCCT builder, or throws when the builder reports failure.
template <typename Maker> const TopoDS_Shape &finished(Maker &maker, const char *what) {
  const TopoDS_Shape &shape = maker.Shape(); // builds lazily, so IsDone is only meaningful afterwards
  if (!maker.IsDone()) {
    throw std::runtime_error(std::string("OpenCascade could not build the ") + what);
  }
  return shape;
}

// Runs the builder and returns its result. A failure (exception or not done) becomes an error that names `what` and
// gives the likely cause in `hint`.
template <typename Maker> const TopoDS_Shape &built(Maker &maker, const char *what, const char *hint) {
  std::string detail;
  try {
    if (!maker.IsDone()) {
      maker.Build();
    }
  } catch (const Standard_Failure &failure) {
    detail = failure.GetMessageString() != nullptr ? failure.GetMessageString() : failure.DynamicType()->Name();
  }
  if (!maker.IsDone()) {
    throw std::runtime_error(std::string("the ") + what + " failed: " + hint +
                             (detail.empty() ? "" : " (" + detail + ")"));
  }
  return maker.Shape();
}

} // namespace daidalos
