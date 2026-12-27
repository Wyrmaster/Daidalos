//! View cube: where it sits, what a pointer position hits, and which view a click selects. Pure logic; the renderer draws
//! the cube with the same matrix and the same region rule.

use glam::{Mat4, Quat, Vec2, Vec3};

use super::camera::orthographic_gl;

/// Side of the square the cube is drawn in, in logical pixels, and the gap to the viewport edge.
pub const CUBE_SIZE: f32 = 120.0;
pub const CUBE_MARGIN: f32 = 12.0;
/// Half extent of the orthographic view of the cube; the corner of the unit cube is at most 1.74 from its centre.
pub const CUBE_HALF_EXTENT: f32 = 1.9;
/// Where a face ends and its edge strip starts, in cube coordinates (the cube spans -1..1).
pub const REGION_LIMIT: f32 = 0.6;

/// One of the 26 clickable parts of the cube: 6 faces, 12 edges, 8 corners. Each component is -1, 0 or 1 and gives the
/// side of the cube; the vector points from the centre to the part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CubeRegion {
  pub x: i8,
  pub y: i8,
  pub z: i8,
}

impl CubeRegion {
  /// The direction from the target to the eye that this region selects.
  pub fn direction(self) -> Vec3 {
    Vec3::new(f32::from(self.x), f32::from(self.y), f32::from(self.z)).normalize()
  }

  /// Number of non-zero components: 1 face, 2 edge, 3 corner.
  pub fn order(self) -> u8 {
    [self.x, self.y, self.z].iter().filter(|c| **c != 0).count() as u8
  }
}

fn side(value: f32) -> i8 {
  if value > REGION_LIMIT {
    1
  } else if value < -REGION_LIMIT {
    -1
  } else {
    0
  }
}

/// The region of a point on the surface of the cube.
pub fn region_at(point: Vec3) -> Option<CubeRegion> {
  let region = CubeRegion {
    x: side(point.x),
    y: side(point.y),
    z: side(point.z),
  };
  (region.order() > 0).then_some(region)
}

/// The square the cube is drawn in: top left corner and side, in logical pixels, for a viewport of this size.
pub fn cube_rect(viewport: Vec2) -> (Vec2, f32) {
  let side = CUBE_SIZE.min(viewport.x.min(viewport.y) * 0.4).max(0.0);
  (Vec2::new(viewport.x - side - CUBE_MARGIN, CUBE_MARGIN), side)
}

/// View-projection matrix of the cube: the camera's rotation only, orthographic.
pub fn cube_matrix(orientation: Quat) -> Mat4 {
  let projection = orthographic_gl(
    -CUBE_HALF_EXTENT,
    CUBE_HALF_EXTENT,
    -CUBE_HALF_EXTENT,
    CUBE_HALF_EXTENT,
    0.1,
    20.0,
  );
  projection * Mat4::from_rotation_translation(orientation, orientation * Vec3::Z * 10.0).inverse()
}

/// Where a ray of the orthographic cube view enters the box -1..1, as the slab method.
fn enter_box(origin: Vec3, direction: Vec3) -> Option<Vec3> {
  let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
  for axis in 0..3 {
    if direction[axis].abs() < 1e-9 {
      if origin[axis].abs() > 1.0 {
        return None;
      }
      continue;
    }
    let (a, b) = (
      (-1.0 - origin[axis]) / direction[axis],
      (1.0 - origin[axis]) / direction[axis],
    );
    near = near.max(a.min(b));
    far = far.min(a.max(b));
  }
  (near <= far && far >= 0.0).then(|| origin + direction * near.max(0.0))
}

