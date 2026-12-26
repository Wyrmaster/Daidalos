// Rigid motion, scaling and mirroring of shapes. All of them return a copy and leave the input untouched.
#include "daidalos-kernel/src/internal.h"

#include <BRepBuilderAPI_Transform.hxx>
#include <gp_Ax1.hxx>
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
