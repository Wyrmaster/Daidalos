//! On-canvas handles (FR-26), the pure part: what a handle is, where it appears on the screen, which one a pointer is on,
//! and how a pointer drag becomes a value. A handle is one-dimensional: an arrow along a line (a signed distance) or a ring
//! about an axis (an angle). Nothing here knows GTK, the camera or a dialog; `handle_view.rs` connects it to the viewport
//! and `forms/handles.rs` to the dialog fields.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use super::camera::Ray;
use super::picking::segment_distance;

/// How far the pointer may be from a handle and still take it, in logical pixels (the arrow is drawn 8 pixels wide).
pub const HIT_RADIUS: f32 = 9.0;
/// The drawn length of an arrow, in pixels (its size on the screen does not change with the zoom).
pub const ARROW_LENGTH: f32 = 46.0;
/// The drawn radius of a ring, in pixels.
pub const RING_RADIUS: f32 = 54.0;
/// A line that is seen shorter than this many pixels per `PROBE_PIXELS` of world length is seen end-on: it has no
/// direction on the screen to drag along.
const END_ON_MIN: f32 = 4.0;
/// World length that is projected to find the direction and scale of a line on the screen, in pixels at the handle's depth.
const PROBE_PIXELS: f32 = 50.0;
/// Segments of a ring.
const RING_STEPS: usize = 72;
/// Two handles that are this much (pixels) near to the pointer are told apart by which is nearer to its tip.
const SAME_DISTANCE: f32 = 1.0;

/// The name of a handle within one dialog: stable while the dialog is open.
pub type HandleId = &'static str;

/// What a handle changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleUnit {
  /// A distance in mm.
  Length,
  /// An angle in radians.
  Angle,
}

/// Where a handle sits in the model and which line or axis it moves along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HandleShape {
  /// The grip is at `origin + direction * value`; `direction` is a unit vector.
  Arrow { origin: Vec3, direction: Vec3 },
  /// A circle about the axis through `center`; the grip is at the angle `value` from a fixed reference direction.
  #[cfg_attr(not(test), expect(dead_code, reason = "first made by the Rotate handle (T-121)"))]
  Ring { center: Vec3, axis: Vec3 },
}

/// A handle as the dialog describes it now. The value is in world units (mm along the arrow, radians about the ring).
#[derive(Clone, Debug, PartialEq)]
pub struct HandleModel {
  pub id: HandleId,
  pub shape: HandleShape,
  pub unit: HandleUnit,
  pub value: f64,
  /// Why the handle cannot be dragged (the field holds a parameter or a formula); `None` when it can.
  pub locked: Option<String>,
}

/// What the camera says about the world, for placing a handle on the screen.
pub struct HandleView<'a> {
  /// World point to pixel (none behind the camera).
  pub project: &'a dyn Fn(Vec3) -> Option<Vec2>,
  /// World length of one pixel at a point (its depth).
  pub pixel_size: &'a dyn Fn(Vec3) -> f32,
  /// The unit vector from the eye towards the scene at a point (to tell which way a ring turns).
  pub view_direction: &'a dyn Fn(Vec3) -> Vec3,
}

/// An arrow on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenArrow {
  /// Where the line starts (the origin of the model).
  pub from: Vec2,
  /// The grip: where the arrow starts.
  pub grip: Vec2,
  /// The tip of the arrow, `ARROW_LENGTH` pixels beyond the grip.
  pub tip: Vec2,
  /// The direction of the line on the screen (unit vector).
  pub unit: Vec2,
  /// How many pixels a world unit along the line is on the screen; zero when the line is seen end-on.
  pub pixels_per_unit: f32,
}

/// A ring on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenRing {
  pub center: Vec2,
  /// The circle as a closed polyline; a point behind the camera is `None`.
  pub points: Vec<Option<Vec2>>,
  /// The grip at the current angle.
  pub grip: Option<Vec2>,
  /// Whether a positive turn is counter-clockwise on the screen (the axis points towards the viewer).
  pub counter_clockwise: bool,
}

