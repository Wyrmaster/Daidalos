//! The origin axes and planes picked in the viewport (T-130, AC-27.1 to AC-27.6): Rotate (the Move dialog with Rotate on)
//! takes an origin axis, Mirror and a construction plane take an origin plane, each with real pointer events: the pointer
//! moves onto the axis or quad (it is highlighted and says what to pick), a click fills the field exactly like the list
//! choice, and the camera stays where it was. The plate and the block are in the model.

use daidalos_model::document::{AxisRef, OriginAxis, OriginPlane, PlaneRef, StepKind};
use glam::{Vec2, Vec3};
use gtk::prelude::WidgetExt;

use crate::forms::field::RefValue;
use crate::forms::{construct, mirror, transform};
use crate::smoke::{Report, sleep};
use crate::smoke_features::{Dialog, commit, ready};
use crate::smoke_flow::world_pixel;
use crate::smoke_flow_picks::{Solid, block_top, close, conclude, near, plate_top, quiet, steps, total, undo_to};
use crate::smoke_flow_tools::{click_toggle, field, open_with, toggle_on};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::viewport::origin::OriginPick;
use crate::viewport::pose::Pose;
use crate::window::Shell;

/// X keysyms: Alt_L, Control_L, Shift_L and the letters of the accelerators.
const ALT_CTRL: [u32; 2] = [crate::smoke_flow::CTRL, 0xffe9];
const SHIFT_CTRL: [u32; 2] = [crate::smoke_flow::CTRL, crate::smoke_flow::SHIFT];
const KEY_M: u32 = 0x6d;
const KEY_P: u32 = 0x70;

type Context<'a> = (&'a Shell, &'a RealInput, &'a Report);

pub(crate) fn camera(shell: &Shell) -> Pose {
  shell.viewport.settle_camera();
  shell.viewport.camera().pose()
}

/// Distances from the origin and offsets in a plane that are tried.
const STEPS: [f32; 9] = [-30.0, -22.0, -14.0, -8.0, 8.0, 14.0, 22.0, 30.0, 40.0];

fn direction(axis: OriginAxis) -> Vec3 {
  match axis {
    OriginAxis::X => Vec3::X,
    OriginAxis::Y => Vec3::Y,
    OriginAxis::Z => Vec3::Z,
  }
}

/// The two axes that span an origin plane.
fn span(plane: OriginPlane) -> (Vec3, Vec3) {
  match plane {
    OriginPlane::Xy => (Vec3::X, Vec3::Y),
    OriginPlane::Xz => (Vec3::X, Vec3::Z),
    OriginPlane::Yz => (Vec3::Y, Vec3::Z),
  }
}

/// Points on the axis or in the plane that are asked for, in the order they are tried.
fn candidates(wanted: OriginPick) -> Vec<Vec3> {
  match wanted {
    OriginPick::Axis(axis) => STEPS.iter().map(|s| direction(axis) * s.abs()).collect(),
    OriginPick::Plane(plane) => {
      let (u, v) = span(plane);
      STEPS
        .iter()
        .flat_map(|a| STEPS.iter().map(move |b| u * *a + v * *b))
        .collect()
    }
  }
}

/// A window position where the viewport takes `wanted` (axis line or quad) and nothing of a body is in the way; the one
/// nearest to the middle of the viewport, away from its overlays.
pub(crate) fn pixel_of(shell: &Shell, wanted: OriginPick) -> Option<(f64, f64)> {
  let middle = Vec2::new(
    shell.viewport.widget.width() as f32,
    shell.viewport.widget.height() as f32,
  ) / 2.0;
  candidates(wanted)
    .into_iter()
    .filter_map(|point| {
      let at = shell.viewport.project(point)?;
      (shell.viewport.origin_target(at, None) == Some(wanted)).then_some(())?;
      Some((at.distance(middle), world_pixel(shell, point)?))
    })
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(_, pixel)| pixel)
}

/// Whether the dialog asks for what `wanted` is: the axis lines react, or the quads are shown and take clicks.
pub(crate) fn asked_for(shell: &Shell, wanted: OriginPick) -> bool {
  let wants = shell.viewport.origin_wanted();
  match wanted {
    OriginPick::Axis(_) => wants.axes,
    OriginPick::Plane(_) => wants.planes,
  }
}

/// What the pointer on an origin axis or quad showed.
pub(crate) struct Seen {
  pub(crate) lit: bool,
  pub(crate) text: Option<String>,
  pub(crate) pointer: Option<Vec2>,
}

