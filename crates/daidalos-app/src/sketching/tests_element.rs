//! Tests of T-144 and T-145 through the tool controller: the text boxes of the typed sizes while drawing (circle with radius
//! and diameter, Tab and Shift+Tab, the cursor) and of a selected circle, rectangle or line (Tab, typing, Enter as one undo
//! step, constraints that refuse).

use daidalos_sketch::{Constraint, Dimension, EntityId, EntityKind, Sketch};

use super::commit::load;
use super::numeric::text_of;
use super::tests::Mode;
use crate::tools::event::ToolKey;
use crate::tools::overlay::{FieldBox, FieldState, OverlayItem};

fn near(a: f64, b: f64) -> bool {
  (a - b).abs() < 1e-6
}

fn type_text(mode: &mut Mode, text: &str) {
  text.chars().for_each(|c| mode.key(ToolKey::Char(c)));
}

fn stored(mode: &Mode) -> Sketch {
  load(&mode.session.document(), mode.step()).unwrap().0
}

/// The boxes the overlay shows now and whether the cursor is on.
fn boxes(mode: &Mode) -> Option<(Vec<FieldBox>, bool)> {
  mode.controller.overlay().into_iter().find_map(|item| match item {
    OverlayItem::Fields { boxes, cursor, .. } => Some((boxes, cursor)),
    _ => None,
  })
}

fn shown(mode: &Mode) -> String {
  boxes(mode).map(|(boxes, _)| text_of(&boxes)).unwrap_or_default()
}

fn find(sketch: &Sketch, matcher: impl Fn(&EntityKind) -> bool) -> EntityId {
  sketch
    .entities()
    .find(|(_, entity)| matcher(&entity.kind))
    .map(|(id, _)| id)
    .expect("an entity of that kind")
}

fn radius_of(sketch: &Sketch) -> f64 {
  sketch
    .radius(find(sketch, |kind| matches!(kind, EntityKind::Circle { .. })))
    .unwrap()
}

fn dimensions(sketch: &Sketch) -> Vec<Dimension> {
  sketch
    .constraints()
    .filter_map(|(_, constraint)| match constraint {
      Constraint::Dimension(dimension) => Some(*dimension),
      _ => None,
    })
    .collect()
}

/// A circle of radius 5 around the origin, nothing selected, no tool active.
fn circle() -> Mode {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((0.0, 0.0));
  mode.click((5.0, 0.0));
  mode.key(ToolKey::Escape);
  assert_eq!(mode.controller.palette().unwrap().active(), None);
  mode
}

/// A rectangle 40 x 20 with its corner at the origin, no tool active.
fn rectangle() -> Mode {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  mode.click((40.0, 20.0));
  mode.key(ToolKey::Escape);
  mode
}

fn move_to(mode: &mut Mode, at: (f64, f64)) {
  mode.pointer(crate::tools::event::PointerPhase::Move, 0, at, false);
}

#[test]
fn a_circle_has_radius_and_diameter_boxes_that_follow_each_other() {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((0.0, 0.0));
  move_to(&mut mode, (3.0, 0.0));
  assert_eq!(shown(&mode), "Radius: 3 mm   Diameter: 6 mm");
  let (fields, _) = boxes(&mode).unwrap();
  assert!(fields[0].active && !fields[1].active, "typing needs no click first");
  type_text(&mut mode, "5");
  assert_eq!(shown(&mode), "Radius: 5|   Diameter: 10 mm", "the other box follows");
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "7");
  assert_eq!(
    shown(&mode),
    "Radius: 3.5 mm   Diameter: 7|",
    "typing in the other box replaces the first one"
  );
  mode.key(ToolKey::Enter);
  let sketch = stored(&mode);
  assert!(near(radius_of(&sketch), 3.5));
  assert!(matches!(dimensions(&sketch)[..], [Dimension::Diameter { value, .. }] if near(value, 7.0)));
}

#[test]
fn tab_and_shift_tab_wrap_around_the_boxes_even_before_anything_is_typed() {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  move_to(&mut mode, (6.0, 4.0));
  let active = |mode: &Mode| boxes(mode).unwrap().0.iter().position(|field| field.active).unwrap();
  assert_eq!(active(&mode), 0);
  mode.key(ToolKey::Tab);
  assert_eq!(active(&mode), 1);
  mode.key(ToolKey::Tab);
  assert_eq!(active(&mode), 0, "wraps");
  mode.key(ToolKey::BackTab);
  assert_eq!(active(&mode), 1, "and backwards");
  type_text(&mut mode, "12");
  assert_eq!(shown(&mode), "Width: 6 mm   Height: 12|");
}

#[test]
fn the_cursor_follows_the_clock_and_a_wrong_text_names_its_reason() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 0.0));
  move_to(&mut mode, (6.0, 4.0));
  mode.controller.tick(0, &mut mode.host);
  assert!(boxes(&mode).unwrap().1, "on in the first half of the blink");
  mode.controller.tick(600, &mut mode.host);
  assert!(!boxes(&mode).unwrap().1, "off in the second half");
  type_text(&mut mode, "1+");
  let (fields, _) = boxes(&mode).unwrap();
  assert!(matches!(&fields[0].state, FieldState::Error(reason) if !reason.is_empty()));
  assert_eq!(fields[0].text, "1+");
  mode.key(ToolKey::Enter);
  assert_eq!(mode.working_entities(), 0, "Enter is refused while the text is wrong");
}

