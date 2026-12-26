// C++ shim over OpenCascade. Every function here may throw std::exception; the cxx bridge turns that into a Rust
// `Err`. OCCT exceptions (Standard_Failure) do not derive from std::exception, so they are translated in bridge.cpp.
#pragma once

#include <memory>

#include <TopoDS_Shape.hxx>

#include "rust/cxx.h"

namespace daidalos {

// Opaque owner of an OCCT shape (a reference-counted handle to its topology).
struct OcctShape {
  TopoDS_Shape shape;
};

struct Bounds;

std::unique_ptr<OcctShape> make_box(double dx, double dy, double dz);
std::unique_ptr<OcctShape> make_cylinder(double radius, double height);
double shape_volume(const OcctShape &shape);
Bounds shape_bounds(const OcctShape &shape);


} // namespace daidalos

// Test hook with C linkage (not part of the cxx bridge, so it is not reachable from production Rust code). Raises an
// exception of the given kind (0: OCCT Standard_DomainError, 1: std::exception, 2: a non-standard type) through
// the same translation as every bridge function and returns the resulting message (valid until the next call on this
// thread).
extern "C" const char *daidalos_test_hook(int kind);
