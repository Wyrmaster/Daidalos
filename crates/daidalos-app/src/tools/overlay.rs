//! Geometry a tool draws over the viewport: polylines, points and text labels, anchored in the model (world or
//! sketch coordinates) or on the screen. The viewport side projects and paints them (`paint.rs`).

use daidalos_kernel::Plane;
use glam::{DVec3, Vec2, Vec3};

/// A plane with a 2D coordinate system (mm), for sketch tools and for drawing in a sketch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SketchFrame {
  pub origin: DVec3,
  /// The direction of the sketch's x axis (unit).
  pub x: DVec3,
  /// The direction of the sketch's y axis (unit).
  pub y: DVec3,
}

impl SketchFrame {
  /// The frame of a kernel plane: x along `x_dir`, y along `normal x x_dir` as the kernel lifts sketches.
  pub fn from_plane(plane: &Plane) -> Self {
    let (origin, x, normal) = (
      DVec3::from(plane.origin),
      DVec3::from(plane.x_dir),
      DVec3::from(plane.normal),
    );
    Self {
      origin,
      x,
      y: normal.cross(x),
    }
  }

  pub fn normal(&self) -> DVec3 {
    self.x.cross(self.y)
  }

  /// The point (u, v) of the plane in space.
  pub fn to_world(self, u: f64, v: f64) -> DVec3 {
    self.origin + self.x * u + self.y * v
  }

  /// Where a ray meets the plane, as (u, v); `None` when it is parallel or points away.
  pub fn intersect(&self, origin: Vec3, direction: Vec3) -> Option<(f64, f64)> {
    let (origin, direction) = (origin.as_dvec3(), direction.as_dvec3());
    let normal = self.normal();
    let denominator = normal.dot(direction);
    if denominator.abs() < 1e-9 {
      return None;
    }
    let t = normal.dot(self.origin - origin) / denominator;
    if t < 0.0 {
      return None;
    }
    let local = origin + direction * t - self.origin;
    Some((local.dot(self.x), local.dot(self.y)))
  }
}

/// Where an overlay item is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
  World(Vec3),
  /// A point (u, v) in a sketch plane.
  Sketch {
    frame: SketchFrame,
    u: f64,
    v: f64,
  },
  /// Pixels of the viewport (top left is 0, 0).
  Screen(Vec2),
}

impl Anchor {
  /// The point in space, for the anchors that have one.
  pub fn world(&self) -> Option<Vec3> {
    match self {
      Self::World(point) => Some(*point),
      Self::Sketch { frame, u, v } => Some(frame.to_world(*u, *v).as_vec3()),
      Self::Screen(_) => None,
    }
  }
}

/// How an item is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
  /// The accent colour.
  Normal,
  /// Something is wrong (the preview failed).
  Error,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OverlayItem {
  Polyline {
    points: Vec<Anchor>,
    closed: bool,
    stroke: Stroke,
  },
  Point {
    at: Anchor,
    stroke: Stroke,
  },
  /// A ring around a point, `radius` in pixels (the snap marker).
  Circle {
    at: Anchor,
    radius: f32,
    stroke: Stroke,
  },
  Label {
    at: Anchor,
    text: String,
    stroke: Stroke,
  },
}

/// Where an item is on the screen, given how the viewport projects points (`None`: behind the camera).
pub fn screen_position(anchor: &Anchor, project: &dyn Fn(Vec3) -> Option<Vec2>) -> Option<Vec2> {
  match anchor {
    Anchor::Screen(at) => Some(*at),
    other => project(other.world()?),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn xy() -> SketchFrame {
    SketchFrame::from_plane(&Plane::XY)
  }

  #[test]
  fn the_frame_of_a_plane_lifts_points_like_the_kernel() {
    let xz = SketchFrame::from_plane(&Plane::XZ);
    assert_eq!(xz.to_world(2.0, 3.0), DVec3::new(2.0, 0.0, 3.0));
    assert_eq!(xy().to_world(2.0, 3.0), DVec3::new(2.0, 3.0, 0.0));
    assert_eq!(xy().normal(), DVec3::Z);
  }

  #[test]
  fn a_ray_meets_the_plane_where_the_geometry_says() {
    let hit = xy().intersect(Vec3::new(1.0, 2.0, 10.0), Vec3::new(0.0, 0.0, -1.0));
    assert_eq!(hit, Some((1.0, 2.0)));
    let slanted = xy().intersect(Vec3::new(0.0, 0.0, 10.0), Vec3::new(1.0, 0.0, -1.0));
    let (u, v) = slanted.unwrap();
    assert!((u - 10.0).abs() < 1e-9 && v.abs() < 1e-9);
  }

  #[test]
  fn a_parallel_ray_or_one_pointing_away_misses() {
    assert_eq!(xy().intersect(Vec3::new(0.0, 0.0, 5.0), Vec3::X), None);
    assert_eq!(xy().intersect(Vec3::new(0.0, 0.0, 5.0), Vec3::Z), None);
  }

  #[test]
  fn anchors_project_or_stay_on_the_screen() {
    let project = |point: Vec3| Some(Vec2::new(point.x, point.y) * 2.0);
    let sketch = Anchor::Sketch {
      frame: xy(),
      u: 3.0,
      v: 4.0,
    };
    assert_eq!(screen_position(&sketch, &project), Some(Vec2::new(6.0, 8.0)));
    assert_eq!(
      screen_position(&Anchor::Screen(Vec2::new(5.0, 6.0)), &project),
      Some(Vec2::new(5.0, 6.0))
    );
    assert_eq!(screen_position(&Anchor::World(Vec3::ONE), &|_| None), None);
  }
}
