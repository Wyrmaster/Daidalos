use super::solver::rectangle;
use super::support::{line, points, solve_ok};
use crate::{
  AnalysisOptions, ConstraintId, Dimension, EntityState, IssueKind, Orientation, Position, Sketch, SketchError,
  SketchStatus, SolveOptions, SolveStatus,
};

fn analyze(sketch: &Sketch) -> crate::SketchAnalysis {
  sketch.analyze(&AnalysisOptions::default()).unwrap()
}

fn length(sketch: &mut Sketch, line: crate::EntityId, value: f64) -> ConstraintId {
  sketch.add_constraint(Dimension::Length { line, value }).unwrap()
}

fn fix(sketch: &mut Sketch, point: crate::EntityId, x: f64, y: f64) -> ConstraintId {
  sketch.add_constraint(Position::Fix { point, x, y }).unwrap()
}

/// A rectangle pinned at `origin` with the given width and height.
fn dimensioned(size: (f64, f64)) -> (Sketch, Vec<crate::EntityId>, Vec<crate::EntityId>, Vec<ConstraintId>) {
  let mut sketch = Sketch::new();
  let (p, lines) = rectangle(&mut sketch, (0.0, 0.0), size);
  let mut ids = vec![fix(&mut sketch, p[0], 0.0, 0.0)];
  ids.push(length(&mut sketch, lines[0], size.0));
  ids.push(length(&mut sketch, lines[1], size.1));
  (sketch, p, lines, ids)
}

#[test]
fn an_empty_sketch_has_no_freedom() {
  let analysis = analyze(&Sketch::new());
  assert_eq!(analysis.dof, 0);
  assert_eq!(analysis.status, SketchStatus::FullyConstrained);
  assert!(analysis.entities.is_empty() && analysis.issues.is_empty());
}

#[test]
fn a_free_point_has_two_degrees_of_freedom() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(1.0, 2.0)])[0];
  let analysis = analyze(&sketch);
  assert_eq!(analysis.dof, 2);
  let entity = analysis.entity(p).unwrap();
  assert_eq!((entity.dof, entity.state), (2, EntityState::UnderConstrained));
  fix(&mut sketch, p, 1.0, 2.0);
  let analysis = analyze(&sketch);
  assert_eq!(analysis.entity(p).unwrap().state, EntityState::FullyConstrained);
  assert_eq!(analysis.status, SketchStatus::FullyConstrained);
}

#[test]
fn a_rectangle_without_dimensions_has_four_degrees_of_freedom() {
  let mut sketch = Sketch::new();
  rectangle(&mut sketch, (0.0, 0.0), (9.0, 6.0));
  let analysis = analyze(&sketch);
  // 8 coordinates, 4 independent horizontal/vertical constraints: position (2), width and height.
  assert_eq!(analysis.dof, 4);
  assert_eq!(analysis.status, SketchStatus::UnderConstrained);
  // Every horizontal or vertical constraint ties two coordinates: four clusters of two unknowns and rank one.
  assert_eq!(analysis.clusters.len(), 4);
  assert!(
    analysis
      .clusters
      .iter()
      .all(|c| (c.variables, c.rank, c.dof) == (2, 1, 1))
  );
  assert!(
    analysis
      .entities
      .iter()
      .all(|entity| entity.state == EntityState::UnderConstrained)
  );
}

#[test]
fn a_pinned_rectangle_is_fully_constrained() {
  let (mut sketch, _, lines, _) = dimensioned((30.0, 20.0));
  solve_ok(&mut sketch);
  let analysis = analyze(&sketch);
  assert_eq!(analysis.dof, 0);
  assert_eq!(analysis.status, SketchStatus::FullyConstrained);
  assert!(analysis.issues.is_empty());
  assert!(
    analysis
      .entities
      .iter()
      .all(|entity| entity.state == EntityState::FullyConstrained && entity.dof == 0)
  );
  assert_eq!(analysis.entity(lines[0]).unwrap().state, EntityState::FullyConstrained);
}

#[test]
fn a_missing_dimension_leaves_exactly_the_free_entities_under_constrained() {
  let mut sketch = Sketch::new();
  let (p, lines) = rectangle(&mut sketch, (0.0, 0.0), (30.0, 20.0));
  fix(&mut sketch, p[0], 0.0, 0.0);
  length(&mut sketch, lines[0], 30.0);
  solve_ok(&mut sketch);
  let analysis = analyze(&sketch);
  assert_eq!(analysis.dof, 1);
  let state = |id| analysis.entity(id).unwrap().state;
  assert_eq!(state(p[0]), EntityState::FullyConstrained);
  assert_eq!(state(p[1]), EntityState::FullyConstrained);
  assert_eq!(state(lines[0]), EntityState::FullyConstrained);
  assert_eq!(state(p[2]), EntityState::UnderConstrained);
  assert_eq!(state(p[3]), EntityState::UnderConstrained);
  assert_eq!(state(lines[1]), EntityState::UnderConstrained);
  // Both end points of the top line share one free height: half a degree each.
  assert_eq!(analysis.entity(lines[2]).unwrap().dof, 1);
}