/// The pointer moves onto `wanted`: it is highlighted and says what to pick.
pub(crate) async fn hover(shell: &Shell, input: &RealInput, at: (f64, f64), wanted: OriginPick) -> Seen {
  input.move_to(at).await;
  let pointer = shell.viewport.pointer();
  let lit = wait_for(|| shell.viewport.options().origin_hover == Some(wanted)).await;
  Seen {
    lit,
    text: shell.viewport.origin_hover_text(),
    pointer,
  }
}

/// The pointer moves onto `wanted` and a real click fills `id`.
async fn hover_and_click(ctx: Context<'_>, dialog: &Dialog, (tool, id): (&str, &str), wanted: OriginPick) -> bool {
  let (shell, input, report) = ctx;
  quiet(dialog).await;
  let asked = wait_for(|| asked_for(shell, wanted)).await;
  let start = camera(shell);
  let Some(at) = pixel_of(shell, wanted) else {
    let (form, toggle) = (dialog.1.asked(), toggle_on(dialog, id));
    report.borrow_mut().check(
      &format!(
        "flow: {tool}, {wanted:?} can be clicked in the viewport (asked {asked}, form asks {form:?}, select toggle of \
        {id}: {toggle:?})"
      ),
      false,
    );
    return false;
  };
  let seen = hover(shell, input, at, wanted).await;
  input.click(at).await;
  let filled = wait_for(|| !field(dialog, id).is_empty()).await;
  let held = field(dialog, id);
  let same = camera(shell) == start;
  let said = seen.text.as_deref() == Some(wanted.hover_text());
  report.borrow_mut().check(
    &format!(
      "flow: {tool}, the pointer on the origin {wanted:?} highlights it and says {:?}, a real click fills the field \
      {id} with it (asked {asked}, pointer {:?} at {at:?}, highlighted {}, field {held:?}, camera unchanged {same}, \
      selection {:?})",
      seen.text,
      seen.pointer,
      seen.lit,
      shell.viewport.selection().items()
    ),
    asked && seen.lit && said && filled && same && held == [expected(wanted)],
  );
  filled
}

/// What the list choice would have put into the field.
pub(crate) fn expected(wanted: OriginPick) -> RefValue {
  match wanted {
    OriginPick::Axis(axis) => RefValue::Axis(AxisRef::Origin { axis }),
    OriginPick::Plane(plane) => RefValue::Plane(PlaneRef::Origin { plane }),
  }
}

/// Moves the pointer off every axis and quad and checks that nothing is highlighted any more.
async fn leave(ctx: Context<'_>, what: &str) {
  let (shell, input, report) = ctx;
  if let Some(away) = world_pixel(shell, block_top()) {
    input.move_to(away).await;
    sleep(300).await;
  }
  report.borrow_mut().check(
    &format!("flow: {what}: with the pointer on a body nothing of the origin is highlighted"),
    shell.viewport.options().origin_hover.is_none(),
  );
}

/// A real click on the body takes it into the body field (Select is off: the first field that waits takes it).
async fn take_body(ctx: Context<'_>, dialog: &Dialog, (tool, id): (&str, &'static str), world: Vec3) {
  crate::smoke_flow_picks::click_into(ctx, dialog, (tool, id), ("a real click takes the body", world, 1)).await;
}

/// A real click on the block is no pick of the axis field (AC-27.5).
async fn block_click_leaves_the_axis_empty(ctx: Context<'_>, dialog: &Dialog) {
  let (shell, input, report) = ctx;
  if let Some(at) = world_pixel(shell, block_top()) {
    input.click(at).await;
    sleep(300).await;
  }
  report.borrow_mut().check(
    &format!(
      "flow: Rotate, a click on the block does not fill the axis field (field {:?})",
      field(dialog, transform::AXIS)
    ),
    field(dialog, transform::AXIS).is_empty(),
  );
}

/// The axis is filled: 90 degrees, OK, and the block stands at negative x.
async fn turn_the_block(ctx: Context<'_>, dialog: &Dialog, before: usize) {
  leave(ctx, "Rotate").await;
  dialog.1.set_text(transform::ANGLE, "90");
  let right = |found: &[Solid]| {
    near(total(found), 5000.0)
      && found
        .iter()
        .any(|solid| near(solid.volume, 1000.0) && solid.max[0] < 1.0)
  };
  let what = "the block turned 90 degrees about the clicked z axis, now at negative x";
  conclude(ctx, (dialog, "move", before), (what, &right)).await;
}

