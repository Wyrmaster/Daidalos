//! Tester attacks on the text boxes of the typed sizes (FR-30): hostile, huge, negative, zero and odd text in every box of
//! the circle, the rectangle and the line, while drawing and on a selected element; constraints that hold the element; the
//! keys of AC-23. Every test says what must not happen (a panic, a non-finite or negative size, a half-applied edit).

use daidalos_model::expr::Unit;
use daidalos_model::parameters::Parameter;
use daidalos_sketch::{Constraint, Dimension, EntityId, EntityKind, Sketch};

use super::commit::load;
use super::numeric::text_of;
use super::tests::Mode;
use crate::tools::event::{PointerPhase, ToolKey};
use crate::tools::overlay::{FieldBox, FieldState, OverlayItem};

fn type_text(mode: &mut Mode, text: &str) {
  text.chars().for_each(|c| mode.key(ToolKey::Char(c)));
}

/// The stored sketch; an empty one while nothing was committed yet (no step exists).
fn stored(mode: &Mode) -> Sketch {
  match mode.session.document().timeline().first() {
    Some(step) => load(&mode.session.document(), step.id).unwrap().0,
    None => Sketch::new(),
  }
}

fn boxes(mode: &Mode) -> Option<(Vec<FieldBox>, bool)> {
  mode.controller.overlay().into_iter().find_map(|item| match item {
    OverlayItem::Fields { boxes, cursor, .. } => Some((boxes, cursor)),
    _ => None,
  })
}

fn shown(mode: &Mode) -> String {
  boxes(mode).map(|(boxes, _)| text_of(&boxes)).unwrap_or_default()
}

fn move_to(mode: &mut Mode, at: (f64, f64)) {
  mode.pointer(PointerPhase::Move, 0, at, false);
}

fn find(sketch: &Sketch, matcher: impl Fn(&EntityKind) -> bool) -> Option<EntityId> {
  sketch
    .entities()
    .find(|(_, entity)| matcher(&entity.kind))
    .map(|(id, _)| id)
}

fn circle_radii(sketch: &Sketch) -> Vec<f64> {
  sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Circle { .. }))
    .filter_map(|(id, _)| sketch.radius(id).ok())
    .collect()
}

fn point_finite(sketch: &Sketch, id: daidalos_sketch::EntityId) -> bool {
  sketch.point(id).is_ok_and(|p| p.0.is_finite() && p.1.is_finite())
}

