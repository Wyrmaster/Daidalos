//! Tester pass on FR-27 with real clicks (T-131, AC-27.4): the origin axes and planes picked for Pattern (all three axis
//! fields), Revolve, Draft (plane, then the pull direction in select mode) and an extent to a plane, a field that takes a
//! plane and a face (each replaces the other), and the cases the viewport has to get right: a hidden body does not hide
//! the quad behind it, and an axis or a plane seen edge-on. Runs at the end of the part `flow`; every check says what it saw.

use daidalos_model::document::{OriginAxis, OriginPlane, PlaneRef};
use glam::Vec3;
use gtk::prelude::WidgetExt;

use crate::forms::field::RefValue;
use crate::forms::{construct, draft, extrude, pattern, revolve};
use crate::smoke::{Report, sleep};
use crate::smoke_features::Dialog;
use crate::smoke_flow::{CTRL, SHIFT, world_pixel};
use crate::smoke_flow_origin::{asked_for, camera, expected, hover, pixel_of};
use crate::smoke_flow_picks::{block_top, click_into, quiet};
use crate::smoke_flow_tools::{click_toggle, field, open_with, toggle_on};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::tools::builtin::SKETCH;
use crate::viewport::origin::OriginPick;
use crate::window::Shell;

type Ctx<'a> = (&'a Shell, &'a RealInput, &'a Report);

const ALT: u32 = 0xffe9;
const KEY_P: u32 = 0x70;
const KEY_R: u32 = 0x72;
const KEY_D: u32 = 0x64;
const KEY_X: u32 = 0x78;

fn check(report: &Report, text: &str, passed: bool) {
  report.borrow_mut().check(&format!("flow: attack: {text}"), passed);
}

fn bodies(shell: &Shell) -> Vec<RefValue> {
  shell
    .session
    .document()
    .bodies()
    .iter()
    .map(|body| RefValue::Body(body.id))
    .collect()
}

/// The unit vector of an axis.
fn direction_of(axis: OriginAxis) -> Vec3 {
  match axis {
    OriginAxis::X => Vec3::X,
    OriginAxis::Y => Vec3::Y,
    OriginAxis::Z => Vec3::Z,
  }
}

/// Whether a viewport point is inside the view with a margin.
fn inside_view(shell: &Shell, at: glam::Vec2) -> bool {
  let (width, height) = (
    shell.viewport.widget.width() as f32,
    shell.viewport.widget.height() as f32,
  );
  at.x > 20.0 && at.y > 20.0 && at.x < width - 20.0 && at.y < height - 20.0
}

/// A window position where the viewport takes `wanted`: for a plane the helper of the other parts, for an axis any point
/// of its positive half line (the axes are half lines from the origin; the plate and the block have edges on all three of
/// them, and a click on such an edge takes the edge, AC-27.1, so the parts that pick an axis hide the bodies first).
fn locate(shell: &Shell, wanted: OriginPick) -> Option<(f64, f64)> {
  let OriginPick::Axis(axis) = wanted else {
    return pixel_of(shell, wanted);
  };
  let direction = direction_of(axis);
  let middle = glam::Vec2::new(
    shell.viewport.widget.width() as f32,
    shell.viewport.widget.height() as f32,
  ) / 2.0;
  let steps: &[f32] = if axis == OriginAxis::Z {
    &[13.0, 15.0, 18.0, 21.0, 24.0, 27.0]
  } else {
    &[6.0, 9.0, 12.0, 15.0, 18.0, 21.0, 24.0, 27.0]
  };
  steps
    .iter()
    .filter_map(|step| {
      let point = direction * *step;
      let at = shell.viewport.project(point)?;
      (inside_view(shell, at) && shell.viewport.origin_target(at, None) == Some(wanted)).then_some(())?;
      Some((at.distance(middle), world_pixel(shell, point)?))
    })
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(_, pixel)| pixel)
}

/// Shows or hides every body (the eye of the browser, undoable like the owner's click).
async fn bodies_visible(shell: &Shell, visible: bool) {
  let keys: Vec<_> = shell
    .session
    .document()
    .bodies()
    .iter()
    .map(|body| crate::session::RowKey::Body(body.id))
    .collect();
  for key in &keys {
    shell.session.set_visible(key, visible);
  }
  sleep(600).await;
}

