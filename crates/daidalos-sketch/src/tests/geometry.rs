use super::support::{circle, line, points};
use crate::{Sketch, SketchError};

fn near(found: &[(f64, f64)], expected: &[(f64, f64)]) {
  assert_eq!(found.len(), expected.len(), "{found:?} vs {expected:?}");
  for want in expected {
    assert!(
      found.iter().any(|p| (p.0 - want.0).hypot(p.1 - want.1) < 1e-9),
      "{want:?} missing in {found:?}"
    );
  }
}

#[test]
fn two_crossing_lines_meet_once() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (10.0, 10.0));
  let b = line(&mut sketch, (0.0, 10.0), (10.0, 0.0));
  near(&sketch.intersections(a, b).unwrap(), &[(5.0, 5.0)]);
}

#[test]
fn lines_that_do_not_reach_or_run_parallel_do_not_meet() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  let short = line(&mut sketch, (20.0, -5.0), (20.0, -1.0));
  let parallel = line(&mut sketch, (0.0, 1.0), (10.0, 1.0));
  let collinear = line(&mut sketch, (3.0, 0.0), (8.0, 0.0));
  for other in [short, parallel, collinear] {
    assert!(sketch.intersections(a, other).unwrap().is_empty());
  }
}

#[test]
fn a_line_ending_on_another_touches_it() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  let b = line(&mut sketch, (4.0, 0.0), (4.0, 5.0));
  near(&sketch.intersections(a, b).unwrap(), &[(4.0, 0.0)]);
}

#[test]
fn a_line_and_a_circle_meet_in_two_one_or_no_points() {
  let mut sketch = Sketch::new();
  let c = circle(&mut sketch, (0.0, 0.0), 5.0);
  let secant = line(&mut sketch, (-10.0, 3.0), (10.0, 3.0));
  let tangent = line(&mut sketch, (-10.0, 5.0), (10.0, 5.0));
  let outside = line(&mut sketch, (-10.0, 6.0), (10.0, 6.0));
  let short = line(&mut sketch, (6.0, 3.0), (10.0, 3.0));
  near(&sketch.intersections(secant, c).unwrap(), &[(-4.0, 3.0), (4.0, 3.0)]);
  near(&sketch.intersections(c, tangent).unwrap(), &[(0.0, 5.0)]);
  assert!(sketch.intersections(outside, c).unwrap().is_empty());
  assert!(sketch.intersections(short, c).unwrap().is_empty());
}

#[test]
fn two_circles() {
  let mut sketch = Sketch::new();
  let a = circle(&mut sketch, (0.0, 0.0), 5.0);
  let overlapping = circle(&mut sketch, (6.0, 0.0), 5.0);
  let external = circle(&mut sketch, (8.0, 0.0), 3.0);
  let internal = circle(&mut sketch, (2.0, 0.0), 3.0);
  let apart = circle(&mut sketch, (20.0, 0.0), 3.0);
  let nested = circle(&mut sketch, (1.0, 0.0), 1.0);
  let concentric = circle(&mut sketch, (0.0, 0.0), 2.0);
  near(
    &sketch.intersections(a, overlapping).unwrap(),
    &[(3.0, 4.0), (3.0, -4.0)],
  );
  near(&sketch.intersections(a, external).unwrap(), &[(5.0, 0.0)]);
  near(&sketch.intersections(a, internal).unwrap(), &[(5.0, 0.0)]);
  for other in [apart, nested, concentric] {
    assert!(sketch.intersections(a, other).unwrap().is_empty());
  }
}

#[test]
fn an_internally_tangent_smaller_circle_on_the_other_side() {
  let mut sketch = Sketch::new();
  let big = circle(&mut sketch, (0.0, 0.0), 5.0);
  let small = circle(&mut sketch, (-2.0, 0.0), 3.0);
  near(&sketch.intersections(big, small).unwrap(), &[(-5.0, 0.0)]);
  near(&sketch.intersections(small, big).unwrap(), &[(-5.0, 0.0)]);
}

#[test]
fn arcs_only_meet_inside_their_angular_range() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (5.0, 0.0), (0.0, 5.0)]);
  let arc = sketch.add_arc(p[0], p[1], p[2]).unwrap();
  let inside = line(&mut sketch, (0.0, 3.0), (10.0, 3.0));
  let outside = line(&mut sketch, (-10.0, 3.0), (-1.0, 3.0));
  near(&sketch.intersections(arc, inside).unwrap(), &[(4.0, 3.0)]);
  assert!(sketch.intersections(arc, outside).unwrap().is_empty());
  let whole = circle(&mut sketch, (0.0, 0.0), 5.0);
  assert!(
    sketch.intersections(arc, whole).unwrap().is_empty(),
    "concentric and equal"
  );
  let other = circle(&mut sketch, (5.0, 5.0), 5.0);
  near(&sketch.intersections(arc, other).unwrap(), &[(5.0, 0.0), (0.0, 5.0)]);
}

#[test]
fn intersections_reject_other_kinds_and_the_same_entity() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0)]);
  let a = line(&mut sketch, (0.0, 0.0), (1.0, 1.0));
  assert!(matches!(
    sketch.intersections(p[0], a),
    Err(SketchError::WrongKind { .. })
  ));
  assert!(matches!(
    sketch.intersections(a, a),
    Err(SketchError::InvalidValue { .. })
  ));
}
