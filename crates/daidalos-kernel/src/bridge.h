// C++ shim over OpenCascade. Every function here may throw std::exception; the cxx bridge turns that into a Rust
// `Err`. OCCT exceptions (Standard_Failure) do not derive from std::exception, so they are translated in internal.h.
// The implementation is split by area: primitives, query, topology, profile, features, transform, sweep, dressup,
// hole, mesh and step (one .cpp each).
#pragma once

#include <array>
#include <cstddef>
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
struct AxisScaleSpec;
struct HoleSpec;
struct FaceInfo;
struct EdgeInfo;
struct EdgeFaceMap;
struct DistanceData;
struct MeshData;
enum class BooleanKind : std::uint8_t;
enum class SweepFrame : std::uint8_t;

// primitives.cpp
std::unique_ptr<OcctShape> make_box(double dx, double dy, double dz);
std::unique_ptr<OcctShape> make_cylinder(double radius, double height);

// query.cpp
double shape_volume(const OcctShape &shape);
double shape_area(const OcctShape &shape);
Bounds shape_bounds(const OcctShape &shape);
DistanceData shape_distance(const OcctShape &first, const OcctShape &second);
DistanceData point_distance(const OcctShape &shape, std::array<double, 3> point);

// topology.cpp: edges and faces are addressed by their 0-based index in OCCT's deterministic enumeration.
std::uint32_t face_count(const OcctShape &shape);
std::uint32_t edge_count(const OcctShape &shape);
FaceInfo face_info(const OcctShape &shape, std::uint32_t index);
EdgeInfo edge_info(const OcctShape &shape, std::uint32_t index);
rust::Vec<std::uint32_t> edge_faces(const OcctShape &shape, std::uint32_t index);
rust::Vec<double> face_infos(const OcctShape &shape);
rust::Vec<double> edge_infos(const OcctShape &shape);
EdgeFaceMap edge_face_map(const OcctShape &shape);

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

// sweep.cpp
std::unique_ptr<OcctShape> sweep_profile(const OcctShape &profile, const OcctShape &path, SweepFrame frame);
std::unique_ptr<OcctShape> loft_profiles(const OcctShapeList &profiles, bool ruled);

// dressup.cpp
std::unique_ptr<OcctShape> fillet_edges(const OcctShape &shape, rust::Slice<const std::uint32_t> edges, double radius);
std::unique_ptr<OcctShape> chamfer_edges(const OcctShape &shape, rust::Slice<const std::uint32_t> edges,
                                         double distance);
std::unique_ptr<OcctShape> shell_solid(const OcctShape &shape, rust::Slice<const std::uint32_t> faces,
                                       double thickness);
std::unique_ptr<OcctShape> draft_faces(const OcctShape &shape, rust::Slice<const std::uint32_t> faces,
                                       std::array<double, 3> pull_direction, double angle,
                                       std::array<double, 3> neutral_origin, std::array<double, 3> neutral_normal);

// hole.cpp
std::unique_ptr<OcctShape> make_hole_tool(const HoleSpec &spec);

// mesh.cpp
MeshData tessellate(const OcctShape &shape, double deviation, double angle);

// step.cpp
std::size_t shape_list_size(const OcctShapeList &list);
std::unique_ptr<OcctShape> shape_list_get(const OcctShapeList &list, std::size_t index);
std::unique_ptr<OcctShapeList> read_step_file(rust::Str path);
void write_step_file(rust::Str path, const OcctShapeList &shapes);

// transform.cpp
std::unique_ptr<OcctShape> move_shape(const OcctShape &shape, const MoveSpec &move);
std::unique_ptr<OcctShape> scale_shape(const OcctShape &shape, double cx, double cy, double cz, double factor);
std::unique_ptr<OcctShape> scale_axes_shape(const OcctShape &shape, const AxisScaleSpec &scale);
std::unique_ptr<OcctShape> mirror_shape(const OcctShape &shape, const AxisSpec &plane);

} // namespace daidalos

// Test hook with C linkage (not part of the cxx bridge, so it is not reachable from production Rust code). Raises an
// exception of the given kind (0: OCCT Standard_DomainError, 1: std::exception, 2: a non-standard type) through
// the same translation as every bridge function and returns the resulting message (valid until the next call on this
// thread). Implemented in test_hook.cpp.
extern "C" const char *daidalos_test_hook(int kind);
