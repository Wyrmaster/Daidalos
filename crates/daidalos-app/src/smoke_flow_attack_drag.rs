//! Tester pass on AC-26.4 with real pointer drags (T-124): the handle of Revolve (the angle ring), Offset plane, Fillet,
//! Chamfer, Shell, Hole depth and the spacing of a Linear pattern. Each drag is made with the left button on the handle; the
//! field must hold the value the pointer's way along the handle's line gives (within the grid step), the preview must follow,
//! OK must commit exactly that text, and the camera must not move. Runs at the end of the part `flow`.

use daidalos_model::document::{AxisRef, OriginAxis, OriginPlane, PlaneRef, StepKind};

use crate::forms::field::RefValue;
use crate::forms::{construct, dressup, hole, pattern, revolve, shell};
use crate::smoke::{Report, sleep};
use crate::smoke_features::{Dialog, ready};
use crate::smoke_flow::{CTRL, SHIFT};
use crate::smoke_flow_handles::{commit_and_compare, expected, number, on_arrow, pose, ring_ends, text};
use crate::smoke_flow_picks::{block_top, click_into, close, plate_top, quiet, steps, undo_to};
use crate::smoke_flow_tools::open_with;
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::window::Shell;

type Ctx<'a> = (&'a Shell, &'a RealInput, &'a Report);

const ALT: u32 = 0xffe9;
const KEY_F: u32 = 0x66;
const KEY_H: u32 = 0x68;
const KEY_P: u32 = 0x70;
const KEY_R: u32 = 0x72;
const KEY_T: u32 = 0x74;

fn check(report: &Report, text: &str, passed: bool) {
  report.borrow_mut().check(&format!("flow: attack: {text}"), passed);
}

/// A real drag of the arrow `id`, `pixels` along it from a point on its shaft where the pointer is on that arrow. Gives the
/// world value the drag must leave (the value at the grab plus the way the pointer moved along the line).
async fn drag_arrow(ctx: Ctx<'_>, id: &'static str, pixels: f32) -> Option<f64> {
  let (shell, input, _) = ctx;
  wait_for(|| shell.viewport.handle_screen(id).is_some()).await;
  for along in [26.0, 36.0, 16.0, 6.0] {
    let ((grab, grab_at), (target, target_at)) = on_arrow(shell, id, along).zip(on_arrow(shell, id, along + pixels))?;
    input.move_to(grab).await;
    if wait_for(|| shell.viewport.handle_hover() == Some(id)).await {
      let line = shell.viewport.handle_line(id);
      return input
        .drag(grab, target)
        .await
        .then(|| expected(shell, line, (grab_at, target_at)));
    }
  }
  None
}

/// What the dialog (opened, its fields set) must do with the arrow `handle` of the field `id`: drag, compare, commit,
/// compare the committed step with the field text, undo.
async fn arrow_step(
  ctx: Ctx<'_>,
  dialog: &Dialog,
  (tool, label): (&'static str, &str),
  (handle, pixels): (&'static str, f32),
) {
  let (shell, _, report) = ctx;
  let before = steps(shell);
  quiet(dialog).await;
  let camera = pose(shell);
  let start = text(dialog, handle);
  let wanted = drag_arrow(ctx, handle, pixels).await;
  sleep(300).await;
  let after = text(dialog, handle);
  let value = number(&after);
  let near = value
    .zip(wanted)
    .is_some_and(|(value, wanted)| (value - wanted).abs() <= 0.6);
  let moved = value
    .zip(number(&start))
    .is_some_and(|(after, start)| (after - start).abs() > 0.2);
  check(
    report,
    &format!(
      "{label}: a real drag of the {handle} arrow sets the field to the pointer's value ({start:?} -> {after:?}, wanted \
      about {wanted:?}, camera unchanged {})",
      pose(shell) == camera
    ),
    near && moved && pose(shell) == camera,
  );
  let wanted_step = |kind: &StepKind| format!("{kind:?}").contains(&after);
  let committed = commit_and_compare(ctx, dialog, (tool, label, before), &wanted_step).await;
  if !committed {
    close(shell, ctx.1).await;
  }
  undo_to(shell, before).await;
}

/// The first sketch of the document that has a profile, as the field stores it.
fn first_profile(shell: &Shell) -> Option<RefValue> {
  let model = shell.session.model()?;
  shell.session.document().timeline().iter().find_map(|step| {
    let profile = model.sketch_output(step.id)?.profiles.first()?.id.value();
    Some(RefValue::Profile(daidalos_model::document::ProfileRef {
      sketch: step.id,
      profile,
    }))
  })
}

/// The shared start: the dialog opened with its keys.
async fn open(ctx: Ctx<'_>, tool: &'static str, keys: (&[u32], u32)) -> Option<Dialog> {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  let dialog = open_with(shell, input, tool, keys).await;
  if dialog.is_none() {
    check(report, &format!("the accelerator opens the {tool} dialog"), false);
  }
  sleep(300).await;
  dialog
}

async fn offset_plane(ctx: Ctx<'_>) {
  let Some(dialog) = open(ctx, "plane", (&[CTRL, ALT], KEY_P)).await else {
    return;
  };
  dialog.1.set_refs(
    construct::BASE,
    vec![RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Xy })],
  );
  arrow_step(ctx, &dialog, ("plane", "Offset plane"), (construct::DISTANCE, 40.0)).await;
  close(ctx.0, ctx.1).await;
}

