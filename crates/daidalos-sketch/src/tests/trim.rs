use super::support::{circle, line, points};
use crate::{Constraint, Dimension, EntityId, EntityKind, Orientation, Position, Sketch, SketchError, SolveOptions};

fn ends(sketch: &Sketch, line: EntityId) -> ((f64, f64), (f64, f64)) {
  let EntityKind::Line { a, b } = sketch.entity(line).unwrap().kind else {
    panic!("not a line");
  };
  (sketch.point(a).unwrap(), sketch.point(b).unwrap())
}

fn same(a: (f64, f64), b: (f64, f64)) -> bool {
  (a.0 - b.0).hypot(a.1 - b.1) < 1e-9
}

/// A horizontal line from (0,0) to (20,0) crossed by verticals at x = 5 and x = 12.
fn crossed() -> (Sketch, EntityId, EntityId, EntityId) {
  let mut sketch = Sketch::new();
  let base = line(&mut sketch, (0.0, 0.0), (20.0, 0.0));
  let first = line(&mut sketch, (5.0, -3.0), (5.0, 3.0));
  let second = line(&mut sketch, (12.0, -3.0), (12.0, 3.0));
  (sketch, base, first, second)
}

fn assert_consistent(sketch: &Sketch) {
  assert!(sketch.max_residual() < 1e-9, "residual {}", sketch.max_residual());
}

#[test]
fn trimming_between_two_crossings_splits_the_line() {
  let (mut sketch, base, first, second) = crossed();
  let result = sketch.trim(base, (8.0, 0.0)).unwrap();
  assert_eq!(
    result.created_entities.len(),
    3,
    "two points and the second piece: {result:?}"
  );
  let piece = *result.created_entities.last().unwrap();
  let (a, b) = ends(&sketch, base);
  assert!(same(a, (0.0, 0.0)) && same(b, (5.0, 0.0)));
  let (c, d) = ends(&sketch, piece);
  assert!(same(c, (12.0, 0.0)) && same(d, (20.0, 0.0)));
  assert_eq!(result.created_constraints.len(), 2);
  assert_consistent(&sketch);
  // The new end points sit on the lines that cut.
  let cutters: Vec<EntityId> = result
    .created_constraints
    .iter()
    .map(|&id| match sketch.constraint(id).unwrap() {
      Constraint::Position(Position::Coincident { b, .. }) => *b,
      other => panic!("{other:?}"),
    })
    .collect();
  assert_eq!(cutters, vec![first, second]);
}

#[test]
fn trimming_the_end_shortens_the_line_and_keeps_its_entity() {
  let (mut sketch, base, ..) = crossed();
  let horizontal = sketch
    .add_constraint(Orientation::Horizontal { a: base, b: None })
    .unwrap();
  let length = sketch
    .add_constraint(Dimension::Length {
      line: base,
      value: 20.0,
    })
    .unwrap();
  let before = sketch.entity_count();
  let result = sketch.trim(base, (18.0, 0.0)).unwrap();
  let (a, b) = ends(&sketch, base);
  assert!(same(a, (0.0, 0.0)) && same(b, (12.0, 0.0)));
  assert!(
    sketch.constraint(horizontal).is_ok(),
    "a constraint that still holds is kept"
  );
  assert!(sketch.constraint(length).is_err(), "the length no longer holds");
  assert_eq!(result.removed_constraints, vec![length]);
  assert_eq!(result.removed_entities.len(), 1, "the old end point is gone");
  assert_eq!(sketch.entity_count(), before, "one point replaced by one");
  assert_consistent(&sketch);
}

#[test]
fn trimming_the_start_moves_the_start() {
  let (mut sketch, base, ..) = crossed();
  sketch.trim(base, (2.0, 0.0)).unwrap();
  let (a, b) = ends(&sketch, base);
  assert!(same(a, (5.0, 0.0)) && same(b, (20.0, 0.0)));
}

#[test]
fn the_point_a_neighbour_shares_stays_where_it_is() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
  let bottom = sketch.add_line(p[0], p[1]).unwrap();
  let right = sketch.add_line(p[1], p[2]).unwrap();
  line(&mut sketch, (5.0, -2.0), (5.0, 2.0));
  sketch.trim(bottom, (8.0, 0.0)).unwrap();
  assert_eq!(sketch.point(p[1]).unwrap(), (10.0, 0.0));
  assert!(same(ends(&sketch, right).0, (10.0, 0.0)));
  assert!(same(ends(&sketch, bottom).1, (5.0, 0.0)));
}

