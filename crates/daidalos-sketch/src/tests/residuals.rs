use super::cases::all_cases;
use super::support::{assert_jacobians_match, jitter, scale};

/// Cases whose residual has a kink at the constructed solution (an absolute value at zero): the derivative there is
/// one-sided, so central differences cannot match it. They are checked at jittered geometry only.
const KINKED_AT_SOLUTION: &[&str] = &["distance zero to line"];

#[test]
fn residuals_are_zero_at_a_constructed_solution() {
  for (name, sketch) in all_cases() {
    assert!(
      sketch.max_residual() < 1e-12,
      "{name}: residual {}",
      sketch.max_residual()
    );
  }
}

#[test]
fn residuals_are_nonzero_when_the_geometry_is_disturbed() {
  for (name, mut sketch) in all_cases() {
    jitter(&mut sketch, 7, 0.3);
    assert!(sketch.max_residual() > 1e-6, "{name}: residual stayed zero");
  }
}

#[test]
fn jacobians_match_finite_differences_at_the_solution() {
  for (name, sketch) in all_cases() {
    if !KINKED_AT_SOLUTION.contains(&name) {
      assert_jacobians_match(&sketch, name);
    }
  }
}

#[test]
fn jacobians_match_finite_differences_away_from_the_solution() {
  for seed in 1..=5 {
    for (name, mut sketch) in all_cases() {
      jitter(&mut sketch, seed, 0.4);
      assert_jacobians_match(&sketch, name);
    }
  }
}

#[test]
fn jacobians_match_finite_differences_at_large_coordinates() {
  for factor in [1e2, 1e4, 1e5] {
    for (name, mut sketch) in all_cases() {
      scale(&mut sketch, factor);
      jitter(&mut sketch, 3, 0.4 * factor);
      assert_jacobians_match(&sketch, name);
    }
  }
}
