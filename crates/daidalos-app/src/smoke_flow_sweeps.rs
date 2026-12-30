//! The sketch picks of the flow part (T-79, T-83, AC-16.1, AC-17.5): a click on one profile picks only that profile and a
//! click on the sketch's curve takes all of them, a Sweep along a path and a Loft between two sketches, all picked with real
//! pointer clicks.

use glam::Vec3;

use daidalos_model::document::StepId;
use gtk::prelude::Cast;

use crate::forms::extrude::PROFILE;
use crate::forms::field::RefValue;
use crate::forms::{loft, sweep};
use crate::smoke::{Report, sleep};
use crate::smoke_features::Dialog;
use crate::smoke_flow::{ESCAPE, selected, world_pixel};
use crate::smoke_flow_picks::{Solid, block_top, click_into, conclude, has_volume, steps};
use crate::smoke_flow_sketches::{Place, Shape, make};
use crate::smoke_flow_tools::{KEY_X, PLATE, field, open_with_keys};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::viewport::selection::SelectionItem;
use crate::window::Shell;

const KEY_W: u32 = 0x77;
const KEY_L: u32 = 0x6c;

type Ctx<'a> = (&'a Shell, &'a RealInput, &'a Report);

async fn close(shell: &Shell, input: &RealInput) {
  input.key(ESCAPE).await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
  shell.viewport.selection().clear();
}

/// Two rectangles on the free part of the plate's top face: a click inside one picks only that profile (AC-16.1), a click on
/// a curve of the sketch picks both, and Extrude takes what was picked.
pub(crate) async fn profile_picks(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  let plate_top = Vec3::new(4.0, 16.0, PLATE.2);
  let shapes = [
    Shape::Rectangle((-18.0, -8.0), (-12.0, -3.0)),
    Shape::Rectangle((12.0, 3.0), (18.0, 8.0)),
  ];
  let what = "a sketch with two rectangles on the plate's top face";
  let Some(sketch) = make(shell, input, report, (what, Place::Face(plate_top), &shapes)).await else {
    return;
  };
  shell.viewport.settle_camera();
  sleep(300).await;
  let Some(inside) = world_pixel(shell, Vec3::new(5.0, 4.5, PLATE.2)) else {
    report
      .borrow_mut()
      .check("flow: the first rectangle is on the screen", false);
    return;
  };
  input.click(inside).await;
  let items = selected(shell);
  let only = matches!(items.as_slice(), [SelectionItem::Profile { sketch: s, .. }] if *s == sketch.0);
  report.borrow_mut().check(
    &format!("flow: a real click inside one of two rectangles picks only that profile (selection: {items:?})"),
    only,
  );
  let Some(dialog) = open_with_keys(shell, input, "extrude", KEY_X).await else {
    report.borrow_mut().check(
      "flow: Ctrl+Shift+X opens the Extrude dialog for the picked profile",
      false,
    );
    return;
  };
  sleep(300).await;
  let held = field(&dialog, PROFILE);
  report.borrow_mut().check(
    &format!("flow: Extrude takes over only the picked profile of the two (field: {held:?})"),
    held.len() == 1,
  );
  dialog.1.set_refs(PROFILE, Vec::new());
  shell.viewport.selection().clear();
  let edge = Vec3::new(5.0, 2.0, PLATE.2);
  click_into(
    ctx,
    &dialog,
    ("Extrude", PROFILE),
    ("a real click on a curve of the sketch picks both profiles", edge, 2),
  )
  .await;
  close(shell, input).await;
}

/// Sweep: the profile (a rectangle in the XY plane that holds the path's start; the XY plane's normal +z points along the path, as the kernel's sweep needs) and the path (a vertical line in the XZ plane) are picked
/// with real clicks; the prism is 8 x 10 x 10 mm.
async fn sweep_dialog(ctx: Ctx<'_>, (profile, made): (Option<StepId>, bool)) {
  let Some(profile) = profile.filter(|_| made) else {
    return;
  };
  let Some(dialog) = open_tool(ctx, "sweep", KEY_W).await else {
    return;
  };
  let before = steps(ctx.0);
  pick_sketch_chip(ctx, &dialog, profile).await;
  let path_point = Vec3::new(22.0, 0.0, 6.0);
  let what = "a real click on the line of the path sketch fills the path";
  click_into(ctx, &dialog, ("Sweep", sweep::PATH), (what, path_point, 1)).await;
  let right = |found: &[Solid]| has_volume(found, 8.0 * 10.0 * 10.0);
  let what = "the profile is swept along the path into a 8 x 10 x 10 mm solid";
  conclude(ctx, (&dialog, "sweep", before), (what, &right)).await;
}

