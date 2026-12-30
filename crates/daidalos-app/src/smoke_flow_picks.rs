//! The tool dialogs of the flow part, one by one (T-83, AC-17.5, AC-17.6): Hole, Combine, Mirror, Pattern, Move, Scale and
//! a construction plane picked with real pointer clicks on the plate with the block, and Measure on two faces. Every check
//! says what the field held afterwards.

use glam::Vec3;

use crate::forms::preview::PreviewStatus;
use crate::forms::{combine, construct, hole, mirror, pattern, transform};
use crate::smoke::{Report, sleep};
use crate::smoke_features::{Dialog, commit, ready};
use gtk::prelude::WidgetExt;

use crate::smoke_flow::{CTRL, ESCAPE, press_button, selected, world_pixel};
use crate::smoke_flow_tools::{PLATE, click_toggle, field, open_with, toggle_on};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::wait_idle;
use crate::tools::tool::ToolState;
use crate::window::Shell;

/// X keysyms: Alt_L, and the letters of the accelerators.
const ALT: u32 = 0xffe9;
const KEY_H: u32 = 0x68;
const KEY_B: u32 = 0x62;
const KEY_M: u32 = 0x6d;
const KEY_P: u32 = 0x70;
const KEY_C: u32 = 0x63;
const SHIFT_CTRL: [u32; 2] = [CTRL, crate::smoke_flow::SHIFT];
const ALT_CTRL: [u32; 2] = [CTRL, ALT];

/// A point of the plate's free top face (beside the block), of the block's top face and of the plate's right face.
pub(crate) fn plate_top() -> Vec3 {
  Vec3::new(4.0, 16.0, PLATE.2)
}
pub(crate) fn block_top() -> Vec3 {
  Vec3::new(20.0, 10.0, PLATE.2 * 2.0)
}
fn plate_front_edge() -> Vec3 {
  Vec3::new(PLATE.0 / 2.0, 0.0, PLATE.2)
}

/// Waits until the dialog's preview is not being rebuilt and the panel has settled: a later click on a widget of the
/// panel must not meet it moving.
pub(crate) async fn quiet(dialog: &Dialog) {
  wait_for(|| {
    !matches!(
      dialog.1.preview_status(),
      PreviewStatus::Pending | PreviewStatus::Running
    )
  })
  .await;
  sleep(400).await;
}

/// What a click at `world` did to `id`: one check; the click is waited for.
pub(crate) async fn click_into(
  (shell, input, report): (&Shell, &RealInput, &Report),
  dialog: &Dialog,
  (tool, id): (&str, &str),
  (what, world, wanted): (&str, Vec3, usize),
) {
  quiet(dialog).await;
  shell.viewport.settle_camera();
  let Some(at) = world_pixel(shell, world) else {
    report
      .borrow_mut()
      .check(&format!("flow: {tool}, {what}: the point is on the screen"), false);
    return;
  };
  input.click(at).await;
  let reached = wait_for(|| field(dialog, id).len() >= wanted).await;
  let (held, items) = (field(dialog, id), selected(shell));
  report.borrow_mut().check(
    &format!(
      "flow: {tool}, {what} (field {id}: {held:?}, wanted at least {wanted}; selection: {items:?}; select toggle: {:?})",
      toggle_on(dialog, id)
    ),
    reached,
  );
}

