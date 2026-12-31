//! Tester attacks on the face-on view, the plane hover and the idle cost of the text boxes (FR-28, FR-29, FR-30), run at the
//! end of the part `flow` with real pointer and key events: sketches that start while a turn runs, repeated start, finish,
//! cancel and undo, orbit and zoom while sketching, an edge-on and a back-side plane, a resize during the turn, hidden
//! bodies and fast pointer movement while the plane is chosen, Escape and leaving the viewport while hovering, and the frames
//! that the blinking cursor costs while nothing happens. Every check says what it saw.

use glam::Vec3;
use gtk::gio::prelude::ActionGroupExt;
use gtk::prelude::*;

use crate::session::RowKey;
use crate::smoke::{Report, sleep};
use crate::smoke_flow::{ESCAPE, world_pixel};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, wait_idle};
use crate::viewport::pose::Pose;
use crate::viewport::selection::SelectionItem;
use crate::window::Shell;

fn camera(shell: &Shell) -> Pose {
  shell.viewport.settle_camera();
  shell.viewport.camera().pose()
}

fn same_view(a: &Pose, b: &Pose) -> bool {
  (a.target - b.target).length() < 1e-3
    && (a.distance - b.distance).abs() < 1e-3
    && a.orientation.dot(b.orientation).abs() > 1.0 - 1e-6
}

fn face_on(pose: &Pose, normal: glam::DVec3) -> bool {
  (pose.orientation * Vec3::Z - normal.as_vec3()).length() < 1e-3
}

fn finite(pose: &Pose) -> bool {
  pose.target.is_finite() && pose.distance.is_finite() && pose.orientation.is_finite() && pose.distance > 0.0
}

async fn start_on(shell: &Shell, plane: &str) -> bool {
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  action(shell, plane);
  wait_for(|| shell.tools.sketch_frame().is_some()).await
}

async fn ended(shell: &Shell) -> bool {
  let gone = wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
  sleep(450).await;
  gone
}

/// Start, then end in a different way each round, with different pauses: the camera must be back where it was.
async fn rapid_cycles(shell: &Shell, input: &RealInput, report: &Report) {
  let start = camera(shell);
  let mut log = Vec::new();
  for (round, pause) in [0_u64, 40, 120, 250, 400, 700].into_iter().enumerate() {
    let planes = ["plane-xy", "plane-xz", "plane-yz"];
    let opened = start_on(shell, planes[round % 3]).await;
    sleep(pause).await;
    match round % 3 {
      0 => action(shell, "finish"),
      1 => {
        input.key(ESCAPE).await;
        input.key(ESCAPE).await;
      }
      _ => {
        ActionGroupExt::activate_action(&shell.window, "undo", None);
      }
    }
    let closed = ended(shell).await;
    let now = camera(shell);
    log.push((round, pause, opened, closed, same_view(&now, &start), finite(&now)));
    if !closed {
      // The tool is still open (undo did not end it): finish so that the next round starts clean.
      action(shell, "finish");
      ended(shell).await;
    }
  }
  report.borrow_mut().check(
    &format!(
      "attack: six sketches started and ended at once, after 40, 120, 250, 400 and 700 ms by Finish, Escape and Undo each \
      give the camera back (round, pause, opened, closed, same, finite: {log:?})"
    ),
    log.iter().all(|(_, _, opened, closed, same, finite)| *opened && *closed && *same && *finite),
  );
}

/// A sketch starts while a turn to the Top view is still running: the camera held is where that turn ends.
async fn start_during_a_turn(shell: &Shell, report: &Report) {
  let start = camera(shell);
  ActionGroupExt::activate_action(&shell.window, "view-top", None);
  let opened = start_on(shell, "plane-xz").await;
  let held = shell.viewport.sketch_view_held();
  action(shell, "finish");
  let closed = ended(shell).await;
  let now = camera(shell);
  let top_goal = held.is_some_and(|held| face_on(&held, glam::DVec3::Z));
  report.borrow_mut().check(
    &format!(
      "attack: a sketch started while a turn to the Top view runs holds the end of that turn and gives it back (opened \
      {opened}, held is top {top_goal}, closed {closed}, back at the held {})",
      held.is_some_and(|held| same_view(&now, &held))
    ),
    opened && closed && top_goal && held.is_some_and(|held| same_view(&now, &held)) && finite(&now),
  );
  shell.viewport.jump_to_pose(start);
  sleep(200).await;
}

