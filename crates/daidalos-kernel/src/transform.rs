//! Moving, copying, scaling, mirroring and patterns. Shapes are immutable, so every function returns a new shape;
//! "move" and "copy" differ only in whether the caller keeps the original.

use std::f64::consts::TAU;

use crate::bridge::ffi;
use crate::error::{KernelError, KernelResult};
use crate::lock::Kernel;
use crate::primitives::MIN_SIZE;
use crate::shape::Shape;

/// Largest number of copies a pattern may create.
pub const MAX_PATTERN_COUNT: usize = 1000;

/// Rotation of `angle` radians about the line through `origin` along `axis`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rotation {
  pub origin: [f64; 3],
  pub axis: [f64; 3],
  pub angle: f64,
}

/// Rectangular pattern: `count_a` copies along `direction_a`, times `count_b` along `direction_b`, spaced in mm.
/// Use `count_b: 1` for a pattern in one direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectangularPattern {
  pub direction_a: [f64; 3],
  pub count_a: usize,
  pub spacing_a: f64,
  pub direction_b: [f64; 3],
  pub count_b: usize,
  pub spacing_b: f64,
}

impl RectangularPattern {
  /// Translation of every copy, direction A first, then B. Validates counts, directions and spacings.
  fn offsets(&self) -> KernelResult<Vec<[f64; 3]>> {
    check_count(self.count_a, "the pattern count")?;
    check_count(self.count_b, "the pattern count")?;
    check_count(self.count_a.saturating_mul(self.count_b), "the total pattern count")?;
    let direction_a = unit(self.direction_a, "pattern direction")?;
    let direction_b = unit(self.direction_b, "pattern direction")?;
    let spacing_a = finite(self.spacing_a, "pattern spacing")?;
    let spacing_b = finite(self.spacing_b, "pattern spacing")?;
    let mut offsets = Vec::with_capacity(self.count_a * self.count_b);
    for a in 0..self.count_a {
      for b in 0..self.count_b {
        let (a, b) = (a as f64 * spacing_a, b as f64 * spacing_b);
        offsets.push([0, 1, 2].map(|axis| direction_a[axis] * a + direction_b[axis] * b));
      }
    }
    Ok(offsets)
  }
}

/// Circular pattern: `count` copies about the axis spread over `angle` radians (a full turn is 2 pi: the copies are
/// then evenly spread around and the last does not land on the first; for less, the last copy sits at `angle`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CircularPattern {
  pub axis_origin: [f64; 3],
  pub axis_direction: [f64; 3],
  pub count: usize,
  pub angle: f64,
}

fn unit(direction: [f64; 3], what: &str) -> KernelResult<[f64; 3]> {
  let length = direction
    .iter()
    .map(|component| component * component)
    .sum::<f64>()
    .sqrt();
  if !length.is_finite() || length < MIN_SIZE {
    return Err(KernelError::new(format!("{what} must be a finite, non-zero vector")));
  }
  Ok(direction.map(|component| component / length))
}

fn check_count(count: usize, what: &str) -> KernelResult<()> {
  if (1..=MAX_PATTERN_COUNT).contains(&count) {
    Ok(())
  } else {
    Err(KernelError::new(format!(
      "{what} must be between 1 and {MAX_PATTERN_COUNT}"
    )))
  }
}

fn finite(value: f64, what: &str) -> KernelResult<f64> {
  if value.is_finite() {
    Ok(value)
  } else {
    Err(KernelError::new(format!("{what} must be a finite number")))
  }
}

/// Angle between copies of a circular pattern.
fn circular_step(count: usize, angle: f64) -> f64 {
  if count < 2 {
    0.0
  } else if angle.abs() >= TAU - 1e-9 {
    angle / count as f64
  } else {
    angle / (count - 1) as f64
  }
}

impl Kernel {
  /// Rotates (if `rotation` is given, first) and then translates a copy of the shape.
  pub fn move_shape(&self, shape: &Shape, translation: [f64; 3], rotation: Option<Rotation>) -> KernelResult<Shape> {
    let rotation = rotation.unwrap_or(Rotation {
      origin: [0.0; 3],
      axis: [0.0, 0.0, 1.0],
      angle: 0.0,
    });
    let movement = ffi::MoveSpec {
      translation,
      rotation_origin: rotation.origin,
      rotation_axis: rotation.axis,
      rotation_angle: rotation.angle,
    };
    Ok(Shape::from_ffi(ffi::move_shape(shape.as_ffi(), &movement)?))
  }

