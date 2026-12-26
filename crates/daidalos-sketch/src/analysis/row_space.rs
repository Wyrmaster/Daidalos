//! The row space of the Jacobian, built row by row (modified Gram-Schmidt with one re-orthogonalization). A new row
//! either adds a direction (it is independent of the rows before it) or it is a combination of earlier rows; in that
//! case the earlier rows with a non-zero coefficient are the constraints that jointly make it redundant.

/// The part of a row's size an earlier row must carry to count as part of the dependency.
const SUPPORT_TOLERANCE: f64 = 1e-6;

/// Result of adding a row.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Inserted {
  /// The row adds a direction to the row space.
  Independent,
  /// The row is a combination of earlier rows; `support` holds the owners of the rows in that combination.
  Dependent { support: Vec<usize> },
}

#[derive(Debug)]
pub(super) struct RowSpace {
  /// Orthonormal basis of the rows added so far.
  basis: Vec<Vec<f64>>,
  /// `coefficients[j][l]` is the part of independent row `j` along basis vector `l` (`l <= j`).
  coefficients: Vec<Vec<f64>>,
  /// Euclidean norm of every independent row.
  norms: Vec<f64>,
  /// The owner (constraint index) of every independent row.
  owners: Vec<usize>,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
  a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn norm(a: &[f64]) -> f64 {
  dot(a, a).sqrt()
}

impl RowSpace {
  pub(super) fn new() -> Self {
    Self {
      basis: Vec::new(),
      coefficients: Vec::new(),
      norms: Vec::new(),
      owners: Vec::new(),
    }
  }

  /// The dimension of the row space (the rank so far).
  pub(super) fn rank(&self) -> usize {
    self.basis.len()
  }

  /// How much of the unit vector of `index` lies outside the row space (0: determined, 1: completely free).
  pub(super) fn deficiency(&self, index: usize) -> f64 {
    let covered: f64 = self.basis.iter().map(|q| q[index] * q[index]).sum();
    (1.0 - covered).clamp(0.0, 1.0)
  }

  /// Splits `row` into its part outside the row space and its coordinates along the basis.
  fn project(&self, row: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let mut rest = row.to_vec();
    let mut along = vec![0.0; self.basis.len()];
    for _ in 0..2 {
      for (q, part) in self.basis.iter().zip(&mut along) {
        let amount = dot(q, &rest);
        rest.iter_mut().zip(q).for_each(|(r, b)| *r -= amount * b);
        *part += amount;
      }
    }
    (rest, along)
  }

  /// Adds a row of the owner. Independent when its part outside the row space is larger than `tolerance` times its
  /// own size.
  pub(super) fn insert(&mut self, row: &[f64], owner: usize, tolerance: f64) -> Inserted {
    let size = norm(row);
    if size == 0.0 {
      return Inserted::Dependent { support: Vec::new() };
    }
    let (rest, mut along) = self.project(row);
    let outside = norm(&rest);
    if outside > tolerance * size {
      self.basis.push(rest.iter().map(|value| value / outside).collect());
      along.push(outside);
      self.coefficients.push(along);
      self.norms.push(size);
      self.owners.push(owner);
      return Inserted::Independent;
    }
    Inserted::Dependent {
      support: self.support_of(&along, size),
    }
  }

  /// The owners of the independent rows whose combination gives the row with the coordinates `along`.
  fn support_of(&self, along: &[f64], size: f64) -> Vec<usize> {
    let count = along.len();
    let mut weights = vec![0.0; count];
    for j in (0..count).rev() {
      let known: f64 = (j + 1..count).map(|m| self.coefficients[m][j] * weights[m]).sum();
      weights[j] = (along[j] - known) / self.coefficients[j][j];
    }
    let mut owners: Vec<usize> = (0..count)
      .filter(|&j| weights[j].abs() * self.norms[j] > SUPPORT_TOLERANCE * size)
      .map(|j| self.owners[j])
      .collect();
    owners.sort_unstable();
    owners.dedup();
    owners
  }
}

#[cfg(test)]
mod tests {
  use super::{Inserted, RowSpace};

  #[test]
  fn an_all_zero_row_is_dependent_on_nothing() {
    let mut space = RowSpace::new();
    assert_eq!(
      space.insert(&[0.0, 0.0], 7, 1e-6),
      Inserted::Dependent { support: Vec::new() }
    );
    assert_eq!(space.rank(), 0);
  }

  #[test]
  fn a_combination_names_the_rows_it_is_made_of() {
    let mut space = RowSpace::new();
    assert_eq!(space.insert(&[1.0, 0.0, 0.0], 1, 1e-6), Inserted::Independent);
    assert_eq!(space.insert(&[0.0, 1.0, 0.0], 2, 1e-6), Inserted::Independent);
    assert_eq!(space.insert(&[0.0, 0.0, 1.0], 3, 1e-6), Inserted::Independent);
    assert_eq!(
      space.insert(&[2.0, 0.0, 3.0], 4, 1e-6),
      Inserted::Dependent { support: vec![1, 3] }
    );
  }
}
