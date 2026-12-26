// Solid features: extrude, revolve and boolean combination.
#include "daidalos-kernel/src/internal.h"

#include <algorithm>

#include <limits>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <gp_Ax1.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Pln.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

// Points checked on every edge when testing on which side of the axis a profile lies.
constexpr int kSideSamples = 16;

// Outward normal of a planar face.
gp_Dir face_normal(const TopoDS_Face &face) {
  const BRepAdaptor_Surface surface(face);
  if (surface.GetType() != GeomAbs_Plane) {
    throw std::invalid_argument("the profile must be planar");
  }
  gp_Dir normal = surface.Plane().Axis().Direction();
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return normal;
}

// Result of a boolean algorithm after merging faces that lie on the same surface.
template <typename Maker> TopoDS_Shape boolean_result(Maker &maker, const char *what) {
  if (maker.HasErrors()) {
    throw std::runtime_error(std::string("OpenCascade could not compute the ") + what +
                             "; the shapes may be invalid or touch in a degenerate way");
  }
  maker.SimplifyResult();
  return finished(maker, what);
}

TopoDS_Shape run_boolean(const TopoDS_Shape &target, const TopoDS_Shape &tool, BooleanKind kind) {
  switch (kind) {
  case BooleanKind::Fuse: {
    BRepAlgoAPI_Fuse maker(target, tool);
    return boolean_result(maker, "union");
  }
  case BooleanKind::Cut: {
    BRepAlgoAPI_Cut maker(target, tool);
    return boolean_result(maker, "cut");
  }
  case BooleanKind::Common: {
    BRepAlgoAPI_Common maker(target, tool);
    return boolean_result(maker, "intersection");
  }
  default:
    throw std::invalid_argument("unknown boolean operation");
  }
}

const char *empty_result_message(BooleanKind kind) {
  return kind == BooleanKind::Common ? "the bodies do not overlap, so the intersection is empty"
                                     : "the operation leaves no solid (the tool removes the whole body)";
}

// Smallest and largest signed distance (mm) of the face from the axis line, measured towards `side`.
std::pair<double, double> side_range(const TopoDS_Face &face, const gp_Ax1 &axis, const gp_Dir &side) {
  double lowest = std::numeric_limits<double>::max();
  double highest = std::numeric_limits<double>::lowest();
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
    for (int i = 0; i <= kSideSamples; ++i) {
      const double parameter = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / kSideSamples;
      const double offset = gp_Vec(axis.Location(), curve.Value(parameter)).Dot(gp_Vec(side));
      lowest = std::min(lowest, offset);
      highest = std::max(highest, offset);
    }
  }
  return {lowest, highest};
}

// The revolve axis must lie in the profile plane and the profile must stay on one side of it.
void require_axis_beside_profile(const TopoDS_Face &face, const gp_Ax1 &axis) {
  const gp_Dir normal = face_normal(face);
  const gp_Pln plane = BRepAdaptor_Surface(face).Plane();
  if (std::fabs(axis.Direction().Dot(normal)) > kAngularTolerance || plane.Distance(axis.Location()) > kAxisTolerance) {
    throw std::invalid_argument("the revolve axis must lie in the plane of the profile");
  }
  const std::pair<double, double> range = side_range(face, axis, gp_Dir(normal.XYZ().Crossed(axis.Direction().XYZ())));
  if (range.first < -kAxisTolerance && range.second > kAxisTolerance) {
    throw std::invalid_argument("the profile crosses the revolve axis; it must stay on one side of it");
  }
}

// The solid(s) of a finished operation, or an error when the result is empty or invalid.
std::unique_ptr<OcctShape> sound_result(const TopoDS_Shape &shape, const char *what, const char *empty_message) {
  require_solid(shape, empty_message);
  require_sound_result(shape, what);
  return wrap(shape);
}

} // namespace

std::unique_ptr<OcctShape> extrude_face(const OcctShape &profile, double distance, bool symmetric) {
  return guarded([&] {
    const TopoDS_Face face = require_face(profile, "the profile");
    if (!std::isfinite(distance) || std::fabs(distance) < kMinSize || std::fabs(distance) > kMaxSize) {
      throw std::invalid_argument("extrude distance must be between 1e-6 and 1e9 in magnitude");
    }
    const gp_Vec offset(face_normal(face).XYZ() * distance);
    TopoDS_Shape base = face;
    if (symmetric) {
      gp_Trsf half_back;
      half_back.SetTranslation(offset.Reversed() * 0.5);
      base = face.Moved(TopLoc_Location(half_back));
    }
    BRepPrimAPI_MakePrism maker(base, offset);
    return sound_result(finished(maker, "extrusion"), "extrusion", "the extrusion produced no solid");
  });
}

std::unique_ptr<OcctShape> revolve_face(const OcctShape &profile, const AxisSpec &axis, double angle) {
  return guarded([&] {
    const TopoDS_Face face = require_face(profile, "the profile");
    if (!std::isfinite(angle) || angle <= kAngularTolerance || angle > kFullTurn + kAngularTolerance) {
      throw std::invalid_argument("revolve angle must be greater than 0 and at most a full turn (2 pi)");
    }
    const gp_Ax1 axis_line(to_point(axis.origin, "axis origin"), to_direction(axis.direction, "axis direction"));
    require_axis_beside_profile(face, axis_line);
    BRepPrimAPI_MakeRevol maker(face, axis_line, std::min(angle, kFullTurn));
    return sound_result(finished(maker, "revolution"), "revolution", "the revolution produced no solid");
  });
}

std::unique_ptr<OcctShape> combine_shapes(const OcctShape &target, const OcctShape &tool, BooleanKind kind) {
  return guarded([&] {
    return sound_result(run_boolean(target.shape, tool.shape, kind), "boolean operation", empty_result_message(kind));
  });
}

std::unique_ptr<OcctShapeList> new_shape_list() {
  return guarded([] { return std::make_unique<OcctShapeList>(); });
}

void shape_list_add(OcctShapeList &list, const OcctShape &shape) {
  guarded([&] {
    if (shape.shape.IsNull()) {
      throw std::invalid_argument("cannot add an empty shape to the list");
    }
    list.shapes.Append(shape.shape);
  });
}

std::unique_ptr<OcctShape> fuse_many(const OcctShapeList &list) {
  return guarded([&] {
    if (list.shapes.Size() < 2) {
      throw std::invalid_argument("a union needs at least two shapes");
    }
    TopTools_ListOfShape tools = list.shapes;
    TopTools_ListOfShape arguments;
    arguments.Append(tools.First());
    tools.RemoveFirst();
    BRepAlgoAPI_Fuse maker;
    maker.SetArguments(arguments);
    maker.SetTools(tools);
    maker.Build();
    return sound_result(boolean_result(maker, "union"), "union", "the union produced no solid");
  });
}

} // namespace daidalos
