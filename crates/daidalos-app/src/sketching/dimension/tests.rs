//! Tests of the dimension tool: which dimension the picks make, the layout of lines and labels, and the flow from the
//! first click to the typed expression.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use daidalos_model::document::Document;
use daidalos_model::expr::Unit;
use daidalos_model::parameters::Parameter;
use daidalos_sketch::{Dimension, EntityId, Sketch};

use super::flow::{DimFlow, Reaction};
use super::layout::{default_offset, layout, offset_for};
use super::plan::{DimTool, Step, plan};
use crate::tools::event::ToolKey;

struct Rect {
  sketch: Sketch,
  points: [EntityId; 4],
  /// Bottom, right, top, left.
  lines: [EntityId; 4],
  circle: EntityId,
  arc: EntityId,
}

fn rect() -> Rect {
  let mut sketch = Sketch::new();
  let corners = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)];
  let points: Vec<EntityId> = corners.iter().map(|c| sketch.add_point(c.0, c.1).unwrap()).collect();
  let lines: Vec<EntityId> = (0..4)
    .map(|i| sketch.add_line(points[i], points[(i + 1) % 4]).unwrap())
    .collect();
  let centre = sketch.add_point(20.0, 10.0).unwrap();
  let circle = sketch.add_circle(centre, 5.0).unwrap();
  let (c, s, e) = (
    sketch.add_point(60.0, 0.0).unwrap(),
    sketch.add_point(63.0, 0.0).unwrap(),
    sketch.add_point(60.0, 3.0).unwrap(),
  );
  let arc = sketch.add_arc(c, s, e).unwrap();
  Rect {
    sketch,
    points: [points[0], points[1], points[2], points[3]],
    lines: [lines[0], lines[1], lines[2], lines[3]],
    circle,
    arc,
  }
}

fn document() -> Document {
  let mut document = Document::new();
  document
    .set_parameter(Parameter {
      name: "width".into(),
      expression: "40 mm".into(),
      unit: Unit::Mm,
      comment: String::new(),
    })
    .unwrap();
  document
}

fn near(a: f64, b: f64) -> bool {
  (a - b).abs() < 1e-9
}

fn made(r: &Rect, tool: DimTool, picks: &[EntityId]) -> Dimension {
  match plan(&r.sketch, tool, picks) {
    Ok(Step::Ready(dimension) | Step::Maybe(dimension)) => dimension,
    other => panic!("{tool:?} {other:?}"),
  }
}

// ----- what the picks make -----

#[test]
fn the_smart_tool_picks_the_dimension_by_what_was_clicked() {
  let r = rect();
  assert!(matches!(
    made(&r, DimTool::Smart, &[r.lines[0]]),
    Dimension::Length { value, .. } if near(value, 40.0)
  ));
  assert!(matches!(
    made(&r, DimTool::Smart, &[r.circle]),
    Dimension::Diameter { value, .. } if near(value, 10.0)
  ));
  assert!(matches!(
    made(&r, DimTool::Smart, &[r.arc]),
    Dimension::Radius { value, .. } if near(value, 3.0)
  ));
  assert!(matches!(
    made(&r, DimTool::Smart, &[r.points[0], r.points[2]]),
    Dimension::Distance { value, .. } if near(value, 40.0_f64.hypot(20.0))
  ));
  assert!(matches!(
    made(&r, DimTool::Smart, &[r.lines[2], r.points[0]]),
    Dimension::Distance { value, .. } if near(value, 20.0)
  ));
  assert!(matches!(
    made(&r, DimTool::Smart, &[r.lines[0], r.lines[1]]),
    Dimension::Angle { value, .. } if near(value, FRAC_PI_2)
  ));
}

