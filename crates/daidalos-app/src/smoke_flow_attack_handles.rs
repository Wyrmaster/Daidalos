//! Tester attacks on the on-canvas handles with real pointer events (FR-26, AC-26.1, AC-26.8), run at the end of the part
//! `flow`: Escape in the middle of a drag of the Move arrow cancels the dialog (no step), and OK (Enter) in the middle of a drag closes
//! the dialog, takes the handles away and leaves the step, the camera and the document alone when the button goes up later.

use crate::smoke::{Report, sleep};
use crate::smoke_flow::{ESCAPE, RETURN};
use crate::smoke_flow_handles::{Context, KEY_M, on_arrow, open_on_block, pose};
use crate::smoke_flow_picks::{steps, undo_to};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::window::Shell;

const ARROW: &str = "x";

/// A real press on the shaft of the x arrow and a move of 40 pixels along it, the button still down. Gives the field text
/// before and in the middle.
async fn hold_the_arrow(ctx: Context<'_>, dialog: &crate::smoke_features::Dialog) -> Option<(String, String)> {
  let (shell, input, _) = ctx;
  wait_for(|| shell.viewport.handle_screen(ARROW).is_some()).await;
  let before = dialog.1.values().text(ARROW).to_string();
  for along in [26.0, 36.0, 16.0, 6.0] {
    let Some(((grab, _), (target, _))) = on_arrow(shell, ARROW, along).zip(on_arrow(shell, ARROW, along + 40.0)) else {
      continue;
    };
    input.move_to(grab).await;
    sleep(150).await;
    if shell.viewport.handle_hover() != Some(ARROW) {
      continue;
    }
    input.hold(grab, target).await;
    return Some((before, dialog.1.values().text(ARROW).to_string()));
  }
  None
}

async fn escape_in_the_middle(ctx: Context<'_>) {
  let (shell, input, report) = ctx;
  let Some((dialog, steps_before)) = open_on_block(ctx, ("move", "Move", KEY_M)).await else {
    report.borrow_mut().check("attack: Move opens on the block", false);
    return;
  };
  let camera = pose(shell);
  let held = hold_the_arrow(ctx, &dialog).await;
  let dragging = shell.viewport.handle_dragging();
  input.key(ESCAPE).await;
  sleep(250).await;
  let after_escape = dialog.1.values().text(ARROW).to_string();
  let still = shell.viewport.handle_dragging();
  let open = shell.tools.active_tool().is_some();
  input.let_go().await;
  let final_text = dialog.1.values().text(ARROW).to_string();
  let (before, middle) = held.clone().unwrap_or_default();
  report.borrow_mut().check(
    &format!(
      "attack: Escape in the middle of a drag of the Move arrow cancels the dialog like anywhere else and ends the drag, no step is made (steps {steps_before} -> {}; field {before:?} -> \
      {middle:?} while dragging, {after_escape:?} after Escape, {final_text:?} after the button went up; dragging \
      {dragging} -> {still}; dialog still open {open}; camera unchanged {})",
      steps(shell),
      pose(shell) == camera
    ),
    held.is_some()
      && dragging
      && middle != before
      && !open
      && steps(shell) == steps_before
      && !still
      && pose(shell) == camera,
  );
  if shell.tools.active_tool().is_some() {
    input.key(ESCAPE).await;
    wait_for(|| shell.tools.active_tool().is_none()).await;
  }
  undo_to(shell, steps_before).await;
}

async fn enter_in_the_middle(ctx: Context<'_>) {
  let (shell, input, report) = ctx;
  let Some((dialog, steps_before)) = open_on_block(ctx, ("move", "Move", KEY_M)).await else {
    report
      .borrow_mut()
      .check("attack: Move opens on the block again", false);
    return;
  };
  let camera = pose(shell);
  let held = hold_the_arrow(ctx, &dialog).await;
  input.key(RETURN).await;
  let closed = wait_for(|| shell.tools.active_tool().is_none()).await;
  sleep(400).await;
  let dragging = shell.viewport.handle_dragging();
  let handles_gone = shell.viewport.handle_screen(ARROW).is_none();
  let committed = steps(shell);
  let text = dialog.1.values().text(ARROW).to_string();
  input.let_go().await;
  sleep(300).await;
  let (before, middle) = held.clone().unwrap_or_default();
  report.borrow_mut().check(
    &format!(
      "attack: Enter in the middle of a drag of the Move arrow closes the dialog and takes the handles away; letting go \
      later changes nothing (field {before:?} -> {middle:?} -> {text:?}, closed {closed}, dragging {dragging}, handles \
      gone {handles_gone}, steps {steps_before} -> {committed} -> {}, camera unchanged {})",
      steps(shell),
      pose(shell) == camera
    ),
    held.is_some()
      && closed
      && !dragging
      && handles_gone
      && steps(shell) == committed
      && pose(shell) == camera,
  );
  undo_to(shell, steps_before).await;
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  // The same corner view as the handle checks of the flow: an axis seen end-on cannot be dragged.
  let before = pose(shell);
  shell
    .viewport
    .show_view_fitted(crate::viewport::pose::StandardView::Isometric, false);
  shell.viewport.settle_camera();
  escape_in_the_middle((shell, input, report)).await;
  enter_in_the_middle((shell, input, report)).await;
  shell.viewport.jump_to_pose(before);
}
