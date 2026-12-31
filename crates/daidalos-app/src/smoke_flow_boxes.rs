//! The text boxes of the typed sizes with real keys (FR-30, T-146, AC-30.5), run at the end of the part `flow`: a circle,
//! a rectangle and a line are drawn with typed numbers and Tab (Shift+Tab goes back), the frame and the cursor of the boxes
//! are in the overlay that is painted, and a selected circle, rectangle and line is changed through its boxes with Tab, typing
//! and Enter. Every check says what it saw.

use daidalos_model::document::StepKind;
use daidalos_sketch::{EntityKind, ProfileOptions, Sketch};

use crate::smoke::{Report, sleep};
use crate::smoke_flow::{ESCAPE, press_button, settle_view, sketch_pixel, start_sketch};
use crate::smoke_flow_keys::all_true;
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, wait_idle};
use crate::tools::overlay::{FieldBox, FieldState, OverlayItem};
use crate::window::Shell;

const TAB: u32 = 0xff09;
const SHIFT: u32 = 0xffe1;
const RETURN: u32 = 0xff0d;

/// The boxes that the painted overlay holds and whether the cursor is on, `None` when there are none.
fn boxes(shell: &Shell) -> Option<(Vec<FieldBox>, bool)> {
  shell.tools.overlay_items().into_iter().find_map(|item| match item {
    OverlayItem::Fields { boxes, cursor, .. } => Some((boxes, cursor)),
    _ => None,
  })
}

/// `Radius: 5|` style text of the boxes now.
fn shown(shell: &Shell) -> String {
  boxes(shell)
    .map(|(boxes, _)| crate::sketching::numeric::text_of(&boxes))
    .unwrap_or_default()
}

fn sketch_of(shell: &Shell) -> Option<Sketch> {
  let document = shell.session.document();
  let step = document
    .timeline()
    .iter()
    .rev()
    .find(|step| matches!(step.kind, StepKind::Sketch(_)))?
    .id;
  crate::sketching::commit::load(&document, step).map(|loaded| loaded.0)
}

async fn type_digits(input: &RealInput, text: &str) {
  for c in text.chars() {
    input.key(u32::from(c)).await;
    sleep(60).await;
  }
}

fn circle_radius(shell: &Shell) -> Option<f64> {
  let sketch = sketch_of(shell)?;
  let (id, _) = sketch
    .entities()
    .find(|(_, entity)| matches!(entity.kind, EntityKind::Circle { .. }))?;
  sketch.radius(id).ok()
}

fn largest_area(shell: &Shell) -> Option<f64> {
  let profiles = sketch_of(shell)?.profiles(&ProfileOptions::default()).ok()?;
  profiles.iter().map(|profile| profile.area).reduce(f64::max)
}

/// The ends of the line that was drawn (the one that is 12 mm long; the rectangle's sides are lines too).
fn line_ends(shell: &Shell) -> Option<((f64, f64), (f64, f64))> {
  let sketch = sketch_of(shell)?;
  sketch.entities().find_map(|(_, entity)| match entity.kind {
    EntityKind::Line { a, b } => {
      let ends = (sketch.point(a).ok()?, sketch.point(b).ok()?);
      (((ends.1.0 - ends.0.0).hypot(ends.1.1 - ends.0.1) - 12.0).abs() < 1e-3).then_some(ends)
    }
    _ => None,
  })
}

async fn click_at(shell: &Shell, input: &RealInput, uv: (f64, f64)) -> bool {
  let Some(at) = sketch_pixel(shell, uv) else {
    return false;
  };
  input.move_to(at).await;
  sleep(150).await;
  let clicked = input.click(at).await;
  sleep(250).await;
  clicked
}

/// Starts `tool` with a click at `first` and moves to `second`; the first real click after a tool change can reach the window
/// before the viewport has settled (a property of the private compositor), so a start that left no boxes is tried again.
/// Clicks the element at `uv` until its boxes show (a click right after a tool ended can be lost in the private compositor).
async fn select(shell: &Shell, input: &RealInput, uvs: &[(f64, f64)]) -> (bool, (f64, f64)) {
  for uv in uvs {
    if click_at(shell, input, *uv).await && boxes(shell).is_some() {
      return (true, *uv);
    }
  }
  (false, uvs[0])
}

