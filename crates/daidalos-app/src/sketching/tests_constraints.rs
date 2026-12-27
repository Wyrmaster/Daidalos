//! Tests of T-36 through the tool controller on a real session: constraint tools (select first or pick in order), the
//! refusals, dimensions with expressions and the rebuild when a parameter changes, glyphs, state colours, the status line and
//! dragging. Each change of the sketch is one undo step.

use daidalos_kernel::Kernel;
use daidalos_model::document::{Document, StepKind};
use daidalos_model::expr::Unit;
use daidalos_model::parameters::Parameter;
use daidalos_sketch::{Constraint, Dimension, EntityId, EntityKind, Orientation, Sketch};

use super::commit::{bindings_of, load};
use super::tests::{Mode, extrude_ring};
use crate::tools::event::{Modifiers, PointerPhase, ToolEvent, ToolKey};
use crate::tools::overlay::{GlyphKind, OverlayItem, Stroke};
use crate::tools::tool::{StatusTone, ToolState};

fn near(a: f64, b: f64) -> bool {
  (a - b).abs() < 1e-6
}

fn stored(mode: &Mode) -> Sketch {
  load(&mode.session.document(), mode.step()).unwrap().0
}

fn point_at(sketch: &Sketch, at: (f64, f64)) -> EntityId {
  sketch
    .entities()
    .map(|(id, _)| id)
    .find(|id| {
      matches!(sketch.entity(*id).map(|e| &e.kind), Ok(EntityKind::Point { .. }))
        && sketch.point(*id).is_ok_and(|p| near(p.0, at.0) && near(p.1, at.1))
    })
    .unwrap_or_else(|| panic!("no point at {at:?}"))
}

fn constraints_of(sketch: &Sketch, matcher: impl Fn(&Constraint) -> bool) -> usize {
  sketch.constraints().filter(|(_, c)| matcher(c)).count()
}

fn is_dimension(constraint: &Constraint) -> bool {
  matches!(constraint, Constraint::Dimension(_))
}

fn key(mode: &mut Mode, c: char) {
  mode.key(ToolKey::Char(c));
}

fn type_text(mode: &mut Mode, text: &str) {
  text.chars().for_each(|c| key(mode, c));
}

fn undo_label(mode: &Mode) -> Option<String> {
  mode.session.undo_label()
}

/// A 40 x 20 rectangle with its corner at the origin, and no tool active.
fn rectangle() -> Mode {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  mode.click((40.0, 20.0));
  mode.key(ToolKey::Escape);
  assert_eq!(mode.controller.palette().unwrap().active(), None);
  mode
}

/// A free line from (0, 30) to (10, 34) and no tool active.
fn free_line() -> Mode {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 30.0));
  mode.click((10.0, 34.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  assert_eq!(mode.controller.palette().unwrap().active(), None);
  mode
}

fn backdrop(mode: &Mode) -> Vec<OverlayItem> {
  mode.controller.backdrop().to_vec()
}

fn glyphs(mode: &Mode) -> Vec<(GlyphKind, Stroke)> {
  backdrop(mode)
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Glyph { glyph, stroke, .. } => Some((*glyph, *stroke)),
      _ => None,
    })
    .collect()
}

fn tags(mode: &Mode) -> Vec<String> {
  backdrop(mode)
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Tag { text, .. } => Some(text.clone()),
      _ => None,
    })
    .collect()
}

fn curve_strokes(mode: &Mode) -> Vec<Stroke> {
  backdrop(mode)
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Curve { stroke, .. } => Some(*stroke),
      _ => None,
    })
    .collect()
}

fn status(mode: &Mode) -> (String, StatusTone) {
  let status = mode.controller.status().expect("a status line");
  (status.text, status.tone)
}

fn last_error(mode: &Mode) -> String {
  mode.host.errors.last().cloned().unwrap_or_default()
}

// ----- constraint tools -----

#[test]
fn a_constraint_tool_applies_to_the_selection_as_one_undo_step() {
  let mut mode = free_line();
  mode.click((5.0, 32.0));
  assert_eq!(mode.host.selected.len(), 1);
  let before = undo_label(&mode);
  mode.action("horizontal");
  assert_eq!(undo_label(&mode).as_deref(), Some("Constrain: Horizontal"));
  let sketch = stored(&mode);
  assert_eq!(
    constraints_of(&sketch, |c| matches!(
      c,
      Constraint::Orientation(Orientation::Horizontal { .. })
    )),
    1
  );
  let ys: Vec<f64> = sketch
    .entities()
    .filter(|(_, e)| matches!(e.kind, EntityKind::Point { .. }))
    .map(|(id, _)| sketch.point(id).unwrap().1)
    .collect();
  assert!(near(ys[0], ys[1]), "the line is horizontal now: {ys:?}");
  assert_eq!(
    mode.controller.palette().unwrap().active(),
    None,
    "the tool is not left active"
  );
  mode.session.undo();
  assert_eq!(undo_label(&mode), before, "one undo step undoes it");
}

