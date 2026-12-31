//! Picking the origin axes and planes in the viewport (FR-27): the hit tests (pure) and what a hit stands for. While a
//! dialog field asks for an axis, the three axis lines of the origin are hit by their distance on the screen; while it
//! asks for a plane, the three quads are hit by a ray. A body in front of the hit wins.

use daidalos_model::document::{OriginAxis, OriginPlane};
use glam::{Vec2, Vec3};

use super::camera::Ray;
use super::picking::{origin_plane_hit, segment_distance};

/// How near the pointer must be to an axis line, in logical pixels (the line is drawn 2.4 pixels wide).
pub const AXIS_PICK_RADIUS: f32 = 6.0;
/// The drawn axes are this much longer than the half size of the quads.
pub const AXIS_REACH: f32 = 1.15;
/// A body part this much behind a hit still counts as at the same place (a face lying in an origin plane).
const DEPTH_TOLERANCE: f32 = 1e-4;
/// Two axes closer than this many pixels to the pointer are told apart by their depth.
const SAME_DISTANCE: f32 = 1.0;

/// An origin axis or plane under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginPick {
  Axis(OriginAxis),
  Plane(OriginPlane),
}

impl OriginPick {
  /// What the viewport says while the pointer is on it.
  pub fn hover_text(self) -> &'static str {
    match self {
      Self::Axis(_) => "Pick an axis",
      Self::Plane(_) => "Pick a plane",
    }
  }
}

/// What a dialog field asks for, as far as the origin goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OriginWanted {
  pub axes: bool,
  pub planes: bool,
}

impl OriginWanted {
  pub fn any(self) -> bool {
    self.axes || self.planes
  }
}

/// A pointer position with the camera's view of it.
pub struct OriginView<'a> {
  /// World point to pixel (none behind the camera).
  pub project: &'a dyn Fn(Vec3) -> Option<Vec2>,
  /// The ray through the pointer.
  pub ray: &'a Ray,
  /// The pointer in logical pixels.
  pub at: Vec2,
  /// Half size of the quads (`gl::passes::plane_half`).
  pub half: f32,
}

fn axis_direction(axis: OriginAxis) -> Vec3 {
  match axis {
    OriginAxis::X => Vec3::X,
    OriginAxis::Y => Vec3::Y,
    OriginAxis::Z => Vec3::Z,
  }
}

/// Distance along the ray of the point of the axis half line (as drawn) that is nearest to the ray.
fn axis_depth(direction: Vec3, (near, far): (f32, f32), ray: &Ray) -> f32 {
  let b = direction.dot(ray.direction);
  let denominator = 1.0 - b * b;
  let s = if denominator < 1e-6 {
    near
  } else {
    // Lines `direction * s` and `origin + ray * u`; the vector between the two start points is `-origin`.
    let (d, e) = (-direction.dot(ray.origin), -ray.direction.dot(ray.origin));
    ((b * e - d) / denominator).clamp(near, far)
  };
  (direction * s - ray.origin).dot(ray.direction)
}

/// The visible parameter range of an axis and the screen points of its two ends.
type AxisPart = ((f32, f32), (Vec2, Vec2));

/// Bisection steps that find where an axis crosses the camera's near plane.
const CLIP_STEPS: u32 = 24;

/// The last parameter between `seen` (in front of the eye) and `hidden` (behind it) that is still in front of the eye.
fn bisect_edge(at: &dyn Fn(f32) -> Option<Vec2>, mut seen: f32, mut hidden: f32) -> f32 {
  for _ in 0..CLIP_STEPS {
    let middle = (seen + hidden) / 2.0;
    if at(middle).is_some() {
      seen = middle;
    } else {
      hidden = middle;
    }
  }
  seen
}

/// The part of the axis half line `0..=length` that is in front of the eye, as the two parameters and their screen points.
/// `project` gives `None` for a point behind the eye; the axis crosses that boundary at most once, so it is bisected.
fn visible_part(project: &dyn Fn(Vec3) -> Option<Vec2>, direction: Vec3, length: f32) -> Option<AxisPart> {
  let at = |s: f32| project(direction * s);
  match (at(0.0), at(length)) {
    (Some(a), Some(b)) => Some(((0.0, length), (a, b))),
    (Some(a), None) => {
      let seen = bisect_edge(&at, 0.0, length);
      Some(((0.0, seen), (a, at(seen)?)))
    }
    (None, Some(b)) => {
      let seen = bisect_edge(&at, length, 0.0);
      Some(((seen, length), (at(seen)?, b)))
    }
    (None, None) => None,
  }
}

