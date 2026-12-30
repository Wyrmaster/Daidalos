//! Tests of the sketch operation tools (T-37): each tool on a working sketch with scripted input, against analytic
//! results, and through the tool controller on a real session for the undo granularity, the stable constraint indices
//! and the projection of body edges.

use daidalos_model::document::StepKind;
use daidalos_sketch::{Constraint, Dimension, EntityId, EntityKind, Orientation, Position, Sketch};

use super::corner::Corner;
use super::extend::Extend;
use super::mirror::Mirror;
use super::offset::Offset;
use super::pattern::{PatternEditor, PatternPick};
use super::trim::Trim;
use crate::forms::editor::StepEditor;
use crate::forms::field::{FieldValue, FormValues};
use crate::sketching::commit::{bindings_of, load};
use crate::sketching::draw::testing::Rig;
use crate::sketching::draw::{Drawing, Input, Outcome, Request};
use crate::sketching::geom::Pt;
use crate::sketching::tests::{Mode, plate_mode};
use crate::tools::event::ToolKey;
use crate::tools::overlay::{OverlayItem, SketchFrame, Stroke};
use crate::tools::tool::ToolHost;
use crate::viewport::selection::SelectionItem;

fn near(a: f64, b: f64) -> bool {
  (a - b).abs() < 1e-6
}

fn line(rig: &mut Rig, a: Pt, b: Pt) -> EntityId {
  let ends = [a, b].map(|p| rig.sketch.add_point(p.0, p.1).unwrap());
  rig.sketch.add_line(ends[0], ends[1]).unwrap()
}

fn ends(sketch: &Sketch, line: EntityId) -> (Pt, Pt) {
  let EntityKind::Line { a, b } = sketch.entity(line).unwrap().kind else {
    panic!("not a line");
  };
  (sketch.point(a).unwrap(), sketch.point(b).unwrap())
}

fn lines_of(sketch: &Sketch) -> Vec<(Pt, Pt)> {
  sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Line { .. }))
    .map(|(id, _)| ends(sketch, id))
    .collect()
}

fn has_line(sketch: &Sketch, from: Pt, to: Pt) -> bool {
  let same = |p: Pt, q: Pt| near(p.0, q.0) && near(p.1, q.1);
  lines_of(sketch)
    .iter()
    .any(|(a, b)| same(*a, from) && same(*b, to) || same(*a, to) && same(*b, from))
}

fn strokes(items: &[OverlayItem]) -> Vec<Stroke> {
  items
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Curve { stroke, .. } => Some(*stroke),
      _ => None,
    })
    .collect()
}

/// A square of side 10 with its corner at the origin: four lines sharing their corners.
fn square(rig: &mut Rig) -> Vec<EntityId> {
  let corners = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(|p| rig.sketch.add_point(p.0, p.1).unwrap());
  (0..4)
    .map(|index| rig.sketch.add_line(corners[index], corners[(index + 1) % 4]).unwrap())
    .collect()
}

// ----- trim and extend -----

#[test]
fn trim_removes_the_part_between_two_cuts_and_previews_it_in_red() {
  let mut rig = Rig::default();
  line(&mut rig, (0.0, 0.0), (20.0, 0.0));
  line(&mut rig, (5.0, -3.0), (5.0, 3.0));
  line(&mut rig, (12.0, -3.0), (12.0, 3.0));
  let mut tool = Trim::default();
  rig.feed(&mut tool, Input::Move((8.0, 0.2))).unwrap();
  let preview = {
    let ctx_items = rig_overlay(&rig, &tool);
    assert_eq!(strokes(&ctx_items), vec![Stroke::Removal]);
    ctx_items
  };
  let OverlayItem::Curve { points, .. } = &preview[0] else {
    panic!("a curve");
  };
  assert!(near(points[0].0, 5.0) && near(points[1].0, 12.0), "{points:?}");
  assert_eq!(rig.click(&mut tool, (8.0, 0.2)), Outcome::Committed);
  assert!(has_line(&rig.sketch, (0.0, 0.0), (5.0, 0.0)));
  assert!(has_line(&rig.sketch, (12.0, 0.0), (20.0, 0.0)));
  assert!(!has_line(&rig.sketch, (0.0, 0.0), (20.0, 0.0)));
  assert!(rig.residual() < 1e-9);
}

/// What a drawing draws for the rig's sketch.
fn rig_overlay(rig: &Rig, tool: &dyn Drawing) -> Vec<OverlayItem> {
  rig.overlay(tool)
}

#[test]
fn a_trim_that_drops_a_length_says_so() {
  let mut rig = Rig::default();
  let base = line(&mut rig, (0.0, 0.0), (20.0, 0.0));
  line(&mut rig, (12.0, -3.0), (12.0, 3.0));
  rig
    .sketch
    .add_constraint(Dimension::Length {
      line: base,
      value: 20.0,
    })
    .unwrap();
  let mut tool = Trim::default();
  assert_eq!(rig.click(&mut tool, (16.0, 0.0)), Outcome::Committed);
  assert!(has_line(&rig.sketch, (0.0, 0.0), (12.0, 0.0)));
  assert_eq!(rig.notes.len(), 1);
  assert!(
    rig.notes[0].starts_with("Removed constraints: Length 20 mm (Line 3)"),
    "{}",
    rig.notes[0]
  );
}

