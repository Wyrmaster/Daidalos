//! The flow part of the smoke run (T-68, T-79, AC-15.1): the sketch workflow done with real input. Every pointer move,
//! click and key reaches the window through the compositor (`smoke_input`), so the GTK gestures, the focus handling and
//! the buttons are in the path, as they are for the owner. The other parts call the viewport or the tool directly and
//! pass while a click in the window does nothing.
//!
//! It runs only with `DAIDALOS_SMOKE_INPUT=remote-desktop` in a private compositor (`packaging/ci/real-input.sh`).
//! Every check says what it saw, so a failing line is already the reproduction of the defect.

use daidalos_model::document::{StepId, StepKind};
use daidalos_sketch::EntityKind;
use gtk::gio::prelude::ActionGroupExt;
use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::smoke::{Report, sleep};
use crate::smoke_input::{
  self, RealInput, button_labelled, centre, count_buttons, in_window, viewport_area, widget_at,
};
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, wait_idle};
use crate::tools::tool::ToolState;
use crate::viewport::selection::SelectionItem;
use crate::window::Shell;

/// The rectangle of the scenario (mm), drawn from its lower left corner.
const WIDTH: f64 = 40.0;
const HEIGHT: f64 = 20.0;
/// X keysyms of the keys the part presses.
pub(crate) const SHIFT: u32 = 0xffe1;
pub(crate) const CTRL: u32 = 0xffe3;
pub(crate) const RETURN: u32 = 0xff0d;
pub(crate) const ESCAPE: u32 = 0xff1b;

pub(crate) fn status(shell: &Shell) -> String {
  shell.tools.status().map(|status| status.text).unwrap_or_default()
}

pub(crate) fn sketch_steps(shell: &Shell) -> usize {
  shell
    .session
    .document()
    .timeline()
    .iter()
    .filter(|step| matches!(step.kind, StepKind::Sketch(_)))
    .count()
}

/// The window position of a point of the sketch plane (u, v in mm).
pub(crate) fn sketch_pixel(shell: &Shell, uv: (f64, f64)) -> Option<(f64, f64)> {
  let frame = shell.tools.sketch_frame()?;
  world_pixel(shell, frame.to_world(uv.0, uv.1).as_vec3())
}

pub(crate) fn world_pixel(shell: &Shell, world: glam::Vec3) -> Option<(f64, f64)> {
  let at = shell.viewport.project(world)?;
  in_window(shell, &viewport_area(shell)?, (f64::from(at.x), f64::from(at.y)))
}

/// Presses `label` with a real click; `false` when no such button is on the screen.
pub(crate) async fn press_button(shell: &Shell, input: &RealInput, label: &str) -> bool {
  let Some(at) = button_labelled(shell, label).and_then(|button| centre(shell, &button)) else {
    return false;
  };
  input.click(at).await
}

pub(crate) fn selected(shell: &Shell) -> Vec<SelectionItem> {
  shell.viewport.selection().items()
}

/// New Sketch on the XY plane; waits until the sketch is open.
pub(crate) async fn start_sketch(shell: &Shell) -> bool {
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  action(shell, "plane-xy");
  wait_for(|| shell.tools.sketch_frame().is_some()).await
}

/// How often the rectangle is tried: the first real click after the sketch started can reach the window before the
/// viewport has settled its camera, which is a property of the private compositor and not of the application.
const RECTANGLE_ATTEMPTS: u32 = 3;

/// Waits until the sketch plane stays where it is on the screen (the camera has stopped and the layout is done).
pub(crate) async fn settle_view(shell: &Shell) -> bool {
  let at = |shell: &Shell| (sketch_pixel(shell, (0.0, 0.0)), sketch_pixel(shell, (WIDTH, HEIGHT)));
  let mut last = at(shell);
  let mut steady = 0;
  for _ in 0..60 {
    shell.viewport.settle_camera();
    sleep(100).await;
    let now = at(shell);
    steady = if now == last && now.0.is_some() { steady + 1 } else { 0 };
    last = now;
    if steady >= 3 {
      return true;
    }
  }
  false
}

/// Two real clicks with the rectangle tool; the corners are looked up again for each attempt.
pub(crate) async fn click_corners(shell: &Shell, input: &RealInput) -> Option<((f64, f64), bool)> {
  action(shell, "rectangle");
  let first = sketch_pixel(shell, (0.0, 0.0))?;
  let second = sketch_pixel(shell, (WIDTH, HEIGHT))?;
  // The pointer first rests on the corner, so the window has seen it (and the tool its move) before the press.
  let rested = input.move_to(first).await;
  sleep(200).await;
  let moved = rested && input.click(first).await && input.click(second).await;
  wait_idle(shell).await;
  Some((first, moved))
}

