// Features that modify an existing solid: fillet, chamfer, shell and draft. Edges and faces are given by index.
#include "daidalos-kernel/src/internal.h"

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <gp_Pln.hxx>
#include <TopoDS.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

// Coincidence tolerance (mm) of the offset surfaces of a shell.
constexpr double kOffsetTolerance = 1e-3;

// Largest draft angle in radians (a bit below 90 degrees).
constexpr double kMaxDraftAngle = 1.5;

const char *const kFilletHint = "the radius may be too large for the selected edges";
const char *const kChamferHint = "the distance may be too large for the selected edges";

// Without open faces the offset is only the inner solid; the shell is the body minus that solid.
TopoDS_Shape with_cavity(const TopoDS_Shape &body, const TopoDS_Shape &inner) {
  BRepAlgoAPI_Cut maker(body, inner);
  return built(maker, "shell", "the wall thickness may be too large for the body");
}

} // namespace

std::unique_ptr<OcctShape> fillet_edges(const OcctShape &shape, rust::Slice<const std::uint32_t> edges, double radius) {
  return guarded([&] {
    const TopoDS_Shape &body = require_body(shape, "a fillet needs a solid");
    require_positive(radius, "fillet radius");
    BRepFilletAPI_MakeFillet maker(body);
    for (const TopoDS_Shape &edge : picked_shapes(indexed_shapes(body, TopAbs_EDGE), edges, "edge", false)) {
      maker.Add(radius, TopoDS::Edge(edge));
    }
    return sound_result(built(maker, "fillet", kFilletHint), "fillet", "the fillet produced no solid");
  });
}

std::unique_ptr<OcctShape> chamfer_edges(const OcctShape &shape, rust::Slice<const std::uint32_t> edges,
                                         double distance) {
  return guarded([&] {
    const TopoDS_Shape &body = require_body(shape, "a chamfer needs a solid");
    require_positive(distance, "chamfer distance");
    BRepFilletAPI_MakeChamfer maker(body);
    for (const TopoDS_Shape &edge : picked_shapes(indexed_shapes(body, TopAbs_EDGE), edges, "edge", false)) {
      maker.Add(distance, TopoDS::Edge(edge));
    }
    return sound_result(built(maker, "chamfer", kChamferHint), "chamfer", "the chamfer produced no solid");
  });
}

// Hollows the solid inwards; the faces in `faces` are left open. Without open faces the result has a closed cavity.
std::unique_ptr<OcctShape> shell_solid(const OcctShape &shape, rust::Slice<const std::uint32_t> faces,
                                       double thickness) {
  return guarded([&] {
    const TopoDS_Shape &body = require_body(shape, "a shell needs a solid");
    require_positive(thickness, "wall thickness");
    const TopTools_ListOfShape open_faces = picked_shapes(indexed_shapes(body, TopAbs_FACE), faces, "face", true);
    BRepOffsetAPI_MakeThickSolid maker;
    maker.MakeThickSolidByJoin(body, open_faces, -thickness, kOffsetTolerance, BRepOffset_Skin, false, false,
                               GeomAbs_Intersection);
    const TopoDS_Shape &offset = built(maker, "shell", "the wall thickness may be too large for the body");
    const TopoDS_Shape result = open_faces.IsEmpty() ? with_cavity(body, offset) : offset;
    const double volume = volume_of(result);
    if (!(volume > 0.0 && volume < volume_of(body))) {
      throw std::runtime_error("the shell failed: the wall thickness is too large for the body");
    }
    return sound_result(result, "shell", "the shell produced no solid");
  });
}

// Tilts the faces by `angle` (radians) about their intersection with the neutral plane; `pull_direction` is the
// direction the body is pulled out of its mould.
std::unique_ptr<OcctShape> draft_faces(const OcctShape &shape, rust::Slice<const std::uint32_t> faces,
                                       std::array<double, 3> pull_direction, double angle,
                                       std::array<double, 3> neutral_origin, std::array<double, 3> neutral_normal) {
  return guarded([&] {
    const TopoDS_Shape &body = require_body(shape, "a draft needs a solid");
    if (!std::isfinite(angle) || std::fabs(angle) < kAngularTolerance || std::fabs(angle) > kMaxDraftAngle) {
      throw std::invalid_argument("draft angle must be between 1e-6 and 1.5 radians in magnitude");
    }
    const gp_Dir pull = to_direction(pull_direction, "pull direction");
    const gp_Pln neutral(to_point(neutral_origin, "neutral plane origin"),
                         to_direction(neutral_normal, "neutral plane normal"));
    BRepOffsetAPI_DraftAngle maker(body);
    for (const TopoDS_Shape &face : picked_shapes(indexed_shapes(body, TopAbs_FACE), faces, "face", false)) {
      maker.Add(TopoDS::Face(face), pull, angle, neutral);
      if (!maker.AddDone()) {
        throw std::runtime_error("the draft failed: a selected face cannot be drafted with this angle and direction");
      }
    }
    return sound_result(built(maker, "draft", "the angle may be too large for the selected faces"), "draft",
                        "the draft produced no solid");
  });
}

} // namespace daidalos