/// The profile of a sketch under the finished solids is picked by a real click on the sketch's chip in the timeline (the
/// sketch under the plate has no free place in the viewport to click).
async fn pick_sketch_chip(ctx: Ctx<'_>, dialog: &Dialog, sketch: StepId) {
  let (shell, input, report) = ctx;
  shell.timeline.scroll_to(sketch);
  sleep(300).await;
  let at = shell
    .timeline
    .chip(sketch)
    .and_then(|chip| crate::smoke_input::centre(shell, chip.upcast_ref()));
  let clicked = match at {
    Some(at) => input.click(at).await,
    None => false,
  };
  let reached = wait_for(|| !field(dialog, sweep::PROFILE).is_empty()).await;
  let held = field(dialog, sweep::PROFILE);
  let ours = held
    .iter()
    .all(|value| matches!(value, RefValue::Profile(profile) if profile.sketch == sketch));
  report.borrow_mut().check(
    &format!(
      "flow: Sweep, a real click on the profile sketch's chip in the timeline fills the profile (clicked {clicked}; \
      field {held:?})"
    ),
    clicked && reached && ours,
  );
}

async fn open_tool(ctx: Ctx<'_>, tool: &'static str, key: u32) -> Option<Dialog> {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  let dialog = open_with_keys(shell, input, tool, key).await;
  report.borrow_mut().check(
    &format!("flow: the accelerator opens the {tool} dialog (real keys)"),
    dialog.is_some(),
  );
  sleep(300).await;
  dialog
}

async fn loft_dialog(ctx: Ctx<'_>) {
  let shell = ctx.0;
  let Some(dialog) = open_tool(ctx, "loft", KEY_L).await else {
    return;
  };
  let before = steps(shell);
  let first = Vec3::new(20.0, 5.0, PLATE.2);
  click_into(
    ctx,
    &dialog,
    ("Loft", loft::PROFILES),
    ("a real click on the first sketch's edge adds its profile", first, 1),
  )
  .await;
  let second = Vec3::new(26.0, 10.0, block_top().z);
  click_into(
    ctx,
    &dialog,
    ("Loft", loft::PROFILES),
    ("a real click on the second sketch's edge adds its profile", second, 2),
  )
  .await;
  let (a1, a2): (f64, f64) = (20.0 * 10.0, 12.0 * 6.0);
  let wanted = 5.0 / 3.0 * (a1 + a2 + (a1 * a2).sqrt());
  let right = |found: &[Solid]| has_volume(found, wanted);
  let what = "the two sections are lofted into a solid of 653.3 mm3";
  conclude(ctx, (&dialog, "loft", before), (what, &right)).await;
}

/// The section sketch on the block's top face (first: the path sketch's line crosses it on the screen) and the profile and
/// path sketches of the sweep, then Sweep and Loft.
pub(crate) async fn sweep_and_loft(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  let top = Place::Face(block_top());
  let section = Shape::Rectangle((-6.0, -3.0), (6.0, 3.0));
  let section = make(
    shell,
    input,
    report,
    ("a section sketch on the block's top face", top, &[section]),
  )
  .await;
  if section.is_some() {
    loft_dialog(ctx).await;
  }
  let profile = Shape::Rectangle((16.0, -6.0), (24.0, 4.0));
  let what = "a profile sketch on the XY plane, reaching out in front of the plate";
  let profile = make(shell, input, report, (what, Place::Plane("plane-xy"), &[profile])).await;
  let path = Shape::Line(Vec3::new(22.0, 0.0, 0.0), Vec3::new(22.0, 0.0, 10.0));
  let made = make(
    shell,
    input,
    report,
    ("a path sketch on the XZ plane", Place::Plane("plane-xz"), &[path]),
  )
  .await;
  sweep_dialog(ctx, (profile, made.is_some())).await;
  if let Some(path) = made {
    undo_prunes_selection(ctx, path).await;
  }
}

/// A sketch that an undo removes leaves the selection together with its elements and profiles.
async fn undo_prunes_selection((shell, _, report): Ctx<'_>, sketch: StepId) {
  let items = [
    SelectionItem::Sketch { sketch: sketch.0 },
    SelectionItem::SketchElement {
      sketch: sketch.0,
      element: 2,
    },
  ];
  shell.viewport.selection().set(items);
  // One undo takes back the line that was drawn (a sketch of one line is made of that line and of the step that holds it:
  // pieces + 1 = 2 undos); the sketch step is still there after the first and gone after the second.
  crate::smoke_features::undo(shell).await;
  let after_first = shell.session.document().step(sketch).is_some();
  crate::smoke_features::undo(shell).await;
  let gone = shell.session.document().step(sketch).is_none();
  let left = selected(shell);
  report.borrow_mut().check(
    &format!("flow: undoing the sketch that was just made takes it out of the selection (still there after the first undo: {after_first}; gone after the second: {gone}; selection: {left:?})"),
    after_first && gone && left.is_empty(),
  );
}
