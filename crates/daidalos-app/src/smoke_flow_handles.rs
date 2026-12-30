//! The on-canvas handles with real pointer events (FR-26, the base step T-118): the arrow of the Extrude dialog is dragged
//! with the left button. The field takes a plain number, the preview follows, and neither the camera nor the selection
//! change. A field that holds a formula locks the arrow: the same drag changes nothing.

use glam::{Vec2, Vec3};

use crate::smoke::{Report, sleep};
use daidalos_model::document::{AxisRef, OriginAxis, StepKind};

use crate::forms::field::RefValue;
use crate::forms::transform;
use crate::smoke_features::{Dialog, ready};
use crate::smoke_flow::selected;
use crate::smoke_flow_picks::{block_top, click_into, press_ok, quiet, steps, undo_to};
use crate::smoke_flow_tools::open_with;
use crate::smoke_input::{RealInput, in_window, viewport_area};
use crate::viewport::handles::{ScreenHandle, line_parameter};
use crate::viewport::pose::Pose;
use crate::window::Shell;

type Context<'a> = (&'a Shell, &'a RealInput, &'a Report);

const DISTANCE: &str = crate::forms::extrude::DISTANCE;
const ARROW: &str = "distance";

/// The window position of a point `along` pixels from the grip along the arrow, and its place in the viewport.
fn on_arrow(shell: &Shell, id: &'static str, along: f32) -> Option<((f64, f64), Vec2)> {
  let ScreenHandle::Arrow(arrow) = shell.viewport.handle_screen(id)? else {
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
  let Some((grab, grab_at)) = on_arrow(shell, ARROW, 23.0) else {
    report
      .borrow_mut()
      .check("flow: Extrude, the arrow handle is on the screen", false);
    return;
  };
  let Some((target, target_at)) = on_arrow(shell, ARROW, 23.0 + 40.0) else {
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
  let (Some((grab, _)), Some((target, _))) = (on_arrow(shell, ARROW, 23.0), on_arrow(shell, ARROW, 63.0)) else {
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

// ----- Move, Rotate and Scale: one real drag per handle, then OK -----

const ALT_CTRL: [u32; 2] = [crate::smoke_flow::CTRL, 0xffe9];
const KEY_M: u32 = 0x6d;
const KEY_C: u32 = 0x63;

/// A real drag of the arrow `id`, 40 pixels along it from a point on its shaft where the pointer is on that arrow and no
/// other (the three arrows of Move start at one point). `false` when there is no such point.
async fn drag_arrow(ctx: Context<'_>, id: &'static str) -> bool {
  let (shell, input, _) = ctx;
  crate::smoke_panels::wait_for(|| shell.viewport.handle_screen(id).is_some()).await;
  for along in [26.0, 36.0, 16.0, 6.0] {
    let (Some((grab, _)), Some((target, _))) = (on_arrow(shell, id, along), on_arrow(shell, id, along + 40.0)) else {
      return false;
    };
    input.move_to(grab).await;
    if crate::smoke_panels::wait_for(|| shell.viewport.handle_hover() == Some(id)).await {
      return input.drag(grab, target).await;
    }
  }
  false
}

/// The text of a field of the dialog.
fn text(dialog: &Dialog, id: &str) -> String {
  dialog.1.values().text(id).to_string()
}

/// Whether `text` is a plain number that differs from `before`.
fn changed(text: &str, before: &str) -> bool {
  number(text).is_some() && text != before
}

/// The last step of the document.
fn last_step(shell: &Shell) -> Option<StepKind> {
  shell.session.document().timeline().last().map(|step| step.kind.clone())
}

/// Each axis arrow of Move changes only its own field.
async fn move_axes(ctx: Context<'_>, dialog: &Dialog) -> [String; 3] {
  let (shell, _, report) = ctx;
  let camera = pose(shell);
  for (index, id) in ["x", "y", "z"].into_iter().enumerate() {
    let before = ["x", "y", "z"].map(|axis| text(dialog, axis));
    let dragged = drag_arrow(ctx, id).await;
    sleep(200).await;
    let after = ["x", "y", "z"].map(|axis| text(dialog, axis));
    let only_own = (0..3).all(|other| (other == index) == changed(&after[other], &before[other]));
    report.borrow_mut().check(
      &format!(
        "flow: Move, a real drag of the {id} arrow changes only the {id} field (dragged {dragged}, before {before:?}, \
        after {after:?})"
      ),
      dragged && only_own,
    );
  }
  report.borrow_mut().check(
    "flow: Move, the camera did not move during the three arrow drags",
    pose(shell) == camera,
  );
  ["x", "y", "z"].map(|axis| text(dialog, axis))
}

/// Two points of the ring's line, a sixth of a turn apart, in window coordinates.
fn ring_ends(shell: &Shell) -> Option<((f64, f64), (f64, f64))> {
  let Some(ScreenHandle::Ring(ring)) = shell.viewport.handle_screen(transform::ANGLE) else {
    return None;
  };
  let around: Vec<Vec2> = ring.points.iter().flatten().copied().collect();
  let area = viewport_area(shell)?;
  let window = |at: Vec2| in_window(shell, &area, (f64::from(at.x), f64::from(at.y)));
  window(*around.get(2)?).zip(window(*around.get(14)?))
}

/// Rotate: the ring about the chosen axis changes the angle.
async fn rotate_ring(ctx: Context<'_>, dialog: &Dialog) -> String {
  let (shell, input, report) = ctx;
  dialog.1.set_bool(transform::ROTATE, true);
  dialog.1.set_refs(
    transform::AXIS,
    vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Z })],
  );
  let found = crate::smoke_panels::wait_for(|| shell.viewport.handle_screen(transform::ANGLE).is_some()).await;
  let before = text(dialog, transform::ANGLE);
  let moved = match ring_ends(shell) {
    Some((from, to)) => input.drag(from, to).await,
    None => false,
  };
  sleep(200).await;
  let after = text(dialog, transform::ANGLE);
  report.borrow_mut().check(
    &format!("flow: Rotate, a real drag along the ring changes the angle (ring {found}, dragged {moved}, {before:?} -> {after:?})"),
    found && moved && changed(&after, &before),
  );
  after
}

/// OK: one step more, and its numbers are the ones the drags wrote.
async fn commit_and_compare(
  ctx: Context<'_>,
  dialog: &Dialog,
  (tool, before): (&'static str, usize),
  wanted: &dyn Fn(&StepKind) -> bool,
) {
  let (shell, input, report) = ctx;
  let shown = ready(&dialog.1).await;
  let done = shown && press_ok(shell, input, tool).await;
  let step = last_step(shell);
  report.borrow_mut().check(
    &format!(
      "flow: {tool}, the preview follows the drags and OK commits the dragged numbers (preview {shown}, committed {done}, \
      steps {before} -> {})",
      steps(shell)
    ),
    done && steps(shell) == before + 1 && step.as_ref().is_some_and(wanted),
  );
}

async fn move_and_rotate(ctx: Context<'_>) {
  let (shell, input, _) = ctx;
  shell.viewport.selection().clear();
  let Some(dialog) = open_with(shell, input, "move", (&ALT_CTRL, KEY_M)).await else {
    return;
  };
  sleep(300).await;
  let before = steps(shell);
  click_into(
    ctx,
    &dialog,
    ("Move", transform::BODIES),
    ("a real click takes the body", block_top(), 1),
  )
  .await;
  quiet(&dialog).await;
  let moved = move_axes(ctx, &dialog).await;
  let angle = rotate_ring(ctx, &dialog).await;
  let wanted = |kind: &StepKind| match kind {
    StepKind::Move(step) => {
      step
        .translation
        .iter()
        .map(|value| value.as_str())
        .eq(moved.iter().map(String::as_str))
        && step
          .rotation
          .as_ref()
          .is_some_and(|rotation| rotation.angle.as_str() == angle)
    }
    _ => false,
  };
  commit_and_compare(ctx, &dialog, ("move", before), &wanted).await;
  undo_to(shell, before).await;
}

async fn scale_arrow(ctx: Context<'_>) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  let Some(dialog) = open_with(shell, input, "scale", (&ALT_CTRL, KEY_C)).await else {
    return;
  };
  sleep(300).await;
  let before = steps(shell);
  click_into(
    ctx,
    &dialog,
    ("Scale", transform::BODIES),
    ("a real click takes the body", block_top(), 1),
  )
  .await;
  quiet(&dialog).await;
  let factor = text(&dialog, transform::FACTOR);
  let dragged = drag_arrow(ctx, transform::FACTOR).await;
  sleep(200).await;
  let after = text(&dialog, transform::FACTOR);
  report.borrow_mut().check(
    &format!("flow: Scale, a real drag of the arrow sets the factor (dragged {dragged}, {factor:?} -> {after:?})"),
    dragged && changed(&after, &factor),
  );
  let wanted = |kind: &StepKind| matches!(kind, StepKind::Scale(step) if step.factor.as_str() == after);
  commit_and_compare(ctx, &dialog, ("scale", before), &wanted).await;
  undo_to(shell, before).await;
}

/// Move (each axis), Rotate and Scale with real drags (T-123); the plate and the block are in the model.
pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  // An axis seen end-on cannot be dragged (a top view would show the z arrow as a point): look from the corner.
  let before = pose(shell);
  shell
    .viewport
    .show_view_fitted(crate::viewport::pose::StandardView::Isometric, false);
  shell.viewport.settle_camera();
  move_and_rotate((shell, input, report)).await;
  scale_arrow((shell, input, report)).await;
  // The next parts of the flow expect the view they had.
  shell.viewport.jump_to_pose(before);
}