/// New Sketch on XY and a rectangle drawn with two real clicks.
async fn draw_rectangle(shell: &Shell, input: &RealInput, report: &Report) -> bool {
  let started = start_sketch(shell).await;
  let settled = settle_view(shell).await;
  let (mut first, mut moved, mut attempts) = ((0.0, 0.0), false, 0);
  while attempts < RECTANGLE_ATTEMPTS && !(moved && status(shell).contains("freedom")) {
    attempts += 1;
    match click_corners(shell, input).await {
      Some((corner, done)) => (first, moved) = (corner, done),
      None => break,
    }
  }
  let text = status(shell);
  let (count, x, y) = input.presses();
  let (mode, under) = (shell.viewport.mode(), widget_at(shell, first));
  report.borrow_mut().check(
    &format!(
      "flow: two real clicks draw a rectangle (status: '{}'; attempts {}, view settled: {}; viewport mode {:?}, \
      widget under the first corner: {}; pointer now {:.1?}, window saw {} presses, last at ({:.1}, {:.1}))",
      text,
      attempts,
      settled,
      mode,
      under,
      input.pointer(),
      count,
      x,
      y
    ),
    started && moved && text.contains("freedom"),
  );
  started && moved && text.contains("freedom")
}

/// The Finish Sketch button, pressed with a real click; what it does is read from the button, the tool and the
/// timeline.
async fn finish(shell: &Shell, input: &RealInput, report: &Report) -> bool {
  let fired = Rc::new(Cell::new(0u32));
  let button = button_labelled(shell, "Finish Sketch");
  if let Some(button) = button.as_ref().and_then(|b| b.downcast_ref::<gtk::Button>()) {
    let fired = Rc::clone(&fired);
    button.connect_clicked(move |_| fired.set(fired.get() + 1));
  }
  let reached = button.as_ref().map(count_buttons);
  let aimed = button.as_ref().and_then(|button| centre(shell, button));
  let under = aimed.map(|at| widget_at(shell, at)).unwrap_or_default();
  let clicked = press_button(shell, input, "Finish Sketch").await;
  let ended = wait_for(|| shell.tools.last_end() == Some(("sketch", ToolState::Committed))).await;
  wait_idle(shell).await;
  report.borrow_mut().check(
    &format!(
      "flow: a real click on 'Finish Sketch' ends sketch mode (button found: {clicked} at {aimed:.1?}, \
      widget under it: {under}, tool ended: {ended}, button signal fired {} times, the button saw \
      (presses, releases) {:?}, sketch steps {})",
      fired.get(),
      reached.map(|counts| counts.get()),
      sketch_steps(shell)
    ),
    clicked && ended && sketch_steps(shell) == 1,
  );
  check_finished_screen(shell, report).await;
  ended
}

/// The screen after Finish Sketch: no button, no palette, the viewport picks again.
async fn check_finished_screen(shell: &Shell, report: &Report) {
  let gone = wait_for(|| button_labelled(shell, "Finish Sketch").is_none()).await;
  report.borrow_mut().check(
    &format!(
      "flow: after Finish Sketch the button and the palette are gone and the viewport picks again (button \
      gone: {gone}, sketch drawn in the viewport: {} overlay items, palette bar on screen: {}, viewport \
      mode {:?}, active tool {:?})",
      shell.tools.overlay_items().len(),
      smoke_input::class_mapped(shell, "daidalos-palette"),
      shell.viewport.mode(),
      shell.tools.active_tool()
    ),
    gone
      && !shell.tools.overlay_items().is_empty()
      && !smoke_input::class_mapped(shell, "daidalos-palette")
      && shell.viewport.mode().picks()
      && shell.tools.active_tool().is_none(),
  );
}

/// The corner at the origin of the sketch, the middle of its lower edge and a point inside, in window pixels.
fn sketch_points(shell: &Shell) -> Option<[(f64, f64); 3]> {
  let at = |x: f32, y: f32| world_pixel(shell, glam::Vec3::new(x, y, 0.0));
  Some([
    at(0.0, 0.0)?,
    at((WIDTH / 2.0) as f32, 0.0)?,
    at((WIDTH / 2.0) as f32, (HEIGHT / 2.0) as f32)?,
  ])
}