/// The axis line nearest to the pointer within `AXIS_PICK_RADIUS`, with its depth along the ray. An axis seen end-on is a
/// point on the screen and still hit there; of two axes at the same distance the nearer one to the eye wins.
pub fn origin_axis_at(view: &OriginView) -> Option<(OriginAxis, f32)> {
  let length = view.half * AXIS_REACH;
  [OriginAxis::X, OriginAxis::Y, OriginAxis::Z]
    .into_iter()
    .filter_map(|axis| {
      let direction = axis_direction(axis);
      let (range, (from, to)) = visible_part(view.project, direction, length)?;
      let (distance, _) = segment_distance(view.at, from, to);
      (distance <= AXIS_PICK_RADIUS).then(|| (axis, distance, axis_depth(direction, range, view.ray)))
    })
    .reduce(|best, next| {
      let nearer = next.1 + SAME_DISTANCE < best.1 || (next.1 < best.1 + SAME_DISTANCE && next.2 < best.2);
      if nearer { next } else { best }
    })
    .map(|(axis, _, depth)| (axis, depth))
}

/// The origin thing under the pointer that a field asks for: an axis line wins over the quad it lies in. A body whose
/// face is in front of the hit or level with it (`body_depth`, along the same ray) wins over it: a face lying in a quad
/// is what is drawn there, so it is the pick (AC-27.7 tie rule).
pub fn origin_pick_at(wanted: OriginWanted, view: &OriginView, body_depth: Option<f32>) -> Option<OriginPick> {
  let axis = wanted
    .axes
    .then(|| origin_axis_at(view))
    .flatten()
    .map(|(axis, depth)| (OriginPick::Axis(axis), depth));
  let found = axis.or_else(|| {
    wanted
      .planes
      .then(|| origin_plane_hit(view.ray, view.half))
      .flatten()
      .map(|(plane, depth)| (OriginPick::Plane(plane), depth))
  })?;
  let hidden = body_depth.is_some_and(|body| body <= found.1 + DEPTH_TOLERANCE * found.1.max(1.0));
  (!hidden).then_some(found.0)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::camera::Camera;

  /// A camera looking at the origin from (1, -1, 0.7) times `distance`, 800 x 600.
  fn camera() -> Camera {
    let mut camera = Camera::default();
    camera.set_size(800.0, 600.0);
    camera
  }

  fn view_of<'a>(project: &'a dyn Fn(Vec3) -> Option<Vec2>, ray: &'a Ray, at: Vec2) -> OriginView<'a> {
    OriginView {
      project,
      ray,
      at,
      half: 50.0,
    }
  }

  const AXES: OriginWanted = OriginWanted {
    axes: true,
    planes: false,
  };
  const PLANES: OriginWanted = OriginWanted {
    axes: false,
    planes: true,
  };

  #[test]
  fn a_pointer_on_an_axis_line_hits_it_and_one_far_from_all_hits_nothing() {
    let camera = camera();
    let project = camera.projector(None);
    let on_x = project(Vec3::X * 30.0).unwrap();
    let ray = camera.ray(on_x);
    assert_eq!(
      origin_pick_at(AXES, &view_of(&project, &ray, on_x), None),
      Some(OriginPick::Axis(OriginAxis::X))
    );
    let near = on_x + Vec2::new(0.0, AXIS_PICK_RADIUS - 1.0);
    let ray = camera.ray(near);
    assert!(origin_pick_at(AXES, &view_of(&project, &ray, near), None).is_some());
    let far = on_x + Vec2::new(0.0, AXIS_PICK_RADIUS + 20.0);
    let ray = camera.ray(far);
    assert_eq!(origin_pick_at(AXES, &view_of(&project, &ray, far), None), None);
  }

  #[test]
  fn nothing_is_hit_that_is_not_asked_for() {
    let camera = camera();
    let project = camera.projector(None);
    let on_y = project(Vec3::Y * 20.0).unwrap();
    let ray = camera.ray(on_y);
    let view = view_of(&project, &ray, on_y);
    assert_eq!(origin_pick_at(OriginWanted::default(), &view, None), None);
    assert!(!OriginWanted::default().any());
    assert_eq!(
      origin_pick_at(PLANES, &view, None).map(|pick| pick.hover_text()),
      Some("Pick a plane")
    );
  }

  #[test]
  fn an_axis_seen_edge_on_is_a_point_on_the_screen_that_is_still_hit() {
    // Looking straight down the z axis: the z line is a point at the origin.
    let mut camera = camera();
    camera.set_orientation(glam::Quat::IDENTITY);
    let project = camera.projector(None);
    let centre = project(Vec3::ZERO).unwrap();
    let ray = camera.ray(centre);
    let hit = origin_axis_at(&view_of(&project, &ray, centre));
    assert!(hit.is_some(), "the three lines meet at the origin, one of them is hit");
    let away = centre + Vec2::new(0.0, 100.0);
    let ray = camera.ray(away);
    assert_eq!(origin_axis_at(&view_of(&project, &ray, away)), None);
  }

  #[test]
  fn of_two_axes_that_overlap_on_the_screen_the_one_nearer_to_the_eye_wins() {
    // A projection that draws the x and the y line on top of each other; the ray is slanted so that y is nearer.
    let project = |point: Vec3| Some(Vec2::new(400.0 + point.x + point.y, 300.0));
    let ray = Ray {
      origin: Vec3::new(20.0, 100.0, 50.0),
      direction: Vec3::new(0.0, -1.0, -1.0).normalize(),
    };
    let view = view_of(&project, &ray, Vec2::new(420.0, 300.0));
    let (axis, _) = origin_axis_at(&view).unwrap();
    let (x, y) = (
      axis_depth(Vec3::X, (0.0, 57.5), &ray),
      axis_depth(Vec3::Y, (0.0, 57.5), &ray),
    );
    assert_eq!(axis == OriginAxis::X, x < y);
  }

  #[test]
  fn the_axis_depth_is_where_the_ray_passes_the_line() {
    let ray = Ray {
      origin: Vec3::new(10.0, 0.0, 100.0),
      direction: -Vec3::Z,
    };
    assert!((axis_depth(Vec3::X, (0.0, 57.5), &ray) - 100.0).abs() < 1e-3);
    let beyond = Ray {
      origin: Vec3::new(90.0, 0.0, 100.0),
      direction: -Vec3::Z,
    };
    assert!(
      (axis_depth(Vec3::X, (0.0, 57.5), &beyond) - 100.0).abs() < 1e-3,
      "the line ends at its length"
    );
  }

  #[test]
  fn a_quad_is_hit_by_the_ray_and_an_axis_in_it_wins_over_it() {
    let camera = camera();
    let project = camera.projector(None);
    let on_x = project(Vec3::X * 30.0).unwrap();
    let ray = camera.ray(on_x);
    let both = OriginWanted {
      axes: true,
      planes: true,
    };
    let view = view_of(&project, &ray, on_x);
    assert_eq!(origin_pick_at(both, &view, None), Some(OriginPick::Axis(OriginAxis::X)));
    assert_eq!(
      origin_pick_at(PLANES, &view, None).map(|pick| pick.hover_text()),
      Some("Pick a plane")
    );
    assert_eq!(OriginPick::Axis(OriginAxis::Z).hover_text(), "Pick an axis");
  }

  #[test]
  fn a_body_in_front_wins_and_one_behind_does_not() {
    let camera = camera();
    let project = camera.projector(None);
    let on_x = project(Vec3::X * 30.0).unwrap();
    let ray = camera.ray(on_x);
    let view = view_of(&project, &ray, on_x);
    let (_, depth) = origin_axis_at(&view).unwrap();
    assert!(
      origin_pick_at(AXES, &view, Some(depth - 5.0)).is_none(),
      "a face in front"
    );
    assert!(
      origin_pick_at(AXES, &view, Some(depth + 5.0)).is_some(),
      "a face behind"
    );
    assert!(
      origin_pick_at(AXES, &view, Some(depth)).is_none(),
      "a face at the same place wins (tie rule)"
    );
  }
}