async fn begin(shell: &Shell, input: &RealInput, tool: &str, (first, second): ((f64, f64), (f64, f64))) -> bool {
  for _ in 0..3 {
    action(shell, tool);
    sleep(300).await;
    if click_at(shell, input, first).await && point_at(shell, input, second).await && boxes(shell).is_some() {
      return true;
    }
    input.key(ESCAPE).await;
    sleep(250).await;
  }
  false
}

async fn point_at(shell: &Shell, input: &RealInput, uv: (f64, f64)) -> bool {
  let Some(at) = sketch_pixel(shell, uv) else {
    return false;
  };
  let moved = input.move_to(at).await;
  sleep(300).await;
  moved
}

/// Whether `value` is `want` (within a micron or a thousandth of a degree).
fn near(value: Option<f64>, want: f64) -> bool {
  value.is_some_and(|value| (value - want).abs() < 1e-3)
}

/// Whether box `index` is the active one.
fn active_is(shell: &Shell, index: usize) -> bool {
  boxes(shell).is_some_and(|(fields, _)| fields[index].active)
}

fn labels(shell: &Shell) -> Vec<String> {
  boxes(shell).map_or_else(Vec::new, |(fields, _)| {
    fields.into_iter().map(|field| field.label).collect()
  })
}

async fn press(input: &RealInput, key: u32) {
  input.key(key).await;
  sleep(150).await;
}

/// Escape, so that the tool is left (and a line chain ended).
async fn leave_tool(input: &RealInput) {
  input.key(ESCAPE).await;
  input.key(ESCAPE).await;
  sleep(250).await;
}

/// Radius typed as 5, Tab to the diameter and 7 typed there, Shift+Tab back: what the boxes said at each point.
async fn circle_typing(shell: &Shell, input: &RealInput) -> ([String; 2], [bool; 2]) {
  type_digits(input, "5").await;
  let radius_typed = shown(shell);
  press(input, TAB).await;
  let on_diameter = active_is(shell, 1);
  type_digits(input, "7").await;
  let diameter_typed = shown(shell);
  input.chord(&[SHIFT], TAB).await;
  sleep(150).await;
  ([radius_typed, diameter_typed], [on_diameter, active_is(shell, 0)])
}

/// The circle: boxes with frame and cursor, radius 5 followed by diameter 10, Tab, diameter 7 replaces it, Enter.
async fn draw_circle(shell: &Shell, input: &RealInput, report: &Report) {
  let started = begin(shell, input, "circle", ((0.0, 0.0), (3.0, 0.0))).await;
  let (names, first_active) = (labels(shell), active_is(shell, 0));
  let ([radius_typed, diameter_typed], [on_diameter, back]) = circle_typing(shell, input).await;
  press(input, RETURN).await;
  wait_idle(shell).await;
  let radius = circle_radius(shell);
  report.borrow_mut().check(
    &format!(
      "flow: a circle shows the boxes {names:?} (first active {first_active}), typed radius 5 shows {radius_typed:?}, Tab \
      moves to the diameter ({on_diameter}), typing 7 there gives {diameter_typed:?}, Shift+Tab goes back ({back}) and Enter \
      draws a circle of radius {radius:?}"
    ),
    all_true(&[
      started,
      names == ["Radius", "Diameter"],
      first_active,
      radius_typed == "Radius: 5|   Diameter: 10 mm",
      on_diameter,
      diameter_typed == "Radius: 3.5 mm   Diameter: 7|",
      back,
      near(radius, 3.5),
    ]),
  );
  input.key(ESCAPE).await;
  sleep(250).await;
}

/// Looks at the painted boxes for a second: whether the cursor was seen on and off.
async fn watch_cursor(shell: &Shell) -> (bool, bool) {
  let (mut on, mut off) = (false, false);
  for _ in 0..40 {
    let seen = boxes(shell).map(|(_, cursor)| cursor);
    on |= seen == Some(true);
    off |= seen == Some(false);
    sleep(60).await;
  }
  (on, off)
}