#[test]
fn one_line_can_still_become_an_angle_but_a_circle_is_complete() {
  let r = rect();
  assert!(matches!(
    plan(&r.sketch, DimTool::Smart, &[r.lines[0]]),
    Ok(Step::Maybe(_))
  ));
  assert!(matches!(
    plan(&r.sketch, DimTool::Smart, &[r.circle]),
    Ok(Step::Ready(_))
  ));
  assert!(matches!(
    plan(&r.sketch, DimTool::Smart, &[r.points[0]]),
    Ok(Step::More(_))
  ));
}

#[test]
fn an_angle_is_the_smaller_one_whichever_line_is_first_and_parallel_lines_give_their_distance() {
  let r = rect();
  let swapped = made(&r, DimTool::Angle, &[r.lines[1], r.lines[0]]);
  let Dimension::Angle { a, b, value } = swapped else {
    panic!("{swapped:?}");
  };
  assert!(near(value, FRAC_PI_2), "{value}");
  assert_eq!(
    (a, b),
    (r.lines[0], r.lines[1]),
    "the order that makes the counter-clockwise angle small"
  );
  let parallel = made(&r, DimTool::Smart, &[r.lines[0], r.lines[2]]);
  assert!(
    matches!(parallel, Dimension::Distance { value, .. } if near(value, 20.0)),
    "{parallel:?}"
  );
}

#[test]
fn the_explicit_tools_take_only_what_fits_and_say_what_they_need() {
  let r = rect();
  assert!(matches!(
    made(&r, DimTool::Radius, &[r.circle]),
    Dimension::Radius { value, .. } if near(value, 5.0)
  ));
  assert!(matches!(
    made(&r, DimTool::Diameter, &[r.arc]),
    Dimension::Diameter { value, .. } if near(value, 6.0)
  ));
  assert_eq!(
    plan(&r.sketch, DimTool::Radius, &[r.lines[0]]),
    Err("Radius needs a circle or an arc.".into())
  );
  assert_eq!(
    plan(&r.sketch, DimTool::Angle, &[r.circle, r.lines[0]]),
    Err("Angle needs two lines.".into())
  );
  assert!(
    plan(&r.sketch, DimTool::Smart, &[r.points[0], r.points[0]]).is_err(),
    "a point and itself"
  );
  assert!(plan(&r.sketch, DimTool::Smart, &[r.points[0], r.points[1], r.points[2]]).is_err());
  assert!(
    matches!(
      made(&r, DimTool::Distance, &[r.lines[1]]),
      Dimension::Length { value, .. } if near(value, 20.0)
    ),
    "the distance tool on one line is its length"
  );
}

#[test]
fn every_tool_has_an_id_that_is_found_again() {
  for tool in DimTool::ALL {
    assert_eq!(DimTool::from_id(tool.id()), Some(tool));
    assert!(!tool.tip().is_empty() && !tool.label().is_empty());
  }
}

// ----- layout -----

#[test]
fn a_length_has_extension_lines_a_dimension_line_with_arrows_and_a_label_above_it() {
  let r = rect();
  let dimension = made(&r, DimTool::Smart, &[r.lines[0]]);
  let shape = layout(&r.sketch, &dimension, -6.0, 0.1).unwrap();
  assert_eq!(shape.lines.len(), 5, "two extension lines, the line, two arrows");
  let line = &shape.lines[2];
  assert!(
    near(line[0].1, -6.0) && near(line[1].1, -6.0),
    "{line:?} is 6 mm below the segment"
  );
  assert!(near(line[0].0, 0.0) && near(line[1].0, 40.0));
  assert!(
    near(shape.label.0, 20.0) && shape.label.1 < -6.0,
    "the label is beyond the line: {:?}",
    shape.label
  );
  let project = |p: (f64, f64)| Some(glam::Vec2::new(p.0 as f32 * 10.0, -p.1 as f32 * 10.0));
  let pixel = |p: (f64, f64)| project(p).unwrap();
  assert!(shape.screen_distance(pixel(shape.label), &project) < 1e-6);
  assert!(
    shape.screen_distance(pixel((20.0, -6.0)), &project) < 1e-6,
    "the line itself is hit"
  );
  assert!(
    shape.screen_distance(pixel((20.0, 8.0)), &project) > 50.0,
    "the middle of the sketch is not"
  );
  let mirrored = |p: (f64, f64)| Some(glam::Vec2::new(-p.0 as f32 * 10.0, -p.1 as f32 * 10.0));
  assert!(
    shape.screen_distance(glam::Vec2::new(-200.0, 60.0), &mirrored) < 1e-6,
    "in a mirrored view the dimension line is where it is drawn"
  );
}