/// A handle placed on the screen.
#[derive(Clone, Debug, PartialEq)]
pub enum ScreenHandle {
  Arrow(ScreenArrow),
  Ring(ScreenRing),
}

impl ScreenHandle {
  /// Whether the pointer's movement can change the value (an arrow seen end-on cannot be dragged).
  pub fn is_draggable(&self) -> bool {
    match self {
      Self::Arrow(arrow) => arrow.pixels_per_unit > 0.0,
      Self::Ring(_) => true,
    }
  }
}

/// A unit vector perpendicular to `axis`.
fn perpendicular(axis: Vec3) -> Vec3 {
  let helper = if axis.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
  axis.cross(helper).normalize_or_zero()
}

/// The arrow of `origin`, `direction` and `value` on the screen; `None` when its grip is behind the camera.
fn place_arrow(view: &HandleView, origin: Vec3, direction: Vec3, value: f64) -> Option<ScreenArrow> {
  let from = (view.project)(origin)?;
  let grip_at = origin + direction * value as f32;
  let grip = (view.project)(grip_at)?;
  let probe = (view.pixel_size)(grip_at) * PROBE_PIXELS;
  // The line's direction on the screen, found with a point further along it (or before it when that one is behind).
  let ahead = (view.project)(grip_at + direction * probe).map(|point| point - grip);
  let behind = (view.project)(grip_at - direction * probe).map(|point| grip - point);
  let along = ahead.or(behind).unwrap_or(Vec2::ZERO);
  let seen = along.length();
  let usable = seen >= END_ON_MIN;
  // An arrow seen end-on points up; the value cannot be dragged then.
  let unit = if usable { along / seen } else { Vec2::new(0.0, -1.0) };
  Some(ScreenArrow {
    from,
    grip,
    tip: grip + unit * ARROW_LENGTH,
    unit,
    pixels_per_unit: if usable && probe > 0.0 { seen / probe } else { 0.0 },
  })
}

/// The ring about `axis` through `center` on the screen; `None` when its centre is behind the camera.
fn place_ring(view: &HandleView, (center, axis): (Vec3, Vec3), value: f64) -> Option<ScreenRing> {
  let middle = (view.project)(center)?;
  let radius = (view.pixel_size)(center) * RING_RADIUS;
  let (u, v) = (perpendicular(axis), axis.cross(perpendicular(axis)));
  let at = |angle: f32| center + (u * angle.cos() + v * angle.sin()) * radius;
  let points = (0..=RING_STEPS)
    .map(|step| (view.project)(at(step as f32 / RING_STEPS as f32 * TAU)))
    .collect();
  Some(ScreenRing {
    center: middle,
    points,
    grip: (view.project)(at(value as f32)),
    counter_clockwise: axis.dot((view.view_direction)(center)) < 0.0,
  })
}

/// Places a handle on the screen; `None` when it cannot be seen (behind the camera).
pub fn place(model: &HandleModel, view: &HandleView) -> Option<ScreenHandle> {
  match model.shape {
    HandleShape::Arrow { origin, direction } => {
      place_arrow(view, origin, direction, model.value).map(ScreenHandle::Arrow)
    }
    HandleShape::Ring { center, axis } => place_ring(view, (center, axis), model.value).map(ScreenHandle::Ring),
  }
}

/// The distance of the pointer from a handle, and how far along it (0 at the grip, 1 at the tip) the nearest point is.
fn distance(handle: &ScreenHandle, at: Vec2) -> (f32, f32) {
  match handle {
    ScreenHandle::Arrow(arrow) => segment_distance(at, arrow.grip, arrow.tip),
    ScreenHandle::Ring(ring) => ring
      .points
      .windows(2)
      .filter_map(|pair| Some(segment_distance(at, pair[0]?, pair[1]?)))
      .min_by(|a, b| a.0.total_cmp(&b.0))
      .unwrap_or((f32::INFINITY, 0.0)),
  }
}

