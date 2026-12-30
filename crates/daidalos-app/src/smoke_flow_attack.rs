//! Tester attacks on Finish Sketch in odd states, with real input (the part `flow`, after everything else): a drawing
//! half done, undo and redo around a finished sketch, and Escape after a drawing was stepped back. Every check says
//! what it saw.

use gtk::gio::prelude::ActionGroupExt;

use crate::smoke::{Report, sleep};
use crate::smoke_flow::{ESCAPE, press_button, settle_view, sketch_pixel, sketch_steps, start_sketch};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, wait_idle};
use crate::window::Shell;

async fn begin(shell: &Shell, input: &RealInput) -> bool {
  let started = start_sketch(shell).await;
  // A new sketch does not turn the view by itself (FR-19, Auto-fit view is off): the owner presses Look At.
  action(shell, "look-at");
  settle_view(shell).await;
  input.move_to((10.0, 10.0)).await;
  started
}

/// One real click on the first corner of a rectangle (the drawing is pending), then Finish Sketch.
async fn finish_mid_drawing(shell: &Shell, input: &RealInput, report: &Report) {
  let before = sketch_steps(shell);
  let started = begin(shell, input).await;
  action(shell, "rectangle");
  let at = sketch_pixel(shell, (0.0, 0.0));
  if let Some(at) = at {
    input.move_to(at).await;
    sleep(200).await;
    input.click(at).await;
  }
  let clicked = press_button(shell, input, "Finish Sketch").await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  report.borrow_mut().check(
    &format!(
      "attack: Finish Sketch with a rectangle half drawn ends sketch mode (started {started}, corner {at:?}, \
      clicked {clicked}, ended {ended}, sketch steps {before} -> {})",
      sketch_steps(shell)
    ),
    started && clicked && ended,
  );
}

/// A real click on the sketch's origin.
async fn first_click(shell: &Shell, input: &RealInput) {
  if let Some(a) = sketch_pixel(shell, (0.0, 0.0)) {
    input.move_to(a).await;
    sleep(200).await;
    input.click(a).await;
  }
}

/// One real line in a new sketch, ended with Escape, then Finish Sketch. Returns (started and clicked, ended).
async fn finished_line(shell: &Shell, input: &RealInput) -> (bool, bool) {
  let started = begin(shell, input).await;
  action(shell, "line");
  if let Some(b) = sketch_pixel(shell, (30.0, 10.0)) {
    first_click(shell, input).await;
    input.click(b).await;
    input.key(ESCAPE).await;
  }
  let clicked = press_button(shell, input, "Finish Sketch").await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  (started && clicked, ended)
}

/// One undo or redo through the window action; returns the number of sketch steps afterwards.
async fn step_history(shell: &Shell, name: &str) -> usize {
  ActionGroupExt::activate_action(&shell.window, name, None);
  wait_idle(shell).await;
  sketch_steps(shell)
}

/// A finished sketch with a line, undone and redone: sketch mode must not come back.
///
/// This pins today's behaviour (finding F2; owner decision 2026-12-30: per-piece undo is kept, pieces + 1 steps):
/// every finished piece is its own undo step, so one undo after Finish Sketch only takes back the line and leaves the
/// sketch step; the second undo removes the step and redo brings it back.
async fn undo_redo(shell: &Shell, input: &RealInput, report: &Report) {
  let before = sketch_steps(shell);
  let (started, ended) = finished_line(shell, input).await;
  let made = sketch_steps(shell);
  let first = step_history(shell, "undo").await;
  let second = step_history(shell, "undo").await;
  let idle_after_undo = shell.tools.active_tool().is_none();
  let redone = step_history(shell, "redo").await;
  let idle_after_redo = shell.tools.active_tool().is_none();
  report.borrow_mut().check(
    &format!(
      "attack: undo and redo around a finished sketch (started {started}, ended {ended}; steps {before} -> made \
      {made} -> undo {first} -> undo {second} (idle {idle_after_undo}) -> redo {redone} (idle {idle_after_redo}))"
    ),
    started
      && ended
      && made == before + 1
      && first == before + 1
      && second == before
      && redone == before + 1
      && idle_after_undo
      && idle_after_redo,
  );
}

/// A line half drawn: the first Escape steps back the pending point, the second leaves the drawing tool, and the sketch
/// stays open until the Escape pair at the end.
async fn escape_steps_back(shell: &Shell, input: &RealInput, report: &Report) {
  let started = begin(shell, input).await;
  action(shell, "line");
  first_click(shell, input).await;
  input.key(ESCAPE).await;
  let open_after_one = shell.tools.active_tool() == Some("sketch");
  input.key(ESCAPE).await;
  let open_after_two = shell.tools.active_tool() == Some("sketch");
  input.key(ESCAPE).await;
  input.key(ESCAPE).await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  report.borrow_mut().check(
    &format!(
      "attack: Escape steps back a half drawn line, the sketch stays open until the Escape pair (started {started}, \
      open after 1: {open_after_one}, after 2: {open_after_two}, ended after 4: {ended})"
    ),
    started && open_after_one && open_after_two && ended,
  );
}

pub(crate) async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  finish_mid_drawing(shell, input, report).await;
  undo_redo(shell, input, report).await;
  escape_steps_back(shell, input, report).await;
}