#[test]
fn the_offset_of_the_pointer_gives_the_label_back() {
  let r = rect();
  for tool_picks in [
    vec![r.lines[0]],
    vec![r.points[0], r.points[2]],
    vec![r.lines[1], r.points[0]],
  ] {
    let dimension = made(&r, DimTool::Smart, &tool_picks);
    let offset = offset_for(&r.sketch, &dimension, (12.0, -7.0)).unwrap();
    let shape = layout(&r.sketch, &dimension, offset, 0.1).unwrap();
    assert!(
      shape
        .lines
        .iter()
        .any(|line| line.len() == 2 && line.iter().all(|p| p.0.is_finite()))
    );
  }
  let radius = made(&r, DimTool::Smart, &[r.circle]);
  let angle = offset_for(&r.sketch, &radius, (20.0, 20.0)).unwrap();
  assert!(near(angle, FRAC_PI_2), "straight above the centre");
  let corner = made(&r, DimTool::Angle, &[r.lines[0], r.lines[1]]);
  assert!(
    near(offset_for(&r.sketch, &corner, (40.0, 7.0)).unwrap(), 7.0),
    "the radius of the arc is the distance from the corner"
  );
}

#[test]
fn a_radius_leader_runs_from_the_centre_through_the_circle_and_a_diameter_through_both_sides() {
  let r = rect();
  let radius = made(&r, DimTool::Radius, &[r.circle]);
  let shape = layout(&r.sketch, &radius, FRAC_PI_4, 0.1).unwrap();
  let leader = &shape.lines[0];
  assert!(
    near(leader[0].0, 20.0) && near(leader[0].1, 10.0),
    "starts at the centre"
  );
  let end_distance = ((leader[1].0 - 20.0).powi(2) + (leader[1].1 - 10.0).powi(2)).sqrt();
  assert!(end_distance > 5.0, "and goes out past the circle: {end_distance}");
  let diameter = made(&r, DimTool::Diameter, &[r.circle]);
  let shape = layout(&r.sketch, &diameter, FRAC_PI_4, 0.1).unwrap();
  assert_eq!(shape.lines.len(), 3, "the leader and two arrows");
  assert!(
    shape.lines[0][0].0 < 20.0,
    "the leader begins on the other side of the circle"
  );
}

#[test]
fn an_angle_draws_an_arc_around_the_corner_that_sweeps_the_value() {
  let r = rect();
  let angle = made(&r, DimTool::Angle, &[r.lines[0], r.lines[1]]);
  let shape = layout(&r.sketch, &angle, 8.0, 0.1).unwrap();
  let arc = shape.arc.expect("an arc");
  assert!(
    near(arc.center.0, 40.0) && near(arc.center.1, 0.0),
    "the corner where the lines meet"
  );
  assert!(near(arc.radius, 8.0) && near(arc.sweep, FRAC_PI_2) && near(arc.start, 0.0));
  let middle = shape.label;
  assert!(middle.0 > 40.0 && middle.1 > 0.0, "{middle:?}");
}

