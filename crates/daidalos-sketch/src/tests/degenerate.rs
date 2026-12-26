//! Zero-length lines, coincident points and zero radii must never produce NaN or panic.

use super::cases::all_cases;
use super::support::{circle, line, points};
use crate::{Dimension, Orientation, Position, Sketch, SolveOptions};

fn collapse(sketch: &mut Sketch) {
  for value in sketch.params_mut() {
    *value = 0.0;
  }
}

#[test]
fn collapsed_geometry_gives_finite_residuals_and_jacobians() {
  for (name, mut sketch) in all_cases() {
    collapse(&mut sketch);
    assert!(
      sketch.residuals().iter().all(|r| r.is_finite()),
      "{name}: residual is not finite"
    );
    for term in sketch.terms() {
      let local = term.evaluate(sketch.params());
      assert!(
        local.jac.iter().flatten().all(|value| value.is_finite()),
        "{name}: Jacobian is not finite"
      );
    }
  }
}

#[test]
fn solving_collapsed_geometry_returns_finite_parameters() {
  for (name, mut sketch) in all_cases() {
    collapse(&mut sketch);
    sketch.solve(&SolveOptions::default()).unwrap();
    assert!(
      sketch.params().iter().all(|value| value.is_finite()),
      "{name}: parameters are not finite"
    );
  }
}

#[test]
fn a_zero_length_line_with_a_length_dimension_is_solved() {
  let mut sketch = Sketch::new();
  let l = line(&mut sketch, (1.0, 1.0), (1.0, 1.0));
  sketch
    .add_constraint(Dimension::Length { line: l, value: 5.0 })
    .unwrap();
  let report = sketch.solve(&SolveOptions::default()).unwrap();
  assert_eq!(report.status, crate::SolveStatus::Converged);
}

#[test]
fn a_zero_length_line_is_tangent_and_parallel_without_nan() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (0.0, 0.0));
  let b = line(&mut sketch, (0.0, 0.0), (1.0, 0.0));
  let c = circle(&mut sketch, (0.0, 0.0), 1.0);
  sketch.add_constraint(Orientation::Parallel { a, b }).unwrap();
  sketch.add_constraint(Orientation::Tangent { a, b: c }).unwrap();
  let p = points(&mut sketch, &[(0.0, 0.0)])[0];
  sketch.add_constraint(Position::Coincident { a: p, b: a }).unwrap();
  sketch
    .add_constraint(Dimension::Distance { a: p, b: a, value: 1.0 })
    .unwrap();
  sketch.solve(&SolveOptions::default()).unwrap();
  assert!(sketch.params().iter().all(|value| value.is_finite()));
}
