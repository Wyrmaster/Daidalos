//! The on-canvas handles with real pointer events (FR-26, the base step T-118): the arrow of the Extrude dialog is dragged
//! with the left button. The field takes a plain number, the preview follows, and neither the camera nor the selection
//! change. A field that holds a formula locks the arrow: the same drag changes nothing.

use glam::{Vec2, Vec3};

use crate::smoke::{Report, sleep};
use crate::smoke_features::{Dialog, ready};
use crate::smoke_flow::selected;
use crate::smoke_input::{RealInput, in_window, viewport_area};
use crate::viewport::handles::{ScreenHandle, line_parameter};
use crate::viewport::pose::Pose;
use crate::window::Shell;

type Context<'a> = (&'a Shell, &'a RealInput, &'a Report);

const DISTANCE: &str = crate::forms::extrude::DISTANCE;
const ARROW: &str = "distance";

/// The window position of a point `along` pixels from the grip along the arrow, and its place in the viewport.
fn on_arrow(shell: &Shell, along: f32) -> Option<((f64, f64), Vec2)> {
  let ScreenHandle::Arrow(arrow) = shell.viewport.handle_screen(ARROW)? else {
    return None;
  };
  let at = arrow.grip + arrow.unit * along;
  let window = in_window(shell, &viewport_area(shell)?, (f64::from(at.x), f64::from(at.y)))?;
  Some((window, at))
}

fn pose(shell: &Shell) -> Pose {
  shell.viewport.settle_camera();
  shell.viewport.camera().pose()
}

/// The number in a field text such as `12.5 mm`.
fn number(text: &str) -> Option<f64> {
  text.split_whitespace().next()?.parse().ok()
}

/// What a drag from `grab` to `target` (viewport pixels) must give: the value when grabbed plus how far along the line the
/// pointer's point moved.
fn expected(shell: &Shell, line: Option<(Vec3, Vec3, f64)>, (grab, target): (Vec2, Vec2)) -> f64 {
  let camera = shell.viewport.camera();
  let Some((origin, direction, value)) = line else {
    return f64::NAN;
  };
  let at = |pixel| line_parameter(origin, direction, &camera.ray(pixel)).unwrap_or(f64::NAN);
  value + at(target) - at(grab)
}

/// The plain drag: 40 pixels along the arrow.
async fn free_drag(ctx: Context<'_>, dialog: &Dialog) {
  let (shell, input, report) = ctx;
  let (camera, items) = (pose(shell), selected(shell));
  let Some((grab, grab_at)) = on_arrow(shell, 23.0) else {
    report
      .borrow_mut()
      .check("flow: Extrude, the arrow handle is on the screen", false);
    return;
  };
  let Some((target, target_at)) = on_arrow(shell, 23.0 + 40.0) else {
    return;
  };
  let hovered =
    input.move_to(grab).await && crate::smoke_panels::wait_for(|| shell.viewport.handle_hover() == Some(ARROW)).await;
  let before = shell.viewport.handle_line(ARROW);
  input.drag(grab, target).await;
  let text = dialog.1.values().text(DISTANCE).to_string();
  // The point of the line under the pointer, as the viewport finds it, snapped to the grid: within one step of it.
  let wanted = expected(shell, before, (grab_at, target_at));
  let value = number(&text);
  let near = value.is_some_and(|value| (value - wanted).abs() < 0.6);
  let previewed = ready(&dialog.1).await;
  report.borrow_mut().check(
    &format!(
      "flow: Extrude, a real drag of the arrow writes a plain number into the distance field and the preview follows \
      (field {text:?}, wanted about {wanted:.1} mm, hovered {hovered}, preview ready {previewed}, camera unchanged \
      {}, selection unchanged {})",
      pose(shell) == camera,
      selected(shell) == items
    ),
    hovered && near && previewed && pose(shell) == camera && selected(shell) == items,
  );
}

/// With a formula in the field the arrow is locked: the same drag changes nothing.
async fn locked_drag(ctx: Context<'_>, dialog: &Dialog) {
  let (shell, input, report) = ctx;
  dialog.1.set_text(DISTANCE, "2 * 3");
  sleep(300).await;
  let camera = pose(shell);
  let (Some((grab, _)), Some((target, _))) = (on_arrow(shell, 23.0), on_arrow(shell, 63.0)) else {
    report
      .borrow_mut()
      .check("flow: Extrude, the locked arrow is on the screen", false);
    return;
  };
  input.drag(grab, target).await;
  let text = dialog.1.values().text(DISTANCE).to_string();
  let lock = shell.viewport.handle_lock(ARROW);
  report.borrow_mut().check(
    &format!(
      "flow: Extrude, a field with a formula locks the arrow: the drag leaves {text:?} alone, says why ({lock:?}) and \
      leaves the camera (unchanged {})",
      pose(shell) == camera
    ),
    text == "2 * 3" && lock.is_some() && pose(shell) == camera,
  );
}

pub async fn drag_the_arrow(ctx: Context<'_>, dialog: &Dialog) {
  free_drag(ctx, dialog).await;
  locked_drag(ctx, dialog).await;
}
