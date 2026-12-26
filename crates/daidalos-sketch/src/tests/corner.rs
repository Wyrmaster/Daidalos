use std::f64::consts::PI;

use super::support::{line, points};
use crate::{Dimension, EntityId, EntityKind, Orientation, Sketch, SketchError, SolveOptions, SolveStatus};

fn same(a: (f64, f64), b: (f64, f64)) -> bool {
  (a.0 - b.0).hypot(a.1 - b.1) < 1e-9
}

fn ends(sketch: &Sketch, line: EntityId) -> ((f64, f64), (f64, f64)) {
  let EntityKind::Line { a, b } = sketch.entity(line).unwrap().kind else {
    panic!("not a line");
  };
  (sketch.point(a).unwrap(), sketch.point(b).unwrap())
}

/// Two lines from the shared corner (0, 0): east 10 and north 10.
fn right_angle() -> (Sketch, EntityId, EntityId) {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)]);
  let a = sketch.add_line(p[0], p[1]).unwrap();
  let b = sketch.add_line(p[0], p[2]).unwrap();
  (sketch, a, b)
}

#[test]
fn a_fillet_rounds_a_right_angle_with_a_tangent_arc() {
  let (mut sketch, a, b) = right_angle();
  let result = sketch.fillet(a, b, 2.0, true).unwrap();
  let arc = *result.created_entities.last().unwrap();
  let curve = sketch.curve(arc).unwrap();
  assert!(same(ends(&sketch, a).0, (2.0, 0.0)) && same(ends(&sketch, a).1, (10.0, 0.0)));
  assert!(same(ends(&sketch, b).0, (0.0, 2.0)) && same(ends(&sketch, b).1, (0.0, 10.0)));
  assert_eq!(sketch.radius(arc).unwrap(), 2.0);
  assert!(same(curve.start_point(), (2.0, 0.0)) || same(curve.start_point(), (0.0, 2.0)));
  // A quarter circle around (2, 2) on the corner side: its middle is the point nearest the corner.
  let middle = curve.point_at(curve.extent() / 2.0);
  let expected = 2.0 - 2.0 / 2f64.sqrt();
  assert!(same(middle, (expected, expected)), "{middle:?}");
  assert!((curve.extent() - PI).abs() < 1e-9);
  assert_eq!(result.created_constraints.len(), 2);
  assert!(sketch.max_residual() < 1e-9);
  let report = sketch.solve(&SolveOptions::default()).unwrap();
  assert_eq!(report.status, SolveStatus::Converged);
}

#[test]
fn the_corner_point_goes_away_and_constraints_that_still_hold_stay() {
  let (mut sketch, a, b) = right_angle();
  let horizontal = sketch.add_constraint(Orientation::Horizontal { a, b: None }).unwrap();
  let vertical = sketch.add_constraint(Orientation::Vertical { a: b, b: None }).unwrap();
  let length = sketch
    .add_constraint(Dimension::Length { line: a, value: 10.0 })
    .unwrap();
  let result = sketch.fillet(a, b, 2.0, false).unwrap();
  assert!(sketch.constraint(horizontal).is_ok() && sketch.constraint(vertical).is_ok());
  assert!(sketch.constraint(length).is_err());
  assert!(result.removed_constraints.contains(&length));
  assert_eq!(result.removed_entities.len(), 1, "the shared corner");
  assert!(result.created_constraints.is_empty());
  assert!(sketch.max_residual() < 1e-9);
}

#[test]
fn a_corner_that_other_geometry_uses_stays() {
  let (mut sketch, a, b) = right_angle();
  let EntityKind::Line { a: corner, .. } = sketch.entity(a).unwrap().kind else {
    panic!()
  };
  let away = points(&mut sketch, &[(-5.0, -5.0)])[0];
  sketch.add_line(corner, away).unwrap();
  let result = sketch.fillet(a, b, 2.0, true).unwrap();
  assert!(result.removed_entities.is_empty());
  assert_eq!(sketch.point(corner).unwrap(), (0.0, 0.0));
}