/// An orbit, a zoom and a pan while sketching: Finish leaves the camera where the owner put it.
async fn orbit_while_sketching(shell: &Shell, input: &RealInput, report: &Report) {
  let held = camera(shell);
  let opened = start_on(shell, "plane-yz").await;
  sleep(700).await;
  let area = crate::smoke_input::viewport_area(shell).and_then(|area| crate::smoke_input::centre(shell, &area));
  let mut dragged = false;
  if let Some((x, y)) = area {
    dragged = input.drag((x + 120.0, y), (x + 200.0, y + 50.0)).await;
  }
  shell.viewport.zoom_by(0.8);
  sleep(200).await;
  let left = camera(shell);
  action(shell, "finish");
  let closed = ended(shell).await;
  let after = camera(shell);
  report.borrow_mut().check(
    &format!(
      "attack: an orbit and a zoom while sketching stay after Finish (opened {opened}, dragged {dragged}, closed {closed}, \
      camera stayed {}, differs from the held one {})",
      same_view(&left, &after),
      !same_view(&left, &held)
    ),
    opened && closed && same_view(&left, &after) && !same_view(&left, &held),
  );
  shell.viewport.jump_to_pose(held);
  sleep(200).await;
}

/// The XY plane seen from below, from the front (edge-on) and from the back: the sketch looks at it from its normal side.
async fn odd_sides(shell: &Shell, report: &Report) {
  let start = camera(shell);
  let mut seen = Vec::new();
  for (view, plane, normal) in [
    ("view-bottom", "plane-xy", glam::DVec3::Z),
    ("view-front", "plane-xy", glam::DVec3::Z),
    ("view-back", "plane-xz", glam::DVec3::NEG_Y),
    ("view-top", "plane-xz", glam::DVec3::NEG_Y),
    ("view-top", "plane-xy", glam::DVec3::Z),
  ] {
    ActionGroupExt::activate_action(&shell.window, view, None);
    sleep(600).await;
    let before = camera(shell);
    let opened = start_on(shell, plane).await;
    sleep(700).await;
    let now = camera(shell);
    let frame_normal = shell.tools.sketch_frame().map(|frame| frame.normal());
    let on = face_on(&now, frame_normal.unwrap_or(normal));
    action(shell, "finish");
    let closed = ended(shell).await;
    let back = same_view(&camera(shell), &before);
    seen.push((view, plane, frame_normal, opened, on, closed, back, finite(&now)));
  }
  report.borrow_mut().check(
    &format!("attack: planes seen from below, edge-on, from the back and already face-on turn and return ({seen:?})"),
    seen.iter().all(|s| s.3 && s.4 && s.5 && s.6 && s.7),
  );
  shell.viewport.jump_to_pose(start);
  sleep(200).await;
}

/// The window is made smaller during the turn: the camera still arrives, finite and face-on.
async fn resize_during_the_turn(shell: &Shell, report: &Report) {
  let start = camera(shell);
  let (width, height) = (shell.window.width(), shell.window.height());
  let opened = start_on(shell, "plane-xz").await;
  shell
    .window
    .set_default_size(width.max(900) - 300, height.max(700) - 200);
  sleep(900).await;
  let now = camera(shell);
  let normal = shell.tools.sketch_frame().map(|frame| frame.normal());
  let on = normal.is_some_and(|normal| face_on(&now, normal));
  shell.window.set_default_size(width, height);
  sleep(500).await;
  action(shell, "finish");
  let closed = ended(shell).await;
  let back = camera(shell);
  report.borrow_mut().check(
    &format!(
      "attack: a window resize during the turn leaves the camera face-on and finite and Finish gives it back (opened \
      {opened}, face-on {on}, closed {closed}, back {}, size {}x{} -> {}x{})",
      same_view(&back, &start),
      width,
      height,
      shell.window.width(),
      shell.window.height()
    ),
    opened && on && closed && same_view(&back, &start) && finite(&back),
  );
}

