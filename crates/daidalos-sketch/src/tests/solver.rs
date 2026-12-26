use std::time::Duration;

use super::support::{assert_point, circle, jitter, line, points, solve_ok};
use crate::{Dimension, EntityId, Orientation, Position, Sketch, SolveOptions, SolveStatus};

/// A rectangle from four points and four lines, horizontal/vertical constraints, no dimensions yet.
pub(super) fn rectangle(sketch: &mut Sketch, origin: (f64, f64), size: (f64, f64)) -> (Vec<EntityId>, Vec<EntityId>) {
  let (x, y) = origin;
  let p = points(
    sketch,
    &[(x, y), (x + size.0, y), (x + size.0, y + size.1), (x, y + size.1)],
  );
  let lines: Vec<EntityId> = (0..4).map(|i| sketch.add_line(p[i], p[(i + 1) % 4]).unwrap()).collect();
  for i in [0, 2] {
    sketch
      .add_constraint(Orientation::Horizontal { a: lines[i], b: None })
      .unwrap();
    sketch
      .add_constraint(Orientation::Vertical {
        a: lines[i + 1],
        b: None,
      })
      .unwrap();
  }
  (p, lines)
}

#[test]
fn a_rectangle_with_dimensions_converges() {
  let mut sketch = Sketch::new();
  let (p, lines) = rectangle(&mut sketch, (0.0, 0.0), (9.0, 6.0));
  sketch
    .add_constraint(Position::Fix {
      point: p[0],
      x: 1.0,
      y: 2.0,
    })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length {
      line: lines[0],
      value: 30.0,
    })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length {
      line: lines[1],
      value: 20.0,
    })
    .unwrap();
  solve_ok(&mut sketch);
  assert_point(&sketch, p[0], (1.0, 2.0), 1e-8);
  assert_point(&sketch, p[1], (31.0, 2.0), 1e-8);
  assert_point(&sketch, p[2], (31.0, 22.0), 1e-8);
  assert_point(&sketch, p[3], (1.0, 22.0), 1e-8);
}

#[test]
fn a_triangle_from_three_lengths_converges() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (2.0, 0.5), (1.0, 2.0)]);
  let lines: Vec<EntityId> = (0..3).map(|i| sketch.add_line(p[i], p[(i + 1) % 3]).unwrap()).collect();
  sketch
    .add_constraint(Position::Fix {
      point: p[0],
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  sketch
    .add_constraint(Orientation::Horizontal { a: lines[0], b: None })
    .unwrap();
  for (line, value) in lines.iter().zip([4.0, 5.0, 3.0]) {
    sketch.add_constraint(Dimension::Length { line: *line, value }).unwrap();
  }
  solve_ok(&mut sketch);
  assert_point(&sketch, p[1], (4.0, 0.0), 1e-8);
  let (x, y) = sketch.point(p[2]).unwrap();
  assert!(x.abs() < 1e-8 && (y.abs() - 3.0).abs() < 1e-8, "({x}, {y})");
}

#[test]
fn a_circle_tangent_to_a_line_with_a_radius_converges() {
  let mut sketch = Sketch::new();
  let ground = line(&mut sketch, (-10.0, 0.0), (10.0, 0.0));
  let c = circle(&mut sketch, (1.0, 3.5), 1.0);
  let ends = match sketch.entity(ground).unwrap().kind {
    crate::EntityKind::Line { a, b } => [a, b],
    _ => unreachable!(),
  };
  sketch
    .add_constraint(Position::Fix {
      point: ends[0],
      x: -10.0,
      y: 0.0,
    })
    .unwrap();
  sketch
    .add_constraint(Position::Fix {
      point: ends[1],
      x: 10.0,
      y: 0.0,
    })
    .unwrap();
  sketch.add_constraint(Orientation::Tangent { a: ground, b: c }).unwrap();
  sketch
    .add_constraint(Dimension::Diameter { circle: c, value: 8.0 })
    .unwrap();
  solve_ok(&mut sketch);
  assert!((sketch.radius(c).unwrap() - 4.0).abs() < 1e-8);
  let center = match sketch.entity(c).unwrap().kind {
    crate::EntityKind::Circle { center, .. } => center,
    _ => unreachable!(),
  };
  assert!(
    (sketch.point(center).unwrap().1 - 4.0).abs() < 1e-6,
    "stays on its side of the line"
  );
}

#[test]
fn an_angle_between_two_lines_of_given_length_converges() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (5.0, 0.1));
  let b = line(&mut sketch, (0.0, 0.0), (4.0, 3.0));
  sketch.add_constraint(Dimension::Angle { a, b, value: 1.0 }).unwrap();
  sketch
    .add_constraint(Dimension::Length { line: a, value: 5.0 })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length { line: b, value: 5.0 })
    .unwrap();
  let report = sketch.solve(&SolveOptions::default()).unwrap();
  assert_eq!(report.status, SolveStatus::Converged);
}

