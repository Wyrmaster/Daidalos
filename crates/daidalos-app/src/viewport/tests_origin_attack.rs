//! Tester attacks on picking the origin axes and planes (AC-27.1, AC-27.2): odd camera positions, zoomed in so that an
//! axis ends behind the eye, planes seen edge-on, rays that are not finite.

use glam::{Vec2, Vec3};

use super::camera::{Camera, Ray};
use super::origin::{OriginView, OriginWanted, origin_pick_at};
use super::picking::{origin_plane_at, origin_plane_hit};

const AXES: OriginWanted = OriginWanted {
  axes: true,
  planes: false,
};

fn view<'a>(project: &'a dyn Fn(Vec3) -> Option<Vec2>, ray: &'a Ray, at: Vec2, half: f32) -> OriginView<'a> {
  OriginView { project, ray, at, half }
}

#[test]
#[ignore = "bug F-1: an origin axis whose far end is behind the eye cannot be picked, although its near part is on screen"]
fn a_zoomed_in_camera_can_still_pick_the_visible_part_of_an_axis() {
  let mut camera = Camera::default();
  camera.set_size(800.0, 600.0);
  let mut pose = camera.pose();
  pose.distance = 15.0;
  camera.set_pose(pose);
  let project = camera.projector(None);
  // A model of radius 100 mm: the quads are 80 mm, the axes 92 mm long.
  let half = 80.0;
  let on_x = project(Vec3::X * 3.0).expect("a point 3 mm along X is in front of the camera");
  assert!(
    on_x.x > 0.0 && on_x.x < 800.0 && on_x.y > 0.0 && on_x.y < 600.0,
    "on screen: {on_x:?}"
  );
  let ray = camera.ray(on_x);
  assert!(
    origin_pick_at(AXES, &view(&project, &ray, on_x, half), None).is_some(),
    "the pointer is on the drawn X axis"
  );
}

#[test]
fn a_ray_parallel_to_a_plane_or_not_finite_picks_no_plane_and_does_not_panic() {
  let flat = Ray {
    origin: Vec3::new(5.0, 5.0, 0.0),
    direction: Vec3::X,
  };
  // Runs inside the XY plane and parallel to the XZ plane, away from the YZ plane: edge-on to all three.
  assert!(origin_plane_hit(&flat, 50.0).is_none());
  for direction in [Vec3::NAN, Vec3::ZERO, Vec3::splat(f32::INFINITY)] {
    let ray = Ray {
      origin: Vec3::new(1.0, 2.0, 3.0),
      direction,
    };
    let _ = origin_plane_at(&ray, 50.0);
    let project = |_: Vec3| Some(Vec2::new(10.0, 10.0));
    let _ = origin_pick_at(
      OriginWanted {
        axes: true,
        planes: true,
      },
      &view(&project, &ray, Vec2::new(10.0, 10.0), 50.0),
      None,
    );
  }
}