#[test]
fn parallel_lines_have_no_angle_layout_and_default_places_are_sensible() {
  let mut sketch = Sketch::new();
  let pts: Vec<EntityId> = [(0.0, 0.0), (10.0, 0.0), (0.0, 5.0), (10.0, 5.0)]
    .iter()
    .map(|c| sketch.add_point(c.0, c.1).unwrap())
    .collect();
  let (a, b) = (
    sketch.add_line(pts[0], pts[1]).unwrap(),
    sketch.add_line(pts[2], pts[3]).unwrap(),
  );
  let dimension = Dimension::Angle { a, b, value: 0.1 };
  assert!(layout(&sketch, &dimension, 3.0, 0.1).is_none());
  let r = rect();
  let length = made(&r, DimTool::Smart, &[r.lines[0]]);
  let offset = default_offset(&r.sketch, &length);
  assert!(offset > 1.0 && offset < 20.0, "{offset}");
  assert!(near(
    default_offset(&r.sketch, &made(&r, DimTool::Smart, &[r.circle])),
    FRAC_PI_4
  ));
}

// ----- the flow -----

fn click_label(flow: &mut DimFlow, r: &Rect) {
  assert_eq!(flow.click(&r.sketch, None, (20.0, -6.0)), Reaction::Used);
}

fn type_text(flow: &mut DimFlow, text: &str) {
  for c in text.chars() {
    assert!(flow.key(ToolKey::Char(c)), "{c}");
  }
}

#[test]
fn clicking_a_line_then_empty_space_places_the_label_and_the_typed_value_is_committed() {
  let r = rect();
  let doc = document();
  let mut flow = DimFlow::new(DimTool::Smart);
  assert_eq!(flow.click(&r.sketch, Some(r.lines[0]), (20.0, 0.0)), Reaction::Used);
  assert!(
    flow.preview(&r.sketch, &doc).is_none(),
    "a line alone may still become an angle"
  );
  flow.click(&r.sketch, None, (20.0, -6.0));
  assert!(
    flow.preview(&r.sketch, &doc).is_some(),
    "now the label follows the pointer"
  );
  flow.moved((20.0, -9.0));
  click_label(&mut flow, &r);
  assert!(flow.is_entering());
  type_text(&mut flow, "55");
  let Reaction::Commit(commit) = flow.accept(&r.sketch, &doc) else {
    panic!("Enter commits");
  };
  assert!(matches!(commit.dimension, Dimension::Length { value, .. } if near(value, 55.0)));
  assert_eq!(commit.expression, None, "a plain number keeps no expression");
  assert!(
    near(commit.offset, -6.0),
    "the label stays where it was clicked: {}",
    commit.offset
  );
  assert_eq!(commit.editing, None);
}

#[test]
fn an_expression_is_kept_with_the_dimension_and_shows_its_value_and_its_errors() {
  let r = rect();
  let doc = document();
  let mut flow = DimFlow::with_picks(&r.sketch, DimTool::Smart, &[r.lines[0]]);
  click_label(&mut flow, &r);
  type_text(&mut flow, "width / 2");
  let shown = flow.preview(&r.sketch, &doc).unwrap().text;
  assert!(shown.contains("width / 2|") && shown.ends_with("= 20 mm"), "{shown}");
  type_text(&mut flow, " +");
  let broken = flow.preview(&r.sketch, &doc).unwrap().text;
  assert!(broken.contains('?'), "{broken}");
  assert_eq!(
    flow.accept(&r.sketch, &doc),
    Reaction::Failed("The value cannot be evaluated.".into())
  );
  assert!(flow.key(ToolKey::Backspace) && flow.key(ToolKey::Backspace));
  let Reaction::Commit(commit) = flow.accept(&r.sketch, &doc) else {
    panic!();
  };
  assert!(matches!(commit.dimension, Dimension::Length { value, .. } if near(value, 20.0)));
  assert_eq!(commit.expression.as_deref(), Some("width / 2"));
}

