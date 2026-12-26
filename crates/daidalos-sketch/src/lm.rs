//! Levenberg-Marquardt over the residuals of one cluster (Nielsen's damping update).
//!
//! The Jacobian is kept as sparse rows; the damped normal equations `(J^T J + mu I) h = -J^T r` are formed dense
//! (clusters are limited in size) and solved by Cholesky. A step is only accepted when it lowers the cost and every
//! number stays finite, so the unknowns always hold the best point found, never NaN.

use std::time::Instant;

use crate::linalg::{Solved, cholesky_solve, expired};
use crate::solve::{SolveOptions, SolveStatus};
use crate::term::Term;

/// Initial damping relative to the largest diagonal entry of `J^T J`.
const INITIAL_MU: f64 = 1e-3;
/// Damping beyond this means no useful step exists.
const MAX_MU: f64 = 1e14;
/// Rejected steps tried per iteration before giving up.
const MAX_REJECTIONS: usize = 40;
/// A step shorter than this (relative to the unknowns) is no progress.
const STEP_EPS: f64 = 1e-15;
/// Floor of the initial damping, for sketches whose Jacobian is (nearly) zero.
const MU_FLOOR: f64 = 1e-12;

/// Result of solving one cluster.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Outcome {
  pub status: SolveStatus,
  pub iterations: usize,
  pub residual: f64,
}

/// Residuals with the Jacobian as sparse rows of `(unknown, partial)`.
struct Linearization {
  residuals: Vec<f64>,
  rows: Vec<Vec<(usize, f64)>>,
}

impl Linearization {
  fn at(terms: &[Term], x: &[f64]) -> Self {
    let mut lin = Self {
      residuals: Vec::new(),
      rows: Vec::new(),
    };
    for term in terms {
      for (residual, row) in term.linearize(x) {
        lin.residuals.push(residual);
        lin.rows.push(row);
      }
    }
    lin
  }

  fn is_finite(&self) -> bool {
    self.residuals.iter().all(|value| value.is_finite())
      && self.rows.iter().flatten().all(|(_, value)| value.is_finite())
  }

  fn cost(&self) -> f64 {
    0.5 * self.residuals.iter().map(|value| value * value).sum::<f64>()
  }

  fn max_residual(&self) -> f64 {
    self.residuals.iter().fold(0.0, |max, value| max.max(value.abs()))
  }

  /// Writes `J^T J` (dense, row-major, `n * n`) and `J^T r` into the given buffers, reusing their memory.
  fn normal_equations(&self, n: usize, matrix: &mut Vec<f64>, gradient: &mut Vec<f64>) {
    matrix.clear();
    matrix.resize(n * n, 0.0);
    gradient.clear();
    gradient.resize(n, 0.0);
    for (row, residual) in self.rows.iter().zip(&self.residuals) {
      for &(i, vi) in row {
        gradient[i] += vi * residual;
        for &(j, vj) in row {
          matrix[i * n + j] += vi * vj;
        }
      }
    }
  }
}

/// What one iteration achieved.
enum Flow {
  Moved,
  Stalled,
  TimedOut,
}

struct Run<'a> {
  terms: &'a [Term],
  x: Vec<f64>,
  lin: Linearization,
  matrix: Vec<f64>,
  /// Scratch copy of the matrix for the factorization (reused, so a run holds two `n * n` buffers).
  work: Vec<f64>,
  gradient: Vec<f64>,
  mu: f64,
  nu: f64,
}

impl<'a> Run<'a> {
  fn new(terms: &'a [Term], x: Vec<f64>) -> Self {
    let lin = Linearization::at(terms, &x);
    let n = x.len();
    let (mut matrix, mut gradient) = (Vec::new(), Vec::new());
    lin.normal_equations(n, &mut matrix, &mut gradient);
    let largest = (0..n).map(|i| matrix[i * n + i]).fold(0.0, f64::max);
    Self {
      terms,
      x,
      lin,
      matrix,
      work: Vec::new(),
      gradient,
      mu: (INITIAL_MU * largest).max(MU_FLOOR),
      nu: 2.0,
    }
  }

