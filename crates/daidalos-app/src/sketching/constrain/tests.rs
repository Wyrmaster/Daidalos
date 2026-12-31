//! Tests of the constraint tools: which picks fit which tool, what they make, and the refusal of redundant and
//! conflicting constraints.

use daidalos_sketch::{Constraint, EntityId, Orientation, Position, Sketch};

use super::apply::apply;
use super::describe::constraint_name;
use super::kind::ConstraintTool;
use super::plan::{Plan, plan};

/// Two lines, two circles, an arc, a free point and an ellipse.
struct Scene {
  sketch: Sketch,
  lines: [EntityId; 2],
  circles: [EntityId; 2],
  arc: EntityId,
  points: [EntityId; 3],
}

fn scene() -> Scene {
  let mut sketch = Sketch::new();
  let (a, b) = (
    sketch.add_point(0.0, 0.0).unwrap(),
    sketch.add_point(10.0, 0.0).unwrap(),
  );
  let (c, d) = (
    sketch.add_point(0.0, 5.0).unwrap(),
    sketch.add_point(10.0, 6.0).unwrap(),
  );
  let l1 = sketch.add_line(a, b).unwrap();
  let l2 = sketch.add_line(c, d).unwrap();
  let (m1, m2) = (
    sketch.add_point(20.0, 0.0).unwrap(),
    sketch.add_point(30.0, 0.0).unwrap(),
  );
  let c1 = sketch.add_circle(m1, 3.0).unwrap();
  let c2 = sketch.add_circle(m2, 2.0).unwrap();
  let (center, start, end) = (
    sketch.add_point(40.0, 0.0).unwrap(),
    sketch.add_point(43.0, 0.0).unwrap(),
    sketch.add_point(40.0, 3.0).unwrap(),
  );
  let arc = sketch.add_arc(center, start, end).unwrap();
  let free = sketch.add_point(5.0, 2.0).unwrap();
  Scene {
    sketch,
    lines: [l1, l2],
    circles: [c1, c2],
    arc,
    points: [a, b, free],
  }
}

fn ready(sketch: &Sketch, tool: ConstraintTool, picks: &[EntityId]) -> Vec<Constraint> {
  match plan(sketch, tool, picks) {
    Ok(Plan::Ready(constraints)) => constraints,
    other => panic!("{tool:?} {other:?}"),
  }
}

fn more(sketch: &Sketch, tool: ConstraintTool, picks: &[EntityId]) -> String {
  match plan(sketch, tool, picks) {
    Ok(Plan::More(text)) => text,
    other => panic!("{tool:?} {other:?}"),
  }
}

#[test]
fn every_tool_has_a_unique_id_a_unique_key_and_is_found_again() {
  let ids: Vec<&str> = ConstraintTool::ALL.iter().map(|t| t.id()).collect();
  let keys: Vec<char> = ConstraintTool::ALL.iter().map(|t| t.key()).collect();
  for (index, tool) in ConstraintTool::ALL.iter().enumerate() {
    assert_eq!(ConstraintTool::from_id(tool.id()), Some(*tool));
    let found = crate::keymap::live::constraint_tool_of(tool.key());
    assert_eq!(found.as_deref(), Some(tool.id()));
    assert!(!ids[..index].contains(&tool.id()) && !keys[..index].contains(&tool.key()));
    assert!(tool.tip().contains(tool.label()) && tool.tip().contains("Shift+"));
  }
  assert_eq!(ConstraintTool::ALL.len(), 11, "AC-3.3 lists eleven constraints");
  assert!(
    ConstraintTool::ALL
      .iter()
      .enumerate()
      .all(|(index, tool)| *tool as usize == index),
    "the table of texts is indexed by the variant"
  );
}

#[test]
fn coincident_takes_two_points_or_a_point_and_a_curve_in_either_order() {
  let s = scene();
  let [a, b, free] = s.points;
  let tool = ConstraintTool::Coincident;
  assert_eq!(
    ready(&s.sketch, tool, &[a, free]),
    vec![Constraint::Position(Position::Coincident { a, b: free })]
  );
  assert_eq!(
    ready(&s.sketch, tool, &[s.lines[0], free]),
    vec![Constraint::Position(Position::Coincident { a: free, b: s.lines[0] })]
  );
  assert_eq!(
    ready(&s.sketch, tool, &[free, s.circles[0]]),
    vec![Constraint::Position(Position::Coincident {
      a: free,
      b: s.circles[0]
    })]
  );
  assert!(more(&s.sketch, tool, &[b]).contains("second"));
  assert_eq!(
    plan(&s.sketch, tool, &[s.lines[0], s.lines[1]]),
    Err("Coincident needs two points, or a point and a curve.".into())
  );
  assert!(plan(&s.sketch, tool, &[a, b, free]).is_err());
}

