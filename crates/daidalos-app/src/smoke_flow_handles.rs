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
use crate::smoke_flow_picks::{Solid, block_top, click_into, press_ok, quiet, solids, steps, total, undo_to};
use crate::smoke_flow_tools::open_with;
use crate::smoke_input::{RealInput, in_window, viewport_area};
use crate::viewport::handles::{ScreenHandle, line_parameter};
use crate::viewport::pose::Pose;
use crate::window::Shell;

pub(crate) type Context<'a> = (&'a Shell, &'a RealInput, &'a Report);

const DISTANCE: &str = crate::forms::extrude::DISTANCE;
const ARROW: &str = "distance";

/// The window position of a point `along` pixels from the grip along the arrow, and its place in the viewport.
pub(crate) fn on_arrow(shell: &Shell, id: &'static str, along: f32) -> Option<((f64, f64), Vec2)> {
  let ScreenHandle::Arrow(arrow) = shell.viewport.handle_screen(id)? else {
    return None;
  };
  let at = arrow.grip + arrow.unit * along;
  let window = in_window(shell, &viewport_area(shell)?, (f64::from(at.x), f64::from(at.y)))?;
  Some((window, at))
}

pub(crate) fn pose(shell: &Shell) -> Pose {
  shell.viewport.settle_camera();
  shell.viewport.camera().pose()
}

/// The number in a field text such as `12.5 mm`.
pub(crate) fn number(text: &str) -> Option<f64> {
  text.split_whitespace().next()?.parse().ok()
}