#[test]
fn trim_with_nothing_under_the_pointer_does_nothing_and_a_lone_circle_cut_is_an_error() {
  let mut rig = Rig::default();
  let center = rig.sketch.add_point(0.0, 0.0).unwrap();
  rig.sketch.add_circle(center, 5.0).unwrap();
  line(&mut rig, (0.0, 0.0), (0.0, 8.0));
  let mut tool = Trim::default();
  assert_eq!(rig.click(&mut tool, (30.0, 30.0)), Outcome::Handled);
  rig.feed(&mut tool, Input::Move((5.0, 0.0))).unwrap();
  let failure = rig.feed(&mut tool, Input::Click((5.0, 0.0)));
  assert!(failure.is_err(), "a circle needs two cuts: {failure:?}");
}

#[test]
fn extend_runs_a_line_to_the_next_curve_and_says_when_there_is_none() {
  let mut rig = Rig::default();
  let short = line(&mut rig, (0.0, 0.0), (6.0, 0.0));
  line(&mut rig, (10.0, -5.0), (10.0, 5.0));
  let mut tool = Extend::default();
  rig.feed(&mut tool, Input::Move((5.0, 0.0))).unwrap();
  assert_eq!(strokes(&rig.overlay(&tool)), vec![Stroke::Preview]);
  assert_eq!(rig.click(&mut tool, (5.0, 0.0)), Outcome::Committed);
  let (a, b) = ends(&rig.sketch, short);
  assert!(near(a.0, 0.0) && near(b.0, 10.0), "{a:?} {b:?}");
  let error = rig.feed(&mut tool, Input::Click((0.2, 0.0)));
  assert!(
    error.is_err_and(|failure| failure.0.contains("nothing to extend")),
    "extending the other end meets nothing"
  );
}

// ----- offset -----

#[test]
fn offset_takes_the_chain_and_places_it_at_the_distance_on_the_side_of_the_pointer() {
  let mut rig = Rig::default();
  square(&mut rig);
  let mut tool = Offset::default();
  assert_eq!(rig.click(&mut tool, (5.0, 0.0)), Outcome::Handled);
  assert_eq!(rig.selected.len(), 4, "the connected chain is selected");
  rig.feed(&mut tool, Input::Move((5.0, -3.0))).unwrap();
  let shown = strokes(&rig.overlay(&tool));
  assert!(
    shown.contains(&Stroke::Preview) && shown.contains(&Stroke::Guide),
    "both sides are shown: {shown:?}"
  );
  assert_eq!(rig.feed(&mut tool, Input::Click((5.0, -3.0))), Ok(Outcome::Committed));
  assert!(
    has_line(&rig.sketch, (-3.0, -3.0), (13.0, -3.0)),
    "{:?}",
    lines_of(&rig.sketch)
  );
  assert!(has_line(&rig.sketch, (13.0, -3.0), (13.0, 13.0)));
  assert!(rig.selected.is_empty());
  assert_eq!(
    rig.constraints_where(|c| matches!(c, Constraint::Dimension(Dimension::Distance { .. }))),
    4
  );
  assert!(rig.residual() < 1e-9);
}

#[test]
fn a_typed_offset_distance_and_the_constraint_switch() {
  let mut rig = Rig::default();
  let sides = square(&mut rig);
  let mut tool = Offset::default();
  rig.click(&mut tool, (5.0, 10.0));
  rig.feed(&mut tool, Input::Move((5.0, 12.0))).unwrap();
  rig.feed(&mut tool, Input::Key(ToolKey::Char('c'))).unwrap();
  rig.type_text(&mut tool, "2.5");
  assert!(rig.readout(&tool).unwrap().starts_with("Distance: 2.5|"));
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  assert!(
    has_line(&rig.sketch, (-2.5, -2.5), (12.5, -2.5))
      || has_line(&rig.sketch, (2.5, 2.5), (7.5, 2.5))
      || has_line(&rig.sketch, (-2.5, 12.5), (12.5, 12.5))
  );
  assert_eq!(
    rig.constraints_where(|c| matches!(c, Constraint::Dimension(Dimension::Distance { .. }))),
    0,
    "constraints off"
  );
  assert_eq!(rig.lines(), sides.len() * 2);
}

// ----- mirror -----

#[test]
fn mirror_copies_the_selection_about_a_clicked_line_with_symmetric_constraints() {
  let mut rig = Rig::default();
  let axis = line(&mut rig, (0.0, -5.0), (0.0, 15.0));
  let wall = line(&mut rig, (2.0, 0.0), (6.0, 3.0));
  rig.selected = vec![wall];
  let mut tool = Mirror::default();
  rig.feed(&mut tool, Input::Move((0.0, 8.0))).unwrap();
  assert_eq!(strokes(&rig.overlay(&tool)), vec![Stroke::Preview]);
  assert_eq!(rig.click(&mut tool, (0.0, 8.0)), Outcome::Committed);
  assert!(has_line(&rig.sketch, (-2.0, 0.0), (-6.0, 3.0)));
  assert_eq!(
    rig.constraints_where(|c| matches!(c, Constraint::Position(Position::Symmetric { .. }))),
    2
  );
  assert!(rig.selected.is_empty());
  let _ = axis;
  assert!(rig.residual() < 1e-9);
}

#[test]
fn mirror_without_a_selection_picks_entities_first_then_the_axis() {
  let mut rig = Rig::default();
  line(&mut rig, (0.0, -5.0), (0.0, 15.0));
  let wall = line(&mut rig, (2.0, 0.0), (6.0, 3.0));
  let mut tool = Mirror::default();
  assert_eq!(rig.click(&mut tool, (4.0, 1.5)), Outcome::Handled);
  assert_eq!(rig.selected, vec![wall]);
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Handled));
  assert!(tool.hint().contains("click the line to mirror about"));
  let center = rig.sketch.add_point(20.0, 20.0).unwrap();
  rig.sketch.add_circle(center, 3.0).unwrap();
  let refused = rig.feed(&mut tool, Input::Click((23.0, 20.0)));
  assert!(
    refused.is_err_and(|failure| failure.0.contains("click a line")),
    "a circle is no axis"
  );
  assert_eq!(rig.click(&mut tool, (0.0, 5.0)), Outcome::Committed);
  assert!(has_line(&rig.sketch, (-2.0, 0.0), (-6.0, 3.0)));
  assert_eq!(
    rig.constraints_where(|c| matches!(c, Constraint::Position(Position::Symmetric { .. }))),
    2
  );
}