#[test]
fn a_selected_circle_shows_its_size_and_enter_changes_it_in_one_undo_step() {
  let mut mode = circle();
  assert!(boxes(&mode).is_none(), "nothing selected, no boxes");
  mode.click((5.0, 0.0));
  assert_eq!(shown(&mode), "Radius: 5 mm   Diameter: 10 mm");
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "24");
  assert_eq!(shown(&mode), "Radius: 12 mm   Diameter: 24|");
  mode.key(ToolKey::Enter);
  let sketch = stored(&mode);
  assert!(near(radius_of(&sketch), 12.0));
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Edit size"));
  assert_eq!(
    shown(&mode),
    "Radius: 12 mm   Diameter: 24 mm",
    "the typed text is gone"
  );
  mode.session.undo();
  assert!(
    near(radius_of(&stored(&mode)), 5.0),
    "one undo brings the old size back"
  );
}

#[test]
fn a_second_edit_changes_the_dimension_it_made_and_does_not_add_another() {
  let mut mode = circle();
  mode.click((5.0, 0.0));
  type_text(&mut mode, "8");
  mode.key(ToolKey::Enter);
  type_text(&mut mode, "9");
  mode.key(ToolKey::Enter);
  let sketch = stored(&mode);
  assert!(near(radius_of(&sketch), 9.0));
  assert_eq!(dimensions(&sketch).len(), 1);
}

#[test]
fn a_selected_rectangle_shows_width_and_height_and_both_can_be_typed() {
  let mut mode = rectangle();
  mode.click((20.0, 10.0));
  assert_eq!(shown(&mode), "Width: 40 mm   Height: 20 mm");
  type_text(&mut mode, "30");
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "15");
  mode.key(ToolKey::Enter);
  let sketch = stored(&mode);
  let area = sketch.profiles(&daidalos_sketch::ProfileOptions::default()).unwrap()[0].area;
  assert!(near(area, 450.0), "{area}");
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Edit size"));
  mode.session.undo();
  let area = stored(&mode)
    .profiles(&daidalos_sketch::ProfileOptions::default())
    .unwrap()[0]
    .area;
  assert!(near(area, 800.0), "both sizes were one step: {area}");
}

#[test]
fn a_selected_line_takes_a_length_and_an_angle_and_a_horizontal_one_refuses_the_angle() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 30.0));
  mode.click((10.0, 34.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.click((5.0, 32.0));
  let text = shown(&mode);
  assert!(text.starts_with("Length: 10.77 mm   Angle: 21.801 deg"), "{text}");
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "90");
  mode.key(ToolKey::Enter);
  let sketch = stored(&mode);
  let line = find(&sketch, |kind| matches!(kind, EntityKind::Line { .. }));
  let EntityKind::Line { a, b } = sketch.entity(line).unwrap().kind else {
    unreachable!()
  };
  let (a, b) = (sketch.point(a).unwrap(), sketch.point(b).unwrap());
  assert!(near(a.0, b.0), "turned to vertical: {a:?} {b:?}");
  mode.click((0.0, 31.0));
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "10");
  mode.key(ToolKey::Enter);
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Edit size"));
  assert!(mode.host.errors.is_empty(), "{:?}", mode.host.errors);
}

#[test]
fn a_line_that_is_horizontal_by_constraint_refuses_a_new_angle_and_stays() {
  let mut mode = rectangle();
  mode.click((20.0, 0.0));
  let text = shown(&mode);
  assert!(text.starts_with("Length: 40 mm   Angle: 0 deg"), "{text}");
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "30");
  mode.key(ToolKey::Enter);
  assert!(
    mode.host.errors.last().is_some_and(|error| error.contains("angle")),
    "{:?}",
    mode.host.errors
  );
  let sketch = stored(&mode);
  let area = sketch.profiles(&daidalos_sketch::ProfileOptions::default()).unwrap()[0].area;
  assert!(near(area, 800.0), "the sketch stays as it was");
}

#[test]
fn escape_clears_the_typed_text_first_and_letters_stay_with_the_tool_keys() {
  let mut mode = circle();
  mode.click((5.0, 0.0));
  type_text(&mut mode, "12");
  mode.key(ToolKey::Escape);
  assert_eq!(
    shown(&mode),
    "Radius: 5 mm   Diameter: 10 mm",
    "the text is cleared, the selection stays"
  );
  mode.key(ToolKey::Char('l'));
  assert_eq!(
    mode.controller.palette().unwrap().active(),
    Some("line".to_string()),
    "an empty box leaves letters to the tool keys"
  );
}

#[test]
fn a_rectangle_drawn_with_typed_sizes_next_to_a_circle_is_selected_by_a_click_inside() {
  let mut mode = circle();
  mode.action("rectangle");
  mode.click((10.0, 10.0));
  move_to(&mut mode, (20.0, 15.0));
  type_text(&mut mode, "30");
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "15");
  mode.key(ToolKey::Enter);
  mode.key(ToolKey::Escape);
  mode.click((25.0, 17.0));
  assert_eq!(shown(&mode), "Width: 30 mm   Height: 15 mm");
}

#[test]
fn a_line_with_a_length_dimension_can_be_turned() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 0.0));
  move_to(&mut mode, (10.0, 4.0));
  type_text(&mut mode, "12");
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "30");
  mode.key(ToolKey::Enter);
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  mode.click((5.2, 3.0));
  assert!(
    shown(&mode).starts_with("Length: 12 mm   Angle: 30 deg"),
    "{}",
    shown(&mode)
  );
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "45");
  mode.key(ToolKey::Enter);
  assert!(mode.host.errors.is_empty(), "{:?}", mode.host.errors);
  assert!(
    shown(&mode).starts_with("Length: 12 mm   Angle: 45 deg"),
    "{}",
    shown(&mode)
  );
}
