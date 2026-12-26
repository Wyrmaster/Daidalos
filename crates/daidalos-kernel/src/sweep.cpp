// Sweep and loft: solids from a profile moved along a path, or from a series of profiles.
#include "daidalos-kernel/src/internal.h"

#include <BRep_Tool.hxx>
#include <BRepOffsetAPI_MakePipe.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepTools.hxx>
#include <GeomFill_Trihedron.hxx>
#include <Precision.hxx>
#include <TopoDS.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

// Largest number of profiles of one loft.
constexpr std::size_t kMaxLoftProfiles = 1000;

GeomFill_Trihedron trihedron_of(SweepFrame frame) {
  switch (frame) {
  case SweepFrame::Frenet:
    return GeomFill_IsFrenet;
  case SweepFrame::CorrectedFrenet:
    return GeomFill_IsCorrectedFrenet;
  case SweepFrame::Fixed:
    return GeomFill_IsFixed;
  default:
    throw std::invalid_argument("unknown sweep frame");
  }
}

// The closed outline of a loft profile: a closed wire, or the outer wire of a face without holes.
TopoDS_Wire loft_outline(const TopoDS_Shape &profile, std::size_t number) {
  const std::string name = "loft profile " + std::to_string(number);
  TopoDS_Wire wire;
  if (profile.ShapeType() == TopAbs_FACE) {
    const TopoDS_Face face = TopoDS::Face(profile);
    if (indexed_shapes(face, TopAbs_WIRE).Extent() > 1) {
      throw std::invalid_argument(name + " has holes; a loft needs profiles without holes");
    }
    wire = BRepTools::OuterWire(face);
  } else if (profile.ShapeType() == TopAbs_WIRE) {
    wire = TopoDS::Wire(profile);
  } else {
    throw std::invalid_argument(name + " must be a wire or a face");
  }
  if (!BRep_Tool::IsClosed(wire)) {
    throw std::invalid_argument(name + " must be closed");
  }
  return wire;
}

} // namespace

std::unique_ptr<OcctShape> sweep_profile(const OcctShape &profile, const OcctShape &path, SweepFrame frame) {
  return guarded([&] {
    const TopoDS_Face face = require_face(profile, "the profile");
    const TopoDS_Wire spine = require_wire(path, "the sweep path");
    BRepOffsetAPI_MakePipe maker(spine, face, trihedron_of(frame), false);
    const TopoDS_Shape &result =
        built(maker, "sweep", "the path may be too sharp or too tightly curved for the profile");
    return sound_result(with_positive_volume(result), "sweep", "the sweep produced no solid");
  });
}

std::unique_ptr<OcctShape> loft_profiles(const OcctShapeList &profiles, bool ruled) {
  return guarded([&] {
    if (profiles.shapes.Size() < 2) {
      throw std::invalid_argument("a loft needs at least two profiles");
    }
    if (static_cast<std::size_t>(profiles.shapes.Size()) > kMaxLoftProfiles) {
      throw std::invalid_argument("a loft takes at most 1000 profiles");
    }
    BRepOffsetAPI_ThruSections maker(true, ruled, Precision::Confusion());
    std::size_t number = 1;
    for (const TopoDS_Shape &profile : profiles.shapes) {
      maker.AddWire(loft_outline(profile, number++));
    }
    const TopoDS_Shape &result = built(maker, "loft", "the profiles may intersect each other or differ too much");
    return sound_result(with_positive_volume(result), "loft", "the loft produced no solid");
  });
}

} // namespace daidalos