#[test]
fn a_line_without_cutters_is_deleted_with_its_points() {
  let mut sketch = Sketch::new();
  let base = line(&mut sketch, (0.0, 0.0), (20.0, 0.0));
  let result = sketch.trim(base, (3.0, 0.0)).unwrap();
  assert_eq!(sketch.entity_count(), 0);
  assert_eq!(result.removed_entities.len(), 3);
}

#[test]
fn a_cut_at_the_end_point_does_not_split() {
  let mut sketch = Sketch::new();
  let base = line(&mut sketch, (0.0, 0.0), (20.0, 0.0));
  line(&mut sketch, (0.0, 0.0), (0.0, 5.0));
  sketch.trim(base, (3.0, 0.0)).unwrap();
  assert!(
    sketch.entity(base).is_err(),
    "deleted: the crossing at the end is no cut"
  );
}

#[test]
fn trimming_an_arc_between_two_cuts_gives_two_arcs() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (-10.0, 0.0)]);
  let arc = sketch.add_arc(p[0], p[1], p[2]).unwrap();
  line(&mut sketch, (3.0, -20.0), (3.0, 20.0));
  line(&mut sketch, (-6.0, -20.0), (-6.0, 20.0));
  let result = sketch.trim(arc, (0.0, 10.0)).unwrap();
  let second = *result.created_entities.last().unwrap();
  assert!(matches!(sketch.entity(second).unwrap().kind, EntityKind::Arc { .. }));
  let first = sketch.curve(arc).unwrap();
  let other = sketch.curve(second).unwrap();
  let r = 10.0;
  assert!(same(first.start_point(), (10.0, 0.0)));
  assert!(same(first.end_point(), (3.0, (r * r - 9.0f64).sqrt())));
  assert!(same(other.start_point(), (-6.0, 8.0)));
  assert!(same(other.end_point(), (-10.0, 0.0)));
  assert!(result.created_constraints.iter().any(|&id| matches!(
    sketch.constraint(id).unwrap(),
    Constraint::Orientation(Orientation::Equal { .. })
  )));
  sketch.solve(&SolveOptions::default()).unwrap();
  assert_consistent(&sketch);
}

#[test]
fn trimming_a_circle_leaves_an_arc() {
  let mut sketch = Sketch::new();
  let c = circle(&mut sketch, (0.0, 0.0), 5.0);
  line(&mut sketch, (-10.0, 3.0), (10.0, 3.0));
  let result = sketch.trim(c, (0.0, 5.0)).unwrap();
  assert!(sketch.entity(c).is_err());
  let arc = *result.created_entities.last().unwrap();
  let curve = sketch.curve(arc).unwrap();
  // The cap above y = 3 is gone: the arc runs counter-clockwise from (-4, 3) down and around to (4, 3).
  let (start, end) = (curve.start_point(), curve.end_point());
  assert!(same(start, (-4.0, 3.0)) && same(end, (4.0, 3.0)), "{start:?} {end:?}");
  let cap = 2.0 * (4.0f64 / 3.0).atan();
  assert!((curve.extent() - 5.0 * (2.0 * std::f64::consts::PI - cap)).abs() < 1e-9);
  assert!(sketch.curve(arc).unwrap().contains((0.0, -5.0), 1e-9));
  assert_consistent(&sketch);
}

#[test]
fn a_circle_with_one_cut_cannot_be_trimmed_and_nothing_changes() {
  let mut sketch = Sketch::new();
  let c = circle(&mut sketch, (0.0, 0.0), 5.0);
  line(&mut sketch, (-10.0, 5.0), (10.0, 5.0));
  let before = sketch.entity_count();
  assert!(matches!(
    sketch.trim(c, (0.0, -5.0)),
    Err(SketchError::InvalidValue { .. })
  ));
  assert_eq!(sketch.entity_count(), before);
  assert!(sketch.entity(c).is_ok());
}

#[test]
fn a_circle_without_cutters_is_deleted() {
  let mut sketch = Sketch::new();
  let c = circle(&mut sketch, (0.0, 0.0), 5.0);
  sketch.trim(c, (5.0, 0.0)).unwrap();
  assert_eq!(sketch.entity_count(), 0);
}

#[test]
fn trim_refuses_other_kinds_and_bad_input() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0)]);
  assert!(matches!(
    sketch.trim(p[0], (0.0, 0.0)),
    Err(SketchError::WrongKind { .. })
  ));
  let a = line(&mut sketch, (0.0, 0.0), (1.0, 0.0));
  assert_eq!(sketch.trim(a, (f64::NAN, 0.0)), Err(SketchError::NonFinite));
}