#[test]
fn independent_parts_are_separate_clusters_and_free_points_stay() {
  let mut sketch = Sketch::new();
  let (p1, l1) = rectangle(&mut sketch, (0.0, 0.0), (9.0, 6.0));
  let (_, l2) = rectangle(&mut sketch, (50.0, 0.0), (9.0, 6.0));
  sketch
    .add_constraint(Dimension::Length {
      line: l1[0],
      value: 10.0,
    })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length {
      line: l2[0],
      value: 12.0,
    })
    .unwrap();
  let free = points(&mut sketch, &[(7.5, 7.5)])[0];
  let report = sketch.solve(&SolveOptions::default()).unwrap();
  // The horizontal/vertical constraints split each rectangle: the length couples x and y of its side, the free
  // side stays a cluster of its own.
  assert_eq!(report.clusters.len(), 4);
  assert!(
    report
      .clusters
      .iter()
      .all(|cluster| cluster.status == SolveStatus::Converged)
  );
  assert_eq!(sketch.point(free).unwrap(), (7.5, 7.5));
  assert!((sketch.point(p1[1]).unwrap().0 - sketch.point(p1[0]).unwrap().0 - 10.0).abs() < 1e-8);
}

#[test]
fn a_perturbed_start_still_converges() {
  for seed in 1..=10 {
    let mut sketch = Sketch::new();
    let (p, lines) = rectangle(&mut sketch, (0.0, 0.0), (30.0, 20.0));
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
        value: 30.0,
      })
      .unwrap();
    sketch
      .add_constraint(Dimension::Length {
        line: lines[1],
        value: 20.0,
      })
      .unwrap();
    jitter(&mut sketch, seed, 2.0);
    solve_ok(&mut sketch);
  }
}

#[test]
fn inconsistent_constraints_return_a_status() {
  let mut sketch = Sketch::new();
  let l = line(&mut sketch, (0.0, 0.0), (4.0, 0.0));
  let ends = points(&mut sketch, &[(0.0, 0.0), (4.0, 0.0)]);
  sketch
    .add_constraint(Position::Coincident { a: ends[0], b: ends[1] })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length { line: l, value: 5.0 })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length { line: l, value: 3.0 })
    .unwrap();
  let report = sketch.solve(&SolveOptions::default()).unwrap();
  assert_ne!(report.status, SolveStatus::Converged);
  assert!(report.residual > 0.1 && report.residual.is_finite());
  assert!(sketch.params().iter().all(|value| value.is_finite()));
}

#[test]
fn conflicting_fixes_stall_instead_of_hanging() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0)])[0];
  sketch
    .add_constraint(Position::Fix {
      point: p,
      x: 1.0,
      y: 0.0,
    })
    .unwrap();
  sketch
    .add_constraint(Position::Fix {
      point: p,
      x: 2.0,
      y: 0.0,
    })
    .unwrap();
  let report = sketch.solve(&SolveOptions::default()).unwrap();
  assert_eq!(report.status, SolveStatus::Stalled);
  assert!(
    (sketch.point(p).unwrap().0 - 1.5).abs() < 1e-6,
    "least squares compromise"
  );
}

#[test]
fn redundant_but_consistent_constraints_converge() {
  let mut sketch = Sketch::new();
  let l = line(&mut sketch, (0.0, 0.0), (4.0, 1.0));
  sketch
    .add_constraint(Dimension::Length { line: l, value: 5.0 })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length { line: l, value: 5.0 })
    .unwrap();
  solve_ok(&mut sketch);
}

#[test]
fn iteration_and_time_limits_end_the_solve() {
  let build = || {
    let mut sketch = Sketch::new();
    let l = line(&mut sketch, (0.0, 0.0), (1.0, 0.0));
    sketch
      .add_constraint(Dimension::Length { line: l, value: 50.0 })
      .unwrap();
    sketch
  };
  let few = SolveOptions {
    max_iterations: 1,
    ..SolveOptions::default()
  };
  assert_eq!(build().solve(&few).unwrap().status, SolveStatus::MaxIterations);
  let none = SolveOptions {
    time_limit: Some(Duration::ZERO),
    ..SolveOptions::default()
  };
  assert_eq!(build().solve(&none).unwrap().status, SolveStatus::TimedOut);
}

#[test]
fn invalid_options_are_rejected() {
  let mut sketch = Sketch::new();
  for options in [
    SolveOptions {
      tolerance: f64::NAN,
      ..SolveOptions::default()
    },
    SolveOptions {
      tolerance: 0.0,
      ..SolveOptions::default()
    },
    SolveOptions {
      max_iterations: 0,
      ..SolveOptions::default()
    },
    SolveOptions {
      max_iterations: 1_000_000,
      ..SolveOptions::default()
    },
  ] {
    assert!(sketch.solve(&options).is_err(), "{options:?}");
  }
}