/// The region under the pointer, or `None` when it is not over the cube.
pub fn hit(pointer: Vec2, viewport: Vec2, orientation: Quat) -> Option<CubeRegion> {
  let (origin, side) = cube_rect(viewport);
  if side <= 0.0 {
    return None;
  }
  let local = (pointer - origin) / side;
  if local.x < 0.0 || local.y < 0.0 || local.x > 1.0 || local.y > 1.0 {
    return None;
  }
  let (x, y) = (
    (local.x * 2.0 - 1.0) * CUBE_HALF_EXTENT,
    (1.0 - local.y * 2.0) * CUBE_HALF_EXTENT,
  );
  let (right, up, back) = (orientation * Vec3::X, orientation * Vec3::Y, orientation * Vec3::Z);
  let point = enter_box(right * x + up * y + back * 10.0, -back)?;
  region_at(point)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::pose::{StandardView, orientation_for_direction};

  const VIEWPORT: Vec2 = Vec2::new(800.0, 600.0);

  fn centre() -> Vec2 {
    let (origin, side) = cube_rect(VIEWPORT);
    origin + Vec2::splat(side * 0.5)
  }

  #[test]
  fn the_middle_of_the_cube_hits_the_face_that_looks_at_the_camera() {
    for view in [
      StandardView::Front,
      StandardView::Back,
      StandardView::Left,
      StandardView::Right,
      StandardView::Top,
      StandardView::Bottom,
    ] {
      let region = hit(centre(), VIEWPORT, orientation_for_direction(view.eye_direction())).unwrap();
      assert_eq!(region.order(), 1, "{view:?}");
      assert!((region.direction() - view.eye_direction()).length() < 1e-5, "{view:?}");
    }
  }

  #[test]
  fn isometric_centre_is_the_corner_and_clicking_it_gives_the_isometric_view() {
    let region = hit(
      centre(),
      VIEWPORT,
      orientation_for_direction(StandardView::Isometric.eye_direction()),
    )
    .unwrap();
    assert_eq!(region, CubeRegion { x: 1, y: -1, z: 1 });
    assert!((region.direction() - StandardView::Isometric.eye_direction()).length() < 1e-5);
  }

  #[test]
  fn near_the_rim_of_a_face_the_edge_strip_is_hit() {
    let orientation = orientation_for_direction(StandardView::Front.eye_direction());
    let (origin, side) = cube_rect(VIEWPORT);
    let near_top = origin + Vec2::new(side * 0.5, side * 0.5 * (1.0 - 0.9 / CUBE_HALF_EXTENT));
    let region = hit(near_top, VIEWPORT, orientation).unwrap();
    assert_eq!(region, CubeRegion { x: 0, y: -1, z: 1 });
  }

  #[test]
  fn outside_the_cube_nothing_is_hit() {
    let orientation = orientation_for_direction(StandardView::Front.eye_direction());
    assert!(hit(Vec2::new(10.0, 300.0), VIEWPORT, orientation).is_none());
    let (origin, _) = cube_rect(VIEWPORT);
    assert!(
      hit(origin + Vec2::new(1.0, 1.0), VIEWPORT, orientation).is_none(),
      "corner of the square, beside the cube"
    );
  }

  #[test]
  fn the_cube_is_smaller_in_a_tiny_viewport() {
    let (_, side) = cube_rect(Vec2::new(100.0, 100.0));
    assert!((side - 40.0).abs() < 1e-4);
  }

  #[test]
  fn region_rule_covers_all_26_parts() {
    let mut seen = std::collections::HashSet::new();
    for x in [-1.0, 0.0, 1.0] {
      for y in [-1.0, 0.0, 1.0] {
        for z in [-1.0, 0.0, 1.0] {
          if let Some(region) = region_at(Vec3::new(x, y, z)) {
            seen.insert(region);
          }
        }
      }
    }
    assert_eq!(seen.len(), 26);
  }

  #[test]
  fn matrix_maps_the_cube_into_the_clip_volume() {
    let matrix = cube_matrix(orientation_for_direction(Vec3::new(1.0, -1.0, 1.0)));
    let cube = crate::viewport::bounds::Aabb {
      min: Vec3::NEG_ONE,
      max: Vec3::ONE,
    };
    for corner in cube.corners() {
      let clip = matrix * corner.extend(1.0);
      assert!(
        clip.x.abs() <= 1.0 && clip.y.abs() <= 1.0 && clip.z.abs() <= 1.0,
        "{clip:?}"
      );
    }
  }
}