/// The cursor blinks: over a second of looking at the painted boxes sees it on and off, and a wrong text is marked.
async fn cursor_and_error(shell: &Shell, input: &RealInput, report: &Report) {
  let started = begin(shell, input, "line", ((-30.0, 12.0), (-20.0, 12.0))).await;
  let (on, off) = watch_cursor(shell).await;
  type_digits(input, "1").await;
  press(input, u32::from('+')).await;
  let wrong = boxes(shell).is_some_and(|(fields, _)| matches!(fields[0].state, FieldState::Error(_)));
  press(input, RETURN).await;
  let refused = line_ends(shell).is_none();
  report.borrow_mut().check(
    &format!(
      "flow: the cursor of the active box blinks (on {on}, off {off}), a wrong text is an error in its box ({wrong}) and Enter \
      is refused ({refused})"
    ),
    all_true(&[started, on, off, wrong, refused]),
  );
  leave_tool(input).await;
}

/// A rectangle typed as Width 30 and Height 15.
async fn rectangle_typed(shell: &Shell, input: &RealInput) -> (bool, String, Option<f64>) {
  let started = begin(shell, input, "rectangle", ((10.0, 10.0), (20.0, 15.0))).await;
  type_digits(input, "30").await;
  input.key(TAB).await;
  type_digits(input, "15").await;
  let typed = shown(shell);
  press(input, RETURN).await;
  wait_idle(shell).await;
  (started, typed, largest_area(shell))
}

/// A rectangle drawn with Width 30 and Height 15, then changed through its boxes to 20 and 10 (rectangle selected by a click
/// inside).
async fn rectangle(shell: &Shell, input: &RealInput, report: &Report) {
  let (started, typed, drawn) = rectangle_typed(shell, input).await;
  input.key(ESCAPE).await;
  sleep(250).await;
  let (selected, _) = select(shell, input, &[(25.0, 17.0), (32.0, 21.0), (14.0, 13.0)]).await;
  let boxes_shown = shown(shell);
  type_digits(input, "20").await;
  input.key(TAB).await;
  type_digits(input, "10").await;
  press(input, RETURN).await;
  wait_idle(shell).await;
  let changed = largest_area(shell);
  report.borrow_mut().check(
    &format!(
      "flow: a rectangle typed as 30 and 15 shows {typed:?} and has area {drawn:?}; selected it shows {boxes_shown:?}, and \
      typing 20, Tab, 10, Enter gives area {changed:?}"
    ),
    all_true(&[
      started,
      selected,
      typed == "Width: 30   Height: 15|",
      near(drawn, 450.0),
      boxes_shown.starts_with("Width: 30 mm   Height: 15 mm"),
      near(changed, 200.0),
    ]),
  );
}

/// A selected circle: Tab to the diameter, 9, Enter gives radius 4.5 in one undo step.
async fn change_circle(shell: &Shell, input: &RealInput, report: &Report) {
  let (selected, _) = select(shell, input, &[(3.5, 0.0), (3.5, 0.0)]).await;
  let boxes_shown = shown(shell);
  input.key(TAB).await;
  type_digits(input, "9").await;
  press(input, RETURN).await;
  wait_idle(shell).await;
  let radius = circle_radius(shell);
  let label = shell.session.undo_label();
  report.borrow_mut().check(
    &format!(
      "flow: a selected circle shows {boxes_shown:?}; Tab, 9, Enter makes its radius {radius:?} as one undo step ({label:?})"
    ),
    all_true(&[
      selected,
      boxes_shown == "Radius: 3.5 mm   Diameter: 7 mm",
      near(radius, 4.5),
      label.as_deref() == Some("Sketch: Edit size"),
    ]),
  );
  input.key(ESCAPE).await;
  sleep(250).await;
}

