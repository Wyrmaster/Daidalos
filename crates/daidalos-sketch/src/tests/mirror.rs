use std::f64::consts::PI;

use super::support::{circle, line, points};
use crate::{
  CircularPattern, EntityId, EntityKind, MAX_ENTITIES, MAX_PATTERN_COPIES, RectangularPattern, Sketch, SketchError,
  SolveOptions,
};

fn same(a: (f64, f64), b: (f64, f64)) -> bool {
  (a.0 - b.0).hypot(a.1 - b.1) < 1e-9
}

fn centre_of(sketch: &Sketch, circle: EntityId) -> (f64, f64) {
  let EntityKind::Circle { center, .. } = sketch.entity(circle).unwrap().kind else {
    panic!("not a circle");
  };
  sketch.point(center).unwrap()
}

#[test]
fn mirroring_a_line_and_a_circle_about_the_y_axis() {
  let mut sketch = Sketch::new();
  let axis = line(&mut sketch, (0.0, -10.0), (0.0, 10.0));
  let a = line(&mut sketch, (2.0, 1.0), (6.0, 4.0));
  let c = circle(&mut sketch, (4.0, -3.0), 2.0);
  let result = sketch.mirror(&[a, c, axis], axis, true).unwrap();
  assert_eq!(
    result.created_entities.len(),
    3 + 2,
    "three points (two line ends, one centre), a line and a circle"
  );
  let copies: Vec<EntityId> = result
    .created_entities
    .iter()
    .copied()
    .filter(|&id| sketch.curve(id).is_ok())
    .collect();
  let mirrored_line = sketch.curve(copies[0]).unwrap();
  assert!(same(mirrored_line.start_point(), (-2.0, 1.0)) && same(mirrored_line.end_point(), (-6.0, 4.0)));
  assert!(same(centre_of(&sketch, copies[1]), (-4.0, -3.0)));
  assert_eq!(sketch.radius(copies[1]).unwrap(), 2.0);
  assert_eq!(
    result.created_constraints.len(),
    3 + 1,
    "three points symmetric, one equal radius"
  );
  assert!(sketch.max_residual() < 1e-9);
}

#[test]
fn mirroring_about_a_slanted_axis() {
  let mut sketch = Sketch::new();
  let axis = line(&mut sketch, (0.0, 0.0), (10.0, 10.0));
  let p = points(&mut sketch, &[(4.0, 0.0)]);
  let result = sketch.mirror(&[p[0]], axis, true).unwrap();
  let mirrored = result.created_entities[0];
  assert!(same(sketch.point(mirrored).unwrap(), (0.0, 4.0)));
  assert!(sketch.max_residual() < 1e-9);
}

#[test]
fn a_mirrored_arc_stays_counter_clockwise_and_covers_the_mirrored_range() {
  let mut sketch = Sketch::new();
  let axis = line(&mut sketch, (0.0, -10.0), (0.0, 10.0));
  let p = points(&mut sketch, &[(5.0, 0.0), (10.0, 0.0), (5.0, 5.0)]);
  let arc = sketch.add_arc(p[0], p[1], p[2]).unwrap();
  let result = sketch.mirror(&[arc], axis, true).unwrap();
  let new = *result.created_entities.last().unwrap();
  let original = sketch.curve(arc).unwrap();
  let copy = sketch.curve(new).unwrap();
  let (om, cm) = (
    original.point_at(original.extent() / 2.0),
    copy.point_at(copy.extent() / 2.0),
  );
  assert!(
    same(cm, (-om.0, om.1)),
    "the middle of the mirrored arc is the mirrored middle"
  );
  assert!(same(copy.start_point(), (-5.0, 5.0)) && same(copy.end_point(), (-10.0, 0.0)));
  assert!((copy.extent() - original.extent()).abs() < 1e-9);
  assert!(sketch.max_residual() < 1e-9);
}