/// The handle the pointer is on: the nearest one within `HIT_RADIUS`. Handles that are about as near are told apart by
/// the one whose nearest point is nearer to its tip (the three arrows of Move start at one point and point apart), then
/// by their order.
pub fn hit(handles: &[(HandleId, ScreenHandle)], at: Vec2) -> Option<HandleId> {
  handles
    .iter()
    .map(|(id, handle)| (*id, distance(handle, at)))
    .filter(|(_, (near, _))| *near <= HIT_RADIUS)
    .reduce(|best, next| {
      let (best_distance, best_along) = best.1;
      let (distance, along) = next.1;
      let nearer =
        distance + SAME_DISTANCE < best_distance || (distance < best_distance + SAME_DISTANCE && along > best_along);
      if nearer { next } else { best }
    })
    .map(|(id, _)| id)
}

/// Where along the line through `origin` in `direction` the pointer's ray passes it closest (the parameter of that point:
/// `origin + direction * t`). `None` when the ray runs parallel to the line: seen end-on, a drag has no meaning.
pub fn line_parameter(origin: Vec3, direction: Vec3, ray: &Ray) -> Option<f64> {
  let (u, v) = (direction.as_dvec3(), ray.direction.as_dvec3());
  let w = origin.as_dvec3() - ray.origin.as_dvec3();
  let (b, d, e) = (u.dot(v), u.dot(w), v.dot(w));
  let denominator = u.dot(u) * v.dot(v) - b * b;
  (denominator.abs() > 1e-9 * u.dot(u) * v.dot(v)).then(|| (b * e - v.dot(v) * d) / denominator)
}

/// The value of an arrow's handle for a pointer ray: the value at the press plus how far along the line the point under
/// the pointer is from the point the press grabbed. The point on the line under the pointer is exact in a perspective view
/// too, however the line points to the eye, so the grip stays under the pointer.
pub fn drag_along(line: (Vec3, Vec3), (start, grabbed): (f64, f64), ray: &Ray) -> Option<f64> {
  line_parameter(line.0, line.1, ray).map(|now| start + now - grabbed)
}

/// The angle a pointer step from `previous` to `now` turns a ring about `center`, in radians (positive about the axis, by
/// the right hand rule). A step never turns more than half a turn either way, so a drag around the ring adds up.
pub fn ring_step(ring_center: Vec2, (previous, now): (Vec2, Vec2), counter_clockwise: bool) -> f64 {
  // The screen's y axis points down: a counter-clockwise turn on the screen is a negative angle in screen terms.
  let angle = |point: Vec2| f64::from(-(point.y - ring_center.y)).atan2(f64::from(point.x - ring_center.x));
  let mut step = angle(now) - angle(previous);
  while step > std::f64::consts::PI {
    step -= std::f64::consts::TAU;
  }
  while step < -std::f64::consts::PI {
    step += std::f64::consts::TAU;
  }
  if counter_clockwise { step } else { -step }
}

/// The grid step of a unit in the unit's own measure: the precision of the settings for a length, one degree for an angle;
/// a tenth of it with Ctrl (fine steps).
pub fn snap_step(unit: HandleUnit, precision_mm: f64, fine: bool) -> f64 {
  let step = match unit {
    HandleUnit::Length => precision_mm,
    HandleUnit::Angle => 1.0_f64.to_radians(),
  };
  if fine { step / 10.0 } else { step }
}

