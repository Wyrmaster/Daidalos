//! The camera as plain data: orbit, pan, zoom, fit, projection and rays. No GTK and no GL in here.
//!
//! Z is up. The eye sits at `target + back * distance`, where `back` is the camera's z axis. The turntable keeps an
//! azimuth (`yaw`) and an elevation (`pitch`) and builds the rotation from them, so there is no gimbal lock and the view
//! cannot flip over the pole: the pitch is clamped to +-90 degrees, where the top and bottom views sit exactly.

use glam::{Mat3, Mat4, Quat, Vec2, Vec3};

use super::bounds::Aabb;
use super::pose::{Pose, StandardView, TRANSITION_SECONDS, Transition, orientation_for_direction};

/// Vertical field of view of the perspective camera.
pub const FOV_Y: f32 = std::f32::consts::FRAC_PI_4;
/// Radians turned per pixel of a drag.
pub const ORBIT_PER_PIXEL: f32 = 0.008;
/// Margin around the model after "fit": 8 percent of the view stays empty.
pub const FIT_MARGIN: f32 = 1.08;
/// Closest and farthest distance of the eye from the target in mm.
pub const MIN_DISTANCE: f32 = 1e-2;
pub const MAX_DISTANCE: f32 = 1e7;
/// Smallest ratio of near to far plane of the perspective camera (depth precision).
const NEAR_FAR_RATIO: f32 = 1e-4;
const POLE: f32 = std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection {
  Perspective,
  Orthographic,
}

/// How a drag turns the model: the turntable keeps Z up, the trackball turns freely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrbitMode {
  Turntable,
  Trackball,
}

/// A ray in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
  pub origin: Vec3,
  pub direction: Vec3,
}

/// The camera orientation for an azimuth and elevation of the eye (Z up, no roll).
pub fn orientation_from_angles(yaw: f32, pitch: f32) -> Quat {
  let back = Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin());
  let right = Vec3::new(-yaw.sin(), yaw.cos(), 0.0);
  let up = back.cross(right);
  Quat::from_mat3(&Mat3::from_cols(right, up, back)).normalize()
}

/// Right handed perspective projection for OpenGL clip space (depth -1..1).
pub fn perspective_gl(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
  let f = 1.0 / (fov_y * 0.5).tan();
  Mat4::from_cols_array(&[
    f / aspect,
    0.0,
    0.0,
    0.0,
    0.0,
    f,
    0.0,
    0.0,
    0.0,
    0.0,
    (far + near) / (near - far),
    -1.0,
    0.0,
    0.0,
    2.0 * far * near / (near - far),
    0.0,
  ])
}

