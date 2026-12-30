//! The settings window and grid snapping of the flow part (T-71, T-72, AC-12.1 to AC-12.6): Ctrl+, opens the window with
//! a real key, the precision is typed with real keys, and the points of a rectangle drawn with real clicks lie on multiples
//! of it. The precision is changed again while a sketch is open, and the palette button is switched with a real click.

use adw::prelude::*;
use daidalos_model::document::StepKind;
use daidalos_sketch::EntityKind;

use crate::settings_window::SettingsDialog;
use crate::sketching::commit::load;
use crate::sketching::grid::precision;
use crate::smoke::{Report, sleep};
use crate::smoke_flow::{CTRL, press_button, sketch_pixel};
use crate::smoke_input::{RealInput, centre, find};
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, wait_idle};
use crate::window::Shell;

/// X keysyms: Ctrl+, opens the settings, Ctrl+A selects the text of the field.
const COMMA: u32 = 0x2c;
const KEY_A: u32 = 0x61;
const ESCAPE: u32 = 0xff1b;

/// The keysym of a character of a number.
fn keysym(c: char) -> u32 {
  u32::from(c)
}

/// Opens the window with the real accelerator.
pub(crate) async fn open_settings(shell: &Shell, input: &RealInput) -> Option<std::rc::Rc<SettingsDialog>> {
  input.chord(&[CTRL], COMMA).await;
  wait_for(|| SettingsDialog::open().is_some()).await;
  let dialog = SettingsDialog::open()?;
  wait_for(|| shell.window.visible_dialog().is_some_and(|shown| shown.is_mapped())).await;
  sleep(300).await;
  Some(dialog)
}

/// Replaces the text of the field with real keys.
async fn type_precision(input: &RealInput, text: &str) {
  input.chord(&[CTRL], KEY_A).await;
  for c in text.chars() {
    input.key(keysym(c)).await;
  }
  sleep(100).await;
}

/// Types a precision and checks what the window and the sketch say; `wanted` is the precision in force afterwards.
async fn set_precision_by_keys(shell: &Shell, input: &RealInput, report: &Report, (text, wanted): (&str, f64)) -> bool {
  let Some(dialog) = open_settings(shell, input).await else {
    report
      .borrow_mut()
      .check("flow: Ctrl+, opens the Settings window with a real key", false);
    return false;
  };
  let first_try = precision();
  type_precision(input, "abc").await;
  let refused = dialog.shown_message();
  let kept = precision();
  type_precision(input, text).await;
  let shown = dialog.text();
  let taken = precision();
  input.key(ESCAPE).await;
  let closed = wait_for(|| SettingsDialog::open().is_none() || shell.window.visible_dialog().is_none()).await;
  dialog.dismiss();
  report.borrow_mut().check(
    &format!(
      "flow: Ctrl+, opens the Settings window, 'abc' is refused with a message that names the range and keeps \
      {first_try} mm (message: {refused:?}, still {kept}), '{text}' typed with real keys is taken at once (field: \
      '{shown}', in force: {taken}), Escape closes the window (closed: {closed})"
    ),
    refused.is_some_and(|message| message.contains("0.001 to 1000 mm"))
      && kept == first_try
      && taken == wanted
      && closed,
  );
  taken == wanted
}

/// The points of the last sketch step of the document.
fn sketch_points(shell: &Shell) -> Vec<(f64, f64)> {
  let document = shell.session.document();
  let Some(step) = document
    .timeline()
    .iter()
    .rev()
    .find(|step| matches!(step.kind, StepKind::Sketch(_)))
  else {
    return Vec::new();
  };
  let Some((sketch, _)) = load(&document, step.id) else {
    return Vec::new();
  };
  sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Point { .. }))
    .filter_map(|(id, _)| sketch.point(id).ok())
    .collect()
}

fn on_multiples(points: &[(f64, f64)], precision: f64) -> bool {
  let fits = |value: f64| ((value / precision) - (value / precision).round()).abs() < 1e-6;
  !points.is_empty() && points.iter().all(|(x, y)| fits(*x) && fits(*y))
}

/// A rectangle with two real clicks at places that are not on the grid.
async fn rectangle_off_grid(shell: &Shell, input: &RealInput, corners: ((f64, f64), (f64, f64))) -> bool {
  action(shell, "rectangle");
  let (Some(first), Some(second)) = (sketch_pixel(shell, corners.0), sketch_pixel(shell, corners.1)) else {
    return false;
  };
  let moved = input.move_to(first).await;
  sleep(200).await;
  let clicked = moved && input.click(first).await && input.click(second).await;
  wait_idle(shell).await;
  clicked
}