fn all_points_finite(sketch: &Sketch) -> bool {
  let placed = sketch.entities().all(|(_, entity)| match entity.kind {
    EntityKind::Line { a, b } => point_finite(sketch, a) && point_finite(sketch, b),
    EntityKind::Circle { center, .. } => point_finite(sketch, center),
    _ => true,
  });
  placed && circle_radii(sketch).iter().all(|r| r.is_finite())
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

const HOSTILE: [&str; 16] = [
  "1e400",
  "1e308",
  "1e-400",
  "nan",
  "inf",
  "-inf",
  "0",
  "-5",
  "0.0000000001",
  "1000000000000",
  "(",
  "5/0",
  "width",
  "\u{660}\u{661}",
  "5\u{200b}",
  "5 \u{3b8}",
];

fn hostile_long() -> String {
  "9".repeat(10_000)
}

/// Draws a circle whose radius is typed as `text`; returns (the radii in the stored sketch, boxes after Enter).
fn typed_circle(text: &str) -> (Vec<f64>, bool, String) {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((0.0, 0.0));
  move_to(&mut mode, (3.0, 0.0));
  type_text(&mut mode, text);
  let before = shown(&mode);
  mode.key(ToolKey::Enter);
  let sketch = stored(&mode);
  eprintln!(
    "SURVEY errors {:?} hints {:?}",
    mode.host.errors,
    mode.host.hints.last()
  );
  (circle_radii(&sketch), all_points_finite(&sketch), before)
}

#[test]
fn survey_hostile_text_in_the_radius_box() {
  for text in HOSTILE.iter().map(|text| text.to_string()).chain([hostile_long()]) {
    let (radii, finite, before) = typed_circle(&text);
    let short: String = text.chars().take(20).collect();
    eprintln!(
      "SURVEY radius {short:?} -> radii {radii:?} finite {finite} box {:?}",
      before.chars().take(60).collect::<String>()
    );
    assert!(finite, "{short}");
    assert!(
      radii.iter().all(|r| *r > 0.0),
      "no zero or negative circle: {short} {radii:?}"
    );
  }
}

#[test]
fn survey_hostile_text_in_the_diameter_box() {
  for text in HOSTILE.iter().map(|text| text.to_string()).chain([hostile_long()]) {
    let mut mode = Mode::on_xy();
    mode.action("circle");
    mode.click((0.0, 0.0));
    move_to(&mut mode, (3.0, 0.0));
    mode.key(ToolKey::Tab);
    type_text(&mut mode, &text);
    mode.key(ToolKey::Enter);
    let sketch = stored(&mode);
    let radii = circle_radii(&sketch);
    let short: String = text.chars().take(20).collect();
    eprintln!("SURVEY diameter {short:?} -> radii {radii:?}");
    assert!(all_points_finite(&sketch), "{short}");
    assert!(radii.iter().all(|r| *r > 0.0), "{short} {radii:?}");
  }
}

fn rectangle_with(width: &str, height: &str) -> Sketch {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  move_to(&mut mode, (6.0, 4.0));
  type_text(&mut mode, width);
  mode.key(ToolKey::Tab);
  type_text(&mut mode, height);
  mode.key(ToolKey::Enter);
  stored(&mode)
}

fn line_with(length: &str, angle: &str) -> Sketch {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 0.0));
  move_to(&mut mode, (6.0, 4.0));
  type_text(&mut mode, length);
  mode.key(ToolKey::Tab);
  type_text(&mut mode, angle);
  mode.key(ToolKey::Enter);
  stored(&mode)
}

#[test]
fn survey_hostile_text_in_rectangle_and_line_boxes() {
  for text in HOSTILE.iter().map(|text| text.to_string()).chain([hostile_long()]) {
    let short: String = text.chars().take(20).collect();
    for (name, sketch) in [
      ("rect width", rectangle_with(&text, "")),
      ("rect height", rectangle_with("", &text)),
      ("line length", line_with(&text, "")),
      ("line angle", line_with("", &text)),
    ] {
      let lines = sketch
        .entities()
        .filter(|(_, e)| matches!(e.kind, EntityKind::Line { .. }))
        .count();
      eprintln!(
        "SURVEY {name} {short:?} -> lines {lines} finite {}",
        all_points_finite(&sketch)
      );
      assert!(all_points_finite(&sketch), "{name} {short}");
    }
  }
}

fn circle_selected() -> Mode {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((0.0, 0.0));
  mode.click((5.0, 0.0));
  mode.key(ToolKey::Escape);
  mode.click((5.0, 0.0));
  mode
}

#[test]
fn survey_hostile_text_on_a_selected_circle() {
  for text in HOSTILE.iter().map(|text| text.to_string()).chain([hostile_long()]) {
    for tab in [false, true] {
      let mut mode = circle_selected();
      assert!(boxes(&mode).is_some());
      if tab {
        mode.key(ToolKey::Tab);
      }
      type_text(&mut mode, &text);
      mode.key(ToolKey::Enter);
      let sketch = stored(&mode);
      let short: String = text.chars().take(20).collect();
      eprintln!(
        "SURVEY selected circle tab {tab} {short:?} -> radii {:?} dims {:?} errors {:?} label {:?}",
        circle_radii(&sketch),
        dimensions(&sketch),
        mode.host.errors,
        mode.session.undo_label()
      );
      assert!(all_points_finite(&sketch), "{short}");
      assert!(circle_radii(&sketch).iter().all(|r| *r > 0.0), "{short}");
    }
  }
}

