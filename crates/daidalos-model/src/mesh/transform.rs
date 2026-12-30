//! Moving, rotating and scaling a mesh. The result is a new mesh, validated again.

use super::data::{MeshData, MeshError, MeshResult, cross, dot, length};
use crate::expr::Unit;

impl MeshData {
  /// A copy moved by `offset` (mm).
  pub fn translated(&self, offset: [f64; 3]) -> MeshResult<Self> {
    check_finite(&offset)?;
    self.mapped(|point| [point[0] + offset[0], point[1] + offset[1], point[2] + offset[2]])
  }

  /// A copy scaled about the origin by a finite `factor` above zero (a mirror is not a scale).
  pub fn scaled(&self, factor: f64) -> MeshResult<Self> {
    self.scaled_about([0.0; 3], [factor; 3])
  }

  /// A copy scaled about `centre` (mm) by one finite factor above zero per axis (x, y, z); the centre stays where
  /// it is.
  pub fn scaled_about(&self, centre: [f64; 3], factors: [f64; 3]) -> MeshResult<Self> {
    check_finite(&centre)?;
    for factor in factors {
      if !(factor.is_finite() && factor > 0.0) {
        return Err(MeshError::BadTransform(format!(
          "the scale factor must be a number above zero, not {factor}"
        )));
      }
    }
    self.mapped(|point| std::array::from_fn(|axis| centre[axis] + (point[axis] - centre[axis]) * factors[axis]))
  }

  /// A copy rotated by `angle` (radians) about the axis through `origin` with the direction `axis`.
  pub fn rotated(&self, origin: [f64; 3], axis: [f64; 3], angle: f64) -> MeshResult<Self> {
    check_finite(&origin)?;
    check_finite(&axis)?;
    check_finite(&[angle])?;
    let size = length(axis);
    if size == 0.0 {
      return Err(MeshError::BadTransform("the rotation axis has no direction".into()));
    }
    let k = axis.map(|value| value / size);
    let (sin, cos) = angle.sin_cos();
    self.mapped(|point| {
      let v = [point[0] - origin[0], point[1] - origin[1], point[2] - origin[2]];
      // Rodrigues: v cos + (k x v) sin + k (k . v)(1 - cos)
      let (kv, along) = (cross(k, v), dot(k, v) * (1.0 - cos));
      [
        origin[0] + v[0] * cos + kv[0] * sin + k[0] * along,
        origin[1] + v[1] * cos + kv[1] * sin + k[1] * along,
        origin[2] + v[2] * cos + kv[2] * sin + k[2] * along,
      ]
    })
  }

  /// A copy of a mesh given in `unit`, in mm.
  pub fn to_mm(&self, unit: Unit) -> MeshResult<Self> {
    if unit.factor() == 1.0 {
      Ok(self.clone())
    } else {
      self.scaled(unit.factor())
    }
  }

  fn mapped(&self, change: impl Fn([f64; 3]) -> [f64; 3]) -> MeshResult<Self> {
    let positions = self
      .positions()
      .iter()
      .map(|position| change(position.map(f64::from)).map(|value| value as f32))
      .collect();
    Self::new(positions, self.indices().to_vec())
  }
}

fn check_finite(values: &[f64]) -> MeshResult<()> {
  if values.iter().all(|value| value.is_finite()) {
    Ok(())
  } else {
    Err(MeshError::BadTransform(
      "a transform value is not a finite number".into(),
    ))
  }
}