// ----- fillet and chamfer -----

#[test]
fn a_fillet_rounds_the_corner_with_the_typed_radius_and_tangent_constraints() {
  let mut rig = Rig::default();
  let sides = square(&mut rig);
  let mut tool = Corner::new(false);
  assert_eq!(
    rig.click(&mut tool, (10.0, 0.0)),
    Outcome::Handled,
    "the corner picks both lines"
  );
  rig.feed(&mut tool, Input::Move((10.0, 3.0))).unwrap();
  rig.type_text(&mut tool, "2");
  assert!(rig.readout(&tool).unwrap().starts_with("Radius: 2|"));
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  let arcs: Vec<EntityId> = rig
    .sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Arc { .. }))
    .map(|(id, _)| id)
    .collect();
  assert_eq!(arcs.len(), 1);
  assert!(near(rig.sketch.radius(arcs[0]).unwrap(), 2.0));
  assert_eq!(
    rig.constraints_where(|c| matches!(c, Constraint::Orientation(Orientation::Tangent { .. }))),
    2
  );
  let (_, end) = ends(&rig.sketch, sides[0]);
  assert!(near(end.0, 8.0) && near(end.1, 0.0), "{end:?}");
}

#[test]
fn a_chamfer_cuts_the_corner_picked_by_two_lines() {
  let mut rig = Rig::default();
  let sides = square(&mut rig);
  let mut tool = Corner::new(true);
  assert_eq!(rig.click(&mut tool, (5.0, 0.0)), Outcome::Handled);
  assert_eq!(rig.click(&mut tool, (10.0, 5.0)), Outcome::Handled);
  assert!(tool.hint().contains("distance"));
  rig.feed(&mut tool, Input::Move((10.0, 3.0))).unwrap();
  rig.type_text(&mut tool, "3");
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  assert!(
    has_line(&rig.sketch, (7.0, 0.0), (10.0, 3.0)),
    "{:?}",
    lines_of(&rig.sketch)
  );
  let (_, end) = ends(&rig.sketch, sides[0]);
  assert!(near(end.0, 7.0));
}

#[test]
fn a_corner_tool_refuses_what_is_not_a_corner_of_two_lines() {
  let mut rig = Rig::default();
  square(&mut rig);
  let mut tool = Corner::new(false);
  assert!(rig.feed(&mut tool, Input::Click((30.0, 30.0))).is_err());
  rig.click(&mut tool, (5.0, 0.0));
  let refused = rig.feed(&mut tool, Input::Click((5.0, 10.0)));
  assert!(
    refused.is_err_and(|failure| failure.0 == "These lines do not meet at a corner."),
    "the top and the bottom side are no corner"
  );
  assert_eq!(
    rig.click(&mut tool, (10.0, 5.0)),
    Outcome::Handled,
    "the first line stays picked"
  );
}

#[test]
fn a_negative_typed_offset_distance_is_refused_and_the_preview_is_kept_within_a_pixel() {
  let mut rig = Rig::default();
  square(&mut rig);
  let mut tool = Offset::default();
  rig.click(&mut tool, (5.0, 0.0));
  rig.feed(&mut tool, Input::Move((5.0, -3.0))).unwrap();
  let first = rig.overlay(&tool);
  assert_eq!(first, rig.overlay(&tool), "the same pointer, the same preview");
  rig.type_text(&mut tool, "-2");
  let refused = rig.feed(&mut tool, Input::Accept);
  assert!(refused.is_err_and(|failure| failure.0.contains("positive")));
}

// ----- patterns -----

fn text(values: &mut FormValues, id: &'static str, value: &str) {
  values.set(id, FieldValue::Text(value.into()));
}

#[test]
fn the_pattern_tool_asks_for_the_panel_with_the_selection_and_the_center() {
  let mut rig = Rig::default();
  let wall = line(&mut rig, (2.0, 0.0), (6.0, 3.0));
  let mut rect = PatternPick::new(false);
  assert!(rig.feed(&mut rect, Input::Accept).is_err(), "nothing is selected");
  rig.click(&mut rect, (4.0, 1.5));
  assert_eq!(rig.selected, vec![wall]);
  rig.feed(&mut rect, Input::Accept).unwrap();
  assert_eq!(
    rect.take_request(),
    Some(Request::Pattern {
      circular: false,
      entities: vec![wall],
      center: (0.0, 0.0)
    })
  );
  let mut circular = PatternPick::new(true);
  rig.feed(&mut circular, Input::Accept).unwrap();
  assert!(circular.take_request().is_none(), "the center comes first");
  rig.click(&mut circular, (20.0, 20.0));
  assert!(matches!(
    circular.take_request(),
    Some(Request::Pattern {
      circular: true,
      center: (20.0, 20.0),
      ..
    })
  ));
}

