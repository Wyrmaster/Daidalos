//! The raw `cxx` bridge to `bridge.cpp`. Private to the crate: use the safe types in `shape` and `lock`.

#[cxx::bridge(namespace = "daidalos")]
pub(crate) mod ffi {
  /// Axis-aligned bounding box as returned by OCCT.
  #[derive(Debug, Clone, Copy)]
  struct Bounds {
    min_x: f64,
    min_y: f64,
    min_z: f64,
    max_x: f64,
    max_y: f64,
    max_z: f64,
  }

  unsafe extern "C++" {
    include!("daidalos-kernel/src/bridge.h");

    type OcctShape;

    fn make_box(dx: f64, dy: f64, dz: f64) -> Result<UniquePtr<OcctShape>>;
    fn make_cylinder(radius: f64, height: f64) -> Result<UniquePtr<OcctShape>>;
    fn shape_volume(shape: &OcctShape) -> Result<f64>;
    fn shape_bounds(shape: &OcctShape) -> Result<Bounds>;
  }
}
