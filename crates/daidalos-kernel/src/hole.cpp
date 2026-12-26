// The tool solid of a hole (simple, counterbore or countersink). Rust cuts it from the target.
#include "daidalos-kernel/src/internal.h"

#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

// How far (mm) the tool starts in front of the face so that the cut does not end on the face itself.
constexpr double kHoleOvershoot = 0.1;

// Smallest and largest included angle of a countersink in radians.
constexpr double kMinCountersinkAngle = 0.01;
constexpr double kMaxCountersinkAngle = 3.131592653589793;

// Half section of the tool as (distance from the axis, distance along the axis) points; closed by the axis itself.
using Section = std::vector<std::pair<double, double>>;

Section counterbore_section(const HoleSpec &spec) {
  require_positive(spec.head_diameter, "counterbore diameter");
  require_positive(spec.head_depth, "counterbore depth");
  if (spec.head_diameter <= spec.diameter) {
    throw std::invalid_argument("the counterbore diameter must be larger than the hole diameter");
  }
  if (spec.depth <= spec.head_depth) {
    throw std::invalid_argument("the hole must be deeper than the counterbore");
  }
  const double head = spec.head_diameter / 2.0;
  const double shaft = spec.diameter / 2.0;
  return {{0.0, -kHoleOvershoot}, {head, -kHoleOvershoot}, {head, spec.head_depth},
          {shaft, spec.head_depth}, {shaft, spec.depth}, {0.0, spec.depth}};
}

Section countersink_section(const HoleSpec &spec) {
  require_positive(spec.head_diameter, "countersink diameter");
  if (!std::isfinite(spec.head_angle) || spec.head_angle < kMinCountersinkAngle ||
      spec.head_angle > kMaxCountersinkAngle) {
    throw std::invalid_argument("the countersink angle must be between 0.01 and pi - 0.01 radians");
  }
  if (spec.head_diameter <= spec.diameter) {
    throw std::invalid_argument("the countersink diameter must be larger than the hole diameter");
  }
  const double head = spec.head_diameter / 2.0;
  const double shaft = spec.diameter / 2.0;
  const double slope = std::tan(spec.head_angle / 2.0);
  const double cone_depth = (head - shaft) / slope;
  if (spec.depth <= cone_depth) {
    throw std::invalid_argument("the hole must be deeper than the countersink");
  }
  return {{0.0, -kHoleOvershoot}, {head + kHoleOvershoot * slope, -kHoleOvershoot}, {shaft, cone_depth},
          {shaft, spec.depth}, {0.0, spec.depth}};
}

Section simple_section(const HoleSpec &spec) {
  const double shaft = spec.diameter / 2.0;
  return {{0.0, -kHoleOvershoot}, {shaft, -kHoleOvershoot}, {shaft, spec.depth}, {0.0, spec.depth}};
}

Section section_of(const HoleSpec &spec) {
  switch (spec.kind) {
  case HoleKind::Simple:
    return simple_section(spec);
  case HoleKind::Counterbore:
    return counterbore_section(spec);
  case HoleKind::Countersink:
    return countersink_section(spec);
  default:
    throw std::invalid_argument("unknown hole type");
  }
}

} // namespace

std::unique_ptr<OcctShape> make_hole_tool(const HoleSpec &spec) {
  return guarded([&] {
    require_positive(spec.diameter, "hole diameter");
    require_positive(spec.depth, "hole depth");
    const gp_Pnt origin = to_point(spec.position, "hole position");
    const gp_Ax2 frame(origin, to_direction(spec.direction, "hole direction"));
    const Section section = section_of(spec);
    BRepBuilderAPI_MakePolygon polygon;
    for (const std::pair<double, double> &point : section) {
      const gp_Vec offset = gp_Vec(frame.XDirection()) * point.first + gp_Vec(frame.Direction()) * point.second;
      polygon.Add(origin.Translated(offset));
    }
    polygon.Close();
    const BRepBuilderAPI_MakeFace face(polygon.Wire(), true);
    BRepPrimAPI_MakeRevol maker(face.Face(), gp_Ax1(origin, frame.Direction()), kFullTurn);
    return sound_result(with_positive_volume(finished(maker, "hole tool")), "hole tool", "the hole tool has no volume");
  });
}

} // namespace daidalos
