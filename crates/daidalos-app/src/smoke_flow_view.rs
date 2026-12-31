//! The viewport of the flow part (T-88, AC-18.1 to AC-18.4, AC-19.1 to AC-19.5, T-142, AC-28.1 to AC-28.3): the origin
//! plane quads only wait for a click while a new sketch asks for its plane; the camera turns face-on to the sketch plane
//! when the sketch starts and comes back when it ends, and stays where the owner put it through an extrude and the rest
//! while "Auto-fit view" is off, and fits when it is on. The clicks are real pointer events.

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
use crate::viewport::origin::OriginPick;
use crate::viewport::pose::Pose;
use crate::viewport::selection::SelectionItem;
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

/// Two poses that are the same view (a pose that was turned away and back differs in the last digit of its quaternion).
fn same_view(a: &Pose, b: &Pose) -> bool {
  (a.target - b.target).length() < 1e-3
    && (a.distance - b.distance).abs() < 1e-3
    && a.orientation.dot(b.orientation).abs() > 1.0 - 1e-6
}

/// Whether the camera looks straight at a plane with this normal, from its normal side.
fn face_on(pose: &Pose, normal: glam::DVec3) -> bool {
  (pose.orientation * Vec3::Z - normal.as_vec3()).length() < 1e-3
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
  let hidden = !shell.viewport.options().planes;
  report.borrow_mut().check(
    &format!(
      "flow: New Sketch shows the origin plane quads, a real click on the XY quad starts the sketch on that plane and \
      the quads go away (shown {shown}, quads at {found:.0?}, open {open}, normal {normal:?}, hidden {hidden})"
    ),
    shown && found.iter().all(Option::is_some) && open && normal == Some(glam::DVec3::Z) && hidden,
  );
  turned_to_the_plane(shell, report, start).await;
  open
}

/// FR-28: within a second of the click, with no help from the smoke run (no settling), the camera looks straight at the
/// sketch plane, keeps the zoom, and the camera it left is held.
async fn turned_to_the_plane(shell: &Shell, report: &Report, start: Pose) {
  sleep(900).await;
  let now = shell.viewport.camera().pose();
  let normal = shell.tools.sketch_frame().map(|frame| frame.normal());
  let held = shell.viewport.sketch_view_held();
  let (turned, zoom) = (
    normal.is_some_and(|normal| face_on(&now, normal)),
    (now.distance - start.distance).abs() < 1e-2,
  );
  report.borrow_mut().check(
    &format!(
      "flow: a sketch that starts turns the camera, within a second, to look straight at its plane and keeps the zoom \
      (face-on {turned}, distance {} -> {}, camera held {})",
      start.distance,
      now.distance,
      held.is_some_and(|held| same_view(&held, &start))
    ),
    turned && zoom && held.is_some_and(|held| same_view(&held, &start)),
  );
}