/// Fillet or Chamfer on the plate's front top edge, taken with a real click.
async fn dress_up(ctx: Ctx<'_>, (tool, label, key): (&'static str, &str, u32)) {
  let (shell, input, _) = ctx;
  let Some(dialog) = open(ctx, tool, (&[CTRL, SHIFT], key)).await else {
    return;
  };
  let edge = glam::Vec3::new(20.0, 0.0, 5.0);
  click_into(
    ctx,
    &dialog,
    (label, dressup::EDGES),
    ("a real click takes the edge", edge, 1),
  )
  .await;
  arrow_step(ctx, &dialog, (tool, label), (dressup::SIZE, 14.0)).await;
  close(shell, input).await;
}

async fn shell_thickness(ctx: Ctx<'_>) {
  let Some(dialog) = open(ctx, "shell", (&[CTRL, SHIFT], KEY_T)).await else {
    return;
  };
  click_into(
    ctx,
    &dialog,
    ("Shell", shell::BODY),
    ("a real click takes the body", block_top(), 1),
  )
  .await;
  click_into(
    ctx,
    &dialog,
    ("Shell", shell::FACES),
    ("a real click takes the face", block_top(), 1),
  )
  .await;
  arrow_step(ctx, &dialog, ("shell", "Shell"), (shell::THICKNESS, 14.0)).await;
  close(ctx.0, ctx.1).await;
}

async fn hole_depth(ctx: Ctx<'_>) {
  let Some(dialog) = open(ctx, "hole", (&[CTRL, ALT], KEY_H)).await else {
    return;
  };
  click_into(
    ctx,
    &dialog,
    ("Hole", hole::FACE),
    ("a real click takes the face", plate_top(), 1),
  )
  .await;
  dialog.1.set_choice(hole::DEPTH_MODE, 0);
  arrow_step(ctx, &dialog, ("hole", "Hole"), (hole::DEPTH, 14.0)).await;
  close(ctx.0, ctx.1).await;
}

async fn pattern_spacing(ctx: Ctx<'_>) {
  let (shell, input, _) = ctx;
  let Some(dialog) = open(ctx, "pattern", (&[CTRL, SHIFT], KEY_P)).await else {
    return;
  };
  let bodies: Vec<RefValue> = shell
    .session
    .document()
    .bodies()
    .iter()
    .take(1)
    .map(|body| RefValue::Body(body.id))
    .collect();
  dialog.1.set_refs(pattern::BODIES, bodies);
  dialog.1.set_refs(
    pattern::DIRECTION_A,
    vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::X })],
  );
  arrow_step(ctx, &dialog, ("pattern", "Linear pattern"), (pattern::SPACING_A, 40.0)).await;
  close(shell, input).await;
}

