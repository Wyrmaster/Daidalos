use super::support::{circle, line, points};
use crate::{MAX_SNAP_CANDIDATES, Sketch, SketchError, SnapCandidate, SnapKind, SnapQuery};

fn query(cursor: (f64, f64), tolerance: f64) -> SnapQuery {
  SnapQuery {
    cursor,
    tolerance,
    from: None,
  }
}

fn kinds(found: &[SnapCandidate]) -> Vec<SnapKind> {
  found.iter().map(|candidate| candidate.kind).collect()
}

fn same(a: (f64, f64), b: (f64, f64)) -> bool {
  (a.0 - b.0).hypot(a.1 - b.1) < 1e-9
}

#[test]
fn an_endpoint_outranks_everything_else_nearby() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  let found = sketch.snap(&query((10.1, 0.05), 0.5)).unwrap();
  assert_eq!(found[0].kind, SnapKind::Endpoint);
  assert!(same(found[0].point, (10.0, 0.0)));
  assert!(
    found
      .iter()
      .any(|c| c.kind == SnapKind::OnCurve && c.entities == vec![a])
  );
  assert!((found[0].distance - 0.1f64.hypot(0.05)).abs() < 1e-12);
}

#[test]
fn the_midpoint_of_a_line_and_of_an_arc() {
  let mut sketch = Sketch::new();
  line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  let found = sketch.snap(&query((5.1, 0.1), 0.5)).unwrap();
  assert_eq!(found[0].kind, SnapKind::Midpoint);
  assert!(same(found[0].point, (5.0, 0.0)));
  let p = points(&mut sketch, &[(0.0, 20.0), (10.0, 20.0), (0.0, 30.0)]);
  sketch.add_arc(p[0], p[1], p[2]).unwrap();
  let half = 10.0 / 2f64.sqrt();
  let found = sketch.snap(&query((half, 20.0 + half), 0.5)).unwrap();
  assert!(
    found
      .iter()
      .any(|c| c.kind == SnapKind::Midpoint && same(c.point, (half, 20.0 + half)))
  );
}

#[test]
fn centres_are_centres_and_other_points_endpoints() {
  let mut sketch = Sketch::new();
  circle(&mut sketch, (5.0, 5.0), 3.0);
  let free = points(&mut sketch, &[(20.0, 20.0)]);
  let found = sketch.snap(&query((5.1, 5.0), 0.5)).unwrap();
  assert_eq!(found[0].kind, SnapKind::Center);
  let found = sketch.snap(&query((20.0, 20.1), 0.5)).unwrap();
  assert_eq!(
    (found[0].kind, found[0].entities.clone()),
    (SnapKind::Endpoint, vec![free[0]])
  );
}

#[test]
fn intersections_of_lines_circles_and_mixed() {
  let mut sketch = Sketch::new();
  let a = line(&mut sketch, (0.0, 0.0), (10.0, 10.0));
  let b = line(&mut sketch, (0.0, 10.0), (10.0, 0.0));
  let found = sketch.snap(&query((5.1, 4.9), 0.5)).unwrap();
  let hit = found.iter().find(|c| c.kind == SnapKind::Intersection).unwrap();
  assert!(same(hit.point, (5.0, 5.0)));
  assert_eq!(hit.entities, vec![a, b]);
  assert!(
    kinds(&found).iter().position(|k| *k == SnapKind::Intersection)
      < kinds(&found).iter().position(|k| *k == SnapKind::OnCurve)
  );
  let c = circle(&mut sketch, (30.0, 0.0), 5.0);
  let l = line(&mut sketch, (20.0, 0.0), (40.0, 0.0));
  let found = sketch.snap(&query((35.05, 0.0), 0.5)).unwrap();
  let hit = found
    .iter()
    .find(|candidate| candidate.kind == SnapKind::Intersection)
    .unwrap();
  assert!(same(hit.point, (35.0, 0.0)) && hit.entities == vec![c, l]);
}

#[test]
fn on_curve_snaps_to_the_nearest_point() {
  let mut sketch = Sketch::new();
  circle(&mut sketch, (0.0, 0.0), 5.0);
  let found = sketch.snap(&query((3.0, 4.2), 0.5)).unwrap();
  let on = found.iter().find(|c| c.kind == SnapKind::OnCurve).unwrap();
  assert!(same(on.point, (3.0, 4.0)) || (on.point.0 - 3.0).abs() < 0.1);
  assert!((on.point.0.hypot(on.point.1) - 5.0).abs() < 1e-9);
  assert!(
    sketch
      .snap(&query((0.0, 0.0), 0.5))
      .unwrap()
      .iter()
      .all(|c| c.kind != SnapKind::OnCurve)
  );
}