#[test]
fn horizontal_and_vertical_take_lines_or_two_points() {
  let s = scene();
  let [a, b, _] = s.points;
  assert_eq!(
    ready(&s.sketch, ConstraintTool::Horizontal, &s.lines),
    vec![
      Constraint::Orientation(Orientation::Horizontal { a: s.lines[0], b: None }),
      Constraint::Orientation(Orientation::Horizontal { a: s.lines[1], b: None }),
    ],
    "every selected line gets one"
  );
  assert_eq!(
    ready(&s.sketch, ConstraintTool::Vertical, &[a, b]),
    vec![Constraint::Orientation(Orientation::Vertical { a, b: Some(b) })]
  );
  assert!(more(&s.sketch, ConstraintTool::Vertical, &[a]).contains("second point"));
  assert!(plan(&s.sketch, ConstraintTool::Horizontal, &[s.circles[0]]).is_err());
  assert!(plan(&s.sketch, ConstraintTool::Horizontal, &[a, s.lines[0]]).is_err());
}

#[test]
fn parallel_and_perpendicular_need_two_lines_and_say_so() {
  let s = scene();
  assert_eq!(
    ready(&s.sketch, ConstraintTool::Parallel, &s.lines),
    vec![Constraint::Orientation(Orientation::Parallel {
      a: s.lines[0],
      b: s.lines[1]
    })]
  );
  assert_eq!(
    ready(&s.sketch, ConstraintTool::Perpendicular, &s.lines),
    vec![Constraint::Orientation(Orientation::Perpendicular {
      a: s.lines[0],
      b: s.lines[1]
    })]
  );
  assert_eq!(
    plan(&s.sketch, ConstraintTool::Parallel, &[s.lines[0], s.circles[0]]),
    Err("Parallel needs two lines.".into())
  );
  assert!(more(&s.sketch, ConstraintTool::Parallel, &[s.lines[1]]).contains("second line"));
}

#[test]
fn tangent_takes_a_line_and_a_round_or_two_rounds() {
  let s = scene();
  let tool = ConstraintTool::Tangent;
  for picks in [
    [s.lines[0], s.circles[0]],
    [s.circles[0], s.lines[0]],
    [s.circles[0], s.circles[1]],
    [s.circles[0], s.arc],
  ] {
    assert_eq!(ready(&s.sketch, tool, &picks).len(), 1, "{picks:?}");
  }
  assert!(plan(&s.sketch, tool, &s.lines).is_err(), "two lines are no tangent");
  assert!(more(&s.sketch, tool, &[s.lines[0]]).contains("circle"));
}

#[test]
fn equal_takes_lines_or_rounds_of_one_kind() {
  let s = scene();
  let tool = ConstraintTool::Equal;
  assert_eq!(ready(&s.sketch, tool, &s.lines).len(), 1);
  assert_eq!(ready(&s.sketch, tool, &[s.circles[0], s.arc, s.circles[1]]).len(), 2);
  assert!(plan(&s.sketch, tool, &[s.lines[0], s.circles[0]]).is_err());
  assert!(more(&s.sketch, tool, &[s.circles[1]]).contains("same kind"));
}

#[test]
fn concentric_takes_two_entities_with_a_centre() {
  let s = scene();
  let tool = ConstraintTool::Concentric;
  assert_eq!(ready(&s.sketch, tool, &[s.circles[0], s.circles[1]]).len(), 1);
  assert_eq!(ready(&s.sketch, tool, &[s.arc, s.points[2]]).len(), 1);
  assert!(plan(&s.sketch, tool, &[s.lines[0], s.circles[1]]).is_err());
  assert!(plan(&s.sketch, tool, &[s.circles[0], s.circles[1], s.arc]).is_err());
}

#[test]
fn midpoint_takes_a_point_and_a_line_and_symmetric_two_points_and_an_axis() {
  let s = scene();
  let [a, b, free] = s.points;
  assert_eq!(
    ready(&s.sketch, ConstraintTool::Midpoint, &[s.lines[1], free]),
    vec![Constraint::Position(Position::Midpoint {
      point: free,
      line: s.lines[1]
    })]
  );
  assert!(plan(&s.sketch, ConstraintTool::Midpoint, &[free, s.circles[0]]).is_err());
  assert_eq!(
    ready(&s.sketch, ConstraintTool::Symmetric, &[a, s.lines[1], b]),
    vec![Constraint::Position(Position::Symmetric { a, b, axis: s.lines[1] })]
  );
  assert!(more(&s.sketch, ConstraintTool::Symmetric, &[a, b]).contains("axis"));
  assert!(plan(&s.sketch, ConstraintTool::Symmetric, &[a, b, free]).is_err());
}