#[test]
fn extending_a_line_stops_at_the_nearest_entity() {
  let mut sketch = Sketch::new();
  let base = line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  line(&mut sketch, (30.0, -5.0), (30.0, 5.0));
  let near_wall = line(&mut sketch, (20.0, -5.0), (20.0, 5.0));
  line(&mut sketch, (-15.0, -5.0), (-15.0, 5.0));
  let result = sketch.extend(base, (9.0, 0.0)).unwrap();
  let (a, b) = ends(&sketch, base);
  assert!(same(a, (0.0, 0.0)) && same(b, (20.0, 0.0)));
  assert_eq!(result.created_constraints.len(), 1);
  let Constraint::Position(Position::Coincident { b: target, .. }) =
    sketch.constraint(result.created_constraints[0]).unwrap()
  else {
    panic!("a point-on-curve constraint");
  };
  assert_eq!(*target, near_wall);
  assert_consistent(&sketch);
  sketch.extend(base, (1.0, 0.0)).unwrap();
  assert!(same(ends(&sketch, base).0, (-15.0, 0.0)));
}

#[test]
fn extending_needs_something_to_meet_and_ignores_what_lies_behind() {
  let mut sketch = Sketch::new();
  let base = line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  line(&mut sketch, (-5.0, -5.0), (-5.0, 5.0));
  line(&mut sketch, (20.0, 1.0), (20.0, 5.0));
  assert_eq!(
    sketch.extend(base, (10.0, 0.0)),
    Err(SketchError::NothingToExtendTo(base.index()))
  );
  assert_eq!(ends(&sketch, base), ((0.0, 0.0), (10.0, 0.0)));
}

#[test]
fn extending_an_arc_follows_its_circle() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)]);
  let arc = sketch.add_arc(p[0], p[1], p[2]).unwrap();
  line(&mut sketch, (-20.0, 6.0), (20.0, 6.0));
  line(&mut sketch, (-20.0, -6.0), (20.0, -6.0));
  sketch.extend(arc, (0.0, 10.0)).unwrap();
  let curve = sketch.curve(arc).unwrap();
  assert!(same(curve.end_point(), (-8.0, 6.0)), "{:?}", curve.end_point());
  sketch.extend(arc, (10.0, 0.0)).unwrap();
  let curve = sketch.curve(arc).unwrap();
  assert!(same(curve.start_point(), (8.0, -6.0)), "{:?}", curve.start_point());
  sketch.solve(&SolveOptions::default()).unwrap();
  assert_consistent(&sketch);
}

#[test]
fn a_circle_cannot_be_extended() {
  let mut sketch = Sketch::new();
  let c = circle(&mut sketch, (0.0, 0.0), 5.0);
  assert!(matches!(
    sketch.extend(c, (5.0, 0.0)),
    Err(SketchError::InvalidValue { .. })
  ));
}

#[test]
fn the_preview_is_the_part_that_trim_removes() {
  let (mut sketch, base, ..) = crossed();
  let preview = sketch.trim_preview(base, (8.0, 0.0)).unwrap();
  assert_eq!(preview.len(), 2);
  assert!(same(preview[0], (5.0, 0.0)) && same(preview[1], (12.0, 0.0)));
  let end = sketch.trim_preview(base, (16.0, 0.0)).unwrap();
  assert!(same(end[0], (12.0, 0.0)) && same(end[1], (20.0, 0.0)));
  sketch.trim(base, (8.0, 0.0)).unwrap();
  assert!(sketch.trim_preview(base, (2.0, 0.0)).is_ok());
}

#[test]
fn the_preview_of_a_circle_runs_between_the_cuts_around_the_click() {
  let mut sketch = Sketch::new();
  let ring = circle(&mut sketch, (0.0, 0.0), 5.0);
  line(&mut sketch, (-6.0, 0.0), (6.0, 0.0));
  let upper = sketch.trim_preview(ring, (0.0, 5.0)).unwrap();
  assert!(upper.len() > 10);
  assert!(upper.iter().all(|p| p.1 >= -1e-9), "the upper half goes: {upper:?}");
  let mut alone = Sketch::new();
  let only = circle(&mut alone, (0.0, 0.0), 5.0);
  assert!(alone.trim_preview(only, (5.0, 0.0)).unwrap().len() > 10);
}