/// The body is taken, Rotate is on, the axis is picked from the viewport and the step is made.
async fn rotate_with_axis(ctx: Context<'_>, dialog: &Dialog, before: usize) -> bool {
  take_body(ctx, dialog, ("Rotate", transform::BODIES), block_top()).await;
  dialog.1.set_bool(transform::ROTATE, true);
  quiet(dialog).await;
  block_click_leaves_the_axis_empty(ctx, dialog).await;
  let axis = OriginPick::Axis(OriginAxis::Z);
  let picked = hover_and_click(ctx, dialog, ("Rotate", transform::AXIS), axis).await;
  if picked {
    turn_the_block(ctx, dialog, before).await;
  }
  picked
}

async fn rotate(ctx: Context<'_>) {
  let (shell, input, _) = ctx;
  shell.viewport.selection().clear();
  let Some(dialog) = open_with(shell, input, "move", (&ALT_CTRL, KEY_M)).await else {
    return;
  };
  sleep(300).await;
  let before = steps(shell);
  if !rotate_with_axis(ctx, &dialog, before).await {
    close(shell, input).await;
  }
  undo_to(shell, before).await;
}

/// The mirror plane is the first thing the dialog asks for, so the body is taken with its Select toggle (as the other
/// dialogs do): while it is on the dialog asks for the body and the quads are hidden; switched off again it asks for the
/// plane.
async fn body_by_select_toggle(ctx: Context<'_>, dialog: &Dialog) {
  let (shell, input, report) = ctx;
  quiet(dialog).await;
  click_toggle(shell, input, dialog, mirror::BODIES).await;
  sleep(200).await;
  take_body(ctx, dialog, ("Mirror", mirror::BODIES), plate_top()).await;
  let asked_body = dialog.1.asked();
  let hidden = wait_for(|| !shell.viewport.options().planes).await;
  report.borrow_mut().check(
    &format!(
      "flow: Mirror, while Select of the body field is on the dialog asks for the body and the quads are hidden \
      (asked {asked_body:?}, hidden {hidden})"
    ),
    asked_body.is_some_and(|(id, _)| id == mirror::BODIES) && hidden,
  );
  // A real click can be lost while the panel is still settling: it is made again while the toggle is on.
  for _ in 0..3 {
    click_toggle(shell, input, dialog, mirror::BODIES).await;
    sleep(300).await;
    if toggle_on(dialog, mirror::BODIES) != Some(true) {
      break;
    }
  }
}

async fn mirror_plane(ctx: Context<'_>) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  let Some(dialog) = open_with(shell, input, "mirror", (&SHIFT_CTRL, KEY_M)).await else {
    return;
  };
  sleep(300).await;
  let before = steps(shell);
  body_by_select_toggle(ctx, &dialog).await;
  let plane = OriginPick::Plane(OriginPlane::Yz);
  if hover_and_click(ctx, &dialog, ("Mirror", mirror::PLANE), plane).await {
    let gone = wait_for(|| !shell.viewport.options().planes).await;
    report.borrow_mut().check(
      &format!("flow: Mirror, the quads are hidden again once the plane is filled (hidden {gone})"),
      gone,
    );
    let right = |found: &[Solid]| {
      near(total(found), 9000.0)
        && found
          .iter()
          .any(|solid| near(solid.volume, 8000.0) && solid.min[0] < -39.0)
    };
    let what = "the plate is mirrored about the clicked YZ plane: 8000 mm3 from x = -40";
    conclude(ctx, (&dialog, "mirror", before), (what, &right)).await;
  } else {
    close(shell, input).await;
  }
  undo_to(shell, before).await;
}

async fn construction_plane(ctx: Context<'_>) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  let Some(dialog) = open_with(shell, input, "plane", (&ALT_CTRL, KEY_P)).await else {
    return;
  };
  sleep(300).await;
  let before = steps(shell);
  let plane = OriginPick::Plane(OriginPlane::Xy);
  if hover_and_click(ctx, &dialog, ("Plane", construct::BASE), plane).await {
    dialog.1.set_text(construct::DISTANCE, "10 mm");
    let preview = ready(&dialog.1).await;
    let done = preview && commit(shell, &dialog.0, "plane").await;
    let base = shell
      .session
      .document()
      .timeline()
      .iter()
      .rev()
      .find_map(|step| match &step.kind {
        StepKind::ConstructionPlane(made) => Some(format!("{made:?}")),
        _ => None,
      });
    report.borrow_mut().check(
      &format!(
        "flow: Plane, the plane made from the clicked XY plane is in the timeline (preview {preview}, committed \
        {done}, step {base:?})"
      ),
      done && base.is_some_and(|text| text.contains("Xy")),
    );
  } else {
    close(shell, input).await;
  }
  undo_to(shell, before).await;
}

pub(crate) async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  let ctx = (shell, input, report);
  rotate(ctx).await;
  mirror_plane(ctx).await;
  construction_plane(ctx).await;
  shell.viewport.selection().clear();
}