#[test]
fn shared_points_are_mirrored_once_and_construction_is_kept() {
  let mut sketch = Sketch::new();
  let axis = line(&mut sketch, (-5.0, 0.0), (5.0, 0.0));
  let p = points(&mut sketch, &[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0)]);
  let a = sketch.add_line(p[0], p[1]).unwrap();
  let b = sketch.add_line(p[1], p[2]).unwrap();
  sketch.set_construction(b, true).unwrap();
  let result = sketch.mirror(&[a, b], axis, false).unwrap();
  assert_eq!(result.created_entities.len(), 3 + 2);
  assert!(result.created_constraints.is_empty());
  let last = *result.created_entities.last().unwrap();
  assert!(sketch.entity(last).unwrap().construction);
}

#[test]
fn mirror_refuses_a_bad_axis() {
  let mut sketch = Sketch::new();
  let c = circle(&mut sketch, (0.0, 0.0), 1.0);
  let p = points(&mut sketch, &[(0.0, 0.0), (0.0, 0.0)]);
  let degenerate = sketch.add_line(p[0], p[1]).unwrap();
  assert!(matches!(
    sketch.mirror(&[], c, false),
    Err(SketchError::WrongKind { .. })
  ));
  assert!(matches!(
    sketch.mirror(&[c], degenerate, false),
    Err(SketchError::InvalidValue { .. })
  ));
}

#[test]
fn a_rectangular_pattern_places_copies_on_a_grid() {
  let mut sketch = Sketch::new();
  let c = circle(&mut sketch, (1.0, 1.0), 0.5);
  let pattern = RectangularPattern {
    x_count: 3,
    x_step: (10.0, 0.0),
    y_count: 2,
    y_step: (0.0, 5.0),
  };
  let result = sketch.rectangular_pattern(&[c], &pattern, true).unwrap();
  let circles: Vec<EntityId> = result
    .created_entities
    .iter()
    .copied()
    .filter(|&id| matches!(sketch.entity(id).unwrap().kind, EntityKind::Circle { .. }))
    .collect();
  assert_eq!(circles.len(), 5);
  let mut centres: Vec<(f64, f64)> = circles.iter().map(|&id| centre_of(&sketch, id)).collect();
  centres.sort_by(|a, b| a.partial_cmp(b).unwrap());
  let expected = [(1.0, 6.0), (11.0, 1.0), (11.0, 6.0), (21.0, 1.0), (21.0, 6.0)];
  assert!(centres.iter().zip(expected).all(|(a, b)| same(*a, b)), "{centres:?}");
  assert_eq!(result.created_constraints.len(), 5);
  assert!(sketch.max_residual() < 1e-9);
}

#[test]
fn a_slanted_grid_and_a_single_copy() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0)]);
  let pattern = RectangularPattern {
    x_count: 2,
    x_step: (3.0, 1.0),
    y_count: 2,
    y_step: (-1.0, 3.0),
  };
  let result = sketch.rectangular_pattern(&[p[0]], &pattern, false).unwrap();
  let at: Vec<(f64, f64)> = result
    .created_entities
    .iter()
    .map(|&id| sketch.point(id).unwrap())
    .collect();
  assert_eq!(at.len(), 3);
  assert!(
    same(at[0], (3.0, 1.0)) && same(at[1], (-1.0, 3.0)) && same(at[2], (2.0, 4.0)),
    "{at:?}"
  );
  let one = RectangularPattern {
    x_count: 1,
    x_step: (1.0, 0.0),
    y_count: 1,
    y_step: (0.0, 1.0),
  };
  assert!(
    sketch
      .rectangular_pattern(&[p[0]], &one, false)
      .unwrap()
      .created_entities
      .is_empty()
  );
}