#[test]
fn an_empty_sketch_converges_trivially() {
  let report = Sketch::new().solve(&SolveOptions::default()).unwrap();
  assert_eq!(report.status, SolveStatus::Converged);
  assert!(report.clusters.is_empty());
}

#[test]
fn two_circles_made_tangent_by_moving_one_converge() {
  let mut sketch = Sketch::new();
  let a = circle(&mut sketch, (0.0, 0.0), 3.0);
  let b = circle(&mut sketch, (4.0, 1.0), 2.0);
  let centers: Vec<EntityId> = [a, b]
    .iter()
    .map(|id| match sketch.entity(*id).unwrap().kind {
      crate::EntityKind::Circle { center, .. } => center,
      _ => unreachable!(),
    })
    .collect();
  sketch
    .add_constraint(Position::Fix {
      point: centers[0],
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  sketch.add_constraint(Orientation::Tangent { a, b }).unwrap();
  sketch
    .add_constraint(Dimension::Radius { circle: a, value: 3.0 })
    .unwrap();
  sketch
    .add_constraint(Dimension::Radius { circle: b, value: 2.0 })
    .unwrap();
  solve_ok(&mut sketch);
  let (x, y) = sketch.point(centers[1]).unwrap();
  assert!(
    (x.hypot(y) - 5.0).abs() < 1e-8,
    "externally tangent circles are r1 + r2 apart"
  );
}

/// A square from a length, perpendicular, equal and parallel constraints, `k` times larger than a unit square.
fn big_square(k: f64) -> (Sketch, Vec<EntityId>) {
  let mut sketch = Sketch::new();
  let p = points(
    &mut sketch,
    &[(0.0, 0.0), (0.9 * k, 0.1 * k), (1.1 * k, 0.8 * k), (0.2 * k, 1.1 * k)],
  );
  let l: Vec<EntityId> = (0..3).map(|i| sketch.add_line(p[i], p[i + 1]).unwrap()).collect();
  sketch
    .add_constraint(Position::Fix {
      point: p[0],
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  sketch
    .add_constraint(Orientation::Horizontal { a: l[0], b: None })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length { line: l[0], value: k })
    .unwrap();
  sketch
    .add_constraint(Orientation::Perpendicular { a: l[0], b: l[1] })
    .unwrap();
  sketch.add_constraint(Orientation::Equal { a: l[0], b: l[1] }).unwrap();
  sketch
    .add_constraint(Orientation::Parallel { a: l[0], b: l[2] })
    .unwrap();
  sketch.add_constraint(Orientation::Equal { a: l[0], b: l[2] }).unwrap();
  (sketch, p)
}

#[test]
fn sketches_ten_and_hundred_metres_wide_converge_as_fast_as_small_ones() {
  for k in [1.0, 1e4, 1e5] {
    let (mut sketch, p) = big_square(k);
    let report = sketch.solve(&SolveOptions::default()).unwrap();
    assert_eq!(report.status, SolveStatus::Converged, "scale {k}: {report:?}");
    assert!(report.iterations <= 30, "scale {k}: {} iterations", report.iterations);
    assert_point(&sketch, p[2], (k, k), 1e-6 * k.max(1.0));
    assert_point(&sketch, p[3], (0.0, k), 1e-6 * k.max(1.0));
  }
}

#[test]
fn a_tangent_circle_and_a_distance_converge_at_large_scale() {
  for k in [1e4, 1e5] {
    let mut sketch = Sketch::new();
    let ground = line(&mut sketch, (0.0, 0.0), (k, 0.0));
    let ends = match sketch.entity(ground).unwrap().kind {
      crate::EntityKind::Line { a, b } => [a, b],
      _ => unreachable!(),
    };
    let c = circle(&mut sketch, (0.4 * k, 0.5 * k), 0.3 * k);
    let center = match sketch.entity(c).unwrap().kind {
      crate::EntityKind::Circle { center, .. } => center,
      _ => unreachable!(),
    };
    sketch
      .add_constraint(Position::Fix {
        point: ends[0],
        x: 0.0,
        y: 0.0,
      })
      .unwrap();
    sketch
      .add_constraint(Position::Fix {
        point: ends[1],
        x: k,
        y: 0.0,
      })
      .unwrap();
    sketch.add_constraint(Orientation::Tangent { a: ground, b: c }).unwrap();
    sketch
      .add_constraint(Dimension::Radius {
        circle: c,
        value: k / 4.0,
      })
      .unwrap();
    sketch
      .add_constraint(Dimension::Distance {
        a: center,
        b: ends[0],
        value: 0.5 * k,
      })
      .unwrap();
    let report = sketch.solve(&SolveOptions::default()).unwrap();
    assert_eq!(report.status, SolveStatus::Converged, "scale {k}: {report:?}");
    assert!(report.iterations <= 30, "scale {k}: {} iterations", report.iterations);
  }
}