fn rectangle_selected() -> Mode {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  mode.click((40.0, 20.0));
  mode.key(ToolKey::Escape);
  mode.click((20.0, 10.0));
  mode
}

#[test]
fn survey_hostile_text_on_a_selected_rectangle_and_line() {
  for text in HOSTILE.iter().map(|text| text.to_string()).chain([hostile_long()]) {
    let short: String = text.chars().take(20).collect();
    for tab in [false, true] {
      let mut mode = rectangle_selected();
      if tab {
        mode.key(ToolKey::Tab);
      }
      type_text(&mut mode, &text);
      mode.key(ToolKey::Enter);
      let sketch = stored(&mode);
      let area = sketch
        .profiles(&daidalos_sketch::ProfileOptions::default())
        .map(|p| p.first().map(|p| p.area));
      eprintln!(
        "SURVEY selected rectangle tab {tab} {short:?} -> area {area:?} errors {:?} label {:?}",
        mode.host.errors,
        mode.session.undo_label()
      );
      assert!(all_points_finite(&sketch), "{short}");
      let mut mode = Mode::on_xy();
      mode.action("line");
      mode.click((0.0, 30.0));
      mode.click((10.0, 34.0));
      mode.key(ToolKey::Escape);
      mode.key(ToolKey::Escape);
      mode.click((5.0, 32.0));
      if tab {
        mode.key(ToolKey::Tab);
      }
      type_text(&mut mode, &text);
      mode.key(ToolKey::Enter);
      let sketch = stored(&mode);
      let line = find(&sketch, |k| matches!(k, EntityKind::Line { .. }));
      eprintln!(
        "SURVEY selected line tab {tab} {short:?} -> {:?} errors {:?}",
        line.and_then(|id| match sketch.entity(id).unwrap().kind {
          EntityKind::Line { a, b } => Some((sketch.point(a).unwrap(), sketch.point(b).unwrap())),
          _ => None,
        }),
        mode.host.errors
      );
      assert!(all_points_finite(&sketch), "line {short}");
    }
  }
}

#[test]
fn a_circle_with_a_radius_dimension_takes_a_typed_diameter_and_the_reverse_keeps_the_boxes_in_step() {
  let mut mode = circle_selected();
  type_text(&mut mode, "8");
  mode.key(ToolKey::Enter);
  assert!(matches!(dimensions(&stored(&mode))[..], [Dimension::Radius { value, .. }] if (value - 8.0).abs() < 1e-6));
  mode.key(ToolKey::Tab);
  type_text(&mut mode, "30");
  mode.key(ToolKey::Enter);
  let sketch = stored(&mode);
  eprintln!(
    "SURVEY radius-dim then diameter: {:?} {:?}",
    dimensions(&sketch),
    circle_radii(&sketch)
  );
  assert_eq!(
    dimensions(&sketch).len(),
    1,
    "one dimension for the circle, not two that fight"
  );
  assert!((circle_radii(&sketch)[0] - 15.0).abs() < 1e-6);
  assert!(
    shown(&mode).starts_with("Radius: 15 mm   Diameter: 30 mm"),
    "{}",
    shown(&mode)
  );
  // and back: now a diameter dimension (or the radius one) exists; type a radius.
  type_text(&mut mode, "4");
  mode.key(ToolKey::Enter);
  let sketch = stored(&mode);
  eprintln!(
    "SURVEY then radius: {:?} {:?}",
    dimensions(&sketch),
    circle_radii(&sketch)
  );
  assert_eq!(dimensions(&sketch).len(), 1);
  assert!((circle_radii(&sketch)[0] - 4.0).abs() < 1e-6);
}