/// What a drag from `grab` to `target` (viewport pixels) must give: the value when grabbed plus how far along the line the
/// pointer's point moved.
pub(crate) fn expected(shell: &Shell, line: Option<(Vec3, Vec3, f64)>, (grab, target): (Vec2, Vec2)) -> f64 {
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
pub(crate) const KEY_M: u32 = 0x6d;
const KEY_C: u32 = 0x63;

/// A real drag of the arrow `id`, 40 pixels along it from a point on its shaft where the pointer is on that arrow and no
/// other (the three arrows of Move start at one point). Gives the world value the drag must leave (the value at the grab
/// plus the way the pointer moved along the line, as for the Extrude arrow), `None` when there is no such point.
async fn drag_arrow(ctx: Context<'_>, id: &'static str) -> Option<f64> {
  let (shell, input, _) = ctx;
  crate::smoke_panels::wait_for(|| shell.viewport.handle_screen(id).is_some()).await;
  for along in [26.0, 36.0, 16.0, 6.0] {
    let ((grab, grab_at), (target, target_at)) = on_arrow(shell, id, along).zip(on_arrow(shell, id, along + 40.0))?;
    input.move_to(grab).await;
    if crate::smoke_panels::wait_for(|| shell.viewport.handle_hover() == Some(id)).await {
      let line = shell.viewport.handle_line(id);
      return input
        .drag(grab, target)
        .await
        .then(|| expected(shell, line, (grab_at, target_at)));
    }
  }
  None
}

/// The text of a field of the dialog.
pub(crate) fn text(dialog: &Dialog, id: &str) -> String {
  dialog.1.values().text(id).to_string()
}

/// Whether the field text is a number within `tolerance` of `wanted`.
pub(crate) fn close(text: &str, wanted: Option<f64>, tolerance: f64) -> bool {
  number(text)
    .zip(wanted)
    .is_some_and(|(value, wanted)| (value - wanted).abs() <= tolerance)
}

/// The last step of the document.
pub(crate) fn last_step(shell: &Shell) -> Option<StepKind> {
  shell.session.document().timeline().last().map(|step| step.kind.clone())
}

/// The solid of the model that holds the point `at` (the block that the tools take with a click).
fn block_solid(shell: &Shell) -> Option<Solid> {
  let at = block_top();
  let inside = |solid: &Solid| {
    (0..3).all(|axis| solid.min[axis] - 1e-3 <= f64::from(at[axis]) && f64::from(at[axis]) <= solid.max[axis] + 1e-3)
  };
  solids(shell).into_iter().find(inside)
}

/// Each axis arrow of Move changes only its own field, to the value that the pointer's way along the axis gives.
async fn move_axes(ctx: Context<'_>, dialog: &Dialog) -> [String; 3] {
  let (shell, _, report) = ctx;
  let camera = pose(shell);
  for (index, id) in ["x", "y", "z"].into_iter().enumerate() {
    let before = ["x", "y", "z"].map(|axis| text(dialog, axis));
    let wanted = drag_arrow(ctx, id).await;
    sleep(200).await;
    let after = ["x", "y", "z"].map(|axis| text(dialog, axis));
    let only_own = (0..3)
      .filter(|other| *other != index)
      .all(|other| after[other] == before[other]);
    report.borrow_mut().check(
      &format!(
        "flow: Move, a real drag of the {id} arrow sets the {id} field to the pointer's value and leaves the others \
        (wanted about {wanted:?}, before {before:?}, after {after:?})"
      ),
      only_own && close(&after[index], wanted, 0.6),
    );
  }
  report.borrow_mut().check(
    "flow: Move, the camera did not move during the three arrow drags",
    pose(shell) == camera,
  );
  ["x", "y", "z"].map(|axis| text(dialog, axis))
}

/// Two points of the ring's line, a sixth of a turn apart, in window coordinates.
pub(crate) fn ring_ends(shell: &Shell) -> Option<((f64, f64), (f64, f64))> {
  let Some(ScreenHandle::Ring(ring)) = shell.viewport.handle_screen(transform::ANGLE) else {
    return None;
  };
  let around: Vec<Vec2> = ring.points.iter().flatten().copied().collect();
  let area = viewport_area(shell)?;
  let window = |at: Vec2| in_window(shell, &area, (f64::from(at.x), f64::from(at.y)));
  window(*around.get(2)?).zip(window(*around.get(14)?))
}

/// Opens the dialog of the last step and gives the x arrow's origin and the field text once the arrow is there.
async fn reopen_last(shell: &Shell) -> (bool, Option<Vec3>, Option<String>) {
  let step = shell.session.document().timeline().last().map(|step| step.id);
  if let Some(step) = step {
    shell.tools.edit_step(step);
  }
  crate::smoke_panels::wait_for(|| shell.tools.active_tool() == Some("move")).await;
  let arrow = crate::smoke_panels::wait_for(|| shell.viewport.handle_line("x").is_some()).await;
  let origin = shell.viewport.handle_line("x").map(|(origin, _, _)| origin);
  let value = shell.tools.form().map(|form| form.values().text("x").to_string());
  (arrow, origin, value)
}

/// Editing a Move step that exists: the arrows stand at the block as it was before the step (the dialog's base model has
/// no edited step), not where the step left it (T-132).
async fn edit_existing_move(ctx: Context<'_>) {
  let (shell, input, report) = ctx;
  let Some((dialog, before)) = open_on_block(ctx, ("move", "Move", KEY_M)).await else {
    return;
  };
  let Some(block) = block_solid(shell) else {
    return;
  };
  dialog.1.set_text("x", "15");
  let wanted = |kind: &StepKind| matches!(kind, StepKind::Move(step) if step.translation[0].as_str() == "15");
  commit_and_compare(ctx, &dialog, ("move", "move", before), &wanted).await;
  let (arrow, origin, value) = reopen_last(shell).await;
  let centre = (block.min[0] + block.max[0]) / 2.0;
  report.borrow_mut().check(
    &format!(
      "flow: Move, editing the existing step puts the x arrow at the block before the step (x {centre:.1}, not {:.1}): \
      arrow {arrow}, origin {origin:?}, field {value:?}",
      centre + 15.0
    ),
    arrow && value.as_deref() == Some("15") && origin.is_some_and(|at| (f64::from(at.x) - centre).abs() < 0.05),
  );
  input.key(crate::smoke_flow::ESCAPE).await;
  sleep(250).await;
  undo_to(shell, before).await;
}

/// Rotate: the ring about the chosen axis; the drag runs the way the ring's line is drawn (the positive way), so the angle
/// must grow, and by less than a half turn.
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
  let turned = number(&after)
    .zip(number(&before))
    .map(|(after, before)| after - before);
  report.borrow_mut().check(
    &format!(
      "flow: Rotate, a real drag along the ring raises the angle by a part of a turn (ring {found}, dragged {moved}, \
      {before:?} -> {after:?}, turned {turned:?} deg)"
    ),
    found && moved && turned.is_some_and(|turned| (5.0..180.0).contains(&turned)),
  );
  after
}

