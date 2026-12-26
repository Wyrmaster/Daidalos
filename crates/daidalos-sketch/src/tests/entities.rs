use super::support::{circle, line, points};
use crate::{Constraint, Dimension, Orientation, Position, Sketch, SketchError, SplineKind};

#[test]
fn points_and_radii_live_in_one_parameter_vector() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(1.0, 2.0)])[0];
  let c = sketch.add_circle(p, 3.0).unwrap();
  assert_eq!(sketch.params(), &[1.0, 2.0, 3.0]);
  assert_eq!(sketch.point(p).unwrap(), (1.0, 2.0));
  assert_eq!(sketch.radius(c).unwrap(), 3.0);
}

#[test]
fn arcs_start_with_the_distance_of_the_start_point_as_radius_and_get_an_internal_constraint() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (3.0, 4.0), (-5.0, 0.0)]);
  let arc = sketch.add_arc(p[0], p[1], p[2]).unwrap();
  assert_eq!(sketch.radius(arc).unwrap(), 5.0);
  assert_eq!(sketch.constraint_count(), 0, "the internal constraint is not counted");
  let (id, constraint) = sketch.constraints().next().unwrap();
  assert!(constraint.is_internal());
  assert_eq!(
    sketch.remove_constraint(id),
    Err(SketchError::InternalConstraint(id.index()))
  );
}

#[test]
fn ellipses_and_splines_are_stored() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (4.0, 0.0), (1.0, 1.0), (2.0, 3.0)]);
  sketch.add_ellipse(p[0], p[1], 2.0).unwrap();
  sketch.add_spline(SplineKind::Fit, &p, 3).unwrap();
  sketch.add_spline(SplineKind::Control, &p, 3).unwrap();
  assert_eq!(sketch.entity_count(), 7);
  assert!(sketch.add_spline(SplineKind::Control, &p[..3], 3).is_err());
  assert!(sketch.add_spline(SplineKind::Fit, &p[..1], 1).is_err());
}

#[test]
fn construction_flag_can_be_toggled() {
  let mut sketch = Sketch::new();
  let l = line(&mut sketch, (0.0, 0.0), (1.0, 0.0));
  sketch.set_construction(l, true).unwrap();
  assert!(sketch.entity(l).unwrap().construction);
}

#[test]
fn wrong_kinds_and_unknown_ids_are_rejected() {
  let mut sketch = Sketch::new();
  let l = line(&mut sketch, (0.0, 0.0), (1.0, 0.0));
  let c = circle(&mut sketch, (0.0, 0.0), 1.0);
  assert!(matches!(
    sketch.add_constraint(Orientation::Parallel { a: l, b: c }),
    Err(SketchError::WrongKind { .. })
  ));
  assert!(matches!(
    sketch.add_constraint(Dimension::Radius { circle: l, value: 1.0 }),
    Err(SketchError::WrongKind { .. })
  ));
  assert!(matches!(sketch.add_line(l, l), Err(SketchError::WrongKind { .. })));
  assert_eq!(sketch.constraint_count(), 0);
}

#[test]
fn dimension_values_are_validated_and_can_be_changed() {
  let mut sketch = Sketch::new();
  let l = line(&mut sketch, (0.0, 0.0), (3.0, 4.0));
  assert!(
    sketch
      .add_constraint(Dimension::Length { line: l, value: 0.0 })
      .is_err()
  );
  assert!(
    sketch
      .add_constraint(Dimension::Length {
        line: l,
        value: f64::NAN
      })
      .is_err()
  );
  let id = sketch
    .add_constraint(Dimension::Length { line: l, value: 5.0 })
    .unwrap();
  sketch.set_dimension_value(id, 10.0).unwrap();
  assert_eq!(sketch.dimension_value(id).unwrap(), Some(10.0));
  assert_eq!(
    sketch.set_dimension_value(id, f64::INFINITY),
    Err(SketchError::NonFinite)
  );
  assert_eq!(sketch.dimension_value(id).unwrap(), Some(10.0));
  let fix = sketch
    .add_constraint(Position::Fix {
      point: sketch_point(&sketch, l),
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  assert_eq!(
    sketch.set_dimension_value(fix, 1.0),
    Err(SketchError::NotADimension(fix.index()))
  );
  assert!(matches!(sketch.constraint(id), Ok(Constraint::Dimension(_))));
}

fn sketch_point(sketch: &Sketch, line: crate::EntityId) -> crate::EntityId {
  match sketch.entity(line).unwrap().kind {
    crate::EntityKind::Line { a, .. } => a,
    _ => unreachable!(),
  }
}

#[test]
fn non_finite_input_is_rejected_everywhere() {
  let mut sketch = Sketch::new();
  assert_eq!(sketch.add_point(f64::NAN, 0.0), Err(SketchError::NonFinite));
  assert_eq!(sketch.add_point(0.0, f64::INFINITY), Err(SketchError::NonFinite));
  let p = points(&mut sketch, &[(0.0, 0.0)])[0];
  assert_eq!(sketch.add_circle(p, f64::NAN), Err(SketchError::NonFinite));
  assert!(sketch.add_circle(p, -1.0).is_err());
  assert_eq!(sketch.set_point(p, f64::NEG_INFINITY, 0.0), Err(SketchError::NonFinite));
  assert_eq!(
    sketch.add_constraint(Position::Fix {
      point: p,
      x: f64::NAN,
      y: 0.0
    }),
    Err(SketchError::NonFinite)
  );
  assert_eq!(sketch.params(), &[0.0, 0.0]);
}

#[test]
fn an_arc_needs_a_positive_radius() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(1.0, 1.0), (1.0, 1.0), (2.0, 1.0)]);
  assert!(matches!(
    sketch.add_arc(p[0], p[1], p[2]),
    Err(SketchError::InvalidValue { .. })
  ));
  assert_eq!(sketch.entity_count(), 3);
  assert_eq!(sketch.params().len(), 6);
}