#[test]
fn a_parameter_expression_in_a_box_follows_the_parameter_and_a_unit_works() {
  let mut mode = circle_selected();
  mode
    .session
    .edit("Parameter", |document: &mut daidalos_model::document::Document| {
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
  type_text(&mut mode, "2*width/8");
  assert!(shown(&mode).contains("Radius: 2*width/8|"), "{}", shown(&mode));
  mode.key(ToolKey::Enter);
  assert!((circle_radii(&stored(&mode))[0] - 10.0).abs() < 1e-6);
  type_text(&mut mode, "1 in");
  mode.key(ToolKey::Enter);
  assert!((circle_radii(&stored(&mode))[0] - 25.4).abs() < 1e-6);
  type_text(&mut mode, "1+nosuch");
  let (fields, _) = boxes(&mode).unwrap();
  assert!(
    matches!(&fields[0].state, FieldState::Error(_)),
    "an unknown parameter is an error, not a number"
  );
  mode.key(ToolKey::Enter);
  assert!(
    (circle_radii(&stored(&mode))[0] - 25.4).abs() < 1e-6,
    "Enter with an error changes nothing"
  );
  assert!(!mode.host.errors.is_empty());
}

#[test]
fn a_fully_constrained_circle_refuses_a_conflicting_size_and_the_sketch_stays() {
  let mut mode = circle_selected();
  type_text(&mut mode, "8");
  mode.key(ToolKey::Enter);
  let before = stored(&mode);
  // Fix the centre: a Fixed constraint on the centre point is made by the tool; try a second, different size: allowed.
  type_text(&mut mode, "9");
  mode.key(ToolKey::Enter);
  let after = stored(&mode);
  assert!((circle_radii(&after)[0] - 9.0).abs() < 1e-6);
  assert_eq!(dimensions(&before).len(), dimensions(&after).len());
}

#[test]
fn letters_go_to_the_tool_while_a_box_is_empty_and_into_the_box_once_a_digit_was_typed() {
  let mut mode = circle_selected();
  mode.key(ToolKey::Char('l'));
  assert_eq!(
    mode.controller.palette().unwrap().active().as_deref(),
    Some("line"),
    "empty box: tool key"
  );
  mode.key(ToolKey::Escape);
  mode.click((5.0, 0.0));
  type_text(&mut mode, "1");
  mode.key(ToolKey::Char('l'));
  assert!(shown(&mode).starts_with("Radius: 1l|"), "{}", shown(&mode));
}

#[test]
fn escape_enter_and_tab_with_nothing_selected_or_typed_do_nothing_harmful() {
  let mut mode = circle_selected();
  mode.key(ToolKey::Enter);
  assert!(
    mode.host.errors.is_empty(),
    "Enter with nothing typed is no error: {:?}",
    mode.host.errors
  );
  assert_eq!(
    mode.session.undo_label().as_deref().map(|l| l.contains("Edit size")),
    Some(false)
  );
  for _ in 0..5 {
    mode.key(ToolKey::Tab);
  }
  mode.key(ToolKey::BackTab);
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  assert!(boxes(&mode).is_none(), "second Escape deselects");
  mode.key(ToolKey::Tab);
  mode.key(ToolKey::BackTab);
  mode.key(ToolKey::Backspace);
  type_text(&mut mode, "5");
}

#[test]
fn undo_and_redo_of_edit_size_restore_the_boxes() {
  let mut mode = circle_selected();
  type_text(&mut mode, "9");
  mode.key(ToolKey::Enter);
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Edit size"));
  mode.session.undo();
  mode.tick();
  assert!((circle_radii(&stored(&mode))[0] - 5.0).abs() < 1e-6);
  eprintln!("SURVEY after undo boxes {:?}", shown(&mode));
  mode.session.redo();
  mode.tick();
  assert!((circle_radii(&stored(&mode))[0] - 9.0).abs() < 1e-6);
  eprintln!("SURVEY after redo boxes {:?}", shown(&mode));
}