/// OK: one step more, and its numbers are the ones the drags wrote.
pub(crate) async fn commit_and_compare(
  ctx: Context<'_>,
  dialog: &Dialog,
  (tool, label, before): (&'static str, &str, usize),
  wanted: &dyn Fn(&StepKind) -> bool,
) -> bool {
  let (shell, input, report) = ctx;
  let shown = ready(&dialog.1).await;
  let done = shown && press_ok(shell, input, tool).await;
  let step = last_step(shell);
  let right = done && steps(shell) == before + 1 && step.as_ref().is_some_and(wanted);
  report.borrow_mut().check(
    &format!(
      "flow: {label}, the preview follows the drags and OK commits the dragged numbers (preview {shown}, committed {done}, \
      steps {before} -> {})",
      steps(shell)
    ),
    right,
  );
  right
}

/// Opens `tool` and takes the block with a real click.
pub(crate) async fn open_on_block(
  ctx: Context<'_>,
  tool: (&'static str, &'static str, u32),
) -> Option<(Dialog, usize)> {
  let (shell, input, _) = ctx;
  shell.viewport.selection().clear();
  let dialog = open_with(shell, input, tool.0, (&ALT_CTRL, tool.2)).await?;
  sleep(300).await;
  let before = steps(shell);
  click_into(
    ctx,
    &dialog,
    (tool.1, transform::BODIES),
    ("a real click takes the body", block_top(), 1),
  )
  .await;
  quiet(&dialog).await;
  Some((dialog, before))
}

/// Move: the three arrows; the committed step has the numbers and the block stands where they put it.
async fn move_arrows(ctx: Context<'_>) {
  let (shell, _, report) = ctx;
  let Some((dialog, before)) = open_on_block(ctx, ("move", "Move", KEY_M)).await else {
    return;
  };
  let block = block_solid(shell);
  let moved = move_axes(ctx, &dialog).await;
  let wanted = |kind: &StepKind| match kind {
    StepKind::Move(step) => step
      .translation
      .iter()
      .map(|value| value.as_str())
      .eq(moved.iter().map(String::as_str)),
    _ => false,
  };
  commit_and_compare(ctx, &dialog, ("move", "move", before), &wanted).await;
  let after = block_solid(shell);
  let shift: Vec<Option<f64>> = moved.iter().map(|text| number(text)).collect();
  let there = block.zip(after).is_some_and(|(block, after)| {
    (0..3).all(|axis| shift[axis].is_some_and(|by| (after.min[axis] - block.min[axis] - by).abs() < 0.01))
  });
  report.borrow_mut().check(
    &format!("flow: Move, the block of the model is where the three dragged numbers {moved:?} put it"),
    there,
  );
  undo_to(shell, before).await;
}

/// Rotate: the ring; the committed step has the dragged angle and the block keeps its volume.
async fn rotate_ring_step(ctx: Context<'_>) {
  let (shell, _, report) = ctx;
  let Some((dialog, before)) = open_on_block(ctx, ("move", "Rotate", KEY_M)).await else {
    return;
  };
  let volume = Some(total(&solids(shell)));
  let angle = rotate_ring(ctx, &dialog).await;
  let wanted = |kind: &StepKind| match kind {
    StepKind::Move(step) => step
      .rotation
      .as_ref()
      .is_some_and(|rotation| rotation.angle.as_str() == angle),
    _ => false,
  };
  commit_and_compare(ctx, &dialog, ("move", "rotate", before), &wanted).await;
  let kept = Some(total(&solids(shell)));
  report.borrow_mut().check(
    &format!("flow: Rotate, the turned block keeps its volume ({volume:?} -> {kept:?})"),
    volume.zip(kept).is_some_and(|(a, b)| (a - b).abs() < 0.01 * a),
  );
  undo_to(shell, before).await;
}

/// Scale: the factor the drag gives is the pointer's value over the reference length (the value at the grab over the
/// factor at the grab); the committed step has it and the block's volume is its cube times the old one.
async fn scale_arrow(ctx: Context<'_>) {
  let (shell, _, report) = ctx;
  let Some((dialog, before)) = open_on_block(ctx, ("scale", "Scale", KEY_C)).await else {
    return;
  };
  let volume = block_solid(shell).map(|solid| solid.volume);
  let factor = text(&dialog, transform::FACTOR);
  let at_grab = shell.viewport.handle_line(transform::FACTOR);
  let wanted = drag_arrow(ctx, transform::FACTOR).await;
  // The reference length is the world value of the arrow over its factor.
  let reference = at_grab
    .zip(number(&factor))
    .map(|((_, _, value), factor)| value / factor);
  let wanted = wanted.zip(reference).map(|(world, reference)| world / reference);
  sleep(200).await;
  let after = text(&dialog, transform::FACTOR);
  report.borrow_mut().check(
    &format!(
      "flow: Scale, a real drag of the arrow sets the factor ({factor:?} -> {after:?}, wanted about {wanted:?})"
    ),
    close(&after, wanted, 0.03),
  );
  let right = |kind: &StepKind| matches!(kind, StepKind::Scale(step) if step.factor.as_str() == after);
  commit_and_compare(ctx, &dialog, ("scale", "scale", before), &right).await;
  let scaled = block_solid(shell).map(|solid| solid.volume);
  let cube = number(&after).map(|factor| factor.powi(3));
  report.borrow_mut().check(
    &format!("flow: Scale, the scaled block's volume is the cube of the factor times the old ({volume:?} -> {scaled:?}, factor {after:?})"),
    volume.zip(scaled).zip(cube).is_some_and(|((old, new), cube)| (new - old * cube).abs() < 0.01 * new),
  );
  undo_to(shell, before).await;
}

const FACTORS: [&str; 3] = [transform::FACTOR_X, transform::FACTOR_Y, transform::FACTOR_Z];

/// The bounds the block must have after scaling about its centre with `factors`.
fn scaled_bounds(block: &Solid, factors: [f64; 3]) -> ([f64; 3], [f64; 3]) {
  let mut bounds = (block.min, block.max);
  for axis in 0..3 {
    let centre = (block.min[axis] + block.max[axis]) / 2.0;
    bounds.0[axis] = centre + (block.min[axis] - centre) * factors[axis];
    bounds.1[axis] = centre + (block.max[axis] - centre) * factors[axis];
  }
  bounds
}

/// Whether a body of the dialog's preview has the bounds `wanted`.
fn preview_has(dialog: &Dialog, wanted: ([f64; 3], [f64; 3])) -> bool {
  let Some(model) = dialog.1.preview_model() else {
    return false;
  };
  let kernel = daidalos_kernel::Kernel::lock();
  model
    .bodies()
    .keys()
    .filter_map(|id| model.measure(&kernel, *id).ok())
    .any(|measure| {
      (0..3).all(|axis| {
        (measure.bounds.min[axis] - wanted.0[axis]).abs() < 0.01
          && (measure.bounds.max[axis] - wanted.1[axis]).abs() < 0.01
      })
    })
}

/// The three factor fields as numbers.
fn factor_values(dialog: &Dialog) -> Option<[f64; 3]> {
  let [x, y, z] = FACTORS.map(|id| number(&text(dialog, id)));
  Some([x?, y?, z?])
}

/// One real drag of each arrow of the per-axis scale: it writes only its own field, to the pointer's value over the
/// reference length (the handle's world value over its factor at the grab).
async fn scale_axis_arrows(ctx: Context<'_>, dialog: &Dialog) {
  let (shell, _, report) = ctx;
  for (index, id) in FACTORS.into_iter().enumerate() {
    let before = FACTORS.map(|field| text(dialog, field));
    let at_grab = shell.viewport.handle_line(id);
    let world = drag_arrow(ctx, id).await;
    sleep(200).await;
    let after = FACTORS.map(|field| text(dialog, field));
    let reference = at_grab
      .zip(number(&before[index]))
      .map(|((_, _, value), factor)| value / factor);
    let wanted = world.zip(reference).map(|(world, reference)| world / reference);
    let only_own = (0..3)
      .filter(|other| *other != index)
      .all(|other| after[other] == before[other]);
    report.borrow_mut().check(
      &format!(
        "flow: Scale per axis, a real drag of the {id} arrow sets only its own factor ({before:?} -> {after:?}, wanted \
        about {wanted:?})"
      ),
      only_own && close(&after[index], wanted, 0.06),
    );
  }
}

/// Whether the step is a per-axis scale whose three factors are the `texts`.
fn has_factors(kind: &StepKind, texts: &[String; 3]) -> bool {
  let StepKind::Scale(step) = kind else {
    return false;
  };
  step.factors.as_ref().is_some_and(|factors| {
    factors
      .iter()
      .map(|factor| factor.as_str())
      .eq(texts.iter().map(String::as_str))
  })
}

/// OK on the per-axis scale: the step holds the dragged numbers and the block has the bounds that they give.
async fn commit_per_axis(ctx: Context<'_>, dialog: &Dialog, before: usize, wanted: Option<([f64; 3], [f64; 3])>) {
  let (shell, _, report) = ctx;
  let texts = FACTORS.map(|id| text(dialog, id));
  let right = |kind: &StepKind| has_factors(kind, &texts);
  commit_and_compare(ctx, dialog, ("scale", "scale per axis", before), &right).await;
  let after = block_solid(shell).map(|solid| (solid.min, solid.max));
  let there = after.zip(wanted).is_some_and(|((min, max), (low, high))| {
    (0..3).all(|axis| (min[axis] - low[axis]).abs() < 0.01 && (max[axis] - high[axis]).abs() < 0.01)
  });
  report.borrow_mut().check(
    &format!("flow: Scale per axis, the committed block has the bounds the factors {texts:?} give ({after:?})"),
    there,
  );
}

/// Scale with Uniform off: three factors typed, the preview has the scaled bounds, the three arrows are dragged, and the
/// committed step holds the three numbers and the block has the bounds that they give.
async fn scale_per_axis(ctx: Context<'_>) {
  let (shell, _, report) = ctx;
  let Some((dialog, before)) = open_on_block(ctx, ("scale", "Scale", KEY_C)).await else {
    return;
  };
  let Some(block) = block_solid(shell) else {
    return;
  };
  dialog.1.set_bool(transform::UNIFORM, false);
  for (id, value) in FACTORS.into_iter().zip(["2", "3", "0.5"]) {
    dialog.1.set_text(id, value);
  }
  let shown = ready(&dialog.1).await;
  let typed = FACTORS.map(|id| text(&dialog, id));
  report.borrow_mut().check(
    &format!("flow: Scale per axis, Uniform off shows three factors {typed:?} and the preview has the scaled bounds"),
    shown && typed == ["2", "3", "0.5"] && preview_has(&dialog, scaled_bounds(&block, [2.0, 3.0, 0.5])),
  );
  scale_axis_arrows(ctx, &dialog).await;
  let factors = factor_values(&dialog);
  let ready_again = ready(&dialog.1).await;
  let wanted_bounds = factors.map(|factors| scaled_bounds(&block, factors));
  report.borrow_mut().check(
    &format!("flow: Scale per axis, the preview follows the dragged factors {factors:?} (ready {ready_again})"),
    ready_again && wanted_bounds.is_some_and(|bounds| preview_has(&dialog, bounds)),
  );
  commit_per_axis(ctx, &dialog, before, wanted_bounds).await;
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
  move_arrows((shell, input, report)).await;
  edit_existing_move((shell, input, report)).await;
  rotate_ring_step((shell, input, report)).await;
  scale_arrow((shell, input, report)).await;
  scale_per_axis((shell, input, report)).await;
  // The next parts of the flow expect the view they had.
  shell.viewport.jump_to_pose(before);
}