#[test]
fn a_repeated_dimension_is_redundant_not_conflicting() {
  let (mut sketch, _, lines, _) = dimensioned((30.0, 20.0));
  let extra = length(&mut sketch, lines[2], 30.0);
  solve_ok(&mut sketch);
  let analysis = analyze(&sketch);
  assert_eq!(analysis.status, SketchStatus::OverConstrained);
  assert_eq!(analysis.conflicting().count(), 0);
  let issue = analysis.redundant().next().unwrap();
  assert!(issue.constraints.contains(&extra));
  assert!(issue.constraints.len() >= 2);
  assert!(issue.constraints.iter().all(|id| !sketch.is_internal(*id).unwrap()));
  assert_eq!(analysis.dof, 0);
  assert!(
    analysis
      .entities
      .iter()
      .all(|entity| entity.state == EntityState::FullyConstrained)
  );
}

#[test]
fn a_contradicting_dimension_is_a_conflict_with_the_constraints_that_cause_it() {
  let (mut sketch, _, lines, ids) = dimensioned((30.0, 20.0));
  let extra = length(&mut sketch, lines[2], 31.0);
  let report = sketch.solve(&SolveOptions::default()).unwrap();
  assert_eq!(report.status, SolveStatus::Stalled);
  let analysis = analyze(&sketch);
  assert_eq!(analysis.status, SketchStatus::Conflicting);
  let issue = analysis.conflicting().next().unwrap();
  assert!(issue.constraints.contains(&extra));
  assert!(issue.constraints.contains(&ids[1]), "{issue:?}");
  assert!(
    !issue.constraints.contains(&ids[2]),
    "the height is not involved: {issue:?}"
  );
  assert_eq!(analysis.entity(lines[2]).unwrap().state, EntityState::Conflicting);
  assert_eq!(analysis.entity(lines[1]).unwrap().state, EntityState::Conflicting);
  assert!(issue.constraints.len() <= 5, "{issue:?}");
}

/// An equilateral triangle: three lengths, the first point fixed and the first line horizontal (6 unknowns, 6 rows).
fn triangle() -> (Sketch, Vec<crate::EntityId>) {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (5.0, 8.0)]);
  let lines: Vec<_> = (0..3).map(|i| sketch.add_line(p[i], p[(i + 1) % 3]).unwrap()).collect();
  fix(&mut sketch, p[0], 0.0, 0.0);
  sketch
    .add_constraint(Orientation::Horizontal { a: lines[0], b: None })
    .unwrap();
  for &side in &lines {
    length(&mut sketch, side, 10.0);
  }
  (sketch, lines)
}

#[test]
fn a_triangle_from_three_lengths_is_fully_constrained() {
  let (mut sketch, _) = triangle();
  solve_ok(&mut sketch);
  let analysis = analyze(&sketch);
  assert_eq!((analysis.dof, analysis.status), (0, SketchStatus::FullyConstrained));
}

#[test]
fn an_over_constrained_triangle_reports_a_redundant_angle() {
  let (mut sketch, lines) = triangle();
  let angle = sketch
    .add_constraint(Dimension::Angle {
      a: lines[0],
      b: lines[1],
      value: 120f64.to_radians(),
    })
    .unwrap();
  solve_ok(&mut sketch);
  let analysis = analyze(&sketch);
  assert_eq!(analysis.status, SketchStatus::OverConstrained);
  assert!(analysis.redundant().next().unwrap().constraints.contains(&angle));
}

#[test]
fn an_over_constrained_triangle_with_a_wrong_angle_conflicts() {
  let (mut sketch, lines) = triangle();
  let angle = sketch
    .add_constraint(Dimension::Angle {
      a: lines[0],
      b: lines[1],
      value: 90f64.to_radians(),
    })
    .unwrap();
  sketch.solve(&SolveOptions::default()).unwrap();
  let analysis = analyze(&sketch);
  assert_eq!(analysis.status, SketchStatus::Conflicting);
  assert!(analysis.conflicting().next().unwrap().constraints.contains(&angle));
}

#[test]
fn an_impossible_triangle_without_dependent_rows_is_still_a_conflict() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (3.0, 0.0), (1.0, 2.0)]);
  let lines: Vec<_> = (0..3).map(|i| sketch.add_line(p[i], p[(i + 1) % 3]).unwrap()).collect();
  let ids: Vec<_> = [3.0, 4.0, 10.0]
    .iter()
    .zip(&lines)
    .map(|(&value, &side)| length(&mut sketch, side, value))
    .collect();
  sketch.solve(&SolveOptions::default()).unwrap();
  let analysis = analyze(&sketch);
  assert_eq!(analysis.status, SketchStatus::Conflicting);
  assert!(
    ids
      .iter()
      .all(|id| analysis.conflicting().any(|issue| issue.constraints.contains(id)))
  );
}