/// Whether a sketch element is a point (a vertex) and not a curve (an edge); `None` when the sketch has no such
/// element.
fn element_is_point(shell: &Shell, item: &SelectionItem) -> Option<bool> {
  let SelectionItem::SketchElement { sketch, element } = *item else {
    return None;
  };
  let model = shell.session.model()?;
  let output = model.sketch_output(StepId(sketch))?;
  let (_, entity) = output.sketch.entities().find(|(id, _)| id.index() as u64 == element)?;
  Some(matches!(entity.kind, EntityKind::Point { .. }))
}

/// Whether `item` is what the owner expects for `what`: a point, a curve or a profile.
fn is_expected(shell: &Shell, what: &str, item: &SelectionItem) -> bool {
  match what {
    "a vertex" => element_is_point(shell, item) == Some(true),
    "an edge" => element_is_point(shell, item) == Some(false),
    _ => matches!(item, SelectionItem::Profile { .. }),
  }
}

/// What a real click at `at` selected, as one check: `what` names the item the owner expects.
async fn pick_check(shell: &Shell, input: &RealInput, report: &Report, (what, at): (&str, (f64, f64))) {
  input.click(at).await;
  let items = selected(shell);
  report.borrow_mut().check(
    &format!("flow: a real click on {what} of the finished sketch selects it (selection: {items:?})"),
    items.iter().any(|item| is_expected(shell, what, item)),
  );
}

/// Real clicks on the vertex, the edge and the inside of the finished sketch, then Ctrl+click.
async fn pick_sketch(shell: &Shell, input: &RealInput, report: &Report) {
  shell.viewport.settle_camera();
  sleep(300).await;
  let Some([corner, edge, inside]) = sketch_points(shell) else {
    report
      .borrow_mut()
      .check("flow: the finished sketch is on the screen", false);
    return;
  };
  pick_check(shell, input, report, ("a vertex", corner)).await;
  pick_check(shell, input, report, ("an edge", edge)).await;
  pick_check(shell, input, report, ("the inside (a profile)", inside)).await;
  input.click_with(edge, CTRL).await;
  let items = selected(shell);
  report.borrow_mut().check(
    &format!("flow: Ctrl+click on an edge adds it to the selection (selection: {items:?})"),
    items.len() >= 2 && items.last().is_some_and(|item| is_expected(shell, "an edge", item)),
  );
}

/// AC-13.6: a double click on the sketch's chip in the timeline opens it again, and finishing keeps its place.
async fn reopen_sketch(shell: &Shell, input: &RealInput, report: &Report) -> bool {
  let chip = smoke_input::with_class(shell, "daidalos-step").and_then(|chip| centre(shell, &chip));
  let Some(chip) = chip else {
    report
      .borrow_mut()
      .check("flow: the timeline shows the sketch chip", false);
    return false;
  };
  input.double_click(chip).await;
  let open = wait_for(|| shell.tools.active_tool() == Some("sketch") && shell.tools.sketch_frame().is_some()).await;
  report.borrow_mut().check(
    &format!(
      "flow: a real double click on the sketch chip in the timeline opens the sketch again (open: {open}, \
      active tool {:?}, chip at {chip:.1?}, widget there: {})",
      shell.tools.active_tool(),
      widget_at(shell, chip)
    ),
    open,
  );
  open && finish_reopened(shell, input, report).await
}

async fn finish_reopened(shell: &Shell, input: &RealInput, report: &Report) -> bool {
  let clicked = press_button(shell, input, "Finish Sketch").await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  let first = shell
    .session
    .document()
    .timeline()
    .first()
    .map(|step| matches!(step.kind, StepKind::Sketch(_)));
  report.borrow_mut().check(
    &format!(
      "flow: finishing the reopened sketch ends sketch mode and keeps its place (clicked: {clicked}, \
      ended: {ended}, sketch steps {}, first step is the sketch: {first:?})",
      sketch_steps(shell)
    ),
    clicked && ended && sketch_steps(shell) == 1 && first == Some(true),
  );
  ended
}

/// A key in a new sketch with nothing drawn ends sketch mode and adds no step (AC-13.2, AC-13.5).
async fn finish_empty(shell: &Shell, input: &RealInput, report: &Report, (name, key, presses): (&str, u32, u32)) {
  let before = shell.session.document().timeline().len();
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  action(shell, "plane-xy");
  let started = wait_for(|| shell.tools.sketch_frame().is_some()).await;
  sleep(300).await;
  for _ in 0..presses {
    input.key(key).await;
  }
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  let after = shell.session.document().timeline().len();
  report.borrow_mut().check(
    &format!(
      "flow: {name} in a new sketch with nothing drawn ends sketch mode and adds no step (started: \
      {started}, ended: {ended}, steps {before} -> {after})"
    ),
    started && ended && before == after,
  );
}