/// The palette's grid button: found by its tooltip.
fn grid_button(shell: &Shell) -> Option<gtk::ToggleButton> {
  find(shell.window.upcast_ref(), &|widget| {
    widget
      .tooltip_text()
      .is_some_and(|tip| tip.starts_with("Snap to the grid"))
  })
  .and_then(|widget| widget.downcast::<gtk::ToggleButton>().ok())
}

/// A real click on the grid button, then the state it shows.
async fn click_grid_button(shell: &Shell, input: &RealInput) -> Option<bool> {
  let at = grid_button(shell).and_then(|button| centre(shell, button.upcast_ref()))?;
  input.click(at).await;
  wait_idle(shell).await;
  grid_button(shell).map(|button| button.is_active())
}

/// Grid snapping is on at the start of a sketch, and a rectangle drawn with real clicks lies on multiples of 0.25.
async fn first_rectangle(shell: &Shell, input: &RealInput, report: &Report) -> usize {
  crate::smoke_flow::start_sketch(shell).await;
  crate::smoke_flow::settle_view(shell).await;
  let drawn = rectangle_off_grid(shell, input, ((3.37, 4.81), (21.62, 13.4))).await;
  let first = sketch_points(shell);
  let on = grid_button(shell).map(|button| (button.is_active(), button.tooltip_text()));
  report.borrow_mut().check(
    &format!(
      "flow: grid snapping is on at the start of a sketch (button {on:?}) and a rectangle drawn with real clicks at \
      (3.37, 4.81) and (21.62, 13.4) lies on multiples of 0.25 (points: {first:?})"
    ),
    drawn && on.is_some_and(|(active, _)| active) && on_multiples(&first, 0.25),
  );
  first.len()
}

/// A precision typed while the sketch is open is used by the next rectangle.
async fn live_change(shell: &Shell, input: &RealInput, report: &Report, known: usize) {
  let changed = set_precision_by_keys(shell, input, report, ("0.5", 0.5)).await;
  let drawn = rectangle_off_grid(shell, input, ((26.3, 2.2), (35.9, 17.1))).await;
  let all = sketch_points(shell);
  let new_points = all.get(known..).unwrap_or_default();
  report.borrow_mut().check(
    &format!(
      "flow: a precision changed while the sketch is open takes effect at once: the next rectangle lies on multiples \
      of 0.5 (changed: {changed}, points: {all:?})"
    ),
    changed && drawn && on_multiples(new_points, 0.5),
  );
}

/// A real click on the grid button switches snapping off; the next rectangle is free.
async fn switched_off(shell: &Shell, input: &RealInput, report: &Report) {
  let off = click_grid_button(shell, input).await;
  let before = sketch_points(shell).len();
  let free = rectangle_off_grid(shell, input, ((2.3, 21.1), (9.9, 27.7))).await;
  let after = sketch_points(shell);
  report.borrow_mut().check(
    &format!(
      "flow: a real click on the grid button switches snapping off and the button shows it (button: {off:?}; \
      points {before} -> {}; off the grid: {})",
      after.len(),
      !on_multiples(&after, 0.5)
    ),
    off == Some(false) && free && !on_multiples(&after, 0.5),
  );
}

/// The sketch of the scenario: grid on at the start, points on multiples of the precision, a changed precision at once.
async fn sketch_on_grid(shell: &Shell, input: &RealInput, report: &Report) {
  let known = first_rectangle(shell, input, report).await;
  live_change(shell, input, report, known).await;
  switched_off(shell, input, report).await;
  press_button(shell, input, "Finish Sketch").await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
}

/// The next sketch starts with snapping on again.
async fn next_sketch_starts_on(shell: &Shell, input: &RealInput, report: &Report) {
  crate::smoke_flow::start_sketch(shell).await;
  let on = grid_button(shell).map(|button| button.is_active());
  report.borrow_mut().check(
    &format!("flow: grid snapping is on again at the start of the next sketch (button: {on:?})"),
    on == Some(true),
  );
  press_button(shell, input, "Finish Sketch").await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  if set_precision_by_keys(shell, input, report, ("0.25", 0.25)).await {
    sketch_on_grid(shell, input, report).await;
    next_sketch_starts_on(shell, input, report).await;
  }
  crate::smoke_flow_keys::run(shell, input, report).await;
}
