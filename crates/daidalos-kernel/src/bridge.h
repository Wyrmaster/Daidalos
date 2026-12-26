// C++ shim over OpenCascade. Every function here may throw std::exception; the cxx bridge turns that into a Rust
// `Err`. OCCT exceptions (Standard_Failure) do not derive from std::exception, so they are translated in internal.h.
// The implementation is split by area: primitives.cpp, query.cpp, profile.cpp, features.cpp, transform.cpp.
#pragma once

#include <cstdint>
#include <memory>

#include <TopoDS_Shape.hxx>
#include <TopTools_ListOfShape.hxx>

#include "rust/cxx.h"

namespace daidalos {

// Opaque owner of an OCCT shape (a reference-counted handle to its topology).
struct OcctShape {
  TopoDS_Shape shape;
};

// Ordered list of shapes, filled one by one from Rust (cxx cannot pass a list of opaque shapes).
struct OcctShapeList {
  TopTools_ListOfShape shapes;
};

struct Bounds;
struct PlaneSpec;
struct AxisSpec;
struct CurveSpec;
struct MoveSpec;
enum class BooleanKind : std::uint8_t;

// primitives.cpp
std::unique_ptr<OcctShape> make_box(double dx, double dy, double dz);
std::unique_ptr<OcctShape> make_cylinder(double radius, double height);

// query.cpp
double shape_volume(const OcctShape &shape);
double shape_area(const OcctShape &shape);
Bounds shape_bounds(const OcctShape &shape);

// profile.cpp
// A wire grows curve by curve: start_wire with the first curve, extend_wire with every further one (`number` is its
// 1-based position, used in error messages).
std::unique_ptr<OcctShape> start_wire(const PlaneSpec &plane, const CurveSpec &curve);
std::unique_ptr<OcctShape> extend_wire(const PlaneSpec &plane, const OcctShape &wire, const CurveSpec &curve,
                                       std::uint32_t number);
std::unique_ptr<OcctShape> make_face(const PlaneSpec &plane, const OcctShape &outer);
std::unique_ptr<OcctShape> add_face_hole(const OcctShape &face, const OcctShape &hole);

// features.cpp
std::unique_ptr<OcctShape> extrude_face(const OcctShape &profile, double distance, bool symmetric);
std::unique_ptr<OcctShape> revolve_face(const OcctShape &profile, const AxisSpec &axis, double angle);
std::unique_ptr<OcctShapeList> new_shape_list();
void shape_list_add(OcctShapeList &list, const OcctShape &shape);
// Unites two or more shapes in one boolean operation.
std::unique_ptr<OcctShape> fuse_many(const OcctShapeList &list);
std::unique_ptr<OcctShape> combine_shapes(const OcctShape &target, const OcctShape &tool, BooleanKind kind);

// transform.cpp
std::unique_ptr<OcctShape> move_shape(const OcctShape &shape, const MoveSpec &move);
std::unique_ptr<OcctShape> scale_shape(const OcctShape &shape, double cx, double cy, double cz, double factor);
std::unique_ptr<OcctShape> mirror_shape(const OcctShape &shape, const AxisSpec &plane);

} // namespace daidalos

// Test hook with C linkage (not part of the cxx bridge, so it is not reachable from production Rust code). Raises an
// exception of the given kind (0: OCCT Standard_DomainError, 1: std::exception, 2: a non-standard type) through
// the same translation as every bridge function and returns the resulting message (valid until the next call on this
// thread). Implemented in test_hook.cpp.
extern "C" const char *daidalos_test_hook(int kind);
