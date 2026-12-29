//! The flow part of the smoke run (T-68, T-79, AC-15.1): the sketch workflow done with real input. Every pointer move,
//! click and key reaches the window through the compositor (`smoke_input`), so the GTK gestures, the focus handling and
//! the buttons are in the path, as they are for the owner. The other parts call the viewport or the tool directly and
//! pass while a click in the window does nothing.
//!
//! It runs only with `DAIDALOS_SMOKE_INPUT=remote-desktop` in a private compositor (`packaging/ci/real-input.sh`).
//! Every check says what it saw, so a failing line is already the reproduction of the defect.

use daidalos_model::document::StepKind;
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
fn sketch_pixel(shell: &Shell, uv: (f64, f64)) -> Option<(f64, f64)> {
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

/// New Sketch on XY and a rectangle drawn with two real clicks.
async fn draw_rectangle(shell: &Shell, input: &RealInput, report: &Report) -> bool {
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  action(shell, "plane-xy");
  let started = wait_for(|| shell.tools.sketch_frame().is_some()).await;
  shell.viewport.settle_camera();
  sleep(300).await;
  action(shell, "rectangle");
  let corners = (sketch_pixel(shell, (0.0, 0.0)), sketch_pixel(shell, (WIDTH, HEIGHT)));
  let (Some(first), Some(second)) = corners else {
    report
      .borrow_mut()
      .check("flow: the sketch plane is on the screen", false);
    return false;
  };
  let moved = input.click(first).await && input.click(second).await;
  wait_idle(shell).await;
  let text = status(shell);
  let (count, x, y) = input.presses();
  let (mode, under) = (shell.viewport.mode(), widget_at(shell, first));
  report.borrow_mut().check(
    &format!(
      "flow: two real clicks draw a rectangle (status: '{text}'; viewport mode {mode:?}, widget under the first corner: {under}; aimed at {first:.1?} and {second:.1?}, pointer now {:.1?}, window saw {count} presses, last at ({x:.1}, {y:.1}))",
      input.pointer()
    ),
    started && moved && text.contains("freedom"),
  );
  started && moved
}

/// The Finish Sketch button, pressed with a real click; what it does is read from the button, the tool and the timeline.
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
      "flow: a real click on 'Finish Sketch' ends sketch mode (button found: {clicked} at {aimed:.1?}, widget under it: {under}, tool ended: {ended}, button signal fired {} times, the button saw (presses, releases) {:?}, sketch steps {})",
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
      "flow: after Finish Sketch the button and the palette are gone and the viewport picks again (button gone: {gone}, palette bar on screen: {}, viewport mode {:?}, active tool {:?})",
      smoke_input::class_mapped(shell, "daidalos-palette"),
      shell.viewport.mode(),
      shell.tools.active_tool()
    ),
    gone && !smoke_input::class_mapped(shell, "daidalos-palette") && shell.viewport.mode().picks() && shell.tools.active_tool().is_none(),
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

/// What a real click at `at` selected, as one check: `what` names the item the owner expects.
async fn pick_check(shell: &Shell, input: &RealInput, report: &Report, (what, at): (&str, (f64, f64))) {
  input.click(at).await;
  let items = selected(shell);
  let fits = |item: &SelectionItem| match what {
    "an edge" => matches!(item, SelectionItem::SketchElement { .. }),
    "a vertex" => matches!(item, SelectionItem::SketchElement { .. } | SelectionItem::Vertex { .. }),
    _ => matches!(item, SelectionItem::Profile { .. }),
  };
  report.borrow_mut().check(
    &format!("flow: a real click on {what} of the finished sketch selects it (selection: {items:?})"),
    items.iter().any(fits),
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
    items.len() >= 2,
  );
}

/// Enter in a sketch with nothing being drawn ends it (AC-13.2).
async fn finish_with_enter(shell: &Shell, input: &RealInput, report: &Report) {
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  action(shell, "plane-xy");
  let started = wait_for(|| shell.tools.sketch_frame().is_some()).await;
  sleep(300).await;
  input.key(RETURN).await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  report.borrow_mut().check(
    &format!("flow: Enter in a sketch with nothing drawn ends sketch mode (started: {started}, ended: {ended})"),
    started && ended,
  );
}

/// A new, empty document, the window large and presented.
async fn prepare(shell: &Shell, report: &Report) -> bool {
  shell.window.maximize();
  shell.window.present();
  sleep(500).await;
  report.borrow_mut().check(
    &format!(
      "flow: the window of the private compositor (active: {}, focus: {:?}; a private mutter gives no keyboard focus, keys still arrive)",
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

pub async fn run(shell: &Shell, report: &Report) {
  if !smoke_input::requested() {
    report.borrow_mut().check(
      "flow: skipped (needs DAIDALOS_SMOKE_INPUT=remote-desktop in a private compositor, packaging/ci/real-input.sh)",
      true,
    );
    return;
  }
  let Some(input) = RealInput::start(shell).await else {
    report
      .borrow_mut()
      .check("flow: the compositor accepts input (RemoteDesktop session)", false);
    return;
  };
  if prepare(shell, report).await && draw_rectangle(shell, &input, report).await && finish(shell, &input, report).await
  {
    pick_sketch(shell, &input, report).await;
    crate::smoke_flow_tools::run(shell, &input, report).await;
    finish_with_enter(shell, &input, report).await;
  }
}
