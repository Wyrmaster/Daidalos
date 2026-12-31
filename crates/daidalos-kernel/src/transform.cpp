// Rigid motion, scaling and mirroring of shapes. All of them return a copy and leave the input untouched.
#include "daidalos-kernel/src/internal.h"

#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepLib.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <GeomLib_IsPlanarSurface.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Mat.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

std::unique_ptr<OcctShape> transformed(const OcctShape &shape, const gp_Trsf &transformation) {
  BRepBuilderAPI_Transform maker(shape.shape, transformation, true);
  return wrap(finished(maker, "transformed shape"));
}

gp_Trsf rotation_of(const MoveSpec &move) {
  gp_Trsf rotation;
  require_finite(move.rotation_angle, "rotation angle");
  if (move.rotation_angle != 0.0) {
    const gp_Ax1 axis(to_point(move.rotation_origin, "rotation origin"),
                      to_direction(move.rotation_axis, "rotation axis"));
    rotation.SetRotation(axis, move.rotation_angle);
  }
  return rotation;
}

// Flat limit for turning a B-spline face back into a plane: the largest distance of the surface from its best plane.
constexpr double kPlanarTolerance = 1e-6;

// The plane a B-spline face lies in, with the normal on the side of the surface normal; null when the face is curved.
Handle(Geom_Plane) plane_of_flat_face(const Handle(Geom_Surface) &surface) {
  const GeomLib_IsPlanarSurface test(surface, kPlanarTolerance);
  if (!test.IsPlanar()) {
    return nullptr;
  }
  gp_Pln plane = test.Plan();
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  gp_Pnt at;
  gp_Vec du, dv;
  surface->D1(0.5 * (u0 + u1), 0.5 * (v0 + v1), at, du, dv);
  if (du.Crossed(dv).Dot(gp_Vec(plane.Axis().Direction())) < 0.0) {
    gp_Ax3 flipped = plane.Position();
    flipped.ZReverse();
    plane = gp_Pln(flipped);
  }
  return new Geom_Plane(plane);
}

// The general transformation approximates every face by a B-spline surface, flat ones included. An affine map keeps
// planes planar, so each B-spline face that is flat gets its plane back and its edges new pcurves on it.
void restore_planes(const TopoDS_Shape &shape) {
  BRep_Builder builder;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face &face = TopoDS::Face(faces.Current());
    TopLoc_Location location;
    const Handle(Geom_Surface) surface = BRep_Tool::Surface(face, location);
    if (surface.IsNull() || !Handle(Geom_Plane)::DownCast(surface).IsNull()) {
      continue;
    }
    const Handle(Geom_Plane) plane = plane_of_flat_face(surface);
    if (plane.IsNull()) {
      continue;
    }
    builder.UpdateFace(face, plane, location, BRep_Tool::Tolerance(face));
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      BRepLib::BuildPCurveForEdgeOnPlane(TopoDS::Edge(edges.Current()), face);
    }
  }
}

} // namespace

// Rotates first, then translates.
std::unique_ptr<OcctShape> move_shape(const OcctShape &shape, const MoveSpec &move) {
  return guarded([&] {
    const gp_Pnt offset = to_point(move.translation, "translation");
    gp_Trsf translation;
    translation.SetTranslation(gp_Vec(offset.XYZ()));
    return transformed(shape, translation.Multiplied(rotation_of(move)));
  });
}

std::unique_ptr<OcctShape> scale_shape(const OcctShape &shape, double cx, double cy, double cz, double factor) {
  return guarded([&] {
    require_positive(factor, "scale factor");
    gp_Trsf scaling;
    scaling.SetScale(to_point({cx, cy, cz}, "scale centre"), factor);
    return transformed(shape, scaling);
  });
}

// Scales about the centre with a factor per axis. The general transformation turns curved surfaces into B-spline
// approximations (a circle becomes an ellipse), so flat faces get their planes back and the result is checked like a
// new solid.
std::unique_ptr<OcctShape> scale_axes_shape(const OcctShape &shape, const AxisScaleSpec &scale) {
  return guarded([&] {
    const gp_Pnt centre = to_point(scale.centre, "scale centre");
    require_positive(scale.factors[0], "x scale factor");
    require_positive(scale.factors[1], "y scale factor");
    require_positive(scale.factors[2], "z scale factor");
    gp_GTrsf scaling;
    scaling.SetVectorialPart(gp_Mat(scale.factors[0], 0.0, 0.0, 0.0, scale.factors[1], 0.0, 0.0, 0.0, scale.factors[2]));
    // p' = c + D (p - c) = D p + (c - D c)
    scaling.SetTranslationPart(gp_XYZ(centre.X() * (1.0 - scale.factors[0]), centre.Y() * (1.0 - scale.factors[1]),
                                      centre.Z() * (1.0 - scale.factors[2])));
    BRepBuilderAPI_GTransform maker(shape.shape, scaling, true);
    const TopoDS_Shape &result = finished(maker, "scaled shape");
    restore_planes(result);
    return sound_result(result, "scale", "the scaled shape is empty");
  });
}

// Mirrors about the plane through `plane.origin` with normal `plane.direction`.
std::unique_ptr<OcctShape> mirror_shape(const OcctShape &shape, const AxisSpec &plane) {
  return guarded([&] {
    gp_Trsf mirroring;
    mirroring.SetMirror(gp_Ax2(to_point(plane.origin, "mirror plane origin"),
                               to_direction(plane.direction, "mirror plane normal")));
    return transformed(shape, mirroring);
  });
}

} // namespace daidalos