#[test]
fn degrees_of_freedom_match_hand_counts() {
  let mut sketch = Sketch::new();
  // A circle: centre (2) + radius (1).
  let centre = points(&mut sketch, &[(0.0, 0.0)])[0];
  let circle = sketch.add_circle(centre, 5.0).unwrap();
  assert_eq!(analyze(&sketch).dof, 3);
  sketch.add_constraint(Dimension::Radius { circle, value: 5.0 }).unwrap();
  assert_eq!(analyze(&sketch).dof, 2);
  // An arc: centre (2), start (2), end (2), radius (1) minus the two internal constraints.
  let q = points(&mut sketch, &[(10.0, 0.0), (15.0, 0.0), (10.0, 5.0)]);
  sketch.add_arc(q[0], q[1], q[2]).unwrap();
  assert_eq!(analyze(&sketch).dof, 2 + 5);
  // A single line with a length and a fixed start: the end can still turn.
  let l = line(&mut sketch, (0.0, 20.0), (4.0, 20.0));
  length(&mut sketch, l, 4.0);
  assert_eq!(analyze(&sketch).dof, 2 + 5 + 3);
}

#[test]
fn removed_entities_do_not_count() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (1.0, 1.0)]);
  sketch.remove_entity(p[0]).unwrap();
  assert_eq!(analyze(&sketch).dof, 2);
}

#[test]
fn analysis_works_at_a_scale_of_ten_thousand() {
  let (mut sketch, _, lines, _) = dimensioned((30_000.0, 20_000.0));
  solve_ok(&mut sketch);
  let analysis = analyze(&sketch);
  assert_eq!((analysis.dof, analysis.status), (0, SketchStatus::FullyConstrained));
  let extra = length(&mut sketch, lines[2], 30_000.0);
  solve_ok(&mut sketch);
  let analysis = analyze(&sketch);
  assert_eq!(analysis.status, SketchStatus::OverConstrained);
  assert!(analysis.redundant().next().unwrap().constraints.contains(&extra));
  let conflict = length(&mut sketch, lines[3], 20_001.0);
  sketch.solve(&SolveOptions::default()).unwrap();
  let analysis = analyze(&sketch);
  assert_eq!(analysis.status, SketchStatus::Conflicting);
  assert!(analysis.conflicting().next().unwrap().constraints.contains(&conflict));
}

#[test]
fn arc_end_constraints_never_show_up() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (5.0, 0.0), (0.0, 5.0)]);
  sketch.add_arc(p[0], p[1], p[2]).unwrap();
  for &id in &p[..2] {
    fix_at(&mut sketch, id);
  }
  let analysis = analyze(&sketch);
  // The end can still move along the circle.
  assert_eq!(analysis.dof, 1);
  assert!(analysis.issues.is_empty());
  assert!(
    analysis
      .clusters
      .iter()
      .all(|cluster| cluster.constraints.iter().all(|id| !sketch.is_internal(*id).unwrap()))
  );
}

fn fix_at(sketch: &mut Sketch, point: crate::EntityId) {
  let (x, y) = sketch.point(point).unwrap();
  fix(sketch, point, x, y);
}

#[test]
fn separate_clusters_are_analysed_separately() {
  let mut sketch = Sketch::new();
  let (_, _) = rectangle(&mut sketch, (0.0, 0.0), (5.0, 5.0));
  let (p, lines) = rectangle(&mut sketch, (20.0, 0.0), (5.0, 5.0));
  fix(&mut sketch, p[0], 20.0, 0.0);
  length(&mut sketch, lines[0], 5.0);
  length(&mut sketch, lines[1], 5.0);
  let analysis = analyze(&sketch);
  assert_eq!(analysis.dof, 4);
  assert_eq!(analysis.clusters.iter().map(|c| c.dof).sum::<usize>(), 4);
  let listed: usize = analysis.clusters.iter().map(|c| c.constraints.len()).sum();
  assert_eq!(listed, sketch.constraint_count());
  assert_eq!(analysis.entity(lines[3]).unwrap().state, EntityState::FullyConstrained);
}

#[test]
fn invalid_options_are_rejected() {
  let sketch = Sketch::new();
  for options in [
    AnalysisOptions {
      rank_tolerance: 0.0,
      residual_tolerance: 1e-6,
    },
    AnalysisOptions {
      rank_tolerance: 1e-6,
      residual_tolerance: -1.0,
    },
    AnalysisOptions {
      rank_tolerance: f64::NAN,
      residual_tolerance: 1e-6,
    },
  ] {
    assert!(sketch.analyze(&options).is_err());
  }
  assert_eq!(
    sketch.analyze(&AnalysisOptions {
      rank_tolerance: 2.0,
      residual_tolerance: 1.0
    }),
    Err(SketchError::InvalidValue {
      what: "analysis options",
      requirement: "a rank tolerance between 0 and 1 and a positive residual tolerance"
    })
  );
  assert_eq!(IssueKind::Redundant, IssueKind::Redundant);
}
