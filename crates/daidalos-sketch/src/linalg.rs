//! Dense symmetric positive definite solve (Cholesky) for the damped normal equations.

use std::time::Instant;

/// Smallest pivot accepted; anything below (or NaN) means the matrix is not positive definite.
const MIN_PIVOT: f64 = 1e-300;

/// Sum of `L[i][k] * L[j][k]` for `k < len`, over the lower triangle stored row-major in `a`.
fn row_dot(a: &[f64], n: usize, i: usize, j: usize, len: usize) -> f64 {
  (0..len).map(|k| a[i * n + k] * a[j * n + k]).sum()
}

/// The factor entry `L[i][j]`, or `None` when the pivot of a diagonal entry is not positive.
fn factor_entry(a: &[f64], n: usize, i: usize, j: usize) -> Option<f64> {
  let reduced = a[i * n + j] - row_dot(a, n, i, j, j);
  if i != j {
    return Some(reduced / a[j * n + j]);
  }
  (reduced > MIN_PIVOT).then(|| reduced.sqrt())
}

/// Rows between two looks at the clock while factorizing.
const CLOCK_ROWS: usize = 32;

/// How a solve ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Solved {
  /// `b` holds the solution.
  Done,
  /// The matrix is not positive definite.
  Indefinite,
  /// The deadline passed during the factorization.
  TimedOut,
}

/// Whether the deadline (if any) has passed.
pub(crate) fn expired(deadline: Option<Instant>) -> bool {
  deadline.is_some_and(|limit| Instant::now() >= limit)
}

/// Computes row `i` of the Cholesky factor in place; `false` if the pivot is not positive.
fn factor_row(a: &mut [f64], n: usize, i: usize) -> bool {
  for j in 0..=i {
    let Some(entry) = factor_entry(a, n, i, j) else {
      return false;
    };
    a[i * n + j] = entry;
  }
  true
}

/// Replaces the lower triangle of `a` (n x n, row-major) by its Cholesky factor.
fn factorize(a: &mut [f64], n: usize, deadline: Option<Instant>) -> Solved {
  for i in 0..n {
    if i % CLOCK_ROWS == 0 && expired(deadline) {
      return Solved::TimedOut;
    }
    if !factor_row(a, n, i) {
      return Solved::Indefinite;
    }
  }
  Solved::Done
}

fn forward(a: &[f64], n: usize, b: &mut [f64]) {
  for i in 0..n {
    b[i] = (b[i] - (0..i).map(|k| a[i * n + k] * b[k]).sum::<f64>()) / a[i * n + i];
  }
}

fn backward(a: &[f64], n: usize, b: &mut [f64]) {
  for i in (0..n).rev() {
    b[i] = (b[i] - (i + 1..n).map(|k| a[k * n + i] * b[k]).sum::<f64>()) / a[i * n + i];
  }
}

/// Solves `a x = b` for a symmetric positive definite `a` (n x n, row-major; only the lower triangle is read and
/// `a` is overwritten). `b` becomes `x` on [`Solved::Done`]. Gives up with [`Solved::TimedOut`] once the deadline
/// passes, so a large cluster cannot overrun the time limit by a whole factorization.
pub(crate) fn cholesky_solve(a: &mut [f64], n: usize, b: &mut [f64], deadline: Option<Instant>) -> Solved {
  match factorize(a, n, deadline) {
    Solved::Done => {}
    other => return other,
  }
  forward(a, n, b);
  backward(a, n, b);
  if b.iter().all(|value| value.is_finite()) {
    Solved::Done
  } else {
    Solved::Indefinite
  }
}