#[test]
fn a_full_circular_pattern_spreads_evenly() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(10.0, 0.0)]);
  let pattern = CircularPattern {
    center: (0.0, 0.0),
    count: 4,
    angle: 2.0 * PI,
  };
  let result = sketch.circular_pattern(&[p[0]], &pattern, false).unwrap();
  let at: Vec<(f64, f64)> = result
    .created_entities
    .iter()
    .map(|&id| sketch.point(id).unwrap())
    .collect();
  assert!(
    same(at[0], (0.0, 10.0)) && same(at[1], (-10.0, 0.0)) && same(at[2], (0.0, -10.0)),
    "{at:?}"
  );
}

#[test]
fn a_partial_circular_pattern_ends_at_the_angle_and_may_turn_clockwise() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(10.0, 0.0)]);
  let ccw = CircularPattern {
    center: (0.0, 0.0),
    count: 3,
    angle: PI,
  };
  let result = sketch.circular_pattern(&[p[0]], &ccw, false).unwrap();
  assert!(same(sketch.point(result.created_entities[0]).unwrap(), (0.0, 10.0)));
  assert!(same(sketch.point(result.created_entities[1]).unwrap(), (-10.0, 0.0)));
  let cw = CircularPattern {
    center: (0.0, 0.0),
    count: 2,
    angle: -PI / 2.0,
  };
  let result = sketch.circular_pattern(&[p[0]], &cw, false).unwrap();
  assert!(same(sketch.point(result.created_entities[0]).unwrap(), (0.0, -10.0)));
}

#[test]
fn rotating_arcs_keeps_them_arcs() {
  let mut sketch = Sketch::new();
  let q = points(&mut sketch, &[(0.0, 0.0), (5.0, 0.0), (0.0, 5.0)]);
  let arc = sketch.add_arc(q[0], q[1], q[2]).unwrap();
  let pattern = CircularPattern {
    center: (20.0, 0.0),
    count: 2,
    angle: PI,
  };
  let result = sketch.circular_pattern(&[arc], &pattern, true).unwrap();
  let copy = sketch.curve(*result.created_entities.last().unwrap()).unwrap();
  // The arc from (5, 0) to (0, 5) turned half a turn about (20, 0) runs from (35, 0) to (40, -5).
  assert!(
    same(copy.start_point(), (35.0, 0.0)) && same(copy.end_point(), (40.0, -5.0)),
    "{:?}",
    copy.start_point()
  );
  assert!(sketch.max_residual() < 1e-9);
  sketch.solve(&SolveOptions::default()).unwrap();
}

#[test]
fn pattern_input_and_limits_are_checked_and_nothing_changes_on_failure() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0)]);
  let grid = |x_count, y_count| RectangularPattern {
    x_count,
    x_step: (1.0, 0.0),
    y_count,
    y_step: (0.0, 1.0),
  };
  assert!(sketch.rectangular_pattern(&[p[0]], &grid(0, 1), false).is_err());
  assert!(
    sketch
      .rectangular_pattern(&[p[0]], &grid(MAX_PATTERN_COPIES, 2), false)
      .is_err()
  );
  assert!(
    sketch
      .rectangular_pattern(&[p[0]], &grid(usize::MAX, 2), false)
      .is_err()
  );
  let around = |count, angle| CircularPattern {
    center: (0.0, 0.0),
    count,
    angle,
  };
  assert!(sketch.circular_pattern(&[p[0]], &around(1, PI), false).is_err());
  assert!(sketch.circular_pattern(&[p[0]], &around(3, 0.0), false).is_err());
  assert_eq!(
    sketch.circular_pattern(&[p[0]], &around(3, f64::NAN), false),
    Err(SketchError::NonFinite)
  );
  while sketch.entity_count() < MAX_ENTITIES - 3 {
    sketch.add_point(0.0, 0.0).unwrap();
  }
  let before = (sketch.entity_count(), sketch.params().len());
  assert_eq!(
    sketch.rectangular_pattern(&[p[0]], &grid(10, 1), false),
    Err(SketchError::TooManyEntities(MAX_ENTITIES))
  );
  assert_eq!((sketch.entity_count(), sketch.params().len()), before);
}