#[test]
fn fix_pins_the_points_of_whatever_is_picked_where_they_are() {
  let s = scene();
  let one = ready(&s.sketch, ConstraintTool::Fix, &[s.points[2]]);
  assert_eq!(
    one,
    vec![Constraint::Position(Position::Fix {
      point: s.points[2],
      x: 5.0,
      y: 2.0
    })]
  );
  assert_eq!(
    ready(&s.sketch, ConstraintTool::Fix, &[s.lines[0], s.points[0]]).len(),
    2,
    "the ends of a line, and the end that was picked as well only once"
  );
  assert_eq!(
    ready(&s.sketch, ConstraintTool::Fix, &[s.circles[0]]).len(),
    1,
    "its centre"
  );
}

#[test]
fn fix_skips_points_that_are_fixed_already_and_only_complains_when_nothing_is_left() {
  let mut s = scene();
  let first = ready(&s.sketch, ConstraintTool::Fix, &[s.points[0]]);
  apply(&mut s.sketch, &first).unwrap();
  let both = ready(&s.sketch, ConstraintTool::Fix, &[s.lines[0]]);
  assert_eq!(
    both,
    vec![Constraint::Position(Position::Fix {
      point: s.points[1],
      x: 10.0,
      y: 0.0
    })],
    "only the end that is still free"
  );
  apply(&mut s.sketch, &both).unwrap();
  assert_eq!(
    plan(&s.sketch, ConstraintTool::Fix, &[s.lines[0]]),
    Err("Everything that was picked is fixed already.".into())
  );
}

#[test]
fn an_empty_pick_says_what_the_tool_needs() {
  let s = scene();
  for tool in ConstraintTool::ALL {
    let text = more(&s.sketch, tool, &[]);
    assert!(text.starts_with("Pick ") && text.contains(tool.needs()), "{text}");
  }
}

#[test]
fn applying_a_constraint_solves_and_returns_its_id() {
  let mut s = scene();
  let constraints = ready(&s.sketch, ConstraintTool::Parallel, &s.lines);
  let added = apply(&mut s.sketch, &constraints).unwrap();
  assert_eq!(added.len(), 1);
  assert!(s.sketch.max_residual() < 1e-9);
  assert_eq!(constraint_name(&s.sketch, added[0]), "Parallel (Line 5, Line 6)");
}

#[test]
fn a_redundant_constraint_is_refused_with_its_name_and_changes_nothing() {
  let mut s = scene();
  let horizontal = ready(&s.sketch, ConstraintTool::Horizontal, &[s.lines[0]]);
  apply(&mut s.sketch, &horizontal).unwrap();
  let before = s.sketch.to_data();
  let message = apply(&mut s.sketch, &horizontal).unwrap_err().message;
  assert!(
    message.starts_with("Redundant:") && message.contains("Horizontal (Line 5)"),
    "{message}"
  );
  assert_eq!(s.sketch.to_data(), before, "the sketch is as it was");
}

#[test]
fn a_conflicting_constraint_is_refused_and_names_both_constraints() {
  let mut s = scene();
  let parallel = ready(&s.sketch, ConstraintTool::Parallel, &s.lines);
  apply(&mut s.sketch, &parallel).unwrap();
  let before = s.sketch.to_data();
  let perpendicular = ready(&s.sketch, ConstraintTool::Perpendicular, &s.lines);
  let message = apply(&mut s.sketch, &perpendicular).unwrap_err().message;
  assert!(
    message.starts_with("Conflict:") && message.contains("Perpendicular") && message.contains("to a point"),
    "a pair that only a collapsed line satisfies: {message}"
  );
  assert_eq!(s.sketch.to_data(), before);
  assert_eq!(s.sketch.constraint_count(), 1);
}

#[test]
fn two_different_lengths_for_one_line_conflict_and_both_are_named() {
  let mut s = scene();
  let length = |value| {
    Constraint::Dimension(daidalos_sketch::Dimension::Length {
      line: s.lines[0],
      value,
    })
  };
  apply(&mut s.sketch, &[length(10.0)]).unwrap();
  let before = s.sketch.to_data();
  let message = apply(&mut s.sketch, &[length(25.0)]).unwrap_err().message;
  assert!(
    message.starts_with("Conflict:") && message.contains("Length 10 mm") && message.contains("Length 25 mm"),
    "{message}"
  );
  assert_eq!(s.sketch.to_data(), before);
}

#[test]
fn several_constraints_are_applied_together_or_not_at_all() {
  let mut s = scene();
  let mut both = ready(&s.sketch, ConstraintTool::Horizontal, &[s.lines[0]]);
  both.extend(ready(&s.sketch, ConstraintTool::Vertical, &[s.lines[0]]));
  let message = apply(&mut s.sketch, &both).unwrap_err().message;
  assert!(
    message.starts_with("Conflict:") && message.contains("to a point"),
    "{message}"
  );
  assert_eq!(s.sketch.constraint_count(), 0, "the horizontal one was not kept either");
}