  /// Scales a copy uniformly about `center`. Only the factor is limited: coordinates of the result are not checked
  /// against the 1e9 limit, so scale a large body by a large factor at your own risk. The factor must be within
  /// [`MIN_SIZE`](crate::MIN_SIZE)..=[`MAX_SIZE`](crate::MAX_SIZE); use [`Kernel::mirror`] to flip a shape.
  pub fn scale(&self, shape: &Shape, center: [f64; 3], factor: f64) -> KernelResult<Shape> {
    Ok(Shape::from_ffi(ffi::scale_shape(
      shape.as_ffi(),
      center[0],
      center[1],
      center[2],
      factor,
    )?))
  }

  /// Scales a copy about `center` with one factor per axis (x, y, z). Unless the factors are equal this turns curved
  /// surfaces into approximated B-spline surfaces, and the result can be an invalid solid for unusual shapes (reported
  /// as an error). Every factor must be within [`MIN_SIZE`](crate::MIN_SIZE)..=[`MAX_SIZE`](crate::MAX_SIZE).
  pub fn scale_axes(&self, shape: &Shape, center: [f64; 3], factors: [f64; 3]) -> KernelResult<Shape> {
    let scale = ffi::AxisScaleSpec {
      centre: center,
      factors,
    };
    Ok(Shape::from_ffi(ffi::scale_axes_shape(shape.as_ffi(), &scale)?))
  }

  /// Mirrors a copy about the plane through `origin` with the given `normal`.
  pub fn mirror(&self, shape: &Shape, origin: [f64; 3], normal: [f64; 3]) -> KernelResult<Shape> {
    let plane = ffi::AxisSpec {
      origin,
      direction: normal,
    };
    Ok(Shape::from_ffi(ffi::mirror_shape(shape.as_ffi(), &plane)?))
  }

  /// Copies of the shape on a grid. The first copy (index 0) sits at the original position; copies are ordered
  /// direction A first, then B. Use [`Kernel::fuse_all`] to merge them into one body.
  pub fn rectangular_pattern(&self, shape: &Shape, pattern: &RectangularPattern) -> KernelResult<Vec<Shape>> {
    pattern
      .offsets()?
      .into_iter()
      .map(|offset| self.move_shape(shape, offset, None))
      .collect()
  }

  /// Copies of the shape rotated about an axis. The first copy (index 0) sits at the original position.
  pub fn circular_pattern(&self, shape: &Shape, pattern: &CircularPattern) -> KernelResult<Vec<Shape>> {
    check_count(pattern.count, "the pattern count")?;
    let angle = finite(pattern.angle, "the pattern angle")?;
    if pattern.count > 1 && (angle == 0.0 || angle.abs() > TAU + 1e-9) {
      return Err(KernelError::new(
        "the pattern angle must be non-zero and at most a full turn (2 pi)",
      ));
    }
    let step = circular_step(pattern.count, angle);
    (0..pattern.count)
      .map(|index| {
        let rotation = Rotation {
          origin: pattern.axis_origin,
          axis: pattern.axis_direction,
          angle: step * index as f64,
        };
        self.move_shape(shape, [0.0; 3], Some(rotation))
      })
      .collect()
  }

  /// Unites all shapes into one body in a single boolean operation (for example the copies of a pattern). One shape
  /// is returned as a copy; none is an error.
  pub fn fuse_all(&self, shapes: &[Shape]) -> KernelResult<Shape> {
    match shapes {
      [] => Err(KernelError::new("there is nothing to fuse")),
      [only] => self.move_shape(only, [0.0; 3], None),
      _ => {
        let mut list = ffi::new_shape_list()?;
        for shape in shapes {
          ffi::shape_list_add(list.pin_mut(), shape.as_ffi())?;
        }
        Ok(Shape::from_ffi(ffi::fuse_many(&list)?))
      }
    }
  }
}