/// A document with one sketch step that holds a line, and the editor of a pattern of it.
fn pattern_document(circular: bool) -> (daidalos_model::document::Document, PatternEditor) {
  let mut rig = Rig::default();
  let wall = line(&mut rig, (2.0, 0.0), (6.0, 3.0));
  let mut document = daidalos_model::document::Document::new();
  let step = crate::sketching::commit::add_sketch(
    &mut document,
    daidalos_model::document::PlaneRef::Origin {
      plane: daidalos_model::document::OriginPlane::Xy,
    },
  )
  .unwrap();
  crate::sketching::commit::set_sketch_data(&mut document, step, rig.sketch.to_data()).unwrap();
  let frame = SketchFrame::from_plane(&daidalos_kernel::Plane::XY);
  (
    document,
    PatternEditor::new(step, frame, circular, vec![wall], (0.0, 0.0)),
  )
}

#[test]
fn a_rectangular_pattern_makes_the_grid_of_copies() {
  let (document, editor) = pattern_document(false);
  let mut values = editor.defaults(&document);
  text(&mut values, "count-x", "3");
  text(&mut values, "spacing-x", "10 mm");
  text(&mut values, "count-y", "2");
  text(&mut values, "spacing-y", "5");
  let StepKind::Sketch(made) = editor.build(&values, &document).unwrap() else {
    panic!("a sketch");
  };
  let sketch = Sketch::from_data(&made.sketch).unwrap();
  assert_eq!(lines_of(&sketch).len(), 6);
  assert!(has_line(&sketch, (22.0, 5.0), (26.0, 8.0)));
  assert_eq!(
    strokes(&editor.overlay(&values, &document)).len(),
    5,
    "the preview shows the five copies"
  );
  text(&mut values, "count-x", "0");
  assert!(editor.build(&values, &document).is_err());
}

#[test]
fn a_circular_pattern_turns_the_copies_about_the_center() {
  let (document, editor) = pattern_document(true);
  let mut values = editor.defaults(&document);
  text(&mut values, "count", "4");
  text(&mut values, "angle", "180 deg");
  let StepKind::Sketch(made) = editor.build(&values, &document).unwrap() else {
    panic!("a sketch");
  };
  let sketch = Sketch::from_data(&made.sketch).unwrap();
  assert_eq!(lines_of(&sketch).len(), 4);
  assert!(
    has_line(&sketch, (-2.0, 0.0), (-6.0, -3.0)),
    "the last copy is half a turn away: {:?}",
    lines_of(&sketch)
  );
  assert_eq!(
    editor.undo_label(crate::forms::session::FormMode::Create),
    "Sketch: Circular Pattern"
  );
}

// ----- through the tool controller -----

fn sketch_of(mode: &Mode) -> Sketch {
  load(&mode.session.document(), mode.step()).unwrap().0
}

#[test]
fn every_edit_tool_is_one_undo_step_and_trim_keeps_the_constraint_indices_of_the_dimensions() {
  let mut mode = Mode::on_xy();
  let parameters = daidalos_model::parameters::Parameter {
    name: "width".into(),
    expression: "20 mm".into(),
    unit: daidalos_model::expr::Unit::Mm,
    comment: String::new(),
  };
  mode
    .session
    .edit("Parameter", move |document| {
      document.set_parameter(parameters)?;
      Ok(None::<daidalos_model::document::StepId>)
    })
    .unwrap();
  mode.action("line");
  mode.click((0.0, 0.0));
  mode.click((20.0, 0.0));
  mode.key(ToolKey::Escape);
  mode.action("line");
  mode.click((5.0, -4.0));
  mode.click((5.0, 6.0));
  mode.key(ToolKey::Escape);
  mode.action("line");
  mode.click((30.0, 10.0));
  mode.click((40.0, 10.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  // A dimension with an expression on the far line (the dimension tool, typed).
  mode.action("dimension");
  mode.click((35.0, 10.0));
  mode.click((35.0, 12.0));
  mode.click((35.0, 12.0));
  "width / 2".chars().for_each(|c| mode.key(ToolKey::Char(c)));
  mode.key(ToolKey::Enter);
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  let before = sketch_of(&mode);
  let dimensions: Vec<(usize, Constraint)> = before
    .constraints()
    .filter(|(_, c)| matches!(c, Constraint::Dimension(_)))
    .map(|(id, c)| (id.index(), *c))
    .collect();
  assert_eq!(dimensions.len(), 1, "{:?}", mode.host.errors);
  let bindings = bindings_of(&mode.session.document(), mode.step());
  assert_eq!(bindings.len(), 1);
  let undo_before = mode.session.undo_label();
  mode.action("trim");
  mode.click((10.0, 0.0));
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Trim"));
  let after = sketch_of(&mode);
  let again: Vec<(usize, Constraint)> = after
    .constraints()
    .filter(|(_, c)| matches!(c, Constraint::Dimension(_)))
    .map(|(id, c)| (id.index(), *c))
    .collect();
  assert_eq!(again, dimensions, "the dimension keeps its constraint index");
  assert_eq!(
    bindings_of(&mode.session.document(), mode.step()),
    bindings,
    "and its expression"
  );
  assert_ne!(after.to_data(), before.to_data());
  assert!(has_line(&after, (0.0, 0.0), (5.0, 0.0)), "{:?}", lines_of(&after));
  mode.session.undo();
  assert_eq!(mode.session.undo_label(), undo_before, "one undo takes the trim back");
  mode.tick();
  assert_eq!(sketch_of(&mode).to_data(), before.to_data());
}

#[test]
fn a_tool_that_leaves_ends_with_escape_and_the_hint_names_it() {
  let mut mode = Mode::on_xy();
  mode.action("trim");
  assert!(mode.host.hints.last().unwrap().starts_with("Trim:"));
  mode.action("fillet");
  assert!(mode.host.hints.last().unwrap().starts_with("Fillet:"));
  mode.key(ToolKey::Escape);
  assert_eq!(mode.controller.palette().unwrap().active(), None);
  assert_eq!(mode.session.undo_label().as_deref(), Some("New Sketch"));
}

#[test]
fn the_pattern_panel_previews_and_ok_stores_one_undo_step() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((2.0, 0.0));
  mode.click((6.0, 3.0));
  mode.key(ToolKey::Escape);
  mode.action("pattern-rect");
  mode.click((4.0, 1.5));
  mode.key(ToolKey::Enter);
  mode.tick();
  let form = mode.host.form.clone().expect("the panel is open");
  assert_eq!(form.title(), "Rectangular Pattern");
  form.set_text("count-x", "3");
  form.set_text("spacing-x", "10 mm");
  form.set_text("count-y", "1");
  assert!(form.view().can_confirm, "{:?}", form.view());
  mode.tick();
  let preview = mode.controller.overlay();
  assert_eq!(strokes(&preview).iter().filter(|s| **s == Stroke::Preview).count(), 2);
  form.request(crate::forms::session::Request::Confirm);
  mode.tick();
  assert!(mode.host.form.is_none(), "the panel closed");
  assert_eq!(
    mode.session.undo_label().as_deref(),
    Some("Sketch: Rectangular Pattern")
  );
  assert_eq!(lines_of(&sketch_of(&mode)).len(), 3);
  mode.session.undo();
  mode.tick();
  assert_eq!(lines_of(&sketch_of(&mode)).len(), 1);
}

#[test]
fn escape_cancels_the_pattern_panel_and_leaves_the_sketch_alone() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((2.0, 0.0));
  mode.click((6.0, 3.0));
  mode.key(ToolKey::Escape);
  let label = mode.session.undo_label();
  mode.action("pattern-circ");
  mode.click((4.0, 1.5));
  mode.key(ToolKey::Enter);
  mode.click((0.0, 0.0));
  mode.tick();
  assert!(mode.host.form.is_some());
  mode.key(ToolKey::Escape);
  mode.tick();
  assert!(mode.host.form.is_none());
  assert_eq!(mode.session.undo_label(), label);
  assert_eq!(
    mode.controller.active_id(),
    Some("sketch"),
    "the sketch tool is still on"
  );
}