/// Undo of the sketch step and Redo: the camera comes back with the undo and the redo leaves it alone.
async fn undo_and_redo(shell: &Shell, report: &Report) {
  let start = camera(shell);
  let opened = start_on(shell, "plane-yz").await;
  sleep(500).await;
  ActionGroupExt::activate_action(&shell.window, "undo", None);
  let closed = ended(shell).await;
  let after_undo = camera(shell);
  ActionGroupExt::activate_action(&shell.window, "redo", None);
  wait_idle(shell).await;
  sleep(600).await;
  let after_redo = camera(shell);
  let open_again = shell.tools.active_tool().is_some();
  report.borrow_mut().check(
    &format!(
      "attack: Undo of the New Sketch step gives the camera back and Redo leaves it alone (opened {opened}, closed \
      {closed}, back after undo {}, unchanged after redo {}, a tool open after redo {open_again})",
      same_view(&after_undo, &start),
      same_view(&after_redo, &after_undo)
    ),
    opened && closed && same_view(&after_undo, &start) && same_view(&after_redo, &after_undo),
  );
  if open_again {
    action(shell, "finish");
    ended(shell).await;
  }
}

/// A window position where the pointer is on the face of the body that the earlier parts extruded.
fn face_pixel(shell: &Shell) -> Option<(f64, f64)> {
  world_pixel(shell, Vec3::new(20.0, 10.0, 5.0))
}

fn hint(shell: &Shell) -> String {
  shell.tools.hint_shown().unwrap_or_default()
}

fn lit_something(shell: &Shell) -> bool {
  shell.viewport.options().origin_hover.is_some()
    || shell.viewport.selection().hover().is_some()
    || !shell.viewport.plane_choice_outline().is_empty()
}

fn face_lit(shell: &Shell) -> bool {
  matches!(shell.viewport.selection().hover(), Some(SelectionItem::Face { .. }))
}

/// The plane choice with the pointer resting on the face of the body in an isometric view.
async fn choose_over_the_face(shell: &Shell, input: &RealInput, at: (f64, f64)) -> bool {
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  let open = wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  sleep(300).await;
  input.move_to((at.0 + 4.0, at.1)).await;
  input.move_to(at).await;
  open && wait_for(|| face_lit(shell)).await
}

async fn isometric_face(shell: &Shell, report: &Report) -> Option<(f64, f64)> {
  ActionGroupExt::activate_action(&shell.window, "view-isometric", None);
  sleep(600).await;
  camera(shell);
  let at = face_pixel(shell);
  if at.is_none() {
    report
      .borrow_mut()
      .check("attack: the face of the body has a pixel", false);
  }
  at
}

fn body_keys(shell: &Shell) -> Vec<RowKey> {
  let document = shell.session.document();
  document.bodies().iter().map(|body| RowKey::Body(body.id)).collect()
}

/// Everything leaves the plane choice: Finish when a sketch started, Escape otherwise.
async fn leave_everything(shell: &Shell, input: &RealInput) {
  if shell.tools.sketch_frame().is_some() {
    action(shell, "finish");
    ended(shell).await;
  }
  input.key(ESCAPE).await;
  ended(shell).await;
}

/// With every body hidden the pointer rests on where the face was and clicks: what is lit, the hint and whether the sketch
/// started on that face.
async fn over_hidden_bodies(shell: &Shell, input: &RealInput, at: (f64, f64)) -> (bool, String, bool) {
  let keys = body_keys(shell);
  keys.iter().for_each(|key| shell.session.set_visible(key, false));
  sleep(500).await;
  input.move_to((at.0 + 3.0, at.1 + 1.0)).await;
  input.move_to(at).await;
  sleep(400).await;
  let (lit, text) = (face_lit(shell), hint(shell));
  input.click(at).await;
  sleep(500).await;
  let started = shell
    .tools
    .sketch_frame()
    .is_some_and(|frame| frame.normal() == glam::DVec3::Z && (frame.origin.z - 5.0).abs() < 1e-6);
  keys.iter().for_each(|key| shell.session.set_visible(key, true));
  sleep(300).await;
  (lit, text, started)
}

/// A hidden body lights nothing and a click does not start a sketch on its face; showing it lights the face again.
async fn hidden_body(shell: &Shell, input: &RealInput, report: &Report) {
  let Some(at) = isometric_face(shell, report).await else {
    return;
  };
  let visible_lit = choose_over_the_face(shell, input, at).await;
  let visible_hint = hint(shell);
  let (hidden_face, hidden_hint, started_on_face) = over_hidden_bodies(shell, input, at).await;
  leave_everything(shell, input).await;
  report.borrow_mut().check(
    &format!(
      "attack: a hidden body is not lit and not sketched on while the plane is chosen (visible: lit {visible_lit} hint \
      {visible_hint:?}; hidden: face lit {hidden_face}, hint {hidden_hint:?}, sketch on its top {started_on_face})"
    ),
    visible_lit && !hidden_face && !hidden_hint.starts_with("Face of") && !started_on_face,
  );
}

