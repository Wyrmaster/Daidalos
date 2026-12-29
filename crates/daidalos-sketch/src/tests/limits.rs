use std::time::{Duration, Instant};

use super::support::points;
use crate::{
  MAX_CLUSTER_VARIABLES, MAX_CONSTRAINTS, MAX_ENTITIES, Position, Sketch, SketchError, SolveOptions, SolveStatus,
};

#[test]
fn the_entity_limit_is_enforced() {
  let mut sketch = Sketch::new();
  for _ in 0..MAX_ENTITIES {
    sketch.add_point(0.0, 0.0).unwrap();
  }
  assert_eq!(
    sketch.add_point(0.0, 0.0),
    Err(SketchError::TooManyEntities(MAX_ENTITIES))
  );
  assert_eq!(sketch.params().len(), 2 * MAX_ENTITIES);
}

#[test]
fn the_constraint_limit_is_enforced() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0)])[0];
  for _ in 0..MAX_CONSTRAINTS {
    sketch
      .add_constraint(Position::Fix {
        point: p,
        x: 0.0,
        y: 0.0,
      })
      .unwrap();
  }
  let result = sketch.add_constraint(Position::Fix {
    point: p,
    x: 0.0,
    y: 0.0,
  });
  assert_eq!(result, Err(SketchError::TooManyConstraints(MAX_CONSTRAINTS)));
}

#[test]
fn a_cluster_beyond_the_solver_limit_is_refused() {
  let mut sketch = Sketch::new();
  let count = MAX_CLUSTER_VARIABLES / 2 + 1;
  let p = points(&mut sketch, &vec![(0.0, 0.0); count]);
  for pair in p.windows(2) {
    sketch
      .add_constraint(Position::Coincident { a: pair[0], b: pair[1] })
      .unwrap();
  }
  let result = sketch.solve(&SolveOptions::default());
  assert!(matches!(result, Err(SketchError::TooLarge { .. })), "{result:?}");
}

/// A chain of coincident points: one cluster of `2 * count` unknowns.
fn chain(count: usize) -> Sketch {
  let mut sketch = Sketch::new();
  let ids = points(&mut sketch, &(0..count).map(|i| (i as f64, 0.0)).collect::<Vec<_>>());
  for pair in ids.windows(2) {
    sketch
      .add_constraint(Position::Coincident { a: pair[0], b: pair[1] })
      .unwrap();
  }
  sketch
}

#[test]
fn a_chain_of_two_hundred_points_is_solved() {
  let mut sketch = chain(200);
  // The test is about convergence, not speed: no wall-clock budget, so a loaded runner cannot time it out.
  let options = SolveOptions {
    time_limit: None,
    ..SolveOptions::default()
  };
  let report = sketch.solve(&options).unwrap();
  assert_eq!(report.status, SolveStatus::Converged);
  assert_eq!(report.clusters.len(), 1);
  assert_eq!(report.clusters[0].variables, 400);
}

#[test]
fn a_cluster_of_exactly_the_limit_is_accepted() {
  // Solving 2048 unknowns takes long in a debug build, so the time limit ends it right away: the point is that the
  // size check lets the cluster through.
  let mut sketch = chain(MAX_CLUSTER_VARIABLES / 2);
  let options = SolveOptions {
    time_limit: Some(Duration::from_millis(1)),
    ..SolveOptions::default()
  };
  let report = sketch.solve(&options).unwrap();
  assert_eq!(report.clusters[0].variables, MAX_CLUSTER_VARIABLES);
}

#[test]
fn the_time_limit_is_respected_inside_a_large_factorization() {
  let mut sketch = chain(750);
  let options = SolveOptions {
    time_limit: Some(Duration::from_millis(20)),
    ..SolveOptions::default()
  };
  let started = Instant::now();
  let report = sketch.solve(&options).unwrap();
  assert_eq!(report.status, SolveStatus::TimedOut);
  assert!(
    started.elapsed() < Duration::from_secs(5),
    "took {:?}",
    started.elapsed()
  );
  assert!(sketch.params().iter().all(|value| value.is_finite()));
}

#[test]
fn a_refused_cluster_leaves_the_whole_sketch_unchanged() {
  let mut sketch = Sketch::new();
  let small = points(&mut sketch, &[(0.0, 0.0), (5.0, 5.0)]);
  sketch
    .add_constraint(Position::Coincident {
      a: small[0],
      b: small[1],
    })
    .unwrap();
  let big = points(&mut sketch, &vec![(0.0, 0.0); MAX_CLUSTER_VARIABLES / 2 + 1]);
  for pair in big.windows(2) {
    sketch
      .add_constraint(Position::Coincident { a: pair[0], b: pair[1] })
      .unwrap();
  }
  let before = sketch.params().to_vec();
  assert!(matches!(
    sketch.solve(&SolveOptions::default()),
    Err(SketchError::TooLarge { .. })
  ));
  assert_eq!(sketch.params(), before.as_slice());
}