/// Right handed orthographic projection for OpenGL clip space (depth -1..1).
pub fn orthographic_gl(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Mat4 {
  Mat4::from_cols_array(&[
    2.0 / (right - left),
    0.0,
    0.0,
    0.0,
    0.0,
    2.0 / (top - bottom),
    0.0,
    0.0,
    0.0,
    0.0,
    -2.0 / (far - near),
    0.0,
    -(right + left) / (right - left),
    -(top + bottom) / (top - bottom),
    -(far + near) / (far - near),
    1.0,
  ])
}

#[derive(Clone, Debug)]
pub struct Camera {
  target: Vec3,
  distance: f32,
  yaw: f32,
  pitch: f32,
  orientation: Quat,
  projection: Projection,
  orbit_mode: OrbitMode,
  size: Vec2,
  transition: Option<Transition>,
}

impl Default for Camera {
  fn default() -> Self {
    let mut camera = Self {
      target: Vec3::ZERO,
      distance: 200.0,
      yaw: 0.0,
      pitch: 0.0,
      orientation: Quat::IDENTITY,
      projection: Projection::Perspective,
      orbit_mode: OrbitMode::Turntable,
      size: Vec2::new(800.0, 600.0),
      transition: None,
    };
    camera.set_orientation(orientation_for_direction(StandardView::Isometric.eye_direction()));
    camera
  }
}

impl Camera {
  pub fn target(&self) -> Vec3 {
    self.target
  }

  pub fn distance(&self) -> f32 {
    self.distance
  }

  pub fn orientation(&self) -> Quat {
    self.orientation
  }

  pub fn projection(&self) -> Projection {
    self.projection
  }

  pub fn orbit_mode(&self) -> OrbitMode {
    self.orbit_mode
  }

  #[cfg(test)]
  pub fn yaw_pitch(&self) -> (f32, f32) {
    (self.yaw, self.pitch)
  }

  pub fn is_animating(&self) -> bool {
    self.transition.is_some()
  }

  /// Size of the viewport in pixels (any unit works as long as pointer positions use the same one).
  pub fn set_size(&mut self, width: f32, height: f32) {
    self.size = Vec2::new(width.max(1.0), height.max(1.0));
  }

  fn aspect(&self) -> f32 {
    self.size.x / self.size.y
  }

  /// The camera's right, up and back axes in world space.
  pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
    (
      self.orientation * Vec3::X,
      self.orientation * Vec3::Y,
      self.orientation * Vec3::Z,
    )
  }

  pub fn eye(&self) -> Vec3 {
    self.target + self.orientation * Vec3::Z * self.distance
  }

  /// Half the height of the visible slice at the target's depth.
  pub fn half_height(&self) -> f32 {
    self.distance * (FOV_Y * 0.5).tan()
  }

  /// World size of one pixel at the target's depth.
  pub fn pixel_size(&self) -> f32 {
    2.0 * self.half_height() / self.size.y
  }

  pub fn view_matrix(&self) -> Mat4 {
    Mat4::from_rotation_translation(self.orientation, self.eye()).inverse()
  }

  pub fn projection_matrix(&self, near: f32, far: f32) -> Mat4 {
    match self.projection {
      Projection::Perspective => perspective_gl(FOV_Y, self.aspect(), near, far),
      Projection::Orthographic => {
        let (half_h, half_w) = (self.half_height(), self.half_height() * self.aspect());
        orthographic_gl(-half_w, half_w, -half_h, half_h, near, far)
      }
    }
  }

  /// Near and far plane for the scene: around the bounds so the depth buffer keeps its precision. Both leave room for
  /// the grid, which reaches up to three radii from the centre.
  pub fn clip_range(&self, bounds: Option<&Aabb>) -> (f32, f32) {
    let Some(bounds) = bounds.filter(|bounds| !bounds.is_empty()) else {
      return (self.distance * 0.01, self.distance * 100.0);
    };
    let radius = bounds.radius().max(1e-3);
    let depth = (bounds.center() - self.eye()).dot(-self.basis().2);
    let far = (depth + radius * 3.0).max(radius * 0.1);
    let near = match self.projection {
      Projection::Perspective => (depth - radius * 3.0).max(far * NEAR_FAR_RATIO),
      Projection::Orthographic => depth - radius * 3.0,
    };
    (near, far.max(near + 1e-3))
  }

  pub fn view_projection(&self, bounds: Option<&Aabb>) -> Mat4 {
    let (near, far) = self.clip_range(bounds);
    self.projection_matrix(near, far) * self.view_matrix()
  }

  pub fn set_projection(&mut self, projection: Projection) {
    self.projection = projection;
  }

  /// Switching to the turntable removes any roll the trackball left.
  /// A running transition is cancelled when this levels the camera (the rotation would jump otherwise).
  pub fn set_orbit_mode(&mut self, mode: OrbitMode) {
    self.orbit_mode = mode;
    if mode == OrbitMode::Turntable {
      self.cancel_transition();
      self.set_orientation(self.orientation);
      self.orientation = orientation_from_angles(self.yaw, self.pitch);
    }
  }

  /// Sets the rotation and derives the turntable angles from it.
  pub fn set_orientation(&mut self, orientation: Quat) {
    self.orientation = orientation.normalize();
    let back = self.orientation * Vec3::Z;
    let right = self.orientation * Vec3::X;
    self.pitch = back.z.clamp(-1.0, 1.0).asin();
    self.yaw = if self.pitch.cos().abs() > 1e-3 {
      back.y.atan2(back.x)
    } else {
      (-right.x).atan2(right.y)
    };
  }

  pub fn pose(&self) -> Pose {
    Pose {
      target: self.target,
      distance: self.distance,
      orientation: self.orientation,
    }
  }

  /// Where the camera is going: the end of a running transition, else the pose it has.
  pub fn goal_pose(&self) -> Pose {
    self
      .transition
      .map_or_else(|| self.pose(), |transition| transition.goal())
  }

  pub fn set_pose(&mut self, pose: Pose) {
    self.target = pose.target;
    self.distance = pose.distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
    self.set_orientation(pose.orientation);
  }

  /// A drag of `dx`, `dy` pixels turns the model under the pointer.
  pub fn orbit(&mut self, dx: f32, dy: f32) {
    if !(dx.is_finite() && dy.is_finite()) {
      return;
    }
    self.cancel_transition();
    match self.orbit_mode {
      OrbitMode::Turntable => {
        self.yaw -= dx * ORBIT_PER_PIXEL;
        self.pitch = (self.pitch + dy * ORBIT_PER_PIXEL).clamp(-POLE, POLE);
        self.orientation = orientation_from_angles(self.yaw, self.pitch);
      }
      OrbitMode::Trackball => {
        let (right, up, _) = self.basis();
        let turn =
          Quat::from_axis_angle(up, -dx * ORBIT_PER_PIXEL) * Quat::from_axis_angle(right, -dy * ORBIT_PER_PIXEL);
        self.set_orientation(turn * self.orientation);
      }
    }
  }

  /// A drag of `dx`, `dy` pixels moves the model with the pointer.
  pub fn pan(&mut self, dx: f32, dy: f32) {
    if !(dx.is_finite() && dy.is_finite()) {
      return;
    }
    self.cancel_transition();
    let (right, up, _) = self.basis();
    let scale = self.pixel_size();
    self.target += (up * dy - right * dx) * scale;
  }

  /// Multiplies the distance by `factor` (below 1 zooms in). With a cursor position the point of the target plane
  /// under the cursor stays under it.
  pub fn zoom(&mut self, factor: f32, cursor: Option<Vec2>) {
    if !factor.is_finite() || factor <= 0.0 {
      return;
    }
    self.cancel_transition();
    let before = cursor.and_then(|cursor| self.plane_point(cursor));
    self.distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
    if let (Some(cursor), Some(before)) = (cursor, before)
      && let Some(after) = self.plane_point(cursor)
    {
      self.target += before - after;
    }
  }

  /// The point of the plane through the target (facing the camera) under a pixel.
  fn plane_point(&self, pixel: Vec2) -> Option<Vec3> {
    let ray = self.ray(pixel);
    let normal = self.basis().2;
    let denominator = ray.direction.dot(normal);
    if denominator.abs() < 1e-6 {
      return None;
    }
    let t = (self.target - ray.origin).dot(normal) / denominator;
    Some(ray.origin + ray.direction * t)
  }

  /// The ray through a pixel (origin top left, y down).
  pub fn ray(&self, pixel: Vec2) -> Ray {
    let ndc = Vec2::new(2.0 * pixel.x / self.size.x - 1.0, 1.0 - 2.0 * pixel.y / self.size.y);
    let (right, up, back) = self.basis();
    let half_h = self.half_height();
    let (x, y) = (ndc.x * half_h * self.aspect(), ndc.y * half_h);
    match self.projection {
      Projection::Orthographic => Ray {
        origin: self.eye() + right * x + up * y,
        direction: -back,
      },
      Projection::Perspective => Ray {
        origin: self.eye(),
        direction: (-back * self.distance + right * x + up * y).normalize(),
      },
    }
  }

  /// The pixel a world point appears at, or `None` when it is behind the camera.
  pub fn project(&self, point: Vec3, bounds: Option<&Aabb>) -> Option<Vec2> {
    self.projector(bounds)(point)
  }

  /// `project` for many points: the matrices are computed once.
  pub fn projector(&self, bounds: Option<&Aabb>) -> impl Fn(Vec3) -> Option<Vec2> + use<> {
    let (matrix, size) = (self.view_projection(bounds), self.size);
    move |point| {
      let clip = matrix * point.extend(1.0);
      if clip.w <= 0.0 {
        return None;
      }
      let ndc = clip.truncate() / clip.w;
      Some(Vec2::new((ndc.x + 1.0) * 0.5 * size.x, (1.0 - ndc.y) * 0.5 * size.y))
    }
  }

  /// The pose that shows `bounds` completely from the current direction (every corner inside the view).
  pub fn fit_pose(&self, bounds: &Aabb) -> Pose {
    self.fit_pose_from(bounds, self.orientation)
  }

  fn fit_pose_from(&self, bounds: &Aabb, orientation: Quat) -> Pose {
    let center = bounds.center();
    let (right, up, back) = (orientation * Vec3::X, orientation * Vec3::Y, orientation * Vec3::Z);
    let tan_y = (FOV_Y * 0.5).tan();
    let tan_x = tan_y * self.aspect();
    let mut distance = MIN_DISTANCE;
    for corner in bounds.corners() {
      let offset = corner - center;
      let (x, y, z) = (offset.dot(right).abs(), offset.dot(up).abs(), offset.dot(back));
      let behind = if self.projection == Projection::Perspective {
        z
      } else {
        0.0
      };
      distance = distance.max((x / tan_x).max(y / tan_y) + behind);
    }
    // A point or a sliver still gets a sane view: at least 1 mm around the centre.
    let floor = 1.0 / tan_x.min(tan_y);
    Pose {
      target: center,
      distance: (distance.max(floor) * FIT_MARGIN).clamp(MIN_DISTANCE, MAX_DISTANCE),
      orientation,
    }
  }

  /// The pose of a standard view that shows `bounds` completely.
  pub fn view_pose(&self, view: StandardView, bounds: &Aabb) -> Pose {
    self.fit_pose_from(bounds, orientation_for_direction(view.eye_direction()))
  }

  /// Starts an eased change to `pose`.
  pub fn animate_to(&mut self, pose: Pose) {
    self.transition = Some(Transition::new(self.pose(), pose, TRANSITION_SECONDS));
  }

  /// Jumps to `pose` without animation.
  pub fn jump_to(&mut self, pose: Pose) {
    self.cancel_transition();
    self.set_pose(pose);
  }

  pub fn cancel_transition(&mut self) {
    self.transition = None;
  }

  /// Advances the running transition by `dt` seconds; false when none is running (any more).
  pub fn tick(&mut self, dt: f32) -> bool {
    let Some(transition) = self.transition.as_mut() else {
      return false;
    };
    let (pose, finished) = transition.advance(dt);
    if finished {
      self.transition = None;
    }
    self.set_pose(pose);
    !finished
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn unit_box() -> Aabb {
    Aabb {
      min: Vec3::new(-40.0, -20.0, 0.0),
      max: Vec3::new(40.0, 20.0, 6.0),
    }
  }

  fn camera() -> Camera {
    let mut camera = Camera::default();
    camera.set_size(800.0, 600.0);
    camera
  }

  fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-3, "{a:?} != {b:?}");
  }

  #[test]
  fn default_view_is_isometric_looking_at_the_target() {
    let camera = camera();
    let eye_direction = (camera.eye() - camera.target()).normalize();
    assert_close(eye_direction, StandardView::Isometric.eye_direction());
    let centre = camera.project(camera.target(), None).unwrap();
    assert!((centre - Vec2::new(400.0, 300.0)).length() < 1e-2);
  }

  #[test]
  fn standard_views_put_the_eye_on_the_expected_side() {
    let mut camera = camera();
    for view in StandardView::ALL {
      camera.jump_to(camera.view_pose(view, &unit_box()));
      let direction = (camera.eye() - camera.target()).normalize();
      assert_close(direction, view.eye_direction());
      assert_close(camera.basis().0.cross(camera.basis().1), camera.basis().2);
    }
  }

  #[test]
  fn turntable_pitch_stops_at_the_poles_and_never_flips() {
    let mut camera = camera();
    camera.orbit(0.0, 1.0e6);
    let (_, pitch) = camera.yaw_pitch();
    assert!((pitch - POLE).abs() < 1e-6);
    let (_, up, _) = camera.basis();
    assert!(up.z >= -1e-5, "the screen up vector never points down");
    camera.orbit(0.0, -1.0e6);
    assert!((camera.yaw_pitch().1 + POLE).abs() < 1e-6);
    assert!(camera.basis().1.length() > 0.999);
  }

  #[test]
  fn turntable_keeps_the_horizon_level() {
    let mut camera = camera();
    for step in 0..50 {
      camera.orbit(13.0 + step as f32, -7.0);
      assert!(camera.basis().0.z.abs() < 1e-5, "the right vector stays horizontal");
    }
  }

  #[test]
  fn dragging_right_moves_the_eye_to_the_left_in_both_modes() {
    for mode in [OrbitMode::Turntable, OrbitMode::Trackball] {
      let mut camera = camera();
      camera.set_orbit_mode(mode);
      camera.jump_to(camera.view_pose(StandardView::Front, &unit_box()));
      camera.orbit(50.0, 0.0);
      assert!(camera.eye().x < camera.target().x - 1.0, "{mode:?}");
    }
  }

  #[test]
  fn trackball_can_roll_and_the_turntable_removes_it_again() {
    let mut camera = camera();
    camera.set_orbit_mode(OrbitMode::Trackball);
    camera.jump_to(camera.view_pose(StandardView::Top, &unit_box()));
    camera.orbit(30.0, 80.0);
    camera.orbit(90.0, 10.0);
    camera.set_orbit_mode(OrbitMode::Turntable);
    assert!(camera.basis().0.z.abs() < 1e-4);
  }

  #[test]
  fn pan_moves_the_scene_with_the_pointer() {
    let mut camera = camera();
    let point = camera.target();
    let before = camera.project(point, None).unwrap();
    camera.pan(30.0, -20.0);
    let after = camera.project(point, None).unwrap();
    assert!(
      (after - before - Vec2::new(30.0, -20.0)).length() < 0.05,
      "{before:?} {after:?}"
    );
  }

  #[test]
  fn zoom_at_the_cursor_keeps_the_point_under_it() {
    for projection in [Projection::Perspective, Projection::Orthographic] {
      let mut camera = camera();
      camera.set_projection(projection);
      let cursor = Vec2::new(620.0, 180.0);
      let ray = camera.ray(cursor);
      let normal = camera.basis().2;
      let t = (camera.target() - ray.origin).dot(normal) / ray.direction.dot(normal);
      let world = ray.origin + ray.direction * t;
      camera.zoom(0.5, Some(cursor));
      let moved = camera.project(world, None).unwrap();
      assert!((moved - cursor).length() < 0.05, "{projection:?}: {moved:?}");
      assert!((camera.distance() - 100.0).abs() < 1e-3);
    }
  }

  #[test]
  fn zoom_is_clamped() {
    let mut camera = camera();
    camera.zoom(1e-12, None);
    assert_eq!(camera.distance(), MIN_DISTANCE);
    camera.zoom(1e30, None);
    assert_eq!(camera.distance(), MAX_DISTANCE);
  }

  #[test]
  fn fit_shows_every_corner_in_both_projections_and_from_every_view() {
    for projection in [Projection::Perspective, Projection::Orthographic] {
      for view in StandardView::ALL {
        let mut camera = camera();
        camera.set_projection(projection);
        let bounds = unit_box();
        camera.jump_to(camera.view_pose(view, &bounds));
        for corner in bounds.corners() {
          let pixel = camera.project(corner, Some(&bounds)).expect("in front of the camera");
          assert!(
            pixel.x >= -0.5 && pixel.x <= 800.5 && pixel.y >= -0.5 && pixel.y <= 600.5,
            "{projection:?} {view:?}: {pixel:?}"
          );
        }
      }
    }
  }

  #[test]
  fn fit_is_tight_on_the_limiting_side() {
    let mut camera = camera();
    camera.set_projection(Projection::Orthographic);
    let bounds = unit_box();
    camera.jump_to(camera.view_pose(StandardView::Front, &bounds));
    let left = camera.project(Vec3::new(-40.0, 0.0, 3.0), Some(&bounds)).unwrap().x;
    assert!(
      (left - 400.0 * (1.0 - 1.0 / FIT_MARGIN)).abs() < 1.0,
      "left edge at {left}"
    );
  }

  #[test]
  fn toggling_the_projection_keeps_the_size_at_the_target() {
    let mut camera = camera();
    let point = camera.target() + camera.basis().0 * 30.0;
    let perspective = camera.project(point, None).unwrap();
    camera.set_projection(Projection::Orthographic);
    assert_eq!(camera.projection(), Projection::Orthographic);
    let orthographic = camera.project(point, None).unwrap();
    assert!((perspective - orthographic).length() < 0.05);
  }

  #[test]
  fn rays_go_through_the_pixel_they_were_made_for() {
    for projection in [Projection::Perspective, Projection::Orthographic] {
      let mut camera = camera();
      camera.set_projection(projection);
      let pixel = Vec2::new(123.0, 456.0);
      let ray = camera.ray(pixel);
      let point = ray.origin + ray.direction * camera.distance();
      let back = camera.project(point, None).unwrap();
      assert!((back - pixel).length() < 0.05, "{projection:?}: {back:?}");
    }
  }

  #[test]
  fn clip_planes_wrap_the_scene_and_keep_precision() {
    let mut camera = camera();
    let bounds = unit_box();
    camera.jump_to(camera.fit_pose(&bounds));
    let (near, far) = camera.clip_range(Some(&bounds));
    assert!(near > 0.0 && far > near);
    assert!(far / near < 1.0e5);
    let depth = (bounds.center() - camera.eye()).length();
    assert!(near < depth - bounds.radius() * 0.99 && far > depth + bounds.radius());
    camera.zoom(1e-3, None);
    let (near, far) = camera.clip_range(Some(&bounds));
    assert!(
      near > 0.0 && far > near,
      "inside the model the near plane stays positive"
    );
  }

  #[test]
  fn animation_arrives_exactly_and_input_cancels_it() {
    let mut camera = camera();
    let bounds = unit_box();
    let target = camera.view_pose(StandardView::Top, &bounds);
    camera.animate_to(target);
    assert!(camera.is_animating());
    assert!(camera.tick(0.1));
    assert!(camera.tick(0.1));
    assert!(!camera.tick(1.0));
    assert!(!camera.is_animating());
    assert_close(
      camera.eye(),
      target.target + target.orientation * Vec3::Z * target.distance,
    );
    camera.animate_to(camera.view_pose(StandardView::Front, &bounds));
    camera.orbit(1.0, 0.0);
    assert!(!camera.is_animating());
  }

  #[test]
  fn fitting_a_point_gives_a_sane_distance() {
    let camera = camera();
    let point = Aabb {
      min: Vec3::splat(5.0),
      max: Vec3::splat(5.0),
    };
    let pose = camera.fit_pose(&point);
    assert!(pose.distance.is_finite() && pose.distance > 1.0, "{}", pose.distance);
    assert_eq!(pose.target, Vec3::splat(5.0));
  }

  #[test]
  fn non_finite_input_changes_nothing() {
    let mut camera = camera();
    let before = camera.pose();
    camera.orbit(f32::NAN, 1.0);
    camera.pan(1.0, f32::INFINITY);
    camera.zoom(f32::NAN, None);
    camera.zoom(-1.0, None);
    assert_eq!(camera.pose(), before);
  }

  #[test]
  fn switching_to_the_turntable_cancels_a_running_transition() {
    let mut camera = camera();
    camera.set_orbit_mode(OrbitMode::Trackball);
    camera.animate_to(camera.view_pose(StandardView::Top, &unit_box()));
    camera.set_orbit_mode(OrbitMode::Turntable);
    assert!(!camera.is_animating());
  }

  #[test]
  fn a_degenerate_viewport_does_not_produce_nan() {
    let mut camera = camera();
    camera.set_size(0.0, 0.0);
    assert!(camera.view_projection(None).is_finite());
  }
}