/// The pointer goes to the part of the window outside the viewport; whether light and name went away.
async fn leave_the_viewport(shell: &Shell, input: &RealInput) -> Option<bool> {
  let outside = crate::smoke_input::button_labelled(shell, "Finish Sketch")
    .or_else(|| crate::smoke_input::with_class(shell, "daidalos-step"))
    .and_then(|widget| crate::smoke_input::centre(shell, &widget))?;
  input.move_to(outside).await;
  Some(wait_for(|| !lit_something(shell) && hint(shell).starts_with("Click a planar face")).await)
}

fn choice_is_clean(shell: &Shell) -> bool {
  shell.viewport.options().origin_hover.is_none()
    && shell.viewport.plane_choice_outline().is_empty()
    && !hint(shell).starts_with("Face of")
    && !shell.viewport.options().planes
}

/// Forty fast moves between the face and the quad, ending on the quad then on the face: whether the name followed each stop
/// and only one thing is lit at the end.
async fn shake(shell: &Shell, input: &RealInput, (face, quad): ((f64, f64), (f64, f64))) -> (bool, bool, bool) {
  for _ in 0..20 {
    input.move_to(quad).await;
    input.move_to(face).await;
  }
  input.move_to(quad).await;
  let on_quad = wait_for(|| hint(shell).ends_with("plane: click to sketch on it.")).await;
  input.move_to(face).await;
  let on_face = wait_for(|| hint(shell).starts_with("Face of")).await;
  (
    on_quad,
    on_face,
    shell.viewport.options().origin_hover.is_none() && face_lit(shell),
  )
}

/// Fast pointer movement between a face, a quad and nothing: when the pointer stops the light and the name are the ones of
/// the item it stopped on. Escape ends the choice and takes everything away; so does leaving the viewport.
async fn fast_moves_escape_and_leaving(shell: &Shell, input: &RealInput, report: &Report) {
  let Some(face) = isometric_face(shell, report).await else {
    return;
  };
  let Some(quad) = world_pixel(shell, Vec3::new(-10.0, -10.0, 0.0)) else {
    report.borrow_mut().check("attack: a pixel on a quad", false);
    return;
  };
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  sleep(300).await;
  let (settled_quad, settled_face, one_light) = shake(shell, input, (face, quad)).await;
  let left = leave_the_viewport(shell, input).await;
  input.move_to(face).await;
  wait_for(|| hint(shell).starts_with("Face of")).await;
  input.key(ESCAPE).await;
  let closed = wait_for(|| shell.tools.active_tool().is_none()).await;
  sleep(300).await;
  let clean = choice_is_clean(shell);
  report.borrow_mut().check(
    &format!(
      "attack: after 40 fast moves between a face and a quad the light and the name are the ones of the item at rest \
      (quad {settled_quad}, face {settled_face}, one light {one_light}); leaving the viewport clears them ({left:?}); \
      Escape ends the choice and clears light, name and quads (closed {closed}, clean {clean})"
    ),
    settled_quad && settled_face && one_light && left != Some(false) && closed && clean,
  );
}

const ODD_NAMES: [&str; 4] = [
  "\u{1f600} \u{65e5}\u{672c}\u{8a9e} \u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629}",
  " ",
  "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
  "Part \"<b>x</b>\" & 'y' %s {}",
];

/// The hint of the plane choice with the body named `name`: (renamed, the start of the hint, the window kept its width).
async fn hint_with_name(shell: &Shell, input: &RealInput, key: &RowKey, name: &str) -> (bool, String, bool) {
  let width = shell.window.width();
  let renamed = shell.session.rename(key, name).is_ok();
  if let Some(at) = face_pixel(shell) {
    choose_over_the_face(shell, input, at).await;
  }
  sleep(300).await;
  let short: String = hint(shell).chars().take(24).collect();
  let same = shell.window.width() == width;
  leave_everything(shell, input).await;
  (renamed, short, same)
}

