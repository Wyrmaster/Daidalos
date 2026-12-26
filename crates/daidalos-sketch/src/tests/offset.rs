use super::support::{circle, line, points};
use crate::{
  AnalysisOptions, Constraint, EntityId, EntityKind, MAX_ENTITIES, Orientation, Sketch, SketchError, SketchStatus,
  SolveOptions,
};

fn same(a: (f64, f64), b: (f64, f64)) -> bool {
  (a.0 - b.0).hypot(a.1 - b.1) < 1e-9
}

fn ends(sketch: &Sketch, line: EntityId) -> ((f64, f64), (f64, f64)) {
  let EntityKind::Line { a, b } = sketch.entity(line).unwrap().kind else {
    panic!("not a line");
  };
  (sketch.point(a).unwrap(), sketch.point(b).unwrap())
}

/// An L: east along the bottom, then north.
fn corner() -> (Sketch, Vec<EntityId>) {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
  let a = sketch.add_line(p[0], p[1]).unwrap();
  let b = sketch.add_line(p[1], p[2]).unwrap();
  (sketch, vec![a, b])
}

#[test]
fn a_line_is_offset_to_the_left_of_its_direction() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  let left = sketch.offset(&[a], 2.0, false).unwrap();
  let right = sketch.offset(&[a], -3.0, false).unwrap();
  let line_of = |result: &crate::EditResult| *result.created_entities.last().unwrap();
  assert_eq!(ends(&sketch, line_of(&left)), ((0.0, 2.0), (10.0, 2.0)));
  assert_eq!(ends(&sketch, line_of(&right)), ((0.0, -3.0), (10.0, -3.0)));
}

#[test]
fn a_chain_is_mitred_at_the_corner() {
  let (mut sketch, chain) = corner();
  let result = sketch.offset(&chain, 2.0, false).unwrap();
  let lines: Vec<EntityId> = result
    .created_entities
    .iter()
    .copied()
    .filter(|&id| matches!(sketch.entity(id).unwrap().kind, EntityKind::Line { .. }))
    .collect();
  assert_eq!(lines.len(), 2);
  assert_eq!(ends(&sketch, lines[0]), ((0.0, 2.0), (8.0, 2.0)));
  assert_eq!(ends(&sketch, lines[1]), ((8.0, 2.0), (8.0, 10.0)));
  // The corner point is shared by the two new lines.
  assert_eq!(result.created_entities.len(), 3 + 2);
}

#[test]
fn the_chain_may_be_given_with_lines_pointing_either_way() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
  let a = sketch.add_line(p[1], p[0]).unwrap();
  let b = sketch.add_line(p[1], p[2]).unwrap();
  let result = sketch.offset(&[a, b], 2.0, false).unwrap();
  let lines: Vec<EntityId> = result
    .created_entities
    .iter()
    .copied()
    .filter(|&id| sketch.curve(id).is_ok())
    .collect();
  assert_eq!(ends(&sketch, lines[0]), ((0.0, 2.0), (8.0, 2.0)));
}

#[test]
fn a_closed_counter_clockwise_loop_shrinks_inwards() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)]);
  let chain: Vec<EntityId> = (0..4).map(|i| sketch.add_line(p[i], p[(i + 1) % 4]).unwrap()).collect();
  let result = sketch.offset(&chain, 1.0, false).unwrap();
  let lines: Vec<EntityId> = result
    .created_entities
    .iter()
    .copied()
    .filter(|&id| sketch.curve(id).is_ok())
    .collect();
  assert_eq!(lines.len(), 4);
  assert_eq!(ends(&sketch, lines[0]), ((1.0, 1.0), (9.0, 1.0)));
  assert_eq!(ends(&sketch, lines[2]), ((9.0, 5.0), (1.0, 5.0)));
  assert_eq!(result.created_entities.len(), 4 + 4, "four shared corner points");
  let outward = sketch.offset(&chain, -1.0, false).unwrap();
  let first = outward
    .created_entities
    .iter()
    .copied()
    .find(|&id| sketch.curve(id).is_ok())
    .unwrap();
  assert_eq!(ends(&sketch, first), ((-1.0, -1.0), (11.0, -1.0)));
}