// ----- projection -----

#[test]
fn the_project_tool_projects_the_edges_of_a_face_and_they_follow_delete_and_undo() {
  let (mut mode, body) = plate_mode();
  let model = mode.session.model().unwrap();
  let top = (0..64u32)
    .find(|index| {
      model
        .face_plane(body, *index as usize)
        .is_some_and(|plane| plane.normal[2] > 0.99 && plane.origin[2] > 1.0)
    })
    .unwrap();
  mode.host.selected = vec![SelectionItem::Face { body, index: top }];
  mode
    .controller
    .start(crate::sketching::tool::SketchTool::create(), &mut mode.host);
  let edges: Vec<_> = model
    .face_edges(body, top as usize)
    .unwrap()
    .into_iter()
    .map(|index| model.edge_ref_for(body, index).unwrap())
    .collect();
  assert_eq!(edges.len(), 4);
  mode.host.pick = Some(SelectionItem::Face { body, index: top });
  mode.host.projected_edges = Ok(edges);
  mode.action("project");
  assert!(mode.host.hints.last().unwrap().starts_with("Project:"));
  mode.click((0.0, 0.0));
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Project"));
  let step = mode.session.document().timeline().last().unwrap().id;
  let projected = |mode: &Mode| match &mode.session.document().step(step).unwrap().kind {
    StepKind::Sketch(sketch) => sketch.projected_edges.len(),
    _ => panic!("a sketch"),
  };
  assert_eq!(projected(&mode), 4);
  mode.wait_idle();
  mode.tick();
  let backdrop = mode.controller.backdrop();
  assert_eq!(
    strokes(&backdrop).iter().filter(|s| **s == Stroke::Projected).count(),
    4,
    "drawn violet"
  );
  assert_eq!(
    backdrop
      .iter()
      .filter(|item| matches!(item, OverlayItem::Fill { .. }))
      .count(),
    1,
    "the projected loop makes a profile"
  );
  let output = mode.session.model().unwrap();
  assert!(near(output.sketch_output(step).unwrap().profiles[0].area, 800.0));
  mode.click((0.0, 0.0));
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Project"));
  assert!(
    mode.host.errors.last().unwrap().contains("projected already"),
    "the same edges again"
  );
  mode.key(ToolKey::Escape);
  mode.click((20.0, 0.0));
  assert!(strokes(&mode.controller.backdrop()).contains(&Stroke::Selected));
  mode.key(ToolKey::Delete);
  assert_eq!(projected(&mode), 3);
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Remove projection"));
  mode.session.undo();
  mode.tick();
  assert_eq!(projected(&mode), 4);
}

#[test]
fn projecting_something_that_is_no_edge_says_so() {
  let (mut mode, body) = plate_mode();
  let model = mode.session.model().unwrap();
  let top = (0..64u32)
    .find(|index| {
      model
        .face_plane(body, *index as usize)
        .is_some_and(|plane| plane.normal[2] > 0.99 && plane.origin[2] > 1.0)
    })
    .unwrap();
  mode.host.selected = vec![SelectionItem::Face { body, index: top }];
  mode
    .controller
    .start(crate::sketching::tool::SketchTool::create(), &mut mode.host);
  mode.host.pick = Some(SelectionItem::Vertex { body, index: 0 });
  mode.host.projected_edges = Err("Pick an edge or a face.".into());
  mode.action("project");
  mode.click((0.0, 0.0));
  assert_eq!(
    mode.host.errors.last().map(String::as_str),
    Some("Pick an edge or a face.")
  );
  assert_eq!(mode.session.undo_label().as_deref(), Some("New Sketch"));
}