#[test]
fn removing_a_point_removes_what_depends_on_it() {
  let mut sketch = Sketch::new();
  let l = line(&mut sketch, (0.0, 0.0), (3.0, 4.0));
  let other = line(&mut sketch, (5.0, 5.0), (6.0, 5.0));
  let length = sketch
    .add_constraint(Dimension::Length { line: l, value: 5.0 })
    .unwrap();
  let horizontal = sketch
    .add_constraint(Orientation::Horizontal { a: other, b: None })
    .unwrap();
  let start = sketch_point(&sketch, l);
  let removal = sketch.remove_entity(start).unwrap();
  assert_eq!(removal.entities, vec![start, l]);
  assert_eq!(removal.constraints, vec![length]);
  assert_eq!(sketch.entity_count(), 4);
  assert_eq!(sketch.constraint_count(), 1);
  assert!(sketch.constraint(horizontal).is_ok());
  assert!(sketch.entity(l).is_err());
  assert_eq!(sketch.remove_entity(l), Err(SketchError::UnknownEntity(l.index())));
  let fresh = sketch.add_point(0.0, 0.0).unwrap();
  assert!(fresh.index() > other.index(), "ids are not reused");
}

#[test]
fn removing_a_centre_removes_the_arc_and_its_internal_constraint() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)]);
  let arc = sketch.add_arc(p[0], p[1], p[2]).unwrap();
  let removal = sketch.remove_entity(p[0]).unwrap();
  assert_eq!(removal.entities, vec![p[0], arc]);
  assert_eq!(removal.constraints.len(), 1);
  assert_eq!(sketch.constraints().count(), 0);
}

#[test]
fn constraints_can_be_removed_and_the_limit_counts_live_ones() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0)])[0];
  let id = sketch
    .add_constraint(Position::Fix {
      point: p,
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  sketch.remove_constraint(id).unwrap();
  assert_eq!(sketch.constraint_count(), 0);
  assert_eq!(
    sketch.remove_constraint(id),
    Err(SketchError::UnknownConstraint(id.index()))
  );
  assert!(sketch.constraint(id).is_err());
}

#[test]
fn a_fix_can_be_moved() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0)])[0];
  let fix = sketch
    .add_constraint(Position::Fix {
      point: p,
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  sketch.set_fix_position(fix, 3.0, 4.0).unwrap();
  assert_eq!(sketch.set_fix_position(fix, f64::NAN, 0.0), Err(SketchError::NonFinite));
  sketch.solve(&crate::SolveOptions::default()).unwrap();
  let (x, y) = sketch.point(p).unwrap();
  assert!((x - 3.0).abs() < 1e-8 && (y - 4.0).abs() < 1e-8);
  let ring = circle(&mut sketch, (9.0, 9.0), 1.0);
  let length = sketch
    .add_constraint(Dimension::Radius {
      circle: ring,
      value: 1.0,
    })
    .unwrap();
  assert_eq!(
    sketch.set_fix_position(length, 0.0, 0.0),
    Err(SketchError::NotAFix(length.index()))
  );
}

#[test]
fn the_jacobian_rows_name_their_constraints() {
  let mut sketch = Sketch::new();
  let l = line(&mut sketch, (0.0, 0.0), (3.0, 4.0));
  let fix = sketch
    .add_constraint(Position::Fix {
      point: sketch_point(&sketch, l),
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  let length = sketch
    .add_constraint(Dimension::Length { line: l, value: 6.0 })
    .unwrap();
  let rows = sketch.jacobian();
  assert_eq!(
    rows.iter().map(|row| row.constraint).collect::<Vec<_>>(),
    vec![fix, fix, length]
  );
  assert_eq!(rows[0].entries, vec![(0, 1.0)]);
  assert!((rows[2].residual + 1.0).abs() < 1e-12);
  assert_eq!(rows[2].entries.len(), 4);
}

#[test]
fn a_sketch_can_be_cloned_and_the_copy_is_independent() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(1.0, 1.0)])[0];
  let copy = sketch.clone();
  sketch.set_point(p, 2.0, 2.0).unwrap();
  assert_eq!(copy.point(p).unwrap(), (1.0, 1.0));
  assert!(!format!("{copy:?}").is_empty());
}