/// `value` rounded to a multiple of `step`; a step that is not positive leaves it as it is.
pub fn snap(value: f64, step: f64) -> f64 {
  if step > 0.0 && step.is_finite() && value.is_finite() {
    // 3 * 0.1 is 0.30000000000000004: a billionth of a unit is below anything a dialog shows.
    ((value / step).round() * step * 1e9).round() / 1e9
  } else {
    value
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A plain view from +Z: x to the right, y up on the screen, 2 pixels per mm, 400 x 300 with the origin at the middle.
  fn project(point: Vec3) -> Option<Vec2> {
    (point.z < 100.0).then(|| Vec2::new(200.0 + point.x * 2.0, 150.0 - point.y * 2.0))
  }

  fn view() -> HandleView<'static> {
    HandleView {
      project: &project,
      pixel_size: &|_| 0.5,
      view_direction: &|_| -Vec3::Z,
    }
  }

  fn arrow_model(id: HandleId, direction: Vec3, value: f64) -> HandleModel {
    HandleModel {
      id,
      shape: HandleShape::Arrow {
        origin: Vec3::ZERO,
        direction,
      },
      unit: HandleUnit::Length,
      value,
      locked: None,
    }
  }

  fn placed(model: &HandleModel) -> (HandleId, ScreenHandle) {
    (model.id, place(model, &view()).unwrap())
  }

  #[test]
  fn an_arrow_starts_at_the_grip_and_has_a_constant_screen_length() {
    let near = place(&arrow_model("a", Vec3::X, 10.0), &view()).unwrap();
    let far = place(&arrow_model("a", Vec3::X, 40.0), &view()).unwrap();
    let (ScreenHandle::Arrow(near), ScreenHandle::Arrow(far)) = (near, far) else {
      panic!("arrows expected");
    };
    assert_eq!(near.grip, Vec2::new(220.0, 150.0));
    assert!(((near.tip - near.grip).length() - ARROW_LENGTH).abs() < 1e-3);
    assert!(
      ((far.tip - far.grip).length() - ARROW_LENGTH).abs() < 1e-3,
      "the same length far out"
    );
    assert!((near.pixels_per_unit - 2.0).abs() < 1e-3);
    assert_eq!(near.from, Vec2::new(200.0, 150.0));
  }

  #[test]
  fn a_handle_behind_the_camera_is_not_placed_and_not_hit() {
    let behind = arrow_model("a", Vec3::Z, 500.0);
    assert!(place(&behind, &view()).is_none());
    let ring = HandleModel {
      id: "r",
      shape: HandleShape::Ring {
        center: Vec3::new(0.0, 0.0, 500.0),
        axis: Vec3::Z,
      },
      unit: HandleUnit::Angle,
      value: 0.0,
      locked: None,
    };
    assert!(place(&ring, &view()).is_none());
    assert_eq!(hit(&[], Vec2::new(200.0, 150.0)), None);
  }

  /// The ray of a pixel of the plain view above (looking down -Z).
  fn ray(at: Vec2) -> Ray {
    Ray {
      origin: Vec3::new((at.x - 200.0) / 2.0, (150.0 - at.y) / 2.0, 50.0),
      direction: -Vec3::Z,
    }
  }

  #[test]
  fn an_arrow_seen_end_on_is_placed_pointing_up_but_cannot_be_dragged() {
    let end_on = placed(&arrow_model("z", Vec3::Z, 0.0)).1;
    let ScreenHandle::Arrow(arrow) = &end_on else {
      panic!("arrow expected");
    };
    assert_eq!(arrow.pixels_per_unit, 0.0);
    assert!(!end_on.is_draggable());
    assert_eq!(
      drag_along((Vec3::ZERO, Vec3::Z), (5.0, 0.0), &ray(Vec2::new(230.0, 180.0))),
      None
    );
  }

  #[test]
  fn a_drag_along_the_line_is_the_point_on_the_line_under_the_pointer() {
    let line = (Vec3::ZERO, Vec3::X);
    let grab = Vec2::new(230.0, 150.0);
    let grabbed = line_parameter(line.0, line.1, &ray(grab)).unwrap();
    let value = |to: Vec2| drag_along(line, (10.0, grabbed), &ray(to)).unwrap();
    // 20 pixels to the right is 10 mm further along x (2 pixels per mm).
    assert!((value(grab + Vec2::new(20.0, 0.0)) - 20.0).abs() < 1e-4);
    // Back past the origin gives a negative distance: the extrusion reverses.
    assert!((value(grab - Vec2::new(60.0, 0.0)) + 20.0).abs() < 1e-4);
    // Movement across the line changes nothing.
    assert!((value(grab + Vec2::new(0.0, 80.0)) - 10.0).abs() < 1e-4);
    // A line along y goes up the screen: dragging up is positive.
    let up = (Vec3::ZERO, Vec3::Y);
    let at_grab = line_parameter(up.0, up.1, &ray(grab)).unwrap();
    let moved = drag_along(up, (0.0, at_grab), &ray(grab - Vec2::new(0.0, 10.0))).unwrap();
    assert!((moved - 5.0).abs() < 1e-4);
  }

  #[test]
  fn a_line_pointing_at_the_eye_in_perspective_keeps_its_grip_under_the_pointer() {
    use crate::viewport::camera::Camera;
    let mut camera = Camera::default();
    camera.set_size(800.0, 600.0);
    let (right, _, back) = camera.basis();
    // Strongly towards the eye, a little aside so that it is not exactly end-on.
    let direction = (back + right * 0.25).normalize();
    let origin = camera.target();
    let grab = camera.project(origin + direction * 10.0, None).unwrap();
    let grabbed = line_parameter(origin, direction, &camera.ray(grab)).unwrap();
    assert!((grabbed - 10.0).abs() < 1e-2, "{grabbed}");
    for far in [30.0_f32, 60.0, 90.0] {
      let pointer = camera.project(origin + direction * far, None).unwrap();
      let value = drag_along((origin, direction), (10.0, grabbed), &camera.ray(pointer)).unwrap();
      let grip = camera.project(origin + direction * value as f32, None).unwrap();
      assert!(grip.distance(pointer) < 0.5, "at {far}: grip {grip}, pointer {pointer}");
      assert!((value - f64::from(far)).abs() < 0.05, "at {far}: {value}");
    }
  }

  #[test]
  fn a_foreshortened_line_scales_the_drag() {
    // The line is seen at a quarter of its length: the same pointer movement is four times as many mm.
    let ray = |at: Vec2| Ray {
      origin: Vec3::new((at.x - 200.0) / 0.5, 0.0, 50.0),
      direction: -Vec3::Z,
    };
    let grab = Vec2::new(200.0, 150.0);
    let grabbed = line_parameter(Vec3::ZERO, Vec3::X, &ray(grab)).unwrap();
    let value = drag_along((Vec3::ZERO, Vec3::X), (0.0, grabbed), &ray(grab + Vec2::new(10.0, 0.0))).unwrap();
    assert!((value - 20.0).abs() < 1e-3);
  }

  #[test]
  fn a_ring_turns_by_the_angle_the_pointer_sweeps_about_its_centre() {
    let centre = Vec2::new(100.0, 100.0);
    let right = Vec2::new(150.0, 100.0);
    let up = Vec2::new(100.0, 50.0);
    // Right to up on the screen is a quarter turn counter-clockwise.
    let quarter = ring_step(centre, (right, up), true);
    assert!((quarter - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
    // The axis pointing away from the viewer turns the other way.
    assert!((ring_step(centre, (right, up), false) + std::f64::consts::FRAC_PI_2).abs() < 1e-6);
    // Crossing the left side does not jump by a whole turn.
    let (above, below) = (Vec2::new(60.0, 99.0), Vec2::new(60.0, 101.0));
    assert!(ring_step(centre, (above, below), true).abs() < 0.1);
    // Not moving is no turn.
    assert_eq!(ring_step(centre, (right, right), true), 0.0);
  }

  #[test]
  fn a_ring_placed_about_the_view_axis_turns_counter_clockwise_when_the_axis_faces_the_viewer() {
    let model = HandleModel {
      id: "ring",
      shape: HandleShape::Ring {
        center: Vec3::ZERO,
        axis: Vec3::Z,
      },
      unit: HandleUnit::Angle,
      value: 0.0,
      locked: None,
    };
    let Some(ScreenHandle::Ring(ring)) = place(&model, &view()) else {
      panic!("ring expected");
    };
    assert!(ring.counter_clockwise, "+Z points at a viewer who looks along -Z");
    assert_eq!(ring.points.len(), RING_STEPS + 1);
    assert!(ring.points.iter().all(Option::is_some));
    let first = ring.points[0].unwrap();
    assert!(
      (first.distance(ring.center) - RING_RADIUS).abs() < 1e-2,
      "constant screen radius"
    );
  }

  #[test]
  fn the_pointer_takes_the_handle_within_the_radius_and_none_farther() {
    let handle = placed(&arrow_model("x", Vec3::X, 10.0));
    let on_shaft = Vec2::new(220.0 + 20.0, 150.0);
    assert_eq!(hit(std::slice::from_ref(&handle), on_shaft), Some("x"));
    let near = on_shaft + Vec2::new(0.0, HIT_RADIUS - 1.0);
    assert_eq!(hit(std::slice::from_ref(&handle), near), Some("x"));
    let far = on_shaft + Vec2::new(0.0, HIT_RADIUS + 3.0);
    assert_eq!(hit(std::slice::from_ref(&handle), far), None);
    // Beyond the tip counts only up to the radius.
    let past_tip = Vec2::new(220.0 + ARROW_LENGTH + HIT_RADIUS + 2.0, 150.0);
    assert_eq!(hit(&[handle], past_tip), None);
  }

  #[test]
  fn the_ring_is_taken_on_its_line_and_not_in_its_middle() {
    let model = HandleModel {
      id: "ring",
      shape: HandleShape::Ring {
        center: Vec3::ZERO,
        axis: Vec3::Z,
      },
      unit: HandleUnit::Angle,
      value: 0.0,
      locked: None,
    };
    let handle = placed(&model);
    let on_line = Vec2::new(200.0 + RING_RADIUS, 150.0);
    assert_eq!(hit(std::slice::from_ref(&handle), on_line), Some("ring"));
    assert_eq!(
      hit(&[handle], Vec2::new(200.0, 150.0)),
      None,
      "the middle is the model's"
    );
  }

  #[test]
  fn of_arrows_that_start_together_the_one_the_pointer_follows_wins() {
    // Move's three arrows all start at the origin and point apart on the screen.
    let handles = [
      placed(&arrow_model("x", Vec3::X, 0.0)),
      placed(&arrow_model("y", Vec3::Y, 0.0)),
    ];
    assert_eq!(hit(&handles, Vec2::new(200.0 + 30.0, 150.0)), Some("x"));
    assert_eq!(hit(&handles, Vec2::new(200.0, 150.0 - 30.0)), Some("y"));
    // At the shared start both are in reach: the earlier one wins (nothing else decides).
    assert_eq!(hit(&handles, Vec2::new(200.0, 150.0)), Some("x"));
  }

  #[test]
  fn snapping_goes_to_the_grid_and_ctrl_gives_a_tenth_of_it() {
    assert_eq!(snap(12.7, 0.5), 12.5);
    assert_eq!(snap(12.8, 0.5), 13.0);
    assert_eq!(snap(-0.2, 0.5), 0.0);
    assert_eq!(snap(0.3, 0.1), 0.3, "no float noise");
    assert_eq!(snap(7.123, 0.0), 7.123, "no step, no snapping");
    assert!(snap(f64::NAN, 1.0).is_nan());
    assert_eq!(snap_step(HandleUnit::Length, 0.5, false), 0.5);
    assert!((snap_step(HandleUnit::Length, 0.5, true) - 0.05).abs() < 1e-12);
    assert!((snap_step(HandleUnit::Angle, 0.5, false) - 1.0_f64.to_radians()).abs() < 1e-12);
    assert!((snap_step(HandleUnit::Angle, 0.5, true) - 0.1_f64.to_radians()).abs() < 1e-12);
  }
}