#[test]
fn an_arc_chain_keeps_the_centre_and_changes_the_radius() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)]);
  let arc = sketch.add_arc(p[0], p[1], p[2]).unwrap();
  let result = sketch.offset(&[arc], 2.0, true).unwrap();
  let new = *result.created_entities.last().unwrap();
  let curve = sketch.curve(new).unwrap();
  assert!(same(curve.start_point(), (8.0, 0.0)) && same(curve.end_point(), (0.0, 8.0)));
  assert_eq!(sketch.radius(new).unwrap(), 8.0);
  let EntityKind::Arc { center, .. } = sketch.entity(new).unwrap().kind else {
    panic!()
  };
  assert_eq!(center, p[0], "the centre point is shared, so the arcs stay concentric");
}

#[test]
fn a_line_arc_line_chain_with_tangent_joints_offsets_cleanly() {
  let mut sketch = Sketch::new();
  // East along y = 0 to x = 10, a quarter arc (centre (10, 5), radius 5) up to (15, 5), then north to (15, 15).
  let p = points(
    &mut sketch,
    &[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (15.0, 5.0), (15.0, 15.0)],
  );
  let first = sketch.add_line(p[0], p[1]).unwrap();
  let arc = sketch.add_arc(p[2], p[1], p[3]).unwrap();
  let last = sketch.add_line(p[3], p[4]).unwrap();
  // The arc turns left (counter-clockwise), so a left offset of 1 shrinks its radius to 4.
  let result = sketch.offset(&[first, arc, last], 1.0, false).unwrap();
  let created: Vec<EntityId> = result
    .created_entities
    .iter()
    .copied()
    .filter(|&id| sketch.curve(id).is_ok())
    .collect();
  assert_eq!(created.len(), 3);
  let (a, b) = (ends(&sketch, created[0]), ends(&sketch, created[2]));
  assert!(same(a.0, (0.0, 1.0)) && same(a.1, (10.0, 1.0)));
  assert!((sketch.radius(created[1]).unwrap() - 4.0).abs() < 1e-9);
  assert!(same(b.0, (14.0, 5.0)) && same(b.1, (14.0, 15.0)));
}

#[test]
fn a_circle_grows_or_shrinks() {
  let mut sketch = Sketch::new();
  let c = circle(&mut sketch, (1.0, 2.0), 5.0);
  let bigger = sketch.offset(&[c], 2.0, true).unwrap();
  let smaller = sketch.offset(&[c], -2.0, false).unwrap();
  assert_eq!(sketch.radius(*bigger.created_entities.last().unwrap()).unwrap(), 7.0);
  assert_eq!(sketch.radius(*smaller.created_entities.last().unwrap()).unwrap(), 3.0);
  assert_eq!(bigger.created_entities.len(), 1, "the centre is shared");
  assert_eq!(smaller.created_entities.len(), 2, "a copy of the centre");
  assert!(matches!(
    sketch.offset(&[c], -5.0, false),
    Err(SketchError::InvalidValue { .. })
  ));
}

#[test]
fn the_offset_constraint_ties_the_new_lines_to_the_old_ones() {
  let (mut sketch, chain) = corner();
  let result = sketch.offset(&chain, 2.0, true).unwrap();
  assert_eq!(result.created_constraints.len(), 4);
  assert!(
    sketch.max_residual() < 1e-9,
    "the constraints hold at the placed geometry"
  );
  let report = sketch.solve(&SolveOptions::default()).unwrap();
  assert_eq!(report.status, crate::SolveStatus::Converged);
  let analysis = sketch.analyze(&AnalysisOptions::default()).unwrap();
  assert_ne!(analysis.status, SketchStatus::Conflicting);
  let kinds: Vec<&Constraint> = result
    .created_constraints
    .iter()
    .map(|&id| sketch.constraint(id).unwrap())
    .collect();
  assert!(
    kinds
      .iter()
      .any(|c| matches!(c, Constraint::Orientation(Orientation::Parallel { .. })))
  );
  // Dragging the original drags the offset with it.
  let EntityKind::Line { b, .. } = sketch.entity(chain[0]).unwrap().kind else {
    panic!()
  };
  sketch.drag(b, (10.0, 3.0), &SolveOptions::default()).unwrap();
  assert!(sketch.max_residual() < 1e-8);
}

