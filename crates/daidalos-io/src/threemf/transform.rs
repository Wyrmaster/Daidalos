//! The 3x4 transform of build items and components.
//!
//! A file lists `m00 m01 m02 m10 m11 m12 m20 m21 m22 m30 m31 m32`; a point is a row vector, so
//! `x' = x*m00 + y*m10 + z*m20 + m30` (and likewise for y and z): the first nine numbers are the linear part with the
//! rows being the images of the axes, the last three the translation.

use super::error::ThreeMfError;

/// An affine transform in the row-vector convention of 3MF.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Affine {
  rows: [[f64; 3]; 3],
  offset: [f64; 3],
}

impl Affine {
  pub(super) const IDENTITY: Self = Self {
    rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    offset: [0.0; 3],
  };

  /// Parses the twelve numbers of a `transform` attribute.
  pub(super) fn parse(text: &str) -> Result<Self, ThreeMfError> {
    let numbers = text
      .split_ascii_whitespace()
      .map(|word| word.parse::<f64>().ok().filter(|value| value.is_finite()))
      .collect::<Option<Vec<f64>>>()
      .filter(|numbers| numbers.len() == 12)
      .ok_or_else(|| ThreeMfError::Model("a transform must be twelve finite numbers".into()))?;
    Ok(Self {
      rows: [
        [numbers[0], numbers[1], numbers[2]],
        [numbers[3], numbers[4], numbers[5]],
        [numbers[6], numbers[7], numbers[8]],
      ],
      offset: [numbers[9], numbers[10], numbers[11]],
    })
  }

  /// Moves a point.
  pub(super) fn apply(&self, point: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|column| {
      point[0] * self.rows[0][column]
        + point[1] * self.rows[1][column]
        + point[2] * self.rows[2][column]
        + self.offset[column]
    })
  }

  /// The transform that does `self` first and `outer` second.
  pub(super) fn then(&self, outer: &Self) -> Self {
    let rows = self.rows.map(|row| {
      [0, 1, 2]
        .map(|column| row[0] * outer.rows[0][column] + row[1] * outer.rows[1][column] + row[2] * outer.rows[2][column])
    });
    Self {
      rows,
      offset: outer.apply(self.offset),
    }
  }

  /// The determinant of the linear part: below zero the transform mirrors, which turns triangles inside out.
  pub(super) fn determinant(&self) -> f64 {
    let [a, b, c] = self.rows;
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
  }
}