/// A real click on the field's Select toggle, then a real click at `world`.
async fn select_and_click(
  ctx: (&Shell, &RealInput, &Report),
  dialog: &Dialog,
  (tool, id): (&str, &'static str),
  (what, world): (&str, Vec3),
) {
  quiet(dialog).await;
  click_toggle(ctx.0, ctx.1, dialog, id).await;
  sleep(200).await;
  click_into(ctx, dialog, (tool, id), (what, world, 1)).await;
}

pub(crate) fn status_of(dialog: &Dialog) -> String {
  let view = dialog.1.view();
  let fields: Vec<String> = view
    .fields
    .iter()
    .filter(|field| field.visible)
    .map(|field| format!("{}: {:?} {:?}", field.id, field.status, field.note))
    .collect();
  format!(
    "{:?}; form problem {:?}; note {:?}; fields {fields:?}",
    view.preview, view.problem, view.note
  )
}

async fn open(
  (shell, input, report): (&Shell, &RealInput, &Report),
  tool: &'static str,
  keys: (&[u32], u32),
) -> Option<Dialog> {
  shell.viewport.selection().clear();
  let dialog = open_with(shell, input, tool, keys).await;
  report.borrow_mut().check(
    &format!("flow: the accelerator opens the {tool} dialog (real keys)"),
    dialog.is_some(),
  );
  sleep(300).await;
  dialog
}

pub(crate) async fn close(shell: &Shell, input: &RealInput) {
  input.key(ESCAPE).await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
  shell.viewport.selection().clear();
}

/// A solid of the model: its volume and bounding box.
pub(crate) struct Solid {
  pub volume: f64,
  pub min: [f64; 3],
  pub max: [f64; 3],
}

/// The solids of the model, smallest volume first.
pub(crate) fn solids(shell: &Shell) -> Vec<Solid> {
  let Some(model) = shell.session.model() else {
    return Vec::new();
  };
  let kernel = daidalos_kernel::Kernel::lock();
  let mut found: Vec<Solid> = model
    .bodies()
    .keys()
    .filter_map(|id| model.measure(&kernel, *id).ok())
    .filter_map(|measure| {
      Some(Solid {
        volume: measure.volume?,
        min: measure.bounds.min,
        max: measure.bounds.max,
      })
    })
    .collect();
  found.sort_by(|a, b| a.volume.total_cmp(&b.volume));
  found
}

/// The volumes of `solids`, as text for the check.
pub(crate) fn describe(solids: &[Solid]) -> String {
  let parts: Vec<String> = solids
    .iter()
    .map(|solid| format!("{:.1} in {:.1?}..{:.1?}", solid.volume, solid.min, solid.max))
    .collect();
  format!("[{}]", parts.join("; "))
}

pub(crate) fn near(value: f64, wanted: f64) -> bool {
  (value - wanted).abs() <= 0.005 * wanted.abs().max(1.0)
}

pub(crate) fn has_volume(solids: &[Solid], wanted: f64) -> bool {
  solids.iter().any(|solid| near(solid.volume, wanted))
}

pub(crate) fn total(solids: &[Solid]) -> f64 {
  solids.iter().map(|solid| solid.volume).sum()
}

pub(crate) fn steps(shell: &Shell) -> usize {
  shell.session.document().timeline().len()
}

/// Presses OK with a real click and waits for the tool to end committed.
pub(crate) async fn press_ok(shell: &Shell, input: &RealInput, tool: &'static str) -> bool {
  let mut done = false;
  for _ in 0..3 {
    // A long form scrolls: focusing OK brings it into view before the real click.
    if let Some(button) = crate::smoke_input::button_labelled(shell, "OK") {
      button.grab_focus();
      sleep(300).await;
    }
    let pressed = press_button(shell, input, "OK").await;
    done = pressed && wait_for(|| shell.tools.last_end() == Some((tool, ToolState::Committed))).await;
    if done || shell.tools.active_tool().is_none() {
      break;
    }
  }
  wait_idle(shell).await;
  done
}

/// Undoes until the document has `steps` steps again (the next tool starts from the same plate and block).
pub(crate) async fn undo_to(shell: &Shell, wanted: usize) {
  for _ in 0..4 {
    if steps(shell) <= wanted {
      return;
    }
    crate::smoke_features::undo(shell).await;
  }
}

/// What the solids of the model must look like after a tool.
pub(crate) type Check<'a> = dyn Fn(&[Solid]) -> bool + 'a;

/// The dialog is done: the preview is there, OK is pressed with a real click, one step was added and the solids are as
/// `right` says (AC-17.6: the result is checked); then the step is undone.
pub(crate) async fn conclude(
  (shell, input, report): (&Shell, &RealInput, &Report),
  (dialog, tool, before): (&Dialog, &'static str, usize),
  (what, right): (&str, &Check<'_>),
) {
  let shown = ready(&dialog.1).await;
  let status = status_of(dialog);
  let done = shown && press_ok(shell, input, tool).await;
  let found = solids(shell);
  let added = steps(shell) == before + 1;
  report.borrow_mut().check(
    &format!(
      "flow: {tool}, {what} (preview {shown}, committed with a real click on OK {done}, steps {before} -> {}, \
      solids {}; status before OK: {status})",
      steps(shell),
      describe(&found)
    ),
    done && added && right(&found),
  );
  if shell.tools.active_tool().is_some() {
    close(shell, input).await;
  }
  undo_to(shell, before).await;
  shell.viewport.selection().clear();
}

async fn hole_dialog(ctx: (&Shell, &RealInput, &Report)) {
  let Some(dialog) = open(ctx, "hole", (&ALT_CTRL, KEY_H)).await else {
    return;
  };
  let before = steps(ctx.0);
  let target = ("Hole", hole::FACE);
  click_into(
    ctx,
    &dialog,
    target,
    (
      "a real click on the plate's top face fills the face field",
      plate_top(),
      1,
    ),
  )
  .await;
  dialog.1.set_text(hole::CENTER_X, "-16 mm");
  dialog.1.set_text(hole::CENTER_Y, "6 mm");
  dialog.1.set_text(hole::DIAMETER, "4 mm");
  dialog.1.set_choice(hole::DEPTH_MODE, 0);
  dialog.1.set_text(hole::DEPTH, "3 mm");
  let wanted = 4000.0 - std::f64::consts::PI * 4.0 * 3.0;
  let right = |found: &[Solid]| found.len() == 2 && has_volume(found, wanted) && has_volume(found, 1000.0);
  conclude(
    ctx,
    (&dialog, "hole", before),
    ("a 4 x 3 mm blind hole in the plate", &right),
  )
  .await;
}

async fn combine_dialog(ctx: (&Shell, &RealInput, &Report)) {
  let Some(dialog) = open(ctx, "combine", (&SHIFT_CTRL, KEY_B)).await else {
    return;
  };
  let before = steps(ctx.0);
  let what = "a real click on the plate takes its body as the target";
  click_into(ctx, &dialog, ("Combine", combine::TARGET), (what, plate_top(), 1)).await;
  let what = "a real click on the block takes its body as the tool";
  click_into(ctx, &dialog, ("Combine", combine::TOOLS), (what, block_top(), 1)).await;
  let right = |found: &[Solid]| found.len() == 1 && near(found[0].volume, 5000.0);
  conclude(
    ctx,
    (&dialog, "combine", before),
    ("the plate and the block are one body of 5000 mm3", &right),
  )
  .await;
}

async fn mirror_dialog(ctx: (&Shell, &RealInput, &Report)) {
  let Some(dialog) = open(ctx, "mirror", (&SHIFT_CTRL, KEY_M)).await else {
    return;
  };
  let before = steps(ctx.0);
  let what = ("Select on: a real click on the plate takes its body", plate_top());
  select_and_click(ctx, &dialog, ("Mirror", mirror::BODIES), what).await;
  let what = (
    "Select on: a real click on the block's top face takes it as the plane",
    block_top(),
  );
  select_and_click(ctx, &dialog, ("Mirror", mirror::PLANE), what).await;
  let right = |found: &[Solid]| {
    near(total(found), 9000.0)
      && found
        .iter()
        .any(|solid| near(solid.max[2], 20.0) && near(solid.volume, 8000.0))
  };
  let what = "the plate is mirrored about the block's top and the copy joins the plate's body (8000 mm3 up to z = 20)";
  conclude(ctx, (&dialog, "mirror", before), (what, &right)).await;
}

async fn pattern_dialog(ctx: (&Shell, &RealInput, &Report)) {
  let Some(dialog) = open(ctx, "pattern", (&SHIFT_CTRL, KEY_P)).await else {
    return;
  };
  let before = steps(ctx.0);
  let what = ("Select on: a real click on the block takes its body", block_top());
  select_and_click(ctx, &dialog, ("Pattern", pattern::BODIES), what).await;
  let what = (
    "Select on: a real click on an edge takes it as the direction",
    plate_front_edge(),
  );
  select_and_click(ctx, &dialog, ("Pattern", pattern::DIRECTION_A), what).await;
  dialog.1.set_text(pattern::COUNT_A, "2");
  dialog.1.set_text(pattern::SPACING_A, "25 mm");
  let right = |found: &[Solid]| near(total(found), 6000.0) && found.iter().any(|solid| near(solid.max[0], 55.0));
  let what = "the block is repeated 25 mm along the clicked edge, reaching x = 55";
  conclude(ctx, (&dialog, "pattern", before), (what, &right)).await;
}

async fn transform_dialog(ctx: (&Shell, &RealInput, &Report), (tool, keys): (&'static str, (&[u32], u32))) {
  let Some(dialog) = open(ctx, tool, keys).await else {
    return;
  };
  let before = steps(ctx.0);
  let what = ("Select on: a real click on the block takes its body", block_top());
  select_and_click(ctx, &dialog, (tool, transform::BODIES), what).await;
  if tool == "move" {
    dialog.1.set_text(transform::X, "5 mm");
    let right = |found: &[Solid]| {
      near(total(found), 5000.0)
        && found
          .iter()
          .any(|solid| near(solid.volume, 1000.0) && near(solid.min[0], 15.0))
    };
    conclude(ctx, (&dialog, tool, before), ("the block moved 5 mm along x", &right)).await;
  } else {
    dialog.1.set_text(transform::FACTOR, "2");
    let right = |found: &[Solid]| found.len() == 2 && has_volume(found, 8000.0);
    conclude(
      ctx,
      (&dialog, tool, before),
      ("the block is twice as large, 8000 mm3", &right),
    )
    .await;
  }
}

/// A construction plane on the plate's top face: the face is clicked, the plane is made 10 mm above it.
async fn plane_dialog(ctx: (&Shell, &RealInput, &Report)) {
  let Some(dialog) = open(ctx, "plane", (&ALT_CTRL, KEY_P)).await else {
    return;
  };
  click_into(
    ctx,
    &dialog,
    ("Plane", construct::BASE),
    ("a real click on the plate's top face is the base", plate_top(), 1),
  )
  .await;
  dialog.1.set_text(construct::DISTANCE, "10 mm");
  let preview = ready(&dialog.1).await;
  let done = preview && commit(ctx.0, &dialog.0, "plane").await;
  let planes = ctx
    .0
    .session
    .document()
    .timeline()
    .iter()
    .filter(|step| matches!(step.kind, daidalos_model::document::StepKind::ConstructionPlane(_)))
    .count();
  ctx.2.borrow_mut().check(
    &format!("flow: Plane, the construction plane 10 mm above the clicked face is made (preview {preview}, committed {done}, planes {planes})"),
    done && planes == 1,
  );
}

/// Measure on two faces: the distance between the plate's top and the block's top is the block's height.
async fn measure_faces((shell, input, report): (&Shell, &RealInput, &Report)) {
  shell.viewport.selection().clear();
  input.chord(&[CTRL], KEY_M).await;
  wait_for(|| shell.measure.is_active()).await;
  shell.viewport.settle_camera();
  let (Some(first), Some(second)) = (world_pixel(shell, plate_top()), world_pixel(shell, block_top())) else {
    report
      .borrow_mut()
      .check("flow: Measure, the two faces are on the screen", false);
    return;
  };
  input.click(first).await;
  input.click_with(second, CTRL).await;
  let shown = wait_for(|| shell.measure.result().text().contains("5 mm")).await;
  report.borrow_mut().check(
    &format!(
      "flow: Measure, two real-clicked faces show their distance, 5 mm (selection {:?}; card: {:?})",
      selected(shell),
      shell.measure.result().text()
    ),
    shown,
  );
  input.chord(&[CTRL], KEY_M).await;
  wait_for(|| !shell.measure.is_active()).await;
  shell.viewport.selection().clear();
}

pub(crate) async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  let ctx = (shell, input, report);
  hole_dialog(ctx).await;
  combine_dialog(ctx).await;
  mirror_dialog(ctx).await;
  pattern_dialog(ctx).await;
  transform_dialog(ctx, ("move", (&ALT_CTRL, KEY_M))).await;
  transform_dialog(ctx, ("scale", (&ALT_CTRL, KEY_C))).await;
  measure_faces(ctx).await;
  plane_dialog(ctx).await;
  let left = solids(shell);
  report.borrow_mut().check(
    &format!(
      "flow: after every tool was undone the model holds the plate and the block again ({})",
      describe(&left)
    ),
    left.len() == 2 && has_volume(&left, 4000.0) && has_volume(&left, 1000.0),
  );
}