/// A rectangle with two real clicks and Finish Sketch.
async fn draw_and_finish(shell: &Shell, input: &RealInput, report: &Report, start: Pose) -> bool {
  let drawn = click_corners(shell, input).await.is_some_and(|(_, done)| done);
  let clicked = press_button(shell, input, "Finish Sketch").await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  let same = same_view(&camera(shell), &start);
  report.borrow_mut().check(
    &format!(
      "flow: a sketch drawn and finished gives the camera back that was held when it started (drawn {drawn}, \
      finished {clicked}, ended {ended}, quads {}, camera back {same})",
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
  let same = same_view(&camera(shell), &start);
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
  let opened_face_on = shell
    .tools
    .sketch_frame()
    .is_some_and(|frame| face_on(&camera(shell), frame.normal()));
  let clicked = press_button(shell, input, "Finish Sketch").await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  sleep(300).await;
  let same = same_view(&camera(shell), &start);
  report.borrow_mut().check(
    &format!(
      "flow: editing the sketch again turns the camera face-on and gives it back (open {open}, face-on \
      {opened_face_on}, finished {clicked}, ended {ended}, camera back {same})"
    ),
    open && opened_face_on && clicked && ended && same,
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

/// With the switch on a new sketch turns the view to look straight at its plane (here YZ) as it does with it off.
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
      "flow: with Auto-fit view on a new sketch turns the view to its plane too (open {open}, orientation {:?} -> {:?})",
      before.orientation, after.orientation
    ),
    open && after.orientation != before.orientation,
  );
}

/// A window position in the middle of the viewport (clear of the tool column, the Create/Edit bar, the view cube and the
/// hint line) where `wanted` holds for the local pixel.
fn find_pixel(shell: &Shell, wanted: impl Fn(Vec2) -> bool) -> Option<(f64, f64)> {
  let (width, height) = shell.viewport.area_size();
  let (width, height) = (width as f32, height as f32);
  let area = crate::smoke_input::viewport_area(shell)?;
  let steps = |from: f32, to: f32, of: f32| {
    let mut at = from * of;
    std::iter::from_fn(move || {
      let now = at;
      at += 0.03 * of;
      (now <= to * of).then_some(now)
    })
  };
  steps(0.25, 0.75, height)
    .flat_map(|y| steps(0.12, 0.8, width).map(move |x| Vec2::new(x, y)))
    .find(|at| wanted(*at))
    .and_then(|at| crate::smoke_input::in_window(shell, &area, (f64::from(at.x), f64::from(at.y))))
}

/// A window position on the quad of `plane` where nothing of a body is: the pointer there is on the quad and nowhere else.
fn free_quad_pixel(shell: &Shell, plane: OriginPlane) -> Option<(f64, f64)> {
  find_pixel(shell, |at| {
    shell.viewport.origin_plane_at(at) == Some(plane) && shell.viewport.item_at(at, false).is_none()
  })
}

/// A window position on the empty background of the viewport: no quad, no body.
fn empty_pixel(shell: &Shell) -> Option<(f64, f64)> {
  find_pixel(shell, |at| {
    shell.viewport.origin_plane_at(at).is_none() && shell.viewport.item_at(at, false).is_none()
  })
}

/// The hint line, as the owner reads it.
fn hint(shell: &Shell) -> String {
  shell.tools.hint_shown().unwrap_or_default()
}

/// The window positions the plane choice is tried at.
struct Spots {
  quad: (f64, f64),
  face: (f64, f64),
  empty: (f64, f64),
}

fn spots(shell: &Shell, report: &Report) -> Option<Spots> {
  let quad = free_quad_pixel(shell, OriginPlane::Xy);
  let face = world_pixel(shell, Vec3::new(20.0, 10.0, 5.0));
  let empty = empty_pixel(shell);
  let found = quad
    .zip(face)
    .zip(empty)
    .map(|((quad, face), empty)| Spots { quad, face, empty });
  if found.is_none() {
    report.borrow_mut().check(
      &format!("flow: the plane choice has a free quad, a face and an empty place on the screen ({quad:?}, {face:?}, {empty:?})"),
      false,
    );
  }
  found
}

/// The pointer on the XY quad lights it up and the hint names it.
async fn hover_a_quad(shell: &Shell, input: &RealInput, report: &Report, at: (f64, f64)) {
  let lit = OriginPick::Plane(OriginPlane::Xy);
  input.move_to(at).await;
  let on_quad = wait_for(|| shell.viewport.options().origin_hover == Some(lit)).await;
  let named = wait_for(|| hint(shell).starts_with("XY plane")).await;
  report.borrow_mut().check(
    &format!(
      "flow: while the plane is chosen the pointer on the XY quad lights it up and the hint names it (lit {on_quad}, \
      hint '{}')",
      hint(shell)
    ),
    on_quad && named && shell.viewport.selection().hover().is_none(),
  );
}

/// The pointer on a planar face lights it with an outline; the hint says "Face of <body>". Returns that text.
async fn hover_a_face(shell: &Shell, input: &RealInput, report: &Report, at: (f64, f64)) -> String {
  input.move_to(at).await;
  let on_face = wait_for(|| matches!(shell.viewport.selection().hover(), Some(SelectionItem::Face { .. }))).await;
  let body = match shell.viewport.selection().hover() {
    Some(SelectionItem::Face { body, .. }) => shell.session.document().body(body).map(|body| body.name.clone()),
    _ => None,
  };
  let body = body.unwrap_or_default();
  let name = format!("Face of {body}");
  let named = !body.is_empty() && wait_for(|| hint(shell).starts_with(&name)).await;
  let outline = shell.viewport.plane_choice_outline().len();
  report.borrow_mut().check(
    &format!(
      "flow: the pointer on a planar face lights the face with an outline of its edges, takes the quad light away and \
      the hint names the body (face lit {on_face}, outline edges {outline}, quad lit {:?}, hint '{}')",
      shell.viewport.options().origin_hover,
      hint(shell)
    ),
    on_face && named && outline >= 4 && shell.viewport.options().origin_hover.is_none(),
  );
  name
}

/// Moving to an empty place takes the light, the outline and the name away together.
async fn leave_the_item(shell: &Shell, input: &RealInput, report: &Report, at: (f64, f64)) {
  input.move_to(at).await;
  let gone = wait_for(|| {
    shell.viewport.options().origin_hover.is_none()
      && shell.viewport.selection().hover().is_none()
      && shell.viewport.plane_choice_outline().is_empty()
      && hint(shell).starts_with("Click a planar face")
  })
  .await;
  report.borrow_mut().check(
    &format!(
      "flow: leaving the item removes the light, the outline and the name together (gone {gone}, hint '{}')",
      hint(shell)
    ),
    gone,
  );
}

/// A click on the lit face starts the sketch there, finishing it gives the camera back.
async fn click_the_face(shell: &Shell, input: &RealInput, report: &Report, (at, name): ((f64, f64), &str)) -> bool {
  let before = camera(shell);
  input.move_to(at).await;
  wait_for(|| hint(shell).starts_with(name)).await;
  input.click(at).await;
  let open = wait_for(|| shell.tools.sketch_frame().is_some()).await;
  let normal = shell.tools.sketch_frame().map(|frame| frame.normal());
  let clear = !hint(shell).starts_with("Face of") && shell.viewport.plane_choice_outline().is_empty();
  report.borrow_mut().check(
    &format!(
      "flow: a click on the lit face starts the sketch on it (open {open}, normal {normal:?}, light gone {clear})"
    ),
    open && normal == Some(glam::DVec3::Z) && clear,
  );
  sleep(700).await;
  action(shell, "finish");
  wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  let back = same_view(&camera(shell), &before);
  report.borrow_mut().check(
    &format!("flow: finishing the sketch on the face gives the camera back (camera back {back})"),
    back,
  );
  open && back
}

/// FR-29: while the plane of a new sketch is chosen, the pointer on a quad and on a planar face lights it up and the hint
/// names it; leaving takes both away; a click on the face starts the sketch there and finishing gives the camera back.
async fn choose_the_plane(shell: &Shell, input: &RealInput, report: &Report) -> bool {
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  sleep(300).await;
  let Some(spots) = spots(shell, report) else {
    return false;
  };
  hover_a_quad(shell, input, report, spots.quad).await;
  let name = hover_a_face(shell, input, report, spots.face).await;
  leave_the_item(shell, input, report, spots.empty).await;
  let clicked = click_the_face(shell, input, report, (spots.face, &name)).await;
  clicked && undo_gives_the_camera_back(shell, report).await
}

/// AC-28.2: undoing the New Sketch step while the sketch is open ends it and the camera goes back too.
async fn undo_gives_the_camera_back(shell: &Shell, report: &Report) -> bool {
  let before = camera(shell);
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  action(shell, "plane-yz");
  let open = wait_for(|| shell.tools.sketch_frame().is_some()).await;
  sleep(500).await;
  let turned = shell
    .tools
    .sketch_frame()
    .is_some_and(|frame| face_on(&shell.viewport.camera().pose(), frame.normal()));
  undo(shell).await;
  let ended = wait_for(|| shell.tools.active_tool().is_none()).await;
  let back = same_view(&camera(shell), &before);
  report.borrow_mut().check(
    &format!(
      "flow: undoing the New Sketch step ends the sketch and gives the camera back (open {open}, face-on {turned}, \
      ended {ended}, camera back {back})"
    ),
    open && turned && ended && back,
  );
  ended && back
}

/// Undoes everything the part made, so the rest of the flow starts from an empty document.
async fn clean_up(shell: &Shell, input: &RealInput) -> bool {
  for _ in 0..10 {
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
    choose_the_plane(shell, input, report).await;
  }
  clean_up(shell, input).await
}
