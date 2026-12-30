//! The viewport of the flow part (T-88, AC-18.1 to AC-18.4, AC-19.1 to AC-19.5): the origin plane quads only wait for a
//! click while a new sketch asks for its plane, and the camera stays where the owner put it through a sketch, an
//! extrude and an edit while "Auto-fit view" is off, and fits when it is on. The clicks are real pointer events.

use adw::prelude::*;
use daidalos_model::document::OriginPlane;
use glam::{Vec2, Vec3};
use gtk::gio::prelude::{ActionGroupExt, ActionMapExt};

use crate::forms::extrude::DISTANCE;
use crate::smoke::{Report, sleep};
use crate::smoke_features::{commit, ready, undo};
use crate::smoke_flow::{ESCAPE, click_corners, press_button, world_pixel};
use crate::smoke_flow_settings::open_settings;
use crate::smoke_flow_tools::{KEY_X, open_with_keys};
use crate::smoke_input::{RealInput, centre, with_class};
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, wait_idle};
use crate::viewport::pose::Pose;
use crate::window::Shell;

/// The camera once it has come to rest.
fn camera(shell: &Shell) -> Pose {
  shell.viewport.settle_camera();
  shell.viewport.camera().pose()
}

/// The two axes that span an origin plane, as the quads are drawn.
fn spans(plane: OriginPlane) -> (Vec3, Vec3) {
  match plane {
    OriginPlane::Xy => (Vec3::X, Vec3::Y),
    OriginPlane::Xz => (Vec3::X, Vec3::Z),
    OriginPlane::Yz => (Vec3::Y, Vec3::Z),
  }
}

/// A window position inside the quad of `plane` where a click chooses that plane (the quads overlap near the origin,
/// so the position is looked for with the picker itself).
fn quad_pixel(shell: &Shell, plane: OriginPlane) -> Option<(f64, f64)> {
  let (u, v) = spans(plane);
  let offsets = [6.0_f32, 10.0, 14.0, 18.0, -6.0, -10.0, -14.0, -18.0];
  offsets
    .iter()
    .flat_map(|a| offsets.iter().map(move |b| u * *a + v * *b))
    .find(|point| {
      let local: Option<Vec2> = shell.viewport.project(*point);
      local.is_some_and(|at| shell.viewport.origin_plane_at(at) == Some(plane))
    })
    .and_then(|point| world_pixel(shell, point))
}

/// The defaults: no quads, no switches for them, Auto-fit view off.
fn defaults(shell: &Shell, report: &Report) {
  let planes = shell.viewport.options().planes;
  let switches = ["show-planes", "show-axes"]
    .iter()
    .any(|name| shell.window.lookup_action(name).is_some());
  let fit = shell.viewport.auto_fit_on();
  report.borrow_mut().check(
    &format!(
      "flow: with no tool the origin plane quads are not drawn, the View menu has no switch for planes or axes and \
      Auto-fit view is off (planes {planes}, switches {switches}, auto-fit {fit})"
    ),
    !planes && !switches && !fit,
  );
}

/// New Sketch shows the quads and a real click on the XY quad starts the sketch on that plane.
async fn click_a_quad(shell: &Shell, input: &RealInput, report: &Report, start: Pose) -> bool {
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  sleep(300).await;
  let shown = shell.viewport.options().planes;
  let found = [OriginPlane::Xy, OriginPlane::Xz, OriginPlane::Yz].map(|plane| quad_pixel(shell, plane));
  let Some(at) = found[0] else {
    report.borrow_mut().check(
      &format!("flow: the three quads can be clicked (pixels {found:?})"),
      false,
    );
    return false;
  };
  input.move_to(at).await;
  sleep(200).await;
  input.click(at).await;
  let open = wait_for(|| shell.tools.sketch_frame().is_some()).await;
  let normal = shell.tools.sketch_frame().map(|frame| frame.normal());
  let (hidden, same) = (!shell.viewport.options().planes, camera(shell) == start);
  report.borrow_mut().check(
    &format!(
      "flow: New Sketch shows the origin plane quads, a real click on the XY quad starts the sketch on that plane, the \
      quads go away and the view stays (shown {shown}, quads at {found:.0?}, open {open}, normal {normal:?}, hidden \
      {hidden}, camera unchanged {same})"
    ),
    shown && found.iter().all(Option::is_some) && open && normal == Some(glam::DVec3::Z) && hidden && same,
  );
  open
}

/// A rectangle with two real clicks and Finish Sketch.
async fn draw_and_finish(shell: &Shell, input: &RealInput, report: &Report, start: Pose) -> bool {
  let drawn = click_corners(shell, input).await.is_some_and(|(_, done)| done);
  let clicked = press_button(shell, input, "Finish Sketch").await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  let same = camera(shell) == start;
  report.borrow_mut().check(
    &format!(
      "flow: a sketch drawn and finished leaves the camera where it was (drawn {drawn}, finished {clicked}, ended \
      {ended}, quads {}, camera unchanged {same})",
      shell.viewport.options().planes
    ),
    drawn && clicked && ended && same && !shell.viewport.options().planes,
  );
  ended
}