#[test]
fn chains_that_do_not_connect_or_are_degenerate_are_refused() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  let b = line(&mut sketch, (20.0, 0.0), (30.0, 0.0));
  let before = sketch.entity_count();
  assert!(matches!(
    sketch.offset(&[a, b], 1.0, false),
    Err(SketchError::InvalidValue { .. })
  ));
  assert!(matches!(
    sketch.offset(&[a], 0.0, false),
    Err(SketchError::InvalidValue { .. })
  ));
  assert!(matches!(
    sketch.offset(&[], 1.0, false),
    Err(SketchError::InvalidValue { .. })
  ));
  assert_eq!(sketch.offset(&[a], f64::NAN, false), Err(SketchError::NonFinite));
  let p = points(&mut sketch, &[(0.0, 0.0)]);
  assert!(matches!(
    sketch.offset(&[p[0]], 1.0, false),
    Err(SketchError::WrongKind { .. })
  ));
  assert_eq!(sketch.entity_count(), before + 1);
}

#[test]
fn an_arc_that_would_collapse_is_refused() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (5.0, 0.0), (0.0, 5.0)]);
  let arc = sketch.add_arc(p[0], p[1], p[2]).unwrap();
  let before = sketch.entity_count();
  assert!(sketch.offset(&[arc], 5.0, false).is_err());
  assert_eq!(sketch.entity_count(), before);
}

#[test]
fn a_very_sharp_corner_is_refused() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (100.0, 0.0), (0.0, 1.0)]);
  let a = sketch.add_line(p[0], p[1]).unwrap();
  let b = sketch.add_line(p[1], p[2]).unwrap();
  assert!(sketch.offset(&[a, b], 5.0, false).is_err());
}

#[test]
fn the_entity_limit_stops_an_offset_without_changes() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  while sketch.entity_count() < MAX_ENTITIES - 1 {
    sketch.add_point(0.0, 0.0).unwrap();
  }
  let before = sketch.entity_count();
  assert_eq!(
    sketch.offset(&[a], 1.0, false),
    Err(SketchError::TooManyEntities(MAX_ENTITIES))
  );
  assert_eq!(sketch.entity_count(), before);
}

#[test]
fn offsets_work_at_a_scale_of_ten_thousand() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (30_000.0, 0.0), (30_000.0, 20_000.0)]);
  let a = sketch.add_line(p[0], p[1]).unwrap();
  let b = sketch.add_line(p[1], p[2]).unwrap();
  let result = sketch.offset(&[a, b], 150.0, true).unwrap();
  assert!(sketch.max_residual() < 1e-6);
  assert_eq!(result.created_constraints.len(), 4);
}

fn closed_chain(sketch: &mut Sketch, corners: &[(f64, f64)]) -> Vec<EntityId> {
  let p = points(sketch, corners);
  (0..p.len())
    .map(|i| sketch.add_line(p[i], p[(i + 1) % p.len()]).unwrap())
    .collect()
}

#[test]
fn an_inward_offset_that_collapses_or_inverts_lines_is_refused() {
  let mut sketch = Sketch::new();
  let chain = closed_chain(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (0.0, 4.0)]);
  let before = (sketch.entity_count(), sketch.params().len());
  for distance in [3.0, 2.0, 5.0] {
    assert!(
      matches!(
        sketch.offset(&chain, distance, false),
        Err(SketchError::InvalidValue { .. })
      ),
      "{distance}"
    );
  }
  assert_eq!((sketch.entity_count(), sketch.params().len()), before);
  assert!(sketch.offset(&chain, 1.0, false).is_ok());
}

#[test]
fn a_concave_chain_that_pinches_shut_is_refused() {
  let mut sketch = Sketch::new();
  // A U shape (counter-clockwise) with a slot 2 wide between x = 4 and x = 6.
  let corners = [
    (0.0, 0.0),
    (10.0, 0.0),
    (10.0, 10.0),
    (6.0, 10.0),
    (6.0, 2.0),
    (4.0, 2.0),
    (4.0, 10.0),
    (0.0, 10.0),
  ];
  let chain = closed_chain(&mut sketch, &corners);
  assert!(
    sketch.offset(&chain, -1.5, false).is_err(),
    "the slot walls would cross"
  );
  assert!(sketch.offset(&chain, -0.5, false).is_ok());
}
