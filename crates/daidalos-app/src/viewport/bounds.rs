//! Axis aligned bounding box in mm, used for fitting the camera and sizing the grid.

use glam::Vec3;

/// An axis aligned box. An empty box has `min > max` and unions with anything to that thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
  pub min: Vec3,
  pub max: Vec3,
}

impl Aabb {
  /// The box that contains nothing.
  pub const EMPTY: Self = Self {
    min: Vec3::splat(f32::INFINITY),
    max: Vec3::splat(f32::NEG_INFINITY),
  };

  pub fn is_empty(&self) -> bool {
    self.min.x > self.max.x || self.min.y > self.max.y || self.min.z > self.max.z
  }

  /// The box around a set of points (empty for none, non-finite points are ignored).
  pub fn from_points(points: impl IntoIterator<Item = [f32; 3]>) -> Self {
    let mut bounds = Self::EMPTY;
    for point in points {
      bounds.include(Vec3::from_array(point));
    }
    bounds
  }

  /// Grows the box to contain `point`; a point that is not finite is ignored.
  pub fn include(&mut self, point: Vec3) {
    if point.is_finite() {
      self.min = self.min.min(point);
      self.max = self.max.max(point);
    }
  }

  pub fn center(&self) -> Vec3 {
    (self.min + self.max) * 0.5
  }

  /// Half the diagonal: the radius of the sphere around the centre that contains the box.
  pub fn radius(&self) -> f32 {
    if self.is_empty() {
      0.0
    } else {
      (self.max - self.min).length() * 0.5
    }
  }

  /// The eight corners.
  pub fn corners(&self) -> [Vec3; 8] {
    let (a, b) = (self.min, self.max);
    [
      Vec3::new(a.x, a.y, a.z),
      Vec3::new(b.x, a.y, a.z),
      Vec3::new(a.x, b.y, a.z),
      Vec3::new(b.x, b.y, a.z),
      Vec3::new(a.x, a.y, b.z),
      Vec3::new(b.x, a.y, b.z),
      Vec3::new(a.x, b.y, b.z),
      Vec3::new(b.x, b.y, b.z),
    ]
  }

  /// The box with `point` included and at least `half` extent around the origin of the box.
  pub fn at_least(&self, half: f32) -> Self {
    let mut bounds = *self;
    bounds.include(Vec3::splat(-half));
    bounds.include(Vec3::splat(half));
    bounds
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn empty_box_is_empty_and_has_no_radius() {
    let b = Aabb::from_points([[1.0, 2.0, 3.0], [4.0, 0.0, 9.0]]);
    assert!(Aabb::EMPTY.is_empty());
    assert!(!b.is_empty());
    assert_eq!(Aabb::EMPTY.radius(), 0.0);
  }

  #[test]
  fn centre_and_radius_follow_the_corners() {
    let b = Aabb::from_points([[0.0, 0.0, 0.0], [2.0, 4.0, 4.0]]);
    assert_eq!(b.center(), Vec3::new(1.0, 2.0, 2.0));
    assert!((b.radius() - 3.0).abs() < 1e-6);
    assert_eq!(b.corners().len(), 8);
  }

  #[test]
  fn non_finite_points_are_ignored() {
    let b = Aabb::from_points([[f32::NAN, 0.0, 0.0], [1.0, 1.0, 1.0]]);
    assert_eq!(b.min, Vec3::ONE);
  }
}
