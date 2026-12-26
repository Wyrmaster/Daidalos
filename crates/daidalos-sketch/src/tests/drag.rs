use super::solver::rectangle;
use super::support::{assert_point, points};
use crate::{Dimension, Position, Sketch, SolveOptions, SolveStatus};

#[test]
fn dragging_a_corner_of_a_free_rectangle_keeps_it_a_rectangle() {
  let mut sketch = Sketch::new();
  let (p, _) = rectangle(&mut sketch, (0.0, 0.0), (10.0, 5.0));
  sketch
    .add_constraint(Position::Fix {
      point: p[0],
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  let report = sketch.drag(p[2], (14.0, 9.0), &SolveOptions::default()).unwrap();
  assert_eq!(report.status, SolveStatus::Converged);
  assert_point(&sketch, p[2], (14.0, 9.0), 1e-6);
  assert_point(&sketch, p[1], (14.0, 0.0), 1e-6);
  assert_point(&sketch, p[3], (0.0, 9.0), 1e-6);
  assert_point(&sketch, p[0], (0.0, 0.0), 1e-9);
}

#[test]
fn dragging_in_small_steps_keeps_the_constraints_satisfied() {
  let mut sketch = Sketch::new();
  let (p, lines) = rectangle(&mut sketch, (0.0, 0.0), (10.0, 5.0));
  sketch
    .add_constraint(Position::Fix {
      point: p[0],
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length {
      line: lines[0],
      value: 10.0,
    })
    .unwrap();
  for step in 1..=30 {
    let t = f64::from(step) * 0.1;
    let report = sketch
      .drag(p[2], (10.0 + t, 5.0 + 2.0 * t), &SolveOptions::default())
      .unwrap();
    assert_eq!(report.status, SolveStatus::Converged, "step {step}");
    assert!(sketch.max_residual() < 1e-8, "step {step}");
  }
  assert_point(&sketch, p[1], (10.0, 0.0), 1e-8);
  assert_point(&sketch, p[2], (10.0, 11.0), 1e-6);
}

#[test]
fn an_unreachable_target_ends_on_the_constraints() {
  let mut sketch = Sketch::new();
  let (p, lines) = rectangle(&mut sketch, (0.0, 0.0), (10.0, 5.0));
  sketch
    .add_constraint(Position::Fix {
      point: p[0],
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length {
      line: lines[0],
      value: 10.0,
    })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length {
      line: lines[1],
      value: 5.0,
    })
    .unwrap();
  let report = sketch.drag(p[2], (40.0, 40.0), &SolveOptions::default()).unwrap();
  assert_eq!(report.status, SolveStatus::Converged);
  assert_point(&sketch, p[2], (10.0, 5.0), 1e-6);
}

#[test]
fn dragging_leaves_other_clusters_and_free_points_untouched() {
  let mut sketch = Sketch::new();
  let (_, _) = rectangle(&mut sketch, (0.0, 0.0), (10.0, 5.0));
  let (q, _) = rectangle(&mut sketch, (100.0, 0.0), (10.0, 5.0));
  let free = points(&mut sketch, &[(55.5, 1.25)])[0];
  let before = sketch.params().to_vec();
  sketch.drag(q[2], (115.0, 9.0), &SolveOptions::default()).unwrap();
  let after = sketch.params();
  assert_eq!(&before[..8], &after[..8], "first rectangle is untouched");
  assert_eq!(sketch.point(free).unwrap(), (55.5, 1.25));
}

#[test]
fn dragging_a_free_point_just_moves_it() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(1.0, 1.0)])[0];
  let report = sketch.drag(p, (3.0, 4.0), &SolveOptions::default()).unwrap();
  assert_eq!(report.status, SolveStatus::Converged);
  assert_point(&sketch, p, (3.0, 4.0), 1e-9);
}

#[test]
fn a_drag_target_must_be_finite_and_the_point_must_exist() {
  let mut sketch = Sketch::new();
  let (p, lines) = rectangle(&mut sketch, (0.0, 0.0), (10.0, 5.0));
  let before = sketch.params().to_vec();
  assert!(sketch.drag(p[1], (f64::NAN, 0.0), &SolveOptions::default()).is_err());
  assert!(
    sketch
      .drag(p[1], (0.0, f64::INFINITY), &SolveOptions::default())
      .is_err()
  );
  assert!(sketch.drag(lines[0], (0.0, 0.0), &SolveOptions::default()).is_err());
  assert_eq!(sketch.params(), before.as_slice());
}
