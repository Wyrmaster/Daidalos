use super::support::line;
use crate::{EntityKind, PROJECTED_BASE, ProfileOptions, ProjectedCurve, Sketch, SolveOptions};

fn square() -> Vec<ProjectedCurve> {
  let corners = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0, 0.0)];
  corners
    .windows(2)
    .map(|pair| ProjectedCurve::Line { a: pair[0], b: pair[1] })
    .collect()
}

#[test]
fn projected_lines_form_a_closed_chain_and_a_profile() {
  let mut sketch = Sketch::new();
  let ids = sketch.add_projected(&square()).unwrap();
  assert_eq!(ids.len(), 4);
  let profiles = sketch.profiles(&ProfileOptions::default()).unwrap();
  assert_eq!(profiles.len(), 1);
  assert!((profiles[0].area - 100.0).abs() < 1e-9);
}

#[test]
fn consecutive_lines_share_their_joint_and_the_loop_closes_with_a_point_of_its_own() {
  let mut sketch = Sketch::new();
  let ids = sketch.add_projected(&square()).unwrap();
  let points = sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Point { .. }))
    .count();
  assert_eq!(
    points, 5,
    "four joints and the closing end, which is a new point at the first one"
  );
  assert!(ids.iter().all(|id| id.index() >= PROJECTED_BASE));
}

#[test]
fn projected_ids_do_not_depend_on_what_the_sketch_holds() {
  let mut own = Sketch::new();
  line(&mut own, (50.0, 0.0), (60.0, 0.0));
  let mut empty = Sketch::new();
  let with = own.add_projected(&square()).unwrap();
  let without = empty.add_projected(&square()).unwrap();
  assert_eq!(
    with, without,
    "the same ids with or without entities of the sketch's own"
  );
  assert!(with.iter().all(|id| id.index() >= PROJECTED_BASE));
  let mut more = Sketch::new();
  for step in 0..10 {
    line(&mut more, (step as f64, 0.0), (step as f64, 1.0));
  }
  let other = more.add_projected(&square()).unwrap();
  assert_eq!(other, without);
}

#[test]
fn circles_arcs_and_points_are_added_and_the_solver_leaves_them_alone() {
  let mut sketch = Sketch::new();
  let curves = [
    ProjectedCurve::Circle {
      center: (5.0, 5.0),
      radius: 2.0,
    },
    ProjectedCurve::Arc {
      center: (0.0, 0.0),
      radius: 3.0,
      start_angle: 0.0,
      sweep: std::f64::consts::FRAC_PI_2,
    },
    ProjectedCurve::Point((7.0, 8.0)),
  ];
  let before = sketch.add_projected(&curves).unwrap();
  assert_eq!(before.len(), 3);
  let params = sketch.params().to_vec();
  sketch.solve(&SolveOptions::default()).unwrap();
  assert_eq!(sketch.params(), params.as_slice());
  assert!(matches!(sketch.entity(before[1]).unwrap().kind, EntityKind::Arc { .. }));
  let EntityKind::Arc { end, .. } = sketch.entity(before[1]).unwrap().kind else {
    unreachable!()
  };
  let (x, y) = sketch.point(end).unwrap();
  assert!(x.abs() < 1e-12 && (y - 3.0).abs() < 1e-12);
}

#[test]
fn projected_ids_and_profile_ids_survive_a_table_of_many_slots() {
  let mut quiet = Sketch::new();
  let calm = quiet.add_projected(&square()).unwrap();
  let calm_profiles = quiet.profiles(&ProfileOptions::default()).unwrap();
  let mut busy = Sketch::new();
  for step in 0..6000 {
    let point = busy.add_point(f64::from(step), 100.0).unwrap();
    if step % 2 == 0 {
      busy.remove_entity(point).unwrap();
    }
  }
  assert!(busy.entity_count() < 3500 && busy.entity_count() > 2000);
  let ids = busy.add_projected(&square()).unwrap();
  assert_eq!(
    ids, calm,
    "more than 5000 slots in the table do not move the projected ids"
  );
  let profiles = busy.profiles(&ProfileOptions::default()).unwrap();
  assert_eq!(profiles.len(), calm_profiles.len());
  assert_eq!(profiles[0].id, calm_profiles[0].id);
}