/// The longest and odd body names in the hint: no panic, the hint line stays one widget of the same width.
async fn odd_names(shell: &Shell, input: &RealInput, report: &Report) {
  let Some(at) = face_pixel(shell) else {
    return;
  };
  let found = choose_over_the_face(shell, input, at).await;
  let body = match shell.viewport.selection().hover() {
    Some(SelectionItem::Face { body, .. }) if found => body,
    _ => {
      leave_everything(shell, input).await;
      return;
    }
  };
  leave_everything(shell, input).await;
  let key = RowKey::Body(body);
  let old = shell.session.document().body(body).map(|body| body.name.clone());
  let mut seen = Vec::new();
  for name in ODD_NAMES {
    seen.push(hint_with_name(shell, input, &key, name).await);
  }
  let _ = shell.session.rename(&key, &old.unwrap_or_default());
  report.borrow_mut().check(
    &format!("attack: unicode, blank, 200 character and markup-like body names reach the hint without harm ({seen:?})"),
    seen
      .iter()
      .all(|(renamed, text, same)| !*renamed || (*same && text.starts_with("Face of"))),
  );
}

/// The CPU time of this process in clock ticks (user plus system), read from /proc.
fn cpu_ticks() -> u64 {
  let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
  let after = stat.rsplit(')').next().unwrap_or_default();
  let fields: Vec<&str> = after.split_whitespace().collect();
  [11, 12]
    .iter()
    .filter_map(|index| fields.get(*index).and_then(|field| field.parse::<u64>().ok()))
    .sum()
}

/// Frames drawn and CPU ticks (1/100 s) used in four seconds of rest.
async fn frames_in_rest(shell: &Shell) -> (u64, u64) {
  let (frames, ticks) = (shell.viewport.frames(), cpu_ticks());
  sleep(4000).await;
  (shell.viewport.frames() - frames, cpu_ticks() - ticks)
}

/// A circle that waits for its radius, the pointer a little to the right of its centre.
async fn circle_waiting(shell: &Shell, input: &RealInput) -> bool {
  action(shell, "circle");
  sleep(200).await;
  let (Some(centre), Some(out)) = (
    crate::smoke_flow::sketch_pixel(shell, (0.0, 0.0)),
    crate::smoke_flow::sketch_pixel(shell, (6.0, 0.0)),
  ) else {
    return false;
  };
  input.move_to(centre).await;
  input.click(centre).await;
  input.move_to(out).await;
  sleep(500).await;
  true
}

/// The cost of the blinking cursor: frames drawn in four seconds with the boxes of a circle in front of the pointer and
/// nothing happening, against four seconds of an idle sketch.
async fn idle_frames(shell: &Shell, input: &RealInput, report: &Report) {
  if !start_on(shell, "plane-xy").await {
    return;
  }
  sleep(900).await;
  let idle = frames_in_rest(shell).await;
  let waiting = circle_waiting(shell, input).await;
  let with_boxes = frames_in_rest(shell).await;
  input.key(ESCAPE).await;
  input.key(ESCAPE).await;
  action(shell, "finish");
  ended(shell).await;
  report.borrow_mut().check(
    &format!(
      "attack: the blinking cursor of the boxes costs a frame only when it changes (frames and CPU ticks in 4 s: idle sketch {idle:?}, \
      circle waiting for its radius {with_boxes:?} (waiting {waiting}); about 8 expected, 120 would be a frame clock that \
      never rests)"
    ),
    waiting && with_boxes.0 <= 40 && with_boxes.1 <= 100 && idle.1 <= 100,
  );
}

/// Another document opened (what New and Open do) while a sketch is open: the tool closes and nothing restores the old camera
/// over the new document.
async fn another_document(shell: &Shell, report: &Report) {
  let opened = start_on(shell, "plane-xz").await;
  sleep(500).await;
  shell.session.load_document(daidalos_model::document::Document::new());
  let closed = wait_for(|| shell.tools.active_tool().is_none()).await;
  sleep(800).await;
  let held = shell.viewport.sketch_view_held();
  let now = camera(shell);
  report.borrow_mut().check(
    &format!(
      "attack: a document loaded while a sketch is open closes the tool and drops the held camera (opened {opened}, closed \
      {closed}, held {held:?}, camera finite {})",
      finite(&now)
    ),
    opened && closed && held.is_none() && finite(&now),
  );
}

async fn camera_attacks(shell: &Shell, input: &RealInput, report: &Report) {
  rapid_cycles(shell, input, report).await;
  start_during_a_turn(shell, report).await;
  orbit_while_sketching(shell, input, report).await;
  odd_sides(shell, report).await;
  resize_during_the_turn(shell, report).await;
  undo_and_redo(shell, report).await;
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  camera_attacks(shell, input, report).await;
  hidden_body(shell, input, report).await;
  fast_moves_escape_and_leaving(shell, input, report).await;
  odd_names(shell, input, report).await;
  idle_frames(shell, input, report).await;
  another_document(shell, report).await;
}