#[test]
fn enter_without_typing_keeps_the_measured_value_and_a_zero_size_is_refused() {
  let r = rect();
  let doc = document();
  let mut flow = DimFlow::with_picks(&r.sketch, DimTool::Smart, &[r.circle]);
  click_label(&mut flow, &r);
  let Reaction::Commit(commit) = flow.accept(&r.sketch, &doc) else {
    panic!();
  };
  assert!(matches!(commit.dimension, Dimension::Diameter { value, .. } if near(value, 10.0)));
  let mut zero = DimFlow::with_picks(&r.sketch, DimTool::Smart, &[r.circle]);
  click_label(&mut zero, &r);
  type_text(&mut zero, "0");
  assert_eq!(
    zero.accept(&r.sketch, &doc),
    Reaction::Failed("Diameter must be greater than zero.".into())
  );
}

#[test]
fn an_angle_is_typed_in_degrees() {
  let r = rect();
  let doc = document();
  let mut flow = DimFlow::with_picks(&r.sketch, DimTool::Angle, &[r.lines[0], r.lines[1]]);
  flow.click(&r.sketch, None, (45.0, 5.0));
  type_text(&mut flow, "60");
  let Reaction::Commit(commit) = flow.accept(&r.sketch, &doc) else {
    panic!();
  };
  assert!(matches!(commit.dimension, Dimension::Angle { value, .. } if near(value, PI / 3.0)));
}

#[test]
fn a_wrong_pick_is_reported_and_dropped_and_escape_steps_back_one_stage_at_a_time() {
  let r = rect();
  let doc = document();
  let mut flow = DimFlow::new(DimTool::Radius);
  assert_eq!(
    flow.click(&r.sketch, Some(r.lines[0]), (20.0, 0.0)),
    Reaction::Failed("Radius needs a circle or an arc.".into())
  );
  assert!(flow.picked().is_empty());
  flow.click(&r.sketch, Some(r.circle), (20.0, 15.0));
  assert!(!flow.is_entering());
  flow.click(&r.sketch, None, (30.0, 15.0));
  assert!(flow.is_entering());
  type_text(&mut flow, "4");
  assert!(flow.back(), "the first Escape clears the typed text");
  assert!(flow.is_entering());
  assert!(flow.back(), "the second goes back to placing the label");
  assert!(!flow.is_entering() && flow.preview(&r.sketch, &doc).is_some());
  assert!(flow.back(), "the third forgets the picks");
  assert!(flow.preview(&r.sketch, &doc).is_none());
  assert!(!flow.back(), "and the fourth leaves the tool");
}

#[test]
fn an_existing_dimension_is_edited_with_its_expression_in_the_entry() {
  let mut r = rect();
  let id = r
    .sketch
    .add_constraint(Dimension::Length {
      line: r.lines[0],
      value: 40.0,
    })
    .unwrap();
  let doc = document();
  let mut flow = DimFlow::edit(&r.sketch, id, Some("width"), -4.0).unwrap();
  assert!(flow.is_entering());
  let shown = flow.preview(&r.sketch, &doc).unwrap();
  assert!(shown.text.contains("width|") && near(shown.offset, -4.0), "{shown:?}");
  type_text(&mut flow, " / 4");
  let Reaction::Commit(commit) = flow.accept(&r.sketch, &doc) else {
    panic!();
  };
  assert_eq!(commit.editing, Some(id));
  assert_eq!(commit.expression.as_deref(), Some("width / 4"));
  assert!(matches!(commit.dimension, Dimension::Length { value, .. } if near(value, 10.0)));
  let other = r
    .sketch
    .add_constraint(daidalos_sketch::Orientation::Horizontal { a: r.lines[2], b: None })
    .unwrap();
  assert!(
    DimFlow::edit(&r.sketch, other, None, 0.0).is_none(),
    "only dimensions are edited"
  );
  let mut again = DimFlow::edit(&r.sketch, id, None, 0.0).unwrap();
  assert!(!again.back(), "an edit has no earlier stage: Escape leaves it");
}