  /// Solves the damped normal equations for the current damping.
  fn damped_step(&mut self, deadline: Option<Instant>) -> (Solved, Vec<f64>) {
    let n = self.x.len();
    self.work.clear();
    self.work.extend_from_slice(&self.matrix);
    for i in 0..n {
      self.work[i * n + i] += self.mu;
    }
    let mut step: Vec<f64> = self.gradient.iter().map(|value| -value).collect();
    (cholesky_solve(&mut self.work, n, &mut step, deadline), step)
  }

  /// The gain predicted by the quadratic model for `step`.
  fn predicted_gain(&self, step: &[f64]) -> f64 {
    let damping = self.mu * step.iter().map(|h| h * h).sum::<f64>();
    let slope: f64 = step.iter().zip(&self.gradient).map(|(h, g)| -h * g).sum();
    0.5 * (damping + slope)
  }

  fn is_negligible(&self, step: &[f64]) -> bool {
    let size = self.x.iter().map(|value| value * value).sum::<f64>().sqrt();
    let length = step.iter().map(|value| value * value).sum::<f64>().sqrt();
    length <= STEP_EPS * (size + STEP_EPS)
  }

  fn reject(&mut self) {
    self.mu *= self.nu;
    self.nu *= 2.0;
  }

  /// Tries `step`; on success moves to the new point and relaxes the damping.
  fn try_accept(&mut self, step: &[f64]) -> bool {
    let candidate: Vec<f64> = self.x.iter().zip(step).map(|(x, h)| x + h).collect();
    let lin = Linearization::at(self.terms, &candidate);
    if !lin.is_finite() {
      return false;
    }
    let gain = self.lin.cost() - lin.cost();
    if gain <= 0.0 {
      return false;
    }
    let ratio = gain / self.predicted_gain(step).max(f64::MIN_POSITIVE);
    self.mu *= (1.0 / 3.0_f64).max(1.0 - (2.0 * ratio - 1.0).powi(3));
    self.nu = 2.0;
    lin.normal_equations(candidate.len(), &mut self.matrix, &mut self.gradient);
    self.x = candidate;
    self.lin = lin;
    true
  }

  /// One iteration: damping is raised until a step lowers the cost. The clock is checked before every attempt and
  /// inside the factorization.
  fn iterate(&mut self, deadline: Option<Instant>) -> Flow {
    for _ in 0..MAX_REJECTIONS {
      if self.mu > MAX_MU {
        return Flow::Stalled;
      }
      if expired(deadline) {
        return Flow::TimedOut;
      }
      match self.damped_step(deadline) {
        (Solved::TimedOut, _) => return Flow::TimedOut,
        (Solved::Done, step) if self.is_negligible(&step) => return Flow::Stalled,
        (Solved::Done, step) if self.try_accept(&step) => return Flow::Moved,
        _ => self.reject(),
      }
    }
    Flow::Stalled
  }

  fn execute(&mut self, options: &SolveOptions, deadline: Option<Instant>) -> Outcome {
    let mut iterations = 0;
    let status = loop {
      if self.lin.max_residual() <= options.tolerance {
        break SolveStatus::Converged;
      }
      if iterations >= options.max_iterations {
        break SolveStatus::MaxIterations;
      }
      if expired(deadline) {
        break SolveStatus::TimedOut;
      }
      iterations += 1;
      match self.iterate(deadline) {
        Flow::Moved => {}
        Flow::Stalled => break SolveStatus::Stalled,
        Flow::TimedOut => break SolveStatus::TimedOut,
      }
    };
    Outcome {
      status,
      iterations,
      residual: self.lin.max_residual(),
    }
  }
}

/// Minimises the terms over `x` (warm start: the current values). `x` always ends finite and never worse than it
/// started.
pub(crate) fn solve(terms: &[Term], x: &mut [f64], options: &SolveOptions, deadline: Option<Instant>) -> Outcome {
  let mut run = Run::new(terms, x.to_vec());
  if !run.lin.is_finite() {
    return Outcome {
      status: SolveStatus::Stalled,
      iterations: 0,
      residual: f64::INFINITY,
    };
  }
  let outcome = run.execute(options, deadline);
  x.copy_from_slice(&run.x);
  outcome
}