/// The angle after the ring drag has grown by part of a turn and the camera stayed.
fn ring_check(ctx: Ctx<'_>, (found, moved): (bool, bool), (start, after): (&str, &str), same_camera: bool) {
  let (_, _, report) = ctx;
  let turned = number(after).zip(number(start)).map(|(after, start)| after - start);
  check(
    report,
    &format!(
      "Revolve: a real drag along the ring raises the angle by part of a turn (ring {found}, dragged {moved}, {start:?} -> \
      {after:?}, turned {turned:?} deg, camera unchanged {same_camera})"
    ),
    found && moved && turned.is_some_and(|turned| (5.0..180.0).contains(&turned)) && same_camera,
  );
}

/// The profile, the Y axis and a part turn; false (and a failed check) without a sketch.
fn fill_revolve(ctx: Ctx<'_>, dialog: &Dialog) -> bool {
  let (shell, _, report) = ctx;
  let Some(profile) = first_profile(shell) else {
    check(report, "Revolve: a sketch with a profile is in the document", false);
    return false;
  };
  dialog.1.set_refs(revolve::PROFILE, vec![profile]);
  dialog.1.set_refs(
    revolve::AXIS,
    vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Y })],
  );
  dialog.1.set_bool(revolve::FULL, false);
  true
}

/// The real drag along the ring: the angle text afterwards (checked against the one before).
async fn ring_drag(ctx: Ctx<'_>, dialog: &Dialog) -> String {
  let (shell, input, _) = ctx;
  let camera = pose(shell);
  let found = wait_for(|| shell.viewport.handle_screen(revolve::ANGLE).is_some()).await;
  let start = text(dialog, revolve::ANGLE);
  let moved = match ring_ends(shell) {
    Some((from, to)) => input.drag(from, to).await,
    None => false,
  };
  sleep(300).await;
  let after = text(dialog, revolve::ANGLE);
  ring_check(ctx, (found, moved), (&start, &after), pose(shell) == camera);
  after
}

/// Revolve: the ring about the Y axis; the drag runs the positive way, so the angle must grow by part of a turn.
async fn revolve_ring(ctx: Ctx<'_>) {
  let (shell, input, _) = ctx;
  let Some(dialog) = open(ctx, "revolve", (&[CTRL, SHIFT], KEY_R)).await else {
    return;
  };
  if !fill_revolve(ctx, &dialog) {
    close(shell, input).await;
    return;
  }
  sleep(300).await;
  quiet(&dialog).await;
  let before = steps(shell);
  let after = ring_drag(ctx, &dialog).await;
  commit_ring(ctx, &dialog, (before, &after)).await;
  undo_to(shell, before).await;
}

/// The committed revolve carries the angle the ring made; the dialog is closed when it did not commit.
async fn commit_ring(ctx: Ctx<'_>, dialog: &Dialog, (before, after): (usize, &str)) {
  let (shell, input, _) = ctx;
  let preview = ready(&dialog.1).await;
  let wanted = |kind: &StepKind| format!("{kind:?}").contains(after);
  if !(preview && commit_and_compare(ctx, dialog, ("revolve", "Revolve", before), &wanted).await) {
    close(shell, input).await;
  }
}

pub(crate) async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  let ctx = (shell, input, report);
  // An axis seen end-on cannot be dragged: look from the corner, and leave the view as it was.
  let before = pose(shell);
  // The settings attacks that ran before leave their typed digits in the grid precision (checked below); the snapping of a
  // drag follows it, so the drags are made with the usual 0.5 mm and the old value is put back.
  let precision = crate::sketching::grid::precision();
  check(
    report,
    &format!("the grid precision the earlier attacks left is {precision} mm (the drags use 0.5 mm, then restore it)"),
    true,
  );
  crate::sketching::grid::set_precision(0.5);
  shell
    .viewport
    .show_view_fitted(crate::viewport::pose::StandardView::Isometric, false);
  shell.viewport.settle_camera();
  offset_plane(ctx).await;
  dress_up(ctx, ("fillet", "Fillet", KEY_F)).await;
  dress_up(ctx, ("chamfer", "Chamfer", KEY_H)).await;
  shell_thickness(ctx).await;
  hole_depth(ctx).await;
  pattern_spacing(ctx).await;
  revolve_ring(ctx).await;
  crate::sketching::grid::set_precision(precision);
  shell.viewport.jump_to_pose(before);
  shell.viewport.settle_camera();
}
