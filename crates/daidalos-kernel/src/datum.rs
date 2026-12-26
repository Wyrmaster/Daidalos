//! Construction planes and axes: plain data helpers that need no kernel lock.

use crate::error::{KernelError, KernelResult};
use crate::primitives::{MAX_SIZE, MIN_SIZE};
use crate::profile::Plane;

/// Smallest sine of the angle between two directions that still counts as "not parallel".
const MIN_SIN: f64 = 1e-9;

/// An axis (a line): a point and a direction. The direction does not have to be a unit vector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
  pub origin: [f64; 3],
  pub direction: [f64; 3],
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
  [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
  [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [f64; 3], factor: f64) -> [f64; 3] {
  [a[0] * factor, a[1] * factor, a[2] * factor]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
  a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
  [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ]
}

fn length(a: [f64; 3]) -> f64 {
  dot(a, a).sqrt()
}

/// Checks that every component is finite and at most `MAX_SIZE` in magnitude.
fn require_vector(value: [f64; 3], name: &str) -> KernelResult<()> {
  if value
    .iter()
    .all(|component| component.is_finite() && component.abs() <= MAX_SIZE)
  {
    Ok(())
  } else {
    Err(KernelError::new(format!(
      "{name} must consist of finite numbers of at most 1e9 in magnitude"
    )))
  }
}

/// The unit vector of `value`; an error when it is (nearly) zero.
fn unit(value: [f64; 3], name: &str) -> KernelResult<[f64; 3]> {
  require_vector(value, name)?;
  let size = length(value);
  if size < MIN_SIZE {
    return Err(KernelError::new(format!("{name} must not be the zero vector")));
  }
  Ok(scale(value, 1.0 / size))
}

/// Rotates `vector` by `angle` about the unit vector `axis` (Rodrigues' formula).
fn rotate(vector: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
  let (sin, cos) = angle.sin_cos();
  let parallel = scale(axis, dot(axis, vector) * (1.0 - cos));
  add(add(scale(vector, cos), scale(cross(axis, vector), sin)), parallel)
}

impl Axis {
  /// The X axis through the origin.
  pub const X: Self = Self {
    origin: [0.0; 3],
    direction: [1.0, 0.0, 0.0],
  };
  /// The Y axis through the origin.
  pub const Y: Self = Self {
    origin: [0.0; 3],
    direction: [0.0, 1.0, 0.0],
  };
  /// The Z axis through the origin.
  pub const Z: Self = Self {
    origin: [0.0; 3],
    direction: [0.0, 0.0, 1.0],
  };

  /// The axis through two points, pointing from `start` to `end`. Fails when the points coincide.
  pub fn through_points(start: [f64; 3], end: [f64; 3]) -> KernelResult<Self> {
    require_vector(start, "the first point")?;
    require_vector(end, "the second point")?;
    let direction = unit(sub(end, start), "the distance between the points")
      .map_err(|_| KernelError::new("the two points of an axis must not coincide"))?;
    Ok(Self {
      origin: start,
      direction,
    })
  }
}

impl Plane {
  /// The plane moved by `distance` mm along its normal (negative moves against it).
  pub fn offset(&self, distance: f64) -> KernelResult<Self> {
    require_vector(self.origin, "the plane origin")?;
    let normal = unit(self.normal, "the plane normal")?;
    if !distance.is_finite() || distance.abs() > MAX_SIZE {
      return Err(KernelError::new(
        "the offset must be a finite number of at most 1e9 in magnitude",
      ));
    }
    Ok(Self {
      origin: add(self.origin, scale(normal, distance)),
      ..*self
    })
  }

  /// The plane turned by `angle` radians (counter-clockwise looking against the axis direction) about `axis`. For a
  /// plane that contains the axis this is the "plane at an angle" through a line of the plane.
  pub fn rotated_about(&self, axis: &Axis, angle: f64) -> KernelResult<Self> {
    require_vector(self.origin, "the plane origin")?;
    let direction = unit(axis.direction, "the axis direction")?;
    require_vector(axis.origin, "the axis origin")?;
    if !angle.is_finite() {
      return Err(KernelError::new("the angle must be a finite number"));
    }
    let from_axis = sub(self.origin, axis.origin);
    Ok(Self {
      origin: add(axis.origin, rotate(from_axis, direction, angle)),
      x_dir: rotate(unit(self.x_dir, "the plane x direction")?, direction, angle),
      normal: rotate(unit(self.normal, "the plane normal")?, direction, angle),
    })
  }

  /// The plane through three points: origin at `a`, x direction towards `b`, normal `(b - a) x (c - a)`. Fails when
  /// the points lie on one line (or coincide).
  pub fn through_points(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> KernelResult<Self> {
    for (point, name) in [(a, "the first point"), (b, "the second point"), (c, "the third point")] {
      require_vector(point, name)?;
    }
    let first = sub(b, a);
    let second = sub(c, a);
    let normal = cross(first, second);
    if length(normal) <= MIN_SIN * length(first) * length(second) || length(normal) < MIN_SIZE {
      return Err(KernelError::new("the three points of a plane must not lie on one line"));
    }
    Ok(Self {
      origin: a,
      x_dir: unit(first, "the first edge")?,
      normal: unit(normal, "the normal")?,
    })
  }
}