#[test]
fn horizontal_and_vertical_alignment_with_points() {
  let mut sketch = Sketch::new();
  points(&mut sketch, &[(0.0, 0.0), (30.0, 40.0)]);
  let found = sketch.snap(&query((12.0, 0.2), 0.5)).unwrap();
  assert_eq!(kinds(&found), vec![SnapKind::AlignHorizontal]);
  assert!(same(found[0].point, (12.0, 0.0)));
  let found = sketch.snap(&query((30.2, 10.0), 0.5)).unwrap();
  assert_eq!(kinds(&found), vec![SnapKind::AlignVertical]);
  assert!(same(found[0].point, (30.0, 10.0)));
  let both = sketch.snap(&query((30.2, 0.2), 0.5)).unwrap();
  assert!(kinds(&both).contains(&SnapKind::AlignHorizontal) && kinds(&both).contains(&SnapKind::AlignVertical));
}

#[test]
fn perpendicular_and_tangent_hints_need_a_start_point() {
  let mut sketch = Sketch::new();
  line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  let without = sketch.snap(&query((3.1, 0.05), 0.5)).unwrap();
  assert!(kinds(&without).iter().all(|k| *k != SnapKind::Perpendicular));
  let with = sketch
    .snap(&SnapQuery {
      cursor: (3.1, 0.05),
      tolerance: 0.5,
      from: Some((3.0, 5.0)),
    })
    .unwrap();
  let foot = with.iter().find(|c| c.kind == SnapKind::Perpendicular).unwrap();
  assert!(same(foot.point, (3.0, 0.0)));
  let mut other = Sketch::new();
  circle(&mut other, (0.0, 0.0), 5.0);
  let tangent = other
    .snap(&SnapQuery {
      cursor: (2.5, 4.3),
      tolerance: 0.5,
      from: Some((10.0, 0.0)),
    })
    .unwrap();
  let touch = tangent.iter().find(|c| c.kind == SnapKind::Tangent).unwrap();
  assert!(same(touch.point, (2.5, 5.0 * 3f64.sqrt() / 2.0)));
  let inside = other
    .snap(&SnapQuery {
      cursor: (2.5, 4.3),
      tolerance: 0.5,
      from: Some((1.0, 0.0)),
    })
    .unwrap();
  assert!(
    inside.iter().all(|c| c.kind != SnapKind::Tangent),
    "no tangent from a point inside"
  );
}

#[test]
fn candidates_are_ranked_by_kind_and_then_by_distance() {
  let mut sketch = Sketch::new();
  points(&mut sketch, &[(0.0, 0.0), (0.3, 0.0), (0.0, 0.1)]);
  let found = sketch.snap(&query((0.05, 0.02), 1.0)).unwrap();
  assert!(
    found
      .windows(2)
      .all(|pair| (pair[0].kind, pair[0].distance) <= (pair[1].kind, pair[1].distance))
  );
  assert_eq!(found[0].kind, SnapKind::Endpoint);
  assert!(same(found[0].point, (0.0, 0.0)));
}

#[test]
fn nothing_outside_the_tolerance_and_the_list_is_capped() {
  let mut sketch = Sketch::new();
  line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  assert!(sketch.snap(&query((5.0, 3.0), 0.5)).unwrap().is_empty());
  for _ in 0..200 {
    sketch.add_point(50.0, 50.0).unwrap();
  }
  assert!(sketch.snap(&query((50.0, 50.0), 0.5)).unwrap().len() <= MAX_SNAP_CANDIDATES);
}

#[test]
fn bad_queries_are_refused() {
  let sketch = Sketch::new();
  assert!(matches!(
    sketch.snap(&query((0.0, 0.0), 0.0)),
    Err(SketchError::InvalidValue { .. })
  ));
  assert_eq!(sketch.snap(&query((f64::NAN, 0.0), 1.0)), Err(SketchError::NonFinite));
  assert_eq!(
    sketch.snap(&SnapQuery {
      cursor: (0.0, 0.0),
      tolerance: 1.0,
      from: Some((f64::INFINITY, 0.0)),
    }),
    Err(SketchError::NonFinite)
  );
  assert_eq!(sketch.snap(&query((0.0, 0.0), f64::NAN)), Err(SketchError::NonFinite));
}

#[test]
fn snapping_in_a_large_sketch_stays_cheap() {
  let mut sketch = Sketch::new();
  for i in 0..400 {
    let x = f64::from(i) * 3.0;
    line(&mut sketch, (x, 0.0), (x, 1000.0));
    circle(&mut sketch, (x, 500.0), 1.0);
  }
  // Every vertical line passes near the cursor: far more curves than the intersection cap.
  let found = sketch.snap(&query((600.0, 500.0), 700.0)).unwrap();
  assert!(found.len() <= MAX_SNAP_CANDIDATES);
  assert!(
    found
      .windows(2)
      .all(|pair| (pair[0].kind, pair[0].distance) <= (pair[1].kind, pair[1].distance))
  );
}
