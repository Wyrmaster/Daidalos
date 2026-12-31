//! Camera poses, standard views and the eased transition between two poses.

use glam::{Quat, Vec3};

use super::camera::orientation_from_angles;

/// Length of an animated change of view.
pub const TRANSITION_SECONDS: f32 = 0.35;

/// Everything that places the camera: the point it looks at, the distance to it and the rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
  pub target: Vec3,
  pub distance: f32,
  pub orientation: Quat,
}

/// The seven standard views of the view cube and the number pad. Z is up; "front" looks along +Y.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandardView {
  Front,
  Back,
  Left,
  Right,
  Top,
  Bottom,
  Isometric,
}

impl StandardView {
  pub const ALL: [Self; 7] = [
    Self::Front,
    Self::Back,
    Self::Left,
    Self::Right,
    Self::Top,
    Self::Bottom,
    Self::Isometric,
  ];

  /// The direction from the target to the eye.
  pub fn eye_direction(self) -> Vec3 {
    match self {
      Self::Front => Vec3::NEG_Y,
      Self::Back => Vec3::Y,
      Self::Left => Vec3::NEG_X,
      Self::Right => Vec3::X,
      Self::Top => Vec3::Z,
      Self::Bottom => Vec3::NEG_Z,
      Self::Isometric => Vec3::new(1.0, -1.0, 1.0).normalize(),
    }
  }

  /// Name of the window action (`view-front`) and menu label.
  pub fn action(self) -> &'static str {
    match self {
      Self::Front => "view-front",
      Self::Back => "view-back",
      Self::Left => "view-left",
      Self::Right => "view-right",
      Self::Top => "view-top",
      Self::Bottom => "view-bottom",
      Self::Isometric => "view-isometric",
    }
  }

  pub fn label(self) -> &'static str {
    match self {
      Self::Front => "Front",
      Self::Back => "Back",
      Self::Left => "Left",
      Self::Right => "Right",
      Self::Top => "Top",
      Self::Bottom => "Bottom",
      Self::Isometric => "Isometric",
    }
  }
}

/// Azimuth and elevation of the eye for a direction from the target to the eye. At the poles the azimuth keeps the
/// front of the model at the bottom of the screen (top view) or the top (bottom view): the same as `Front`.
pub fn angles_for_direction(direction: Vec3) -> (f32, f32) {
  let direction = direction.normalize_or_zero();
  if direction == Vec3::ZERO {
    return (-std::f32::consts::FRAC_PI_2, 0.0);
  }
  let pitch = direction.z.clamp(-1.0, 1.0).asin();
  let horizontal = direction.truncate();
  let yaw = if horizontal.length() > 1e-4 {
    horizontal.y.atan2(horizontal.x)
  } else {
    -std::f32::consts::FRAC_PI_2
  };
  (yaw, pitch)
}

/// The rotation of a camera that looks at the target from `direction` with Z up.
pub fn orientation_for_direction(direction: Vec3) -> Quat {
  let (yaw, pitch) = angles_for_direction(direction);
  orientation_from_angles(yaw, pitch)
}

/// Smooth start and end: 0 at 0, 1 at 1, slope 0 at both ends.
pub fn ease_in_out(t: f32) -> f32 {
  let t = t.clamp(0.0, 1.0);
  t * t * (3.0 - 2.0 * t)
}

/// An animated change from one pose to another, advanced by the frame clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
  from: Pose,
  to: Pose,
  duration: f32,
  elapsed: f32,
}

impl Transition {
  pub fn new(from: Pose, to: Pose, duration: f32) -> Self {
    Self {
      from,
      to,
      duration: duration.max(1e-3),
      elapsed: 0.0,
    }
  }

  /// The pose the transition ends at.
  pub fn goal(&self) -> Pose {
    self.to
  }

  /// Advances by `dt` seconds. Returns the pose to show and whether the transition is over.
  pub fn advance(&mut self, dt: f32) -> (Pose, bool) {
    self.elapsed += dt.max(0.0);
    if self.elapsed >= self.duration {
      return (self.to, true);
    }
    (self.at(ease_in_out(self.elapsed / self.duration)), false)
  }

  /// The pose at eased progress `e` (0..=1): the target moves linearly, the distance geometrically (so zooming feels
  /// even) and the rotation along the shortest arc.
  fn at(&self, e: f32) -> Pose {
    let ratio = (self.to.distance / self.from.distance).max(1e-6);
    Pose {
      target: self.from.target.lerp(self.to.target, e),
      distance: self.from.distance * ratio.powf(e),
      orientation: self.from.orientation.slerp(self.to.orientation, e).normalize(),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn pose(distance: f32, direction: Vec3) -> Pose {
    Pose {
      target: Vec3::ZERO,
      distance,
      orientation: orientation_for_direction(direction),
    }
  }

  #[test]
  fn easing_is_flat_at_both_ends_and_monotonic() {
    assert_eq!(ease_in_out(0.0), 0.0);
    assert_eq!(ease_in_out(1.0), 1.0);
    assert!(ease_in_out(0.1) < 0.1 && ease_in_out(0.9) > 0.9);
    let mut last = 0.0;
    for i in 0..=20 {
      let value = ease_in_out(i as f32 / 20.0);
      assert!(value >= last);
      last = value;
    }
  }

  #[test]
  fn poles_keep_front_at_the_bottom_of_the_screen() {
    let top = orientation_for_direction(Vec3::Z);
    assert!(
      (top * Vec3::Y - Vec3::Y).length() < 1e-5,
      "screen up is +Y in the top view"
    );
    let bottom = orientation_for_direction(Vec3::NEG_Z);
    assert!((bottom * Vec3::Y - Vec3::NEG_Y).length() < 1e-5);
  }

  #[test]
  fn standard_views_have_the_expected_screen_axes() {
    let front = orientation_for_direction(StandardView::Front.eye_direction());
    assert!((front * Vec3::X - Vec3::X).length() < 1e-5, "right is +X");
    assert!((front * Vec3::Y - Vec3::Z).length() < 1e-5, "up is +Z");
    let right = orientation_for_direction(StandardView::Right.eye_direction());
    assert!(
      (right * Vec3::X - Vec3::Y).length() < 1e-5,
      "looking from +X, right is +Y"
    );
  }

  #[test]
  fn transition_starts_at_from_and_ends_exactly_at_to() {
    let (from, to) = (pose(100.0, Vec3::NEG_Y), pose(25.0, Vec3::Z));
    let mut transition = Transition::new(from, to, 1.0);
    let (start, done) = transition.advance(0.0);
    assert!(!done && (start.distance - 100.0).abs() < 1e-3);
    let (middle, done) = transition.advance(0.5);
    assert!(
      !done && (middle.distance - 50.0).abs() < 1.0,
      "geometric halfway: {}",
      middle.distance
    );
    let (end, done) = transition.advance(10.0);
    assert!(done);
    assert_eq!(end, to);
  }

  #[test]
  fn transition_takes_the_short_way_round() {
    let (from, to) = (pose(10.0, Vec3::NEG_Y), pose(10.0, Vec3::X));
    let mut transition = Transition::new(from, to, 1.0);
    let (middle, _) = transition.advance(0.5);
    let eye = middle.orientation * Vec3::Z;
    assert!(eye.x > 0.2 && eye.y < -0.2, "between front and right: {eye:?}");
  }
}