/// Ends the open dialog with Escape; a dialog with changes asks first, and Discard answers it.
async fn leave(ctx: Ctx<'_>) {
  let (shell, input, _) = ctx;
  input.key(crate::smoke_flow::ESCAPE).await;
  sleep(600).await;
  if crate::smoke_flow::press_button(shell, input, "Discard").await {
    sleep(600).await;
  }
  wait_for(|| shell.tools.active_tool().is_none()).await;
  sleep(500).await;
  shell.viewport.selection().clear();
}

/// The keys once, and once more when the tool did not open: they can arrive while the last dialog's question is leaving.
async fn open_twice(shell: &Shell, input: &RealInput, tool: &'static str, keys: (&[u32], u32)) -> Option<Dialog> {
  let dialog = open_with(shell, input, tool, keys).await;
  if shell.tools.active_tool() == Some(tool) {
    return dialog;
  }
  sleep(800).await;
  open_with(shell, input, tool, keys).await
}

/// Opens the tool with its keys; `None` (and a failed check) when another tool is active instead.
async fn open(ctx: Ctx<'_>, tool: &'static str, keys: (&[u32], u32)) -> Option<Dialog> {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  if let Some(area) = crate::smoke_input::viewport_area(shell) {
    area.grab_focus();
    sleep(200).await;
  }
  let dialog = open_twice(shell, input, tool, keys).await;
  let right = shell.tools.active_tool() == Some(tool) && dialog.is_some();
  check(
    report,
    &format!(
      "the accelerator opens the {tool} dialog (active {:?})",
      shell.tools.active_tool()
    ),
    right,
  );
  if !right {
    leave(ctx).await;
    bodies_visible(shell, true).await;
    return None;
  }
  sleep(300).await;
  dialog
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

/// Whether two poses are the same view (the orientation is normalised again after a settle: a rounding error is no move).
fn same_pose(a: &crate::viewport::pose::Pose, b: &crate::viewport::pose::Pose) -> bool {
  (a.target - b.target).length() < 1e-4
    && (a.distance - b.distance).abs() < 1e-3
    && a.orientation.dot(b.orientation).abs() > 0.999_999
}

/// The failed check of an origin thing that has no clickable pixel, with where the line points of it fall.
fn unreachable_origin(ctx: Ctx<'_>, dialog: &Dialog, (tool, id): (&str, &str), wanted: OriginPick, asked: bool) {
  let (shell, _, report) = ctx;
  let line = match wanted {
    OriginPick::Axis(axis) => direction_of(axis),
    _ => Vec3::Z,
  };
  let seen: Vec<_> = [-45.0_f32, -30.0, -15.0, 15.0, 30.0, 45.0]
    .iter()
    .map(|step| {
      let at = shell.viewport.project(line * *step);
      (
        *step,
        at.map(|at| (at.x as i32, at.y as i32)),
        at.and_then(|at| shell.viewport.origin_target(at, None)),
      )
    })
    .collect();
  check(
    report,
    &format!(
      "{tool}, {wanted:?} can be clicked for {id} (asked {asked}, form asks {:?}, viewport {}x{}, points {seen:?})",
      dialog.1.asked(),
      shell.viewport.widget.width(),
      shell.viewport.widget.height()
    ),
    false,
  );
}

/// The pointer moves onto the origin thing `wanted` and a real click fills the field `id`; the field must end up holding
/// exactly it (also when it held something else before), and the camera must not move.
async fn pick(ctx: Ctx<'_>, dialog: &Dialog, (tool, id): (&str, &str), wanted: OriginPick) -> bool {
  let (shell, input, report) = ctx;
  quiet(dialog).await;
  let asked = wait_for(|| asked_for(shell, wanted)).await;
  sleep(300).await;
  let start = camera(shell);
  let Some(at) = locate(shell, wanted) else {
    unreachable_origin(ctx, dialog, (tool, id), wanted, asked);
    return false;
  };
  let seen = hover(shell, input, at, wanted).await;
  input.click(at).await;
  let filled = wait_for(|| field(dialog, id) == [expected(wanted)]).await;
  let held = field(dialog, id);
  let end = camera(shell);
  let same = same_pose(&start, &end);
  check(
    report,
    &format!(
      "{tool}, a real click on the origin {wanted:?} fills {id} with it (asked {asked}, highlighted {}, said {:?}, field \
      {held:?}, camera unchanged {}{})",
      seen.lit,
      seen.text,
      same,
      if same {
        String::new()
      } else {
        format!(": {start:?} -> {end:?}")
      }
    ),
    asked && seen.lit && filled && same,
  );
  filled
}

/// Bodies shown and hidden in the browser while the dialog asks for an axis: the axes stay pickable and the dialog stays
/// open (F-T3, AC-27.8).
async fn axes_stay_after_showing(ctx: Ctx<'_>, dialog: &Dialog) {
  let (shell, _, report) = ctx;
  dialog.1.set_choice(pattern::KIND, 0);
  dialog.1.set_refs(pattern::DIRECTION_A, Vec::new());
  quiet(dialog).await;
  let before = shell.viewport.origin_wanted().axes;
  bodies_visible(shell, true).await;
  let shown = shell.viewport.origin_wanted().axes;
  bodies_visible(shell, false).await;
  let hidden = shell.viewport.origin_wanted().axes;
  bodies_visible(shell, true).await;
  check(
    report,
    &format!(
      "showing and hiding the bodies in the browser while a dialog asks for an axis keeps the axes pickable and the dialog \
      open (axes pickable before {before}, after showing {shown}, after hiding {hidden}, form asks {:?}, tool {:?})",
      dialog.1.asked(),
      shell.tools.active_tool()
    ),
    before && shown && hidden && dialog.1.asked().is_some() && shell.tools.active_tool() == Some("pattern"),
  );
}

/// Pattern: the direction, the second direction and the axis of a circular pattern, each from the viewport.
async fn pattern_fields(ctx: Ctx<'_>) {
  let (shell, _, _) = ctx;
  shell.viewport.selection().clear();
  bodies_visible(shell, false).await;
  let Some(dialog) = open(ctx, "pattern", (&[CTRL, SHIFT], KEY_P)).await else {
    return;
  };
  sleep(300).await;
  dialog.1.set_refs(pattern::BODIES, bodies(shell));
  quiet(&dialog).await;
  pick(
    ctx,
    &dialog,
    ("Pattern", pattern::DIRECTION_A),
    OriginPick::Axis(OriginAxis::X),
  )
  .await;
  dialog.1.set_bool(pattern::SECOND, true);
  pick(
    ctx,
    &dialog,
    ("Pattern", pattern::DIRECTION_B),
    OriginPick::Axis(OriginAxis::Y),
  )
  .await;
  dialog.1.set_choice(pattern::KIND, 1);
  pick(
    ctx,
    &dialog,
    ("Pattern", pattern::AXIS),
    OriginPick::Axis(OriginAxis::Z),
  )
  .await;
  axes_stay_after_showing(ctx, &dialog).await;
  leave(ctx).await;
}

/// Revolve: the axis.
async fn revolve_axis(ctx: Ctx<'_>) {
  let (shell, _, _) = ctx;
  shell.viewport.selection().clear();
  bodies_visible(shell, false).await;
  let Some(dialog) = open(ctx, "revolve", (&[CTRL, SHIFT], KEY_R)).await else {
    return;
  };
  sleep(300).await;
  if let Some(profile) = first_profile(shell) {
    dialog.1.set_refs(revolve::PROFILE, vec![profile]);
  }
  pick(
    ctx,
    &dialog,
    ("Revolve", revolve::AXIS),
    OriginPick::Axis(OriginAxis::Y),
  )
  .await;
  bodies_visible(shell, true).await;
  leave(ctx).await;
}

/// A real click on the pull direction's Select toggle.
async fn pull_toggle(ctx: Ctx<'_>, dialog: &Dialog) {
  let (shell, input, report) = ctx;
  if let Some(toggle) = dialog.0.select_toggle(draft::PULL) {
    toggle.grab_focus();
    sleep(300).await;
  }
  let clicked = click_toggle(shell, input, dialog, draft::PULL).await;
  sleep(300).await;
  check(
    report,
    &format!(
      "Draft: a real click on the pull direction's Select toggle turns it on (clicked {clicked}, on {:?}, form asks {:?})",
      toggle_on(dialog, draft::PULL),
      dialog.1.asked()
    ),
    toggle_on(dialog, draft::PULL) == Some(true),
  );
}

/// Draft: the face is taken with a real click, then the neutral plane from the quads, then the pull direction in select mode.
async fn draft_fields(ctx: Ctx<'_>) {
  let (shell, _, _) = ctx;
  shell.viewport.selection().clear();
  let Some(dialog) = open(ctx, "draft", (&[CTRL, SHIFT], KEY_D)).await else {
    return;
  };
  sleep(300).await;
  click_into(
    ctx,
    &dialog,
    ("Draft", draft::FACES),
    ("a real click takes the face", block_top(), 1),
  )
  .await;
  pick(
    ctx,
    &dialog,
    ("Draft", draft::PLANE),
    OriginPick::Plane(OriginPlane::Xy),
  )
  .await;
  pull_toggle(ctx, &dialog).await;
  pick(ctx, &dialog, ("Draft", draft::PULL), OriginPick::Axis(OriginAxis::Z)).await;
  leave(ctx).await;
}

/// Turns the Select toggle of a field on with real clicks (up to three tries); what it was before.
async fn select_on(ctx: Ctx<'_>, dialog: &Dialog, id: &str) -> Option<bool> {
  let (shell, input, _) = ctx;
  let was = toggle_on(dialog, id);
  for _ in 0..3 {
    if toggle_on(dialog, id) == Some(true) {
      break;
    }
    if let Some(toggle) = dialog.0.select_toggle(id) {
      toggle.grab_focus();
      sleep(300).await;
    }
    click_toggle(shell, input, dialog, id).await;
    sleep(300).await;
  }
  was
}

/// Select is on: a real click on the block's top face replaces the origin plane of the field.
async fn face_replaces_plane(ctx: Ctx<'_>, dialog: &Dialog) {
  let (shell, input, report) = ctx;
  let was = select_on(ctx, dialog, extrude::TO_PLANE).await;
  let now = toggle_on(dialog, extrude::TO_PLANE);
  if let Some(at) = world_pixel(shell, block_top()) {
    input.click(at).await;
  }
  let face = wait_for(|| {
    matches!(
      field(dialog, extrude::TO_PLANE).first(),
      Some(RefValue::Plane(PlaneRef::Face { .. }))
    )
  })
  .await;
  check(
    report,
    &format!(
      "Extent to a plane: a real click on a planar face replaces the origin plane (Select was {was:?}, then {now:?}; \
      field {:?}, selection {:?})",
      field(dialog, extrude::TO_PLANE),
      crate::smoke_flow::selected(shell)
    ),
    face,
  );
}

/// After the first quad: a face replaces it, the toggle goes off with that, and on again a quad replaces the face.
async fn face_then_quad(ctx: Ctx<'_>, dialog: &Dialog, picked: bool) {
  if !picked {
    return;
  }
  face_replaces_plane(ctx, dialog).await;
  select_on(ctx, dialog, extrude::TO_PLANE).await;
  pick(
    ctx,
    dialog,
    ("Extent to a plane, again", extrude::TO_PLANE),
    OriginPick::Plane(OriginPlane::Yz),
  )
  .await;
}

/// Extent to a plane: the plane from the quads; a real click on a face replaces it (Select on), and a quad replaces the face.
async fn extent_to_plane(ctx: Ctx<'_>) {
  let (shell, _, _) = ctx;
  shell.viewport.selection().clear();
  let Some(dialog) = open(ctx, "extrude", (&[CTRL, SHIFT], KEY_X)).await else {
    return;
  };
  sleep(300).await;
  if let Some(profile) = first_profile(shell) {
    dialog.1.set_refs(extrude::PROFILE, vec![profile]);
  }
  dialog.1.set_choice(extrude::EXTENT, 3);
  quiet(&dialog).await;
  let first = OriginPick::Plane(OriginPlane::Xz);
  let picked = pick(ctx, &dialog, ("Extent to a plane", extrude::TO_PLANE), first).await;
  face_then_quad(ctx, &dialog, picked).await;
  leave(ctx).await;
}

/// The viewport pixels (a grid) where the pointer finds the XY quad now.
fn xy_pixels(shell: &Shell) -> Vec<glam::Vec2> {
  let (width, height) = (shell.viewport.widget.width(), shell.viewport.widget.height());
  (1..width / 12)
    .flat_map(|column| (1..height / 12).map(move |row| glam::Vec2::new(column as f32 * 12.0, row as f32 * 12.0)))
    .filter(|at| shell.viewport.origin_target(*at, None) == Some(OriginPick::Plane(OriginPlane::Xy)))
    .collect()
}

fn window_of(shell: &Shell, at: glam::Vec2) -> Option<(f64, f64)> {
  let area = crate::smoke_input::viewport_area(shell)?;
  crate::smoke_input::in_window(shell, &area, (f64::from(at.x), f64::from(at.y)))
}

/// A real click at `at` in the construction plane dialog; what the base plane field holds afterwards.
async fn click_for_base(ctx: Ctx<'_>, dialog: &Dialog, at: (f64, f64)) -> Vec<RefValue> {
  let (shell, input, _) = ctx;
  shell.viewport.selection().clear();
  input.move_to(at).await;
  sleep(300).await;
  input.click(at).await;
  wait_for(|| !field(dialog, construct::BASE).is_empty()).await;
  sleep(300).await;
  field(dialog, construct::BASE)
}

/// With the bodies hidden a real click on the XY quad takes it; false when no pixel shows it.
async fn quad_behind_hidden_bodies(ctx: Ctx<'_>, candidates: &[glam::Vec2], dialog: &Dialog) -> bool {
  let (shell, _, report) = ctx;
  let Some(at) = candidates.first().and_then(|at| window_of(shell, *at)) else {
    check(
      report,
      &format!(
        "a pixel with the XY quad is on the screen with the bodies hidden (wanted {:?}, asked {:?})",
        shell.viewport.origin_wanted(),
        dialog.1.asked()
      ),
      false,
    );
    return false;
  };
  let behind = click_for_base(ctx, dialog, at).await;
  check(
    report,
    &format!("with the bodies hidden a real click takes the XY quad (field {behind:?})"),
    behind == [expected(OriginPick::Plane(OriginPlane::Xy))],
  );
  true
}

/// With the bodies shown again, the same quad where a body is under the pointer (AC-27.7, Q-T1). Where a face is exactly
/// under the pointer the click takes the face, not the quad; a pixel that only lies beside the outline of a body (the id
/// pass finds an edge within a few pixels) is decided by depth: the click takes what `origin_target` said.
async fn quad_behind_shown_bodies(ctx: Ctx<'_>, candidates: &[glam::Vec2], dialog: &Dialog) {
  let (shell, _, report) = ctx;
  let face_under = |at: &&glam::Vec2| shell.viewport.candidates_cpu(**at).face.is_some();
  let beside = |at: &&glam::Vec2| {
    shell
      .viewport
      .item_at(**at, true)
      .and_then(|item| item.body())
      .is_some()
  };
  let on_face = candidates.iter().find(face_under).copied();
  let covered_at = on_face.or_else(|| candidates.iter().find(beside).copied());
  let Some(at) = covered_at.and_then(|at| window_of(shell, at)) else {
    check(report, "a pixel of the XY quad under a body is on the screen", false);
    return;
  };
  let viewport_at = covered_at.unwrap_or_default();
  let target_before = shell.viewport.origin_target(viewport_at, None);
  let item = shell.viewport.item_at(viewport_at, true);
  let in_front = click_for_base(ctx, dialog, at).await;
  let xy = OriginPick::Plane(OriginPlane::Xy);
  let took_quad = in_front == [expected(xy)];
  let right = if on_face.is_some() {
    !took_quad && target_before != Some(xy)
  } else {
    took_quad == (target_before == Some(xy))
  };
  check(
    report,
    &format!(
      "Q-T1: with the bodies shown again, a real click at a pixel of the XY quad that a body covers takes what is nearest \
      (face under the pointer {}, field {in_front:?}; before the click: origin target {target_before:?}, item under the \
      pointer {item:?}, pixel {viewport_at:?})",
      on_face.is_some()
    ),
    right,
  );
}

/// The XY quad is under the plate: with the bodies hidden a real click there takes the quad; with them shown the plate in
/// front is recorded. (The bodies are hidden before the dialog opens: a visibility change while a dialog asks is the
/// finding F-T3.)
async fn hidden_body(ctx: Ctx<'_>) {
  let (shell, _, _) = ctx;
  bodies_visible(shell, false).await;
  let candidates = hidden_phase(ctx).await;
  bodies_visible(shell, true).await;
  if let Some(candidates) = candidates {
    shown_phase(ctx, &candidates).await;
  }
}

/// The bodies are hidden: the quad is clicked in a construction plane dialog; the pixels that showed it (`None` when the
/// dialog did not open or no pixel did).
async fn hidden_phase(ctx: Ctx<'_>) -> Option<Vec<glam::Vec2>> {
  let (shell, _, _) = ctx;
  let dialog = open(ctx, "plane", (&[CTRL, ALT], KEY_P)).await?;
  quiet(&dialog).await;
  let candidates = xy_pixels(shell);
  let found = quad_behind_hidden_bodies(ctx, &candidates, &dialog).await;
  leave(ctx).await;
  found.then_some(candidates)
}

/// The bodies are shown again: the pixels that showed the quad, in a new dialog.
async fn shown_phase(ctx: Ctx<'_>, candidates: &[glam::Vec2]) {
  let (shell, _, _) = ctx;
  shell.viewport.selection().clear();
  let Some(dialog) = open(ctx, "plane", (&[CTRL, ALT], KEY_P)).await else {
    return;
  };
  quiet(&dialog).await;
  quad_behind_shown_bodies(ctx, candidates, &dialog).await;
  leave(ctx).await;
}

/// Views that show a plane or an axis edge-on: a click there fills the field with a valid value or nothing, never a wrong
/// plane, and the camera stays.
async fn edge_on(ctx: Ctx<'_>) {
  let (shell, _, report) = ctx;
  shell.viewport.selection().clear();
  let Some(dialog) = open(ctx, "plane", (&[CTRL, ALT], KEY_P)).await else {
    return;
  };
  let before = camera(shell);
  // From the front (looking along +y) the XY plane is a line and the XZ plane is face-on.
  shell
    .viewport
    .show_view_fitted(crate::viewport::pose::StandardView::Front, false);
  shell.viewport.settle_camera();
  quiet(&dialog).await;
  let face_on = OriginPick::Plane(OriginPlane::Xz);
  let seen_face_on = pixel_of(shell, face_on).is_some();
  // A pixel on the line the XY plane makes (z = 0, y = anything): whatever it gives must be one of the planes there.
  let line = shell.viewport.project(Vec3::new(20.0, 0.0, 0.0));
  let on_line = line.and_then(|at| shell.viewport.origin_target(at, None));
  check(
    report,
    &format!(
      "a plane seen edge-on: from the front the XZ plane is face-on and pickable ({seen_face_on}); on the line of the XY \
      plane the viewport gives {on_line:?} (an XZ or XY plane, or nothing, never YZ)"
    ),
    seen_face_on && on_line != Some(OriginPick::Plane(OriginPlane::Yz)),
  );
  if pick(
    ctx,
    &dialog,
    ("Construction plane, front view", construct::BASE),
    face_on,
  )
  .await
  {
    dialog.1.set_refs(construct::BASE, Vec::new());
  }
  // From above the Z axis is a point; a click on it gives one of the three axes (or nothing), reported here.
  shell
    .viewport
    .show_view_fitted(crate::viewport::pose::StandardView::Top, false);
  shell.viewport.settle_camera();
  let end_on = shell.viewport.project(Vec3::new(0.0, 0.0, 0.0));
  let hit = end_on.and_then(|at| shell.viewport.origin_target(at, None));
  check(
    report,
    &format!(
      "an axis seen end-on: from above the origin point answers {hit:?} for a plane field (planes only: no axis)"
    ),
    !matches!(hit, Some(OriginPick::Axis(_))),
  );
  shell.viewport.jump_to_pose(before);
  shell.viewport.settle_camera();
  leave(ctx).await;
  let _ = SKETCH;
}

pub(crate) async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  let ctx = (shell, input, report);
  let start = camera(shell);
  // The view of the other parts may hide an axis behind the model or show a quad edge-on: look from the corner, from far.
  shell
    .viewport
    .show_view_fitted(crate::viewport::pose::StandardView::Isometric, false);
  shell.viewport.settle_camera();
  let mut far = camera(shell);
  far.distance *= 2.2;
  shell.viewport.jump_to_pose(far);
  shell.viewport.settle_camera();
  pattern_fields(ctx).await;
  revolve_axis(ctx).await;
  draft_fields(ctx).await;
  extent_to_plane(ctx).await;
  hidden_body(ctx).await;
  edge_on(ctx).await;
  shell.viewport.jump_to_pose(start);
  shell.viewport.settle_camera();
  shell.viewport.selection().clear();
}
