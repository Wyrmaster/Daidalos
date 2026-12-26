//! Helpers shared by the sketch tests.

use crate::term::Term;
use crate::{EntityId, Sketch, SolveOptions, SolveStatus};

/// Relative step of the central finite differences: `FD_STEP * (1 + |x|)`, so large coordinates keep their precision.
const FD_STEP: f64 = 1e-6;
/// A partial derivative matches when `|analytic - numeric| <= FD_TOLERANCE * (1 + |analytic|)`. Central differences
/// have a truncation error of about `h^2 f''' / 6` (1e-12 for these functions) and a rounding error of about
/// `eps |f| / h` (1e-10 for residuals up to 100), so 1e-7 leaves a wide margin while still catching a wrong sign or
/// factor.
const FD_TOLERANCE: f64 = 1e-7;

/// Adds points and returns their ids.
pub(super) fn points(sketch: &mut Sketch, coordinates: &[(f64, f64)]) -> Vec<EntityId> {
  coordinates
    .iter()
    .map(|&(x, y)| sketch.add_point(x, y).unwrap())
    .collect()
}

/// Adds a line between two new points.
pub(super) fn line(sketch: &mut Sketch, a: (f64, f64), b: (f64, f64)) -> EntityId {
  let ends = points(sketch, &[a, b]);
  sketch.add_line(ends[0], ends[1]).unwrap()
}

/// Adds a circle with a new centre.
pub(super) fn circle(sketch: &mut Sketch, center: (f64, f64), radius: f64) -> EntityId {
  let center = points(sketch, &[center])[0];
  sketch.add_circle(center, radius).unwrap()
}

/// Shifts every parameter by a deterministic pseudo-random amount of at most `amount`.
pub(super) fn jitter(sketch: &mut Sketch, seed: u64, amount: f64) {
  let mut state = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
  for value in sketch.params_mut() {
    state = state
      .wrapping_mul(6364136223846793005)
      .wrapping_add(1442695040888963407);
    let unit = (state >> 11) as f64 / (1u64 << 53) as f64;
    *value += (unit * 2.0 - 1.0) * amount;
  }
}

/// Compares every analytic Jacobian entry with central finite differences.
pub(super) fn assert_jacobians_match(sketch: &Sketch, label: &str) {
  for term in sketch.terms() {
    assert_term_jacobian(&term, sketch.params(), label);
  }
}

fn assert_term_jacobian(term: &Term, params: &[f64], label: &str) {
  let analytic = term.evaluate(params);
  for (column, &var) in term.vars().iter().enumerate() {
    let step = FD_STEP * (1.0 + params[var].abs());
    let (plus, minus) = (shifted(term, params, var, step), shifted(term, params, var, -step));
    for row in 0..analytic.rows {
      let numeric = (plus.res[row] - minus.res[row]) / (2.0 * step);
      let expected = analytic.jac[row][column];
      assert!(expected.is_finite(), "{label}: Jacobian entry is not finite");
      assert!(
        (expected - numeric).abs() <= FD_TOLERANCE * (1.0 + expected.abs()),
        "{label}: row {row}, unknown {var}: analytic {expected} vs numeric {numeric}"
      );
    }
  }
}

fn shifted(term: &Term, params: &[f64], var: usize, delta: f64) -> crate::residual::Local {
  let mut moved = params.to_vec();
  moved[var] += delta;
  term.evaluate(&moved)
}

/// Solves with default options and asserts convergence.
pub(super) fn solve_ok(sketch: &mut Sketch) {
  let report = sketch.solve(&SolveOptions::default()).unwrap();
  assert_eq!(report.status, SolveStatus::Converged, "{report:?}");
  assert!(sketch.max_residual() < 1e-8);
}

/// Asserts a point is at the given position within `tolerance`.
pub(super) fn assert_point(sketch: &Sketch, id: EntityId, expected: (f64, f64), tolerance: f64) {
  let (x, y) = sketch.point(id).unwrap();
  assert!(
    (x - expected.0).abs() <= tolerance && (y - expected.1).abs() <= tolerance,
    "({x}, {y}) != {expected:?}"
  );
}

/// Multiplies every coordinate and radius by `factor` (dimension values stay as they are).
pub(super) fn scale(sketch: &mut Sketch, factor: f64) {
  for value in sketch.params_mut() {
    *value *= factor;
  }
}