/// Extrude of the sketch with the real accelerator; the quads are not drawn while the dialog is open.
async fn extrude(shell: &Shell, input: &RealInput, report: &Report, start: Pose) -> bool {
  let Some(dialog) = open_with_keys(shell, input, "extrude", KEY_X).await else {
    report
      .borrow_mut()
      .check("flow: Ctrl+Shift+X opens the Extrude dialog", false);
    return false;
  };
  let quads = shell.viewport.options().planes;
  dialog.1.set_text(DISTANCE, "5 mm");
  let preview = ready(&dialog.1).await;
  let done = preview && commit(shell, &dialog.0, "extrude").await;
  let arrived = wait_for(|| shell.viewport.body_count() == 1).await;
  sleep(300).await;
  let same = camera(shell) == start;
  report.borrow_mut().check(
    &format!(
      "flow: an extrude with the dialog open leaves the camera where it was and draws no quads (quads {quads}, \
      preview {preview}, committed {done}, body shown {arrived}, camera unchanged {same})"
    ),
    !quads && done && arrived && same,
  );
  done
}

/// Reopens the sketch with a double click on its chip and finishes it again: an edit.
async fn edit_sketch(shell: &Shell, input: &RealInput, report: &Report, start: Pose) -> bool {
  let chip = with_class(shell, "daidalos-step").and_then(|chip| centre(shell, &chip));
  let Some(chip) = chip else {
    report
      .borrow_mut()
      .check("flow: the timeline shows the sketch chip", false);
    return false;
  };
  input.double_click(chip).await;
  let open = wait_for(|| shell.tools.sketch_frame().is_some()).await;
  sleep(300).await;
  let opened_same = camera(shell) == start;
  let clicked = press_button(shell, input, "Finish Sketch").await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  sleep(300).await;
  let same = camera(shell) == start;
  report.borrow_mut().check(
    &format!(
      "flow: editing the sketch again leaves the camera where it was (open {open}, camera unchanged when opened \
      {opened_same}, finished {clicked}, ended {ended}, camera unchanged afterwards {same})"
    ),
    open && opened_same && clicked && ended && same,
  );
  ended
}

/// Undo and redo bring the body back: the camera answers to the switch only.
async fn undo_redo(shell: &Shell) -> Pose {
  undo(shell).await;
  wait_for(|| shell.viewport.body_count() == 0).await;
  ActionGroupExt::activate_action(&shell.window, "redo", None);
  wait_idle(shell).await;
  wait_for(|| shell.viewport.body_count() == 1).await;
  sleep(500).await;
  camera(shell)
}

/// The switch in the Settings window, flipped while the window is open (Escape closes it again).
async fn set_auto_fit(shell: &Shell, input: &RealInput, on: bool) -> bool {
  let Some(dialog) = open_settings(shell, input).await else {
    return false;
  };
  dialog.set_auto_fit_active(on);
  sleep(100).await;
  input.key(ESCAPE).await;
  wait_for(|| shell.window.visible_dialog().is_none()).await;
  dialog.dismiss();
  shell.viewport.auto_fit_on() == on
}

/// With the switch on the body that comes back is fitted, with it off it is not (the owner's own zoom stays).
async fn switch_on_and_off(shell: &Shell, input: &RealInput, report: &Report, start: Pose) {
  let on = set_auto_fit(shell, input, true).await;
  let fitted = undo_redo(shell).await;
  report.borrow_mut().check(
    &format!(
      "flow: with Auto-fit view on the model that changes its extent is fitted (switch {on}, camera {fitted:?})"
    ),
    on && fitted != start,
  );
  turns_to_plane(shell, report, fitted).await;
  let off = set_auto_fit(shell, input, false).await;
  shell.viewport.zoom_by(0.5);
  let zoomed = camera(shell);
  let after = undo_redo(shell).await;
  report.borrow_mut().check(
    &format!(
      "flow: with Auto-fit view off again the owner's zoom stays when the model changes (switch off {off}, \
      zoomed {zoomed:?}, afterwards {after:?})"
    ),
    off && zoomed != fitted && after == zoomed,
  );
}

/// With the switch on a new sketch turns the view to look straight at its plane (here YZ).
async fn turns_to_plane(shell: &Shell, report: &Report, before: Pose) {
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  action(shell, "plane-yz");
  let open = wait_for(|| shell.tools.sketch_frame().is_some()).await;
  sleep(700).await;
  let after = camera(shell);
  action(shell, "finish");
  wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  report.borrow_mut().check(
    &format!(
      "flow: with Auto-fit view on a new sketch turns the view to its plane (open {open}, orientation {:?} -> {:?})",
      before.orientation, after.orientation
    ),
    open && after.orientation != before.orientation,
  );
}

/// Undoes everything the part made, so the rest of the flow starts from an empty document.
async fn clean_up(shell: &Shell, input: &RealInput) -> bool {
  for _ in 0..6 {
    if shell.session.document().timeline().is_empty() {
      break;
    }
    undo(shell).await;
  }
  // The Settings window took the keyboard focus and gave it back; the next keys must reach the window as before.
  crate::smoke_flow::wake_keyboard(shell, input).await;
  // The owner's Isometric view button with a fit brings the view back to a known place for the rest of the flow.
  shell
    .viewport
    .show_view_fitted(crate::viewport::pose::StandardView::Isometric, false);
  shell.viewport.settle_camera();
  shell.session.document().timeline().is_empty()
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) -> bool {
  defaults(shell, report);
  let start = camera(shell);
  if click_a_quad(shell, input, report, start).await
    && draw_and_finish(shell, input, report, start).await
    && extrude(shell, input, report, start).await
    && edit_sketch(shell, input, report, start).await
  {
    switch_on_and_off(shell, input, report, start).await;
  }
  clean_up(shell, input).await
}