/// The (angle in degrees, length) of a line.
fn polar((a, b): Ends) -> (f64, f64) {
  ((b.1 - a.1).atan2(b.0 - a.0).to_degrees(), (b.0 - a.0).hypot(b.1 - a.1))
}

/// A line typed as Length 12 and Angle 30.
type Ends = ((f64, f64), (f64, f64));

async fn line_typed(shell: &Shell, input: &RealInput) -> (bool, String, Option<Ends>) {
  let started = begin(shell, input, "line", ((-30.0, -10.0), (-20.0, -4.0))).await;
  type_digits(input, "12").await;
  input.key(TAB).await;
  type_digits(input, "30").await;
  let typed = shown(shell);
  press(input, RETURN).await;
  wait_idle(shell).await;
  (started, typed, line_ends(shell))
}

/// A line drawn with Length 12 and Angle 30, then turned to 45 degrees through its boxes.
async fn line(shell: &Shell, input: &RealInput, report: &Report) {
  let (started, typed, ends) = line_typed(shell, input).await;
  let drawn = ends.map(polar);
  leave_tool(input).await;
  let middle = ends.map_or((-24.8, -7.0), |(a, b)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
  let (selected, _) = select(shell, input, &[middle, (middle.0, middle.1 + 0.1)]).await;
  let boxes_shown = shown(shell);
  input.key(TAB).await;
  type_digits(input, "45").await;
  press(input, RETURN).await;
  wait_idle(shell).await;
  let turned = line_ends(shell).map(polar);
  report.borrow_mut().check(
    &format!(
      "flow: a line typed as 12 and 30 shows {typed:?} and is (angle, length) {drawn:?}; selected it shows {boxes_shown:?} \
      and Tab, 45, Enter turns it to {turned:?}"
    ),
    all_true(&[
      started,
      selected,
      typed == "Length: 12   Angle: 30|",
      near(drawn.map(|d| d.0), 30.0) && near(drawn.map(|d| d.1), 12.0),
      boxes_shown.starts_with("Length: 12 mm   Angle: 30 deg"),
      near(turned.map(|d| d.0), 45.0) && near(turned.map(|d| d.1), 12.0),
    ]),
  );
}

/// The drawings and the changes, one after the other in the sketch that was started.
async fn all(shell: &Shell, input: &RealInput, report: &Report) {
  draw_circle(shell, input, report).await;
  cursor_and_error(shell, input, report).await;
  rectangle(shell, input, report).await;
  change_circle(shell, input, report).await;
  line(shell, input, report).await;
}

/// Looks straight at the sketch plane at about 8 pixels per millimetre, whatever the earlier parts left of the camera (the
/// points that are clicked below were chosen for that); the pixels of the origin are returned for the report.
async fn frame_view(shell: &Shell) -> Option<((f64, f64), f64)> {
  let frame = shell.tools.sketch_frame()?;
  shell.viewport.look_at_frame(&frame, false);
  shell.viewport.settle_camera();
  sleep(200).await;
  let (origin, ten) = (sketch_pixel(shell, (0.0, 0.0))?, sketch_pixel(shell, (10.0, 0.0))?);
  shell
    .viewport
    .zoom_by((((ten.0 - origin.0).hypot(ten.1 - origin.1)) / 10.0 / 8.0) as f32);
  shell.viewport.settle_camera();
  sleep(200).await;
  let (origin, ten) = (sketch_pixel(shell, (0.0, 0.0))?, sketch_pixel(shell, (10.0, 0.0))?);
  Some((origin, (ten.0 - origin.0).hypot(ten.1 - origin.1) / 10.0))
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  let started = start_sketch(shell).await && settle_view(shell).await;
  let framed = if started { frame_view(shell).await } else { None };
  report.borrow_mut().check(
    &format!("flow: a sketch starts for the text boxes of the typed sizes (origin and pixels per mm {framed:?})"),
    framed.is_some(),
  );
  if framed.is_some() {
    all(shell, input, report).await;
    press_button(shell, input, "Finish Sketch").await;
    wait_for(|| shell.tools.active_tool().is_none()).await;
  }
}