#[test]
fn a_constraint_tool_can_be_pressed_first_and_then_picks_entities_in_order() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 0.0));
  mode.click((10.0, 3.0));
  mode.key(ToolKey::Escape);
  mode.click((20.0, 0.0));
  mode.click((30.0, 9.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.action("parallel");
  assert_eq!(mode.controller.palette().unwrap().active().as_deref(), Some("parallel"));
  mode.click((5.0, 1.5));
  assert_eq!(
    undo_label(&mode).as_deref(),
    Some("Sketch: Line"),
    "one line is not enough"
  );
  mode.click((25.0, 4.5));
  assert_eq!(undo_label(&mode).as_deref(), Some("Constrain: Parallel"));
  assert_eq!(
    constraints_of(&stored(&mode), |c| matches!(
      c,
      Constraint::Orientation(Orientation::Parallel { .. })
    )),
    1
  );
  assert_eq!(
    mode.controller.palette().unwrap().active().as_deref(),
    Some("parallel"),
    "the tool stays for the next pair"
  );
  mode.key(ToolKey::Escape);
  assert_eq!(mode.controller.palette().unwrap().active(), None);
}

#[test]
fn a_selection_that_does_not_fit_shows_what_the_tool_needs_and_changes_nothing() {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((50.0, 50.0));
  mode.click((55.0, 50.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.click((55.0, 50.0));
  let before = undo_label(&mode);
  mode.action("parallel");
  assert_eq!(last_error(&mode), "Parallel needs two lines.");
  assert_eq!(undo_label(&mode), before);
  assert_eq!(mode.controller.palette().unwrap().active(), None);
  assert_eq!(mode.host.selected.len(), 1, "the selection stays");
}

#[test]
fn a_redundant_constraint_is_refused_naming_it_and_the_undo_stack_is_untouched() {
  let mut mode = free_line();
  mode.click((5.0, 32.0));
  mode.action("horizontal");
  let label = undo_label(&mode);
  let (y0, y1) = {
    let sketch = stored(&mode);
    let ys: Vec<f64> = sketch
      .entities()
      .filter(|(_, e)| matches!(e.kind, EntityKind::Point { .. }))
      .map(|(id, _)| sketch.point(id).unwrap().1)
      .collect();
    (ys[0], ys[1])
  };
  mode.click((5.0, (y0 + y1) / 2.0));
  mode.action("horizontal");
  assert!(
    last_error(&mode).starts_with("Redundant: Horizontal"),
    "{}",
    last_error(&mode)
  );
  assert_eq!(undo_label(&mode), label);
  assert_eq!(stored(&mode).constraint_count(), 1);
}

#[test]
fn constraints_that_only_a_collapsed_line_meets_are_refused() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 0.0));
  mode.click((10.0, 3.0));
  mode.key(ToolKey::Escape);
  mode.click((20.0, 0.0));
  mode.click((30.0, 9.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.action("parallel");
  mode.click((5.0, 1.5));
  mode.click((25.0, 4.5));
  let label = undo_label(&mode);
  mode.action("perpendicular");
  mode.click((5.0, 1.5));
  mode.click((25.0, 4.5));
  assert!(last_error(&mode).starts_with("Conflict:"), "{}", last_error(&mode));
  assert_eq!(undo_label(&mode), label);
}

#[test]
fn fix_pins_a_picked_corner_and_the_shortcut_keys_start_the_tools() {
  let mut mode = rectangle();
  mode.click((0.0, 0.0));
  key(&mut mode, 'F');
  assert_eq!(undo_label(&mode).as_deref(), Some("Constrain: Fix"));
  assert_eq!(
    constraints_of(&stored(&mode), |c| matches!(
      c,
      Constraint::Position(daidalos_sketch::Position::Fix { .. })
    )),
    1
  );
  key(&mut mode, 'H');
  assert_eq!(
    mode.controller.palette().unwrap().active().as_deref(),
    Some("horizontal")
  );
  mode.key(ToolKey::Escape);
  key(&mut mode, 'd');
  assert_eq!(
    mode.controller.palette().unwrap().active().as_deref(),
    Some("dimension")
  );
}

// ----- glyphs -----

#[test]
fn every_constraint_has_a_glyph_that_can_be_hidden_selected_and_deleted() {
  let mut mode = free_line();
  mode.click((5.0, 32.0));
  mode.action("horizontal");
  assert_eq!(glyphs(&mode), vec![(GlyphKind::Horizontal, Stroke::Dimension)]);
  mode.action("glyphs");
  assert!(glyphs(&mode).is_empty(), "the symbols are hidden");
  mode.action("glyphs");
  assert_eq!(glyphs(&mode).len(), 1);
  let sketch = stored(&mode);
  let ys: Vec<f64> = sketch
    .entities()
    .filter(|(_, e)| matches!(e.kind, EntityKind::Point { .. }))
    .map(|(id, _)| sketch.point(id).unwrap().1)
    .collect();
  // The glyph stands 15 pixels (1.5 mm here) above the middle of the line.
  mode.click((5.0, ys[0] + 1.5));
  assert_eq!(
    glyphs(&mode),
    vec![(GlyphKind::Horizontal, Stroke::Selected)],
    "a click on the glyph selects it"
  );
  let label = undo_label(&mode);
  mode.key(ToolKey::Delete);
  assert_eq!(undo_label(&mode).as_deref(), Some("Sketch: Delete constraint"));
  assert_eq!(stored(&mode).constraint_count(), 0);
  assert!(glyphs(&mode).is_empty());
  mode.session.undo();
  assert_eq!(undo_label(&mode), label, "one undo step");
}

#[test]
fn hovering_a_glyph_highlights_what_it_constrains() {
  let mut mode = free_line();
  mode.click((5.0, 32.0));
  mode.action("horizontal");
  mode.pointer(PointerPhase::Move, 0, (-50.0, -50.0), false);
  let plain = curve_strokes(&mode);
  let sketch = stored(&mode);
  let y = sketch.point(point_at_any(&sketch)).unwrap().1;
  mode.pointer(PointerPhase::Move, 0, (5.0, y + 1.5), false);
  let hovered = curve_strokes(&mode);
  assert_ne!(plain, hovered);
  assert!(hovered.contains(&Stroke::Hover), "{hovered:?}");
}

fn point_at_any(sketch: &Sketch) -> EntityId {
  sketch
    .entities()
    .find(|(_, e)| matches!(e.kind, EntityKind::Point { .. }))
    .map(|(id, _)| id)
    .unwrap()
}

// ----- dimensions -----

/// Dimensions the line from (a) to (b) with the typed text: click the line, click the empty place for the label, type, Enter.
fn dimension_line(mode: &mut Mode, on_line: (f64, f64), label: (f64, f64), text: &str) {
  mode.action("dimension");
  mode.click(on_line);
  mode.click(label);
  mode.click(label);
  type_text(mode, text);
  mode.key(ToolKey::Enter);
}

#[test]
fn a_dimension_is_added_with_its_value_as_one_undo_step_and_shows_its_label() {
  let mut mode = rectangle();
  dimension_line(&mut mode, (20.0, 0.0), (20.0, -6.0), "55");
  assert_eq!(undo_label(&mode).as_deref(), Some("Dimension: Length"));
  let sketch = stored(&mode);
  assert!(
    constraints_of(
      &sketch,
      |c| matches!(c, Constraint::Dimension(Dimension::Length { value, .. }) if near(*value, 55.0))
    ) == 1
  );
  assert!(sketch.max_residual() < 1e-9, "the rectangle grew to the length");
  assert!(tags(&mode).contains(&"55 mm".to_string()), "{:?}", tags(&mode));
  assert!(
    bindings_of(&mode.session.document(), mode.step()).is_empty(),
    "a plain number has no expression"
  );
  assert_eq!(
    mode.controller.palette().unwrap().active().as_deref(),
    Some("dimension"),
    "ready for the next one"
  );
}

#[test]
fn a_dimension_typed_as_an_expression_keeps_it_and_follows_the_parameter() {
  let mut mode = rectangle();
  mode
    .session
    .edit("Parameter", |document: &mut Document| {
      document
        .set_parameter(Parameter {
          name: "width".into(),
          expression: "40 mm".into(),
          unit: Unit::Mm,
          comment: String::new(),
        })
        .map_err(Into::into)
    })
    .unwrap();
  mode.click((0.0, 0.0));
  key(&mut mode, 'F');
  dimension_line(&mut mode, (20.0, 0.0), (20.0, -6.0), "width / 2");
  assert_eq!(undo_label(&mode).as_deref(), Some("Dimension: Length"));
  let bindings = bindings_of(&mode.session.document(), mode.step());
  assert_eq!(
    bindings.values().map(String::as_str).collect::<Vec<_>>(),
    vec!["width / 2"]
  );
  assert!(tags(&mode).contains(&"fx 20 mm".to_string()), "{:?}", tags(&mode));
  dimension_line(&mut mode, (20.0, 10.0), (26.0, 10.0), "10");
  mode.action("finish");
  mode.wait_idle();
  let area = |mode: &Mode| {
    let model = mode.session.model().unwrap();
    model.sketch_output(mode.step()).unwrap().profiles[0].area
  };
  assert!(near(area(&mode), 20.0 * 10.0), "{}", area(&mode));
  let profile = mode
    .session
    .model()
    .unwrap()
    .sketch_output(mode.step())
    .unwrap()
    .profiles[0]
    .id
    .value();
  let body = extrude_ring(&mode, profile);
  mode.wait_idle();
  let volume = |mode: &Mode| {
    let model = mode.session.model().unwrap();
    model.measure(&Kernel::lock(), body).unwrap().volume.unwrap()
  };
  assert!((volume(&mode) - 20.0 * 10.0 * 5.0).abs() < 1e-3, "{}", volume(&mode));
  mode
    .session
    .edit("Parameter", |document: &mut Document| {
      document
        .set_parameter(Parameter {
          name: "width".into(),
          expression: "100 mm".into(),
          unit: Unit::Mm,
          comment: String::new(),
        })
        .map_err(Into::into)
    })
    .unwrap();
  mode.wait_idle();
  assert!(
    near(area(&mode), 50.0 * 10.0),
    "the parameter changed the profile: {}",
    area(&mode)
  );
  assert!(
    (volume(&mode) - 50.0 * 10.0 * 5.0).abs() < 1e-3,
    "and the volume: {}",
    volume(&mode)
  );
}

#[test]
fn a_parameter_that_changes_while_the_sketch_is_open_moves_the_working_sketch() {
  let mut mode = rectangle();
  mode
    .session
    .edit("Parameter", |document: &mut Document| {
      document
        .set_parameter(Parameter {
          name: "w".into(),
          expression: "40 mm".into(),
          unit: Unit::Mm,
          comment: String::new(),
        })
        .map_err(Into::into)
    })
    .unwrap();
  mode.click((0.0, 0.0));
  key(&mut mode, 'F');
  dimension_line(&mut mode, (20.0, 0.0), (20.0, -6.0), "w");
  mode
    .session
    .edit("Parameter", |document: &mut Document| {
      document
        .set_parameter(Parameter {
          name: "w".into(),
          expression: "60 mm".into(),
          unit: Unit::Mm,
          comment: String::new(),
        })
        .map_err(Into::into)
    })
    .unwrap();
  mode.tick();
  assert!(tags(&mode).contains(&"fx 60 mm".to_string()), "{:?}", tags(&mode));
}

#[test]
fn a_dimension_that_contradicts_the_sketch_is_refused_and_a_repeated_one_is_redundant() {
  let mut mode = rectangle();
  mode.click((0.0, 0.0));
  key(&mut mode, 'F');
  dimension_line(&mut mode, (20.0, 0.0), (20.0, -6.0), "40");
  let label = undo_label(&mode);
  dimension_line(&mut mode, (20.0, 0.0), (20.0, -10.0), "55");
  assert!(last_error(&mode).starts_with("Conflict: "), "{}", last_error(&mode));
  assert!(last_error(&mode).contains("Length 40 mm") && last_error(&mode).contains("Length 55 mm"));
  assert_eq!(undo_label(&mode), label);
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  let (text, tone) = status(&mode);
  assert_ne!(
    tone,
    StatusTone::Bad,
    "the refused dimension left no conflict behind: {text}"
  );
}

#[test]
fn a_dimension_is_edited_by_selecting_it_and_pressing_enter_or_by_a_double_click() {
  let mut mode = rectangle();
  mode.click((0.0, 0.0));
  key(&mut mode, 'F');
  dimension_line(&mut mode, (20.0, 0.0), (20.0, -6.0), "40");
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.click((20.0, -6.0));
  mode.key(ToolKey::Enter);
  type_text(&mut mode, "30");
  mode.key(ToolKey::Enter);
  assert_eq!(undo_label(&mode).as_deref(), Some("Dimension: Length"));
  let sketch = stored(&mode);
  assert!(
    near(sketch.point(point_at(&sketch, (30.0, 0.0))).unwrap().0, 30.0),
    "the corner moved to 30"
  );
  assert_eq!(
    constraints_of(&sketch, is_dimension),
    1,
    "the dimension was changed, not added"
  );
  assert_eq!(
    mode.controller.palette().unwrap().active(),
    None,
    "an edit ends the tool"
  );
  let event = ToolEvent::Pointer {
    phase: PointerPhase::Press,
    button: 1,
    clicks: 2,
    at: glam::Vec2::new(150.0, 60.0),
    sketch: Some((15.0, -6.0)),
    dragged: false,
    modifiers: Modifiers::default(),
  };
  mode.controller.event(&event, &mut mode.host);
  type_text(&mut mode, "35");
  mode.key(ToolKey::Enter);
  let sketch = stored(&mode);
  assert!(
    near(sketch.point(point_at(&sketch, (35.0, 0.0))).unwrap().0, 35.0),
    "the double click edited it too"
  );
}

#[test]
fn an_expression_typed_while_drawing_is_kept_with_the_dimension() {
  let mut mode = Mode::on_xy();
  mode
    .session
    .edit("Parameter", |document: &mut Document| {
      document
        .set_parameter(Parameter {
          name: "width".into(),
          expression: "40 mm".into(),
          unit: Unit::Mm,
          comment: String::new(),
        })
        .map_err(Into::into)
    })
    .unwrap();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  mode.pointer(PointerPhase::Move, 0, (10.0, 10.0), false);
  type_text(&mut mode, "(width)");
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "20");
  mode.key(ToolKey::Enter);
  let bindings = bindings_of(&mode.session.document(), mode.step());
  assert_eq!(
    bindings.values().map(String::as_str).collect::<Vec<_>>(),
    vec!["(width)"],
    "only the width is an expression"
  );
  let step = mode.session.document().step(mode.step()).cloned().unwrap();
  let StepKind::Sketch(step) = &step.kind else { panic!() };
  assert_eq!(step.bindings.len(), 1);
  mode
    .session
    .edit("Parameter", |document: &mut Document| {
      document
        .set_parameter(Parameter {
          name: "width".into(),
          expression: "70 mm".into(),
          unit: Unit::Mm,
          comment: String::new(),
        })
        .map_err(Into::into)
    })
    .unwrap();
  mode.wait_idle();
  let model = mode.session.model().unwrap();
  let area = model.sketch_output(mode.step()).unwrap().profiles[0].area;
  assert!(
    near(area, 70.0 * 20.0),
    "the typed expression drives the sketch: {area}"
  );
}

// ----- state colours and the status line -----

#[test]
fn the_status_line_counts_degrees_of_freedom_and_turns_to_fully_constrained() {
  let mut mode = rectangle();
  assert_eq!(status(&mode), ("4 degrees of freedom".to_string(), StatusTone::Neutral));
  assert!(
    curve_strokes(&mode).iter().all(|s| *s == Stroke::Active),
    "under-constrained: the plain blue"
  );
  mode.click((0.0, 0.0));
  key(&mut mode, 'F');
  assert_eq!(status(&mode).0, "2 degrees of freedom");
  dimension_line(&mut mode, (20.0, 0.0), (20.0, -6.0), "40");
  assert_eq!(status(&mode).0, "1 degree of freedom");
  dimension_line(&mut mode, (40.0, 10.0), (46.0, 10.0), "20");
  assert_eq!(status(&mode), ("Fully constrained".to_string(), StatusTone::Good));
  let strokes = curve_strokes(&mode);
  assert_eq!(
    strokes.iter().filter(|s| **s == Stroke::Fixed).count(),
    4,
    "{strokes:?}"
  );
  assert!(!mode.controller.status().unwrap().clickable);
}

#[test]
fn a_conflict_is_red_in_the_status_line_and_a_click_on_it_selects_the_constraints() {
  // A conflict cannot be made through the tools, which refuse it; a file or an older version can hold one.
  let mut mode = rectangle();
  let mut sketch = stored(&mode);
  let line = sketch
    .entities()
    .find(|(_, e)| matches!(e.kind, EntityKind::Line { .. }))
    .map(|(id, _)| id)
    .unwrap();
  sketch.add_constraint(Dimension::Length { line, value: 40.0 }).unwrap();
  sketch.add_constraint(Dimension::Length { line, value: 55.0 }).unwrap();
  let (step, data) = (mode.step(), sketch.to_data());
  mode
    .session
    .edit("Conflict", |document| {
      super::commit::set_sketch_data(document, step, data)
    })
    .unwrap();
  mode.tick();
  let (text, tone) = status(&mode);
  assert!(
    text.starts_with("Conflict: Length 40 mm") && text.ends_with("(click to select)"),
    "{text}"
  );
  assert_eq!(tone, StatusTone::Bad);
  assert!(mode.controller.status().unwrap().clickable);
  assert!(
    curve_strokes(&mode).contains(&Stroke::Conflict),
    "{:?}",
    curve_strokes(&mode)
  );
  let before = mode.host.selected.len();
  mode.action("status");
  assert_eq!(
    mode.host.selected.len(),
    before,
    "constraints are no viewport selection"
  );
  assert!(
    glyphs(&mode).iter().all(|(_, stroke)| *stroke != Stroke::Selected),
    "the glyphs of the rectangle are not part of the conflict"
  );
  let selected = backdrop(&mode)
    .iter()
    .filter(|item| {
      matches!(
        item,
        OverlayItem::Polyline {
          stroke: Stroke::Selected,
          ..
        }
      )
    })
    .count();
  assert!(selected > 0, "the offending dimensions are highlighted");
}

// ----- dragging -----

#[test]
fn dragging_a_corner_follows_the_pointer_live_and_is_stored_once_on_release() {
  let mut mode = rectangle();
  let label = undo_label(&mode);
  mode.pointer(PointerPhase::Move, 0, (40.0, 20.0), false);
  mode.pointer(PointerPhase::Press, 1, (40.0, 20.0), false);
  mode.pointer(PointerPhase::Move, 0, (50.0, 30.0), true);
  assert_eq!(undo_label(&mode), label, "nothing is stored while the button is down");
  assert!(
    backdrop(&mode).iter().any(|item| matches!(item, OverlayItem::Curve { points, .. } if points.iter().any(|p| near(p.0, 50.0) && near(p.1, 30.0)))),
    "the overlay follows the pointer"
  );
  mode.pointer(PointerPhase::Move, 0, (52.0, 33.0), true);
  mode.pointer(PointerPhase::Release, 1, (52.0, 33.0), true);
  assert_eq!(undo_label(&mode).as_deref(), Some("Sketch: Drag"));
  let sketch = stored(&mode);
  let corner = point_at(&sketch, (52.0, 33.0));
  assert!(near(sketch.point(corner).unwrap().0, 52.0));
  assert!(
    sketch.max_residual() < 1e-9,
    "the horizontal and vertical constraints still hold"
  );
  mode.session.undo();
  assert_eq!(undo_label(&mode), label, "one undo step");
}

#[test]
fn a_pinned_corner_cannot_be_dragged_and_leaves_no_undo_step() {
  let mut mode = rectangle();
  mode.click((0.0, 0.0));
  key(&mut mode, 'F');
  let label = undo_label(&mode);
  mode.pointer(PointerPhase::Press, 1, (0.0, 0.0), false);
  mode.pointer(PointerPhase::Move, 0, (-9.0, -9.0), true);
  mode.pointer(PointerPhase::Release, 1, (-9.0, -9.0), true);
  assert_eq!(undo_label(&mode), label);
  let sketch = stored(&mode);
  point_at(&sketch, (0.0, 0.0));
  assert_eq!(mode.controller.state(), Some(ToolState::Active));
}

#[test]
fn a_free_point_and_a_whole_line_can_be_dragged() {
  let mut mode = free_line();
  mode.pointer(PointerPhase::Press, 1, (5.0, 32.0), false);
  mode.pointer(PointerPhase::Move, 0, (8.0, 40.0), true);
  mode.pointer(PointerPhase::Release, 1, (8.0, 40.0), true);
  let sketch = stored(&mode);
  point_at(&sketch, (3.0, 38.0));
  point_at(&sketch, (13.0, 42.0));
}

#[test]
fn a_tangent_circle_slides_along_its_line_when_it_is_dragged() {
  let mut mode = Mode::on_xy();
  mode.action("grid");
  mode.action("rectangle");
  mode.click((-15.0, -10.0));
  mode.click((15.0, 10.0));
  mode.key(ToolKey::Escape);
  mode.click((-15.0, -10.0));
  key(&mut mode, 'F');
  dimension_line(&mut mode, (0.0, -10.0), (0.0, -16.0), "30");
  dimension_line(&mut mode, (15.0, 0.0), (21.0, 0.0), "20");
  mode.key(ToolKey::Escape);
  mode.action("circle");
  mode.click((28.0, 0.0));
  type_text(&mut mode, "5");
  mode.key(ToolKey::Enter);
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.action("tangent");
  mode.click((33.0, 0.0));
  mode.click((15.0, 6.0));
  mode.key(ToolKey::Escape);
  assert_eq!(undo_label(&mode).as_deref(), Some("Constrain: Tangent"));
  mode.pointer(PointerPhase::Move, 0, (25.0, 0.0), false);
  mode.pointer(PointerPhase::Press, 1, (25.0, 0.0), false);
  mode.pointer(PointerPhase::Move, 0, (25.0, 4.0), true);
  mode.pointer(PointerPhase::Move, 0, (25.0, 8.0), true);
  mode.pointer(PointerPhase::Release, 1, (25.0, 8.0), true);
  assert_eq!(undo_label(&mode).as_deref(), Some("Sketch: Drag"));
  let sketch = stored(&mode);
  let (x, y) = sketch
    .entities()
    .find_map(|(_, e)| match e.kind {
      EntityKind::Circle { center, .. } => sketch.point(center).ok(),
      _ => None,
    })
    .unwrap();
  assert!(near(x, 20.0) && (y - 8.0).abs() < 0.2, "{x} {y}");
}

// ----- review follow-ups -----

/// A staircase of `n` lines (horizontal, vertical, ...) with a length for each: 2 n constraints on one chain.
fn staircase(n: usize) -> Sketch {
  let mut sketch = Sketch::new();
  let (mut x, mut y) = (0.0, 0.0);
  let mut last = sketch.add_point(x, y).unwrap();
  for index in 0..n {
    if index % 2 == 0 {
      x += 2.0;
    } else {
      y += 2.0;
    }
    let next = sketch.add_point(x, y).unwrap();
    let line = sketch.add_line(last, next).unwrap();
    let orientation = if index % 2 == 0 {
      Orientation::Horizontal { a: line, b: None }
    } else {
      Orientation::Vertical { a: line, b: None }
    };
    sketch.add_constraint(orientation).unwrap();
    sketch.add_constraint(Dimension::Length { line, value: 2.0 }).unwrap();
    last = next;
  }
  sketch
}

fn load_sketch(mode: &mut Mode, sketch: &Sketch) {
  let (step, data) = (mode.step(), sketch.to_data());
  mode
    .session
    .edit("Big sketch", move |document| {
      super::commit::set_sketch_data(document, step, data).map(|()| Some(step))
    })
    .unwrap();
  mode.tick();
}

#[test]
fn escape_cancels_a_drag_and_the_release_that_follows_changes_nothing() {
  let mut mode = rectangle();
  let label = undo_label(&mode);
  let before = stored(&mode).to_data();
  mode.pointer(PointerPhase::Move, 0, (40.0, 20.0), false);
  mode.pointer(PointerPhase::Press, 1, (40.0, 20.0), false);
  mode.pointer(PointerPhase::Move, 0, (50.0, 30.0), true);
  assert!(
    backdrop(&mode)
      .iter()
      .any(|item| matches!(item, OverlayItem::Curve { points, .. } if points.iter().any(|p| near(p.0, 50.0)))),
    "the drag was live"
  );
  mode.key(ToolKey::Escape);
  assert!(
    backdrop(&mode)
      .iter()
      .all(|item| !matches!(item, OverlayItem::Curve { points, .. } if points.iter().any(|p| near(p.0, 50.0)))),
    "the overlay is back at the start"
  );
  mode.pointer(PointerPhase::Move, 0, (55.0, 35.0), true);
  mode.pointer(PointerPhase::Release, 1, (55.0, 35.0), true);
  assert_eq!(undo_label(&mode), label, "nothing was stored");
  assert_eq!(stored(&mode).to_data(), before);
  assert_eq!(
    mode.controller.state(),
    Some(ToolState::Active),
    "and Escape did not leave the sketch"
  );
  // The next drag works as before.
  mode.pointer(PointerPhase::Press, 1, (40.0, 20.0), false);
  mode.pointer(PointerPhase::Move, 0, (44.0, 24.0), true);
  mode.pointer(PointerPhase::Release, 1, (44.0, 24.0), true);
  assert_eq!(undo_label(&mode).as_deref(), Some("Sketch: Drag"));
}

#[test]
fn a_pointer_move_while_dragging_a_long_chain_stays_within_a_small_budget() {
  let mut mode = Mode::on_xy();
  let chain = staircase(150);
  load_sketch(&mut mode, &chain);
  let end = chain
    .entities()
    .filter(|(_, e)| matches!(e.kind, EntityKind::Point { .. }))
    .map(|(id, _)| chain.point(id).unwrap())
    .last()
    .unwrap();
  mode.pointer(PointerPhase::Press, 1, end, false);
  let mut worst = std::time::Duration::ZERO;
  for step in 1..=10 {
    let target = (end.0 + f64::from(step), end.1 + f64::from(step));
    let started = std::time::Instant::now();
    mode.pointer(PointerPhase::Move, 0, target, true);
    worst = worst.max(started.elapsed());
  }
  // 50 ms of solving per move; this is a debug build and the rest of the move (overlay of 150 lines) comes on top.
  assert!(worst < std::time::Duration::from_millis(400), "{worst:?}");
  mode.pointer(PointerPhase::Release, 1, end, true);
  assert!(
    stored(&mode).max_residual() < 1e-6,
    "the release leaves a solved sketch"
  );
}

#[test]
fn glyphs_and_dimensions_are_hit_where_they_are_drawn_in_a_turned_view() {
  let mut mode = free_line();
  mode.click((5.0, 32.0));
  mode.action("horizontal");
  // A view that is turned a quarter: pixel x is the sketch y and pixel y is the sketch x.
  mode.host.projection = Some(|p| glam::Vec2::new(p.y * 10.0, p.x * 10.0));
  let sketch = stored(&mode);
  let (y, x) = (sketch.point(point_at_any(&sketch)).unwrap().1, 5.0);
  let glyph_pixel = glam::Vec2::new(y as f32 * 10.0, x as f32 * 10.0 - 15.0);
  let press = |pixel: glam::Vec2, sketch: (f64, f64)| ToolEvent::Pointer {
    phase: PointerPhase::Press,
    button: 1,
    clicks: 1,
    at: pixel,
    sketch: Some(sketch),
    dragged: false,
    modifiers: Modifiers::default(),
  };
  // The sketch coordinates given are far from everything: only the pixel can find the glyph.
  mode
    .controller
    .event(&press(glyph_pixel, (200.0, 200.0)), &mut mode.host);
  assert_eq!(glyphs(&mode), vec![(GlyphKind::Horizontal, Stroke::Selected)]);
  mode
    .controller
    .event(&press(glam::Vec2::new(0.0, 0.0), (200.0, 200.0)), &mut mode.host);
  assert_eq!(
    glyphs(&mode),
    vec![(GlyphKind::Horizontal, Stroke::Dimension)],
    "a pixel elsewhere hits nothing"
  );
}

#[test]
fn the_dimension_shapes_of_a_sketch_with_300_constraints_are_built_once() {
  let mut mode = Mode::on_xy();
  load_sketch(&mut mode, &staircase(150));
  mode.action("line");
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.tick();
  let builds = mode.controller.layout_builds();
  assert!(builds >= 150, "one layout per dimension: {builds}");
  let backdrop_builds = mode.controller.backdrop_builds();
  for index in 0..60 {
    mode.pointer(
      PointerPhase::Move,
      0,
      (f64::from(index) * 0.7, f64::from(index) * 0.4),
      false,
    );
    mode.tick();
  }
  assert_eq!(
    mode.controller.layout_builds(),
    builds,
    "pointer moves and hovers reuse the shapes"
  );
  assert!(mode.controller.backdrop_builds() >= backdrop_builds);
  mode.click((2.0, 0.0));
  assert_eq!(mode.controller.layout_builds(), builds, "a selection does too");
}

#[test]
fn fixing_a_line_with_one_pinned_end_pins_the_other_end_only_and_then_says_it_is_done() {
  let mut mode = free_line();
  mode.click((0.0, 30.0));
  key(&mut mode, 'F');
  let fixes = |mode: &Mode| {
    constraints_of(&stored(mode), |c| {
      matches!(c, Constraint::Position(daidalos_sketch::Position::Fix { .. }))
    })
  };
  assert_eq!(fixes(&mode), 1);
  mode.click((5.0, 32.0));
  key(&mut mode, 'F');
  assert_eq!(
    fixes(&mode),
    2,
    "the line had one pinned end; the other one was added: {:?}",
    mode.host.errors
  );
  assert_eq!(undo_label(&mode).as_deref(), Some("Constrain: Fix"));
  mode.click((5.0, 32.0));
  key(&mut mode, 'F');
  assert_eq!(last_error(&mode), "Everything that was picked is fixed already.");
  assert_eq!(fixes(&mode), 2);
}

#[test]
fn a_refused_constraint_selects_the_constraints_it_clashes_with_and_the_hint_says_why() {
  let mut mode = free_line();
  mode.click((5.0, 32.0));
  mode.action("horizontal");
  let sketch = stored(&mode);
  let y = sketch.point(point_at_any(&sketch)).unwrap().1;
  mode.click((5.0, y));
  mode.action("horizontal");
  assert!(last_error(&mode).starts_with("Redundant:"));
  assert!(
    mode
      .host
      .hints
      .last()
      .cloned()
      .unwrap_or_default()
      .starts_with("Redundant:"),
    "the hint names them: {}",
    mode.host.hints.last().cloned().unwrap_or_default()
  );
  assert_eq!(
    glyphs(&mode),
    vec![(GlyphKind::Horizontal, Stroke::Selected)],
    "the constraint it repeats is highlighted"
  );
  mode.click((60.0, 60.0));
  assert!(
    !mode
      .host
      .hints
      .last()
      .cloned()
      .unwrap_or_default()
      .starts_with("Redundant:"),
    "the next click ends the notice"
  );
}