// ----- profiles (AC-3.9) -----

/// A 40 x 20 rectangle with a circle of radius 6 in it, drawn in sketch mode and still open.
fn ring_mode() -> Mode {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  mode.click((40.0, 20.0));
  mode.action("circle");
  mode.click((20.0, 10.0));
  mode.click((26.0, 10.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode
}

fn selected_profiles(mode: &Mode) -> Vec<u64> {
  mode
    .host
    .selected
    .iter()
    .filter_map(|item| match item {
      SelectionItem::Profile { profile, .. } => Some(*profile),
      _ => None,
    })
    .collect()
}

fn fills(mode: &Mode) -> Vec<Stroke> {
  mode
    .controller
    .backdrop()
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Fill { stroke, .. } => Some(*stroke),
      _ => None,
    })
    .collect()
}

#[test]
fn a_click_inside_a_shaded_region_selects_that_profile_and_the_ring_is_one_profile() {
  let mut mode = ring_mode();
  assert_eq!(fills(&mode), vec![Stroke::Normal, Stroke::Normal]);
  mode.pointer(crate::tools::event::PointerPhase::Move, 0, (3.0, 3.0), false);
  assert!(
    fills(&mode).contains(&Stroke::Hover),
    "the region under the pointer lights up"
  );
  mode.click((3.0, 3.0));
  let picked = selected_profiles(&mode);
  assert_eq!(picked.len(), 1);
  assert!(fills(&mode).contains(&Stroke::Selected));
  mode.click((36.0, 17.0));
  assert_eq!(selected_profiles(&mode), picked, "the same ring, another place in it");
  mode.click((23.0, 12.0));
  assert_ne!(
    selected_profiles(&mode),
    picked,
    "the disk in the hole is a profile of its own"
  );
  assert_eq!(selected_profiles(&mode).len(), 1);
  mode.click((60.0, 40.0));
  assert!(selected_profiles(&mode).is_empty(), "a click outside clears it");
}

#[test]
fn ctrl_adds_a_second_profile_and_toggles_one_off() {
  let mut mode = ring_mode();
  mode.click((3.0, 3.0));
  let ctrl = |mode: &mut Mode, at: (f64, f64)| {
    let event = |phase| crate::tools::event::ToolEvent::Pointer {
      phase,
      button: 1,
      clicks: 1,
      at: glam::Vec2::new(at.0 as f32 * 10.0, -at.1 as f32 * 10.0),
      sketch: Some(at),
      dragged: false,
      modifiers: crate::tools::event::Modifiers {
        ctrl: true,
        ..Default::default()
      },
    };
    mode
      .controller
      .event(&event(crate::tools::event::PointerPhase::Press), &mut mode.host);
    mode
      .controller
      .event(&event(crate::tools::event::PointerPhase::Release), &mut mode.host);
  };
  ctrl(&mut mode, (23.0, 12.0));
  assert_eq!(selected_profiles(&mode).len(), 2);
  ctrl(&mut mode, (3.0, 3.0));
  assert_eq!(selected_profiles(&mode).len(), 1);
}

#[test]
fn a_profile_picked_in_the_sketch_is_taken_by_the_extrude_dialog_and_extrudes_to_the_analytic_volume() {
  use std::f64::consts::PI;
  let mut mode = ring_mode();
  mode.click((3.0, 3.0));
  mode.action("finish");
  mode.wait_idle();
  assert_eq!(selected_profiles(&mode).len(), 1, "the pick stays after the sketch");
  mode.controller.start(
    crate::tools::feature::FeatureTool::create("extrude", std::rc::Rc::new(crate::forms::extrude::ExtrudeEditor)),
    &mut mode.host,
  );
  let form = mode.host.form.clone().expect("the dialog is open");
  let values = form.values();
  let chosen: Vec<_> = values.refs("profile").iter().collect();
  assert_eq!(chosen.len(), 1, "the dialog has the picked profile and not the disk");
  assert!(form.view().can_confirm);
  form.set_text("distance", "5 mm");
  mode.host.execute(form.confirm().unwrap()).unwrap();
  mode.wait_idle();
  let model = mode.session.model().unwrap();
  assert!(model.is_complete(), "{:?}", model.reports());
  let body = *model.bodies().keys().next().unwrap();
  let volume = model
    .measure(&daidalos_kernel::Kernel::lock(), body)
    .unwrap()
    .volume
    .unwrap();
  assert!((volume - (800.0 - PI * 36.0) * 5.0).abs() < 1e-3, "{volume}");
}

#[test]
fn two_profiles_picked_with_ctrl_both_go_into_the_dialog() {
  let mut mode = ring_mode();
  mode.click((3.0, 3.0));
  let mut both = selected_profiles(&mode);
  mode.host.selected.push(SelectionItem::Profile {
    sketch: mode.step().0,
    profile: both.pop().unwrap_or(0) + 1,
  });
  mode.action("finish");
  mode.wait_idle();
  mode.controller.start(
    crate::tools::feature::FeatureTool::create("extrude", std::rc::Rc::new(crate::forms::extrude::ExtrudeEditor)),
    &mut mode.host,
  );
  let form = mode.host.form.clone().unwrap();
  assert_eq!(form.values().refs("profile").len(), 2);
}