#[test]
fn an_acute_corner_uses_the_tangent_distance() {
  let mut sketch = Sketch::new();
  let angle = 60f64.to_radians();
  let p = points(
    &mut sketch,
    &[(0.0, 0.0), (20.0, 0.0), (20.0 * angle.cos(), 20.0 * angle.sin())],
  );
  let a = sketch.add_line(p[0], p[1]).unwrap();
  let b = sketch.add_line(p[2], p[0]).unwrap();
  let result = sketch.fillet(a, b, 2.0, true).unwrap();
  let arc = *result.created_entities.last().unwrap();
  let reach = 2.0 / 30f64.to_radians().tan();
  assert!(same(ends(&sketch, a).0, (reach, 0.0)));
  assert!(same(ends(&sketch, b).1, (reach * angle.cos(), reach * angle.sin())));
  let centre = sketch.curve(arc).unwrap();
  assert!((sketch.radius(arc).unwrap() - 2.0).abs() < 1e-9);
  assert!(centre.extent() > 0.0);
  assert!(sketch.max_residual() < 1e-9);
}

#[test]
fn a_fillet_works_for_the_lines_in_either_direction() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(10.0, 0.0), (0.0, 0.0), (0.0, 10.0)]);
  let a = sketch.add_line(p[0], p[1]).unwrap();
  let b = sketch.add_line(p[1], p[2]).unwrap();
  sketch.fillet(a, b, 3.0, true).unwrap();
  assert!(same(ends(&sketch, a).1, (3.0, 0.0)));
  assert!(same(ends(&sketch, b).0, (0.0, 3.0)));
  assert!(sketch.max_residual() < 1e-9);
}

#[test]
fn bad_fillets_are_refused_and_change_nothing() {
  let (mut sketch, a, b) = right_angle();
  let far = line(&mut sketch, (50.0, 50.0), (60.0, 50.0));
  let parallel = line(&mut sketch, (0.0, 0.0), (-10.0, 0.0));
  let before = (sketch.entity_count(), sketch.constraints().count());
  assert!(matches!(
    sketch.fillet(a, far, 1.0, true),
    Err(SketchError::InvalidValue { .. })
  ));
  assert!(
    matches!(
      sketch.fillet(a, parallel, 1.0, true),
      Err(SketchError::InvalidValue { .. })
    ),
    "folded back"
  );
  assert!(
    matches!(sketch.fillet(a, b, 20.0, true), Err(SketchError::InvalidValue { .. })),
    "too large"
  );
  assert!(matches!(
    sketch.fillet(a, b, 0.0, true),
    Err(SketchError::InvalidValue { .. })
  ));
  assert!(matches!(
    sketch.fillet(a, a, 1.0, true),
    Err(SketchError::InvalidValue { .. })
  ));
  assert_eq!(sketch.fillet(a, b, f64::NAN, true), Err(SketchError::NonFinite));
  assert_eq!((sketch.entity_count(), sketch.constraints().count()), before);
  assert_eq!(ends(&sketch, a), ((0.0, 0.0), (10.0, 0.0)));
}

#[test]
fn a_chamfer_cuts_the_corner_with_a_line() {
  let (mut sketch, a, b) = right_angle();
  let result = sketch.chamfer(a, b, 3.0, 4.0).unwrap();
  let cut = *result.created_entities.last().unwrap();
  let (start, end) = ends(&sketch, cut);
  assert!(same(start, (3.0, 0.0)) && same(end, (0.0, 4.0)));
  assert!(same(ends(&sketch, a).0, (3.0, 0.0)) && same(ends(&sketch, b).0, (0.0, 4.0)));
  assert!((sketch.curve(cut).unwrap().extent() - 5.0).abs() < 1e-9);
  assert_eq!(result.removed_entities.len(), 1);
}

#[test]
fn bad_chamfers_are_refused() {
  let (mut sketch, a, b) = right_angle();
  assert!(sketch.chamfer(a, b, 10.0, 1.0).is_err());
  assert!(sketch.chamfer(a, b, 1.0, 0.0).is_err());
  assert!(sketch.chamfer(a, b, -1.0, 1.0).is_err());
  assert_eq!(sketch.chamfer(a, b, f64::INFINITY, 1.0), Err(SketchError::NonFinite));
  assert_eq!(ends(&sketch, a), ((0.0, 0.0), (10.0, 0.0)));
}