/// The private compositor gives the window the keyboard focus only when the first key arrives; a modifier pressed before
/// that is lost (a Ctrl+click would be a plain click). A Shift press, which nothing reacts to, takes care of that first.
pub(crate) async fn wake_keyboard(shell: &Shell, input: &RealInput) {
  shell.window.present();
  input.key(SHIFT).await;
  wait_for(|| shell.window.is_active()).await;
  sleep(200).await;
}

/// A new, empty document, the window large and presented.
async fn prepare(shell: &Shell, report: &Report) -> bool {
  shell.window.maximize();
  shell.window.present();
  sleep(500).await;
  report.borrow_mut().check(
    &format!(
      "flow: the window of the private compositor (active: {}, focus: {:?}; a private mutter gives no \
      keyboard focus, keys still arrive)",
      shell.window.is_active(),
      GtkWindowExt::focus(&shell.window).map(|widget| widget.type_().name())
    ),
    true,
  );
  ActionGroupExt::activate_action(&shell.window, "new", None);
  let empty = wait_for(|| shell.session.document().timeline().is_empty()).await;
  sleep(500).await;
  report
    .borrow_mut()
    .check("flow: the part starts from an empty document", empty);
  empty
}

/// What follows a finished sketch: picks, reopening, empty sketches, then the tool dialogs.
async fn after_finish(shell: &Shell, input: &RealInput, report: &Report) {
  pick_sketch(shell, input, report).await;
  crate::smoke_flow_measure::run(shell, input, report).await;
  reopen_sketch(shell, input, report).await;
  finish_empty(shell, input, report, ("Enter", RETURN, 1)).await;
  finish_empty(shell, input, report, ("Escape (the first only asks)", ESCAPE, 2)).await;
  crate::smoke_flow_tools::run(shell, input, report).await;
  crate::smoke_flow_settings::run(shell, input, report).await;
  crate::smoke_flow_modify::run(shell, input, report).await;
  crate::smoke_flow_attack::run(shell, input, report).await;
}

/// True when real input may be driven; else the reason is on the report.
fn input_allowed(report: &Report) -> bool {
  match smoke_input::mode() {
    smoke_input::Mode::Real => true,
    smoke_input::Mode::Skipped => {
      report.borrow_mut().check(
        "flow: skipped (needs DAIDALOS_SMOKE_INPUT=remote-desktop in a private compositor, packaging/ci/real-input.sh)",
        true,
      );
      false
    }
    smoke_input::Mode::Refused => {
      report.borrow_mut().check(
        "flow: real input was asked for but this is not the private compositor and bus of packaging/ci/real-input.sh \
        (WAYLAND_DISPLAY daidalos-real-input-*, DAIDALOS_REAL_INPUT_INNER=1), so nothing was driven",
        false,
      );
      false
    }
  }
}

pub async fn run(shell: &Shell, report: &Report) {
  if !input_allowed(report) {
    return;
  }
  let Some(input) = RealInput::start(shell).await else {
    report
      .borrow_mut()
      .check("flow: the compositor accepts input (RemoteDesktop session)", false);
    return;
  };
  wake_keyboard(shell, &input).await;
  if sketch_flow(shell, &input, report).await {
    after_finish(shell, &input, report).await;
    tester_attacks(shell, &input, report).await;
  }
}

/// The Tester's attacks at the end of the part: the view, the keys, the Create/Edit bar and its menus, the origin axes and
/// planes of the dialogs, and the handles of the dialogs.
async fn tester_attacks(shell: &Shell, input: &RealInput, report: &Report) {
  crate::smoke_flow_view_attack::run(shell, input, report).await;
  crate::smoke_flow_attack_keys::run(shell, input, report).await;
  crate::smoke_flow_attack_bar::run(shell, input, report).await;
  crate::smoke_flow_attack_origin::run(shell, input, report).await;
  crate::smoke_flow_attack_drag::run(shell, input, report).await;
  crate::smoke_flow_boxes::run(shell, input, report).await;
  crate::smoke_flow_attack_sketch_view::run(shell, input, report).await;
}

/// Prepares, shows the view, draws and finishes a rectangle; false at the first step that fails.
async fn sketch_flow(shell: &Shell, input: &RealInput, report: &Report) -> bool {
  prepare(shell, report).await
    && crate::smoke_flow_view::run(shell, input, report).await
    && draw_rectangle(shell, input, report).await
    && finish(shell, input, report).await
}