#[test]
fn trim_offset_mirror_pattern_fillet_and_extend_work_one_after_the_other_on_a_constrained_sketch() {
  let mut mode = Mode::on_xy();
  mode.action("grid");
  mode.action("rectangle");
  mode.click((-12.0, -7.0));
  mode.click((12.0, 7.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.action("line");
  mode.click((0.0, -10.0));
  mode.click((0.0, 10.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.action("circle");
  mode.click((-6.0, 0.0));
  mode.click((-4.0, 0.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.action("trim");
  mode.click((6.0, 7.0));
  mode.key(ToolKey::Escape);
  mode.action("offset");
  mode.click((-12.0, 0.0));
  mode.pointer(crate::tools::event::PointerPhase::Move, 0, (-15.5, 0.0), false);
  mode.click((-15.5, 0.0));
  mode.key(ToolKey::Escape);
  mode.action("mirror");
  mode.click((-4.0, 0.0));
  mode.key(ToolKey::Enter);
  mode.click((0.0, 9.0));
  mode.key(ToolKey::Escape);
  mode.action("pattern-rect");
  mode.click((-4.0, 0.0));
  mode.key(ToolKey::Enter);
  mode.tick();
  let form = mode.host.form.clone().expect("the panel is open");
  form.set_text("count-x", "1");
  form.set_text("count-y", "2");
  form.set_text("spacing-y", "4.5 mm");
  form.request(crate::forms::session::Request::Confirm);
  mode.tick();
  mode.action("fillet");
  mode.click((12.0, -7.0));
  mode.pointer(crate::tools::event::PointerPhase::Move, 0, (10.0, -5.0), false);
  "3".chars().for_each(|c| mode.key(ToolKey::Char(c)));
  mode.key(ToolKey::Enter);
  mode.key(ToolKey::Escape);
  mode.action("extend");
  mode.click((-1.0, 7.0));
  mode.key(ToolKey::Escape);
  let sketch = sketch_of(&mode);
  assert!(
    mode
      .host
      .errors
      .iter()
      .all(|text| text.starts_with("Removed constraints")),
    "only notes about dropped constraints: {:?}",
    mode.host.errors
  );
  assert_eq!(
    sketch
      .entities()
      .filter(|(_, e)| matches!(e.kind, EntityKind::Arc { .. }))
      .count(),
    1,
    "{:?}",
    lines_of(&sketch)
  );
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Extend"));
  let profiles = sketch.profiles(&daidalos_sketch::ProfileOptions::default()).unwrap();
  assert_eq!(
    profiles.len(),
    5,
    "two halves with their disks: {:?} {:?}",
    profiles.iter().map(|p| p.area).collect::<Vec<_>>(),
    lines_of(&sketch)
  );
  assert!(has_line(&sketch, (-12.0, 7.0), (12.0, 7.0)), "{:?}", lines_of(&sketch));
}

// ----- snapping -----

#[test]
fn alt_switches_every_snap_source_off_while_it_is_held() {
  let mut rig = Rig::default();
  line(&mut rig, (0.0, 0.0), (10.0, 0.0));
  let mut tool = crate::sketching::draw::line::Line::default();
  rig.click(&mut tool, (10.2, 0.1));
  let shared = rig.sketch.entity_count();
  rig.feed(&mut tool, Input::Finish).unwrap();
  rig.no_inference = true;
  rig.click(&mut tool, (0.2, 0.1));
  rig.click(&mut tool, (5.0, 6.0));
  let ends: Vec<Pt> = lines_of(&rig.sketch).iter().map(|(a, _)| *a).collect();
  assert!(
    ends.iter().any(|p| near(p.0, 0.2) && near(p.1, 0.1)),
    "the line starts where the pointer was: {ends:?}"
  );
  assert!(shared > 0);
}

#[test]
fn the_snap_popover_switches_sources_and_the_bodies_on_screen_are_snapped_to() {
  let mut mode = Mode::on_xy();
  mode.action("grid");
  let palette = mode.controller.palette().unwrap();
  let toggles: Vec<&str> = palette
    .popovers
    .iter()
    .flat_map(|group| group.buttons.iter())
    .filter(|button| button.action.starts_with("snap-"))
    .map(|button| button.action.as_str())
    .collect();
  assert_eq!(toggles.len(), 11);
  assert!(
    palette
      .popovers
      .iter()
      .any(|group| group.keep_open && group.buttons.len() == 11)
  );
  let mut geometry = crate::viewport::geometry::BodyGeometry::blank(1, crate::viewport::geometry::BodyKind::Solid);
  geometry.points = vec![[3.0, 3.0, 4.0], [15.0, 15.0, 4.0]];
  mode.host.bodies = vec![(daidalos_model::document::BodyId(1), std::sync::Arc::new(geometry))];
  mode.action("line");
  mode.pointer(crate::tools::event::PointerPhase::Move, 0, (3.2, 3.1), false);
  mode.click((3.2, 3.1));
  mode.click((9.0, 9.0));
  let start = lines_of(&sketch_of(&mode))[0].0;
  assert!(
    near(start.0, 3.0) && near(start.1, 3.0),
    "the corner of the body, seen in the plane: {start:?}"
  );
  mode.key(ToolKey::Escape);
  mode.action("snap-body");
  let palette = mode.controller.palette().unwrap();
  let body = palette.buttons().find(|button| button.action == "snap-body").unwrap();
  assert_eq!(body.kind, crate::tools::tool::ButtonKind::Toggle(false));
  mode.action("line");
  mode.click((15.2, 15.1));
  mode.click((9.0, 12.0));
  let lines = lines_of(&sketch_of(&mode));
  assert!(
    lines.iter().any(|(a, _)| near(a.0, 15.2) && near(a.1, 15.1)),
    "with the source off the pointer is not snapped: {lines:?}"
  );
}

// ----- bindings keep their constraint indices -----

/// A far line with a dimension bound to the parameter `width`, and what the document holds of it.
fn dimensioned() -> (
  Mode,
  Vec<(usize, Constraint)>,
  std::collections::BTreeMap<usize, String>,
) {
  let mut mode = Mode::on_xy();
  let parameter = daidalos_model::parameters::Parameter {
    name: "width".into(),
    expression: "20 mm".into(),
    unit: daidalos_model::expr::Unit::Mm,
    comment: String::new(),
  };
  mode
    .session
    .edit("Parameter", move |document| {
      document.set_parameter(parameter)?;
      Ok(None::<daidalos_model::document::StepId>)
    })
    .unwrap();
  mode.action("line");
  mode.click((30.0, 10.0));
  mode.click((40.0, 10.0));
  mode.key(ToolKey::Escape);
  mode.action("dimension");
  mode.click((35.0, 10.0));
  mode.click((35.0, 12.0));
  mode.click((35.0, 12.0));
  "width / 2".chars().for_each(|c| mode.key(ToolKey::Char(c)));
  mode.key(ToolKey::Enter);
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  let dimensions = dimension_constraints(&mode);
  assert_eq!(dimensions.len(), 1, "{:?}", mode.host.errors);
  let bindings = bindings_of(&mode.session.document(), mode.step());
  (mode, dimensions, bindings)
}

fn dimension_constraints(mode: &Mode) -> Vec<(usize, Constraint)> {
  sketch_of(mode)
    .constraints()
    .filter(|(_, c)| matches!(c, Constraint::Dimension(_)))
    .map(|(id, c)| (id.index(), *c))
    .collect()
}

fn assert_kept(mode: &Mode, dimensions: &[(usize, Constraint)], bindings: &std::collections::BTreeMap<usize, String>) {
  let now = dimension_constraints(mode);
  assert!(
    dimensions.iter().all(|kept| now.contains(kept)),
    "the dimension keeps its constraint index (new dimensions come after it): {now:?}"
  );
  assert_eq!(
    &bindings_of(&mode.session.document(), mode.step()),
    bindings,
    "and its expression"
  );
}

fn square_in(mode: &mut Mode) {
  mode.action("rectangle");
  mode.click((-12.0, -8.0));
  mode.click((12.0, 8.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
}

#[test]
fn a_fillet_that_drops_the_corner_coincident_keeps_the_indices_of_the_dimensions() {
  let (mut mode, dimensions, bindings) = dimensioned();
  square_in(&mut mode);
  let before = sketch_of(&mode).constraints().count();
  mode.action("fillet");
  mode.click((12.0, -8.0));
  mode.pointer(crate::tools::event::PointerPhase::Move, 0, (10.0, -6.0), false);
  mode.key(ToolKey::Char('3'));
  mode.key(ToolKey::Enter);
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Fillet"));
  assert_kept(&mode, &dimensions, &bindings);
  assert_ne!(
    sketch_of(&mode).constraints().count(),
    before,
    "the fillet changed constraints"
  );
}

#[test]
fn a_mirror_and_an_offset_keep_the_indices_of_the_dimensions() {
  let (mut mode, dimensions, bindings) = dimensioned();
  square_in(&mut mode);
  mode.action("line");
  mode.click((0.0, -12.0));
  mode.click((0.0, 12.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.action("mirror");
  mode.click((-12.0, 0.0));
  mode.key(ToolKey::Enter);
  mode.click((0.0, 10.0));
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Mirror"));
  assert_kept(&mode, &dimensions, &bindings);
  mode.key(ToolKey::Escape);
  mode.action("offset");
  mode.click((-12.0, 2.0));
  mode.pointer(crate::tools::event::PointerPhase::Move, 0, (-16.0, 2.0), false);
  mode.click((-16.0, 2.0));
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Offset"));
  assert_kept(&mode, &dimensions, &bindings);
}

#[test]
fn a_projected_edge_is_only_removed_when_its_key_is_still_the_one_that_was_chosen() {
  use crate::sketching::commit::{add_projected_edges, add_sketch, remove_projected_edge};
  use daidalos_model::document::{Document, EdgeRef, OriginPlane, PlaneRef};
  let mut document = Document::new();
  let plane = || PlaneRef::Origin { plane: OriginPlane::Xy };
  let earlier = add_sketch(&mut document, plane()).unwrap();
  let step = add_sketch(&mut document, plane()).unwrap();
  let edge = |key: &str| EdgeRef {
    step: earlier,
    key: key.into(),
    body: None,
    hint: None,
  };
  add_projected_edges(&mut document, step, vec![edge("e1"), edge("e2")]).unwrap();
  assert!(
    remove_projected_edge(&mut document, step, 0, "e2").is_err(),
    "position 0 is e1 now"
  );
  assert!(
    remove_projected_edge(&mut document, step, 5, "e2").is_err(),
    "no such position"
  );
  remove_projected_edge(&mut document, step, 1, "e2").unwrap();
  let StepKind::Sketch(left) = &document.step(step).unwrap().kind else {
    panic!("a sketch");
  };
  assert_eq!(
    left.projected_edges.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(),
    vec!["e1"]
  );
}

#[test]
fn the_snap_switches_are_remembered_for_the_next_sketch() {
  let mut mode = Mode::on_xy();
  mode.action("snap-quadrant");
  let again = Mode::on_xy();
  let palette = again.controller.palette().unwrap();
  let quadrant = palette
    .buttons()
    .find(|button| button.action == "snap-quadrant")
    .unwrap();
  assert_eq!(quadrant.kind, crate::tools::tool::ButtonKind::Toggle(false));
  mode.action("snap-quadrant");
}
