#include "daidalos-kernel/src/internal.h"

#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>

namespace daidalos {

std::unique_ptr<OcctShape> make_box(double dx, double dy, double dz) {
  return guarded([&] {
    require_positive(dx, "box width");
    require_positive(dy, "box depth");
    require_positive(dz, "box height");
    BRepPrimAPI_MakeBox maker(dx, dy, dz);
    return wrap(finished(maker, "box"));
  });
}

std::unique_ptr<OcctShape> make_cylinder(double radius, double height) {
  return guarded([&] {
    require_positive(radius, "cylinder radius");
    require_positive(height, "cylinder height");
    BRepPrimAPI_MakeCylinder maker(radius, height);
    return wrap(finished(maker, "cylinder"));
  });
}

} // namespace daidalos
