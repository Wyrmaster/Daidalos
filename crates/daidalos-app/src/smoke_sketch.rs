//! The sketch part of the smoke run (T-35): a sketch on the XY plane made by the tool API with pointer events at pixels
//! projected from sketch coordinates: a rectangle, a circle in it (a hole) and a line; the profiles of the rebuilt
//! sketch (the ring and the disk), finishing, extruding the ring with the T-34 dialog (analytic volume), and
//! screenshots of sketch mode in light and dark.

use std::f64::consts::PI;

use daidalos_kernel::Kernel;
use daidalos_model::document::{OriginPlane, PlaneRef, ProfileRef};
use gtk::gio::prelude::ActionGroupExt;

use crate::forms::extrude::{DISTANCE, PROFILE};
use crate::forms::field::RefValue;
use crate::forms::preview::PreviewStatus;
use crate::session::RowKey;
use crate::sketching::tool::SketchTool;
use crate::smoke::{Report, screenshot_retry, sleep};
use crate::smoke_panels::wait_for;
use crate::tools::event::{Modifiers, PointerPhase, ToolEvent, ToolKey};
use crate::tools::overlay::{Anchor, OverlayItem};
use crate::tools::tool::ToolState;
use crate::window::Shell;

type Uv = (f64, f64);

thread_local! {
  /// The largest distance (mm) between the sketch point a pointer event was meant for and the one the camera ray gives.
  static MAPPING_ERROR: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

pub(crate) fn pointer(shell: &Shell, phase: PointerPhase, button: u32, uv: Uv) {
  let Some(frame) = shell.tools.sketch_frame() else {
    return;
  };
  let at = shell
    .viewport
    .project(frame.to_world(uv.0, uv.1).as_vec3())
    .unwrap_or_default();
  // The real path of the application: the camera ray through the pixel meets the sketch plane.
  let ray = shell.viewport.camera().ray(at);
  let sketch = frame.intersect(ray.origin, ray.direction);
  let error = sketch.map_or(f64::INFINITY, |(u, v)| (u - uv.0).hypot(v - uv.1));
  MAPPING_ERROR.with(|worst| worst.set(worst.get().max(error)));
  shell.tools.dispatch(&ToolEvent::Pointer {
    phase,
    button,
    clicks: 1,
    at,
    sketch,
    dragged: false,
    modifiers: Modifiers::default(),
  });
}

pub(crate) fn click(shell: &Shell, uv: Uv) {
  pointer(shell, PointerPhase::Move, 0, uv);
  pointer(shell, PointerPhase::Press, 1, uv);
  pointer(shell, PointerPhase::Release, 1, uv);
}

pub(crate) fn action(shell: &Shell, name: &str) {
  shell.tools.dispatch(&ToolEvent::Action(name.to_string()));
}

pub(crate) async fn wait_idle(shell: &Shell) {
  wait_for(|| !shell.session.is_rebuilding()).await;
  sleep(100).await;
}

/// Removes the toasts that earlier parts of the run left, so they are not in the screenshots.
pub(crate) fn dismiss_toasts() {
  crate::toasts::dismiss_all();
}

async fn shots(shell: &Shell, report: &Report) {
  dismiss_toasts();
  for (scheme, name) in [
    (adw::ColorScheme::ForceDark, "dark"),
    (adw::ColorScheme::ForceLight, "light"),
  ] {
    adw::StyleManager::default().set_color_scheme(scheme);
    sleep(900).await;
    shell.viewport.queue_render();
    sleep(300).await;
    screenshot_retry(shell, report, &format!("sketch-mode-{name}")).await;
  }
  adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

/// The Create/Edit menu's New Sketch with nothing selected: the plane buttons appear, and a plane button starts the sketch.
async fn start_from_menu(shell: &Shell, report: &Report) {
  shell.viewport.selection().set([]);
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  let waiting = wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  sleep(100).await;
  let planes = shell.tools.palette_buttons();
  report.borrow_mut().check(
    "sketch: New Sketch from the menu with nothing selected asks for a plane (XY, XZ, YZ buttons and a hint)",
    waiting
      && planes == Some(3)
      && shell.tools.palette_size().is_some()
      && shell.tools.hint_shown().is_some_and(|hint| hint.contains("plane")),
  );
  action(shell, "plane-xz");
  wait_for(|| shell.tools.sketch_frame().is_some()).await;
  report.borrow_mut().check(
    "sketch: a plane button of the menu's New Sketch starts the sketch on that plane",
    shell.tools.sketch_frame().is_some(),
  );
  action(shell, "finish");
  wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
}

async fn start(shell: &Shell, report: &Report) -> bool {
  start_from_menu(shell, report).await;
  let first = shell.session.document().timeline()[0].id;
  shell.session.set_visible(&RowKey::Step(first), false);
  shell
    .tools
    .start_boxed(SketchTool::on_plane(PlaneRef::Origin { plane: OriginPlane::Xy }));
  let active = wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  // A new sketch does not turn the view by itself (FR-19, Auto-fit view is off): the owner presses Look At.
  action(shell, "look-at");
  shell.viewport.settle_camera();
  sleep(50).await;
  action(shell, "grid");
  report.borrow_mut().check(
    "sketch: New Sketch on the XY plane enters sketch mode with its palette (one undo step)",
    active
      && shell.session.undo_label().as_deref() == Some("New Sketch")
      && shell.tools.palette_buttons().is_some_and(|count| count > 10)
      && shell.viewport.mode() == crate::viewport::controls::ViewportMode::Tool,
  );
  active
}

async fn draw(shell: &Shell, report: &Report) {
  action(shell, "rectangle");
  click(shell, (-15.0, -10.0));
  click(shell, (15.0, 10.0));
  action(shell, "circle");
  click(shell, (0.0, 0.0));
  click(shell, (5.0, 0.0));
  action(shell, "line");
  click(shell, (-20.0, 12.0));
  click(shell, (-8.0, 16.0));
  shell.tools.dispatch(&ToolEvent::Key {
    key: ToolKey::Escape,
    modifiers: Modifiers::default(),
  });
  wait_idle(shell).await;
  let undo_steps = shell.session.undo_label();
  let model = shell.session.model();
  let step = shell.session.document().timeline().last().map(|step| step.id);
  let output = model
    .zip(step)
    .and_then(|(model, step)| model.sketch_output(step).cloned());
  let worst = MAPPING_ERROR.with(std::cell::Cell::get);
  report.borrow_mut().check(
    &format!("sketch: the camera ray through each projected pixel meets the plane within 0.05 mm of the intended point (worst {worst:.4})"),
    worst < 0.05,
  );
  report.borrow_mut().check(
    "sketch: a rectangle, a circle in it and a line give the ring and the disk as profiles after the rebuild",
    undo_steps.as_deref() == Some("Sketch: Line") && output.as_ref().is_some_and(|output| output.profiles.len() == 2),
  );
}

async fn check_marker(shell: &Shell, report: &Report) {
  action(shell, "line");
  click(shell, (-8.0, 16.0));
  pointer(shell, PointerPhase::Move, 0, (14.9, 9.9));
  sleep(300).await;
  let items = shell.tools.overlay_items();
  let has_ring = items.iter().any(|item| match item {
    OverlayItem::Circle {
      at: Anchor::Sketch { u, v, .. },
      ..
    } => (u - 15.0).abs() < 0.05 && (v - 10.0).abs() < 0.05,
    _ => false,
  });
  let has_fill = items.iter().any(|item| matches!(item, OverlayItem::Fill { .. }));
  report.borrow_mut().check(
    "sketch: the snap marker is exactly on the corner (15, 10) under the pointer and the profiles are shaded",
    has_ring && has_fill && items.iter().any(|item| matches!(item, OverlayItem::Veil)),
  );
  shots(shell, report).await;
  shell.tools.dispatch(&ToolEvent::Key {
    key: ToolKey::Escape,
    modifiers: Modifiers::default(),
  });
}

async fn finish(shell: &Shell, report: &Report) -> Option<(daidalos_model::document::StepId, u64)> {
  action(shell, "finish");
  let ended = wait_for(|| shell.tools.last_end() == Some(("sketch", ToolState::Committed))).await;
  wait_idle(shell).await;
  let sketch = shell.session.document().timeline().last().map(|step| step.id);
  let output = shell
    .session
    .model()
    .zip(sketch)
    .and_then(|(model, step)| model.sketch_output(step).cloned());
  let ring = output.and_then(|output| {
    output
      .profiles
      .iter()
      .find(|p| !p.holes.is_empty())
      .map(|p| p.id.value())
  });
  report.borrow_mut().check(
    "sketch: Finish Sketch ends sketch mode and the viewport picks again",
    ended && ring.is_some() && shell.viewport.mode() == crate::viewport::controls::ViewportMode::Select,
  );
  sketch.zip(ring)
}

async fn extrude_ring(shell: &Shell, report: &Report, (sketch, ring): (daidalos_model::document::StepId, u64)) {
  ActionGroupExt::activate_action(&shell.window, "tool-extrude", None);
  wait_for(|| shell.tools.form().is_some()).await;
  let Some(form) = shell.tools.form() else {
    return;
  };
  form.set_refs(PROFILE, vec![RefValue::Profile(ProfileRef { sketch, profile: ring })]);
  form.set_text(DISTANCE, "5 mm");
  if let Some(panel) = shell.tools.form_panel() {
    // The preview is rebuilt after the debounce; OK waits for it.
    sleep(200).await;
    wait_for(|| matches!(form.preview_status(), PreviewStatus::Ready) && panel.ok_enabled()).await;
    panel.press_ok();
  }
  wait_for(|| shell.tools.last_end() == Some(("extrude", ToolState::Committed))).await;
  wait_idle(shell).await;
  let volume = shell.session.model().and_then(|model| {
    let id = *model.bodies().keys().next()?;
    model.measure(&Kernel::lock(), id).ok()?.volume
  });
  let expected = (30.0 * 20.0 - PI * 25.0) * 5.0;
  report.borrow_mut().check(
    "sketch: the Extrude dialog extrudes the ring of the drawn sketch to the analytic volume",
    volume.is_some_and(|volume| (volume - expected).abs() < 1e-5 * expected),
  );
}

async fn finish_and_extrude(shell: &Shell, report: &Report) {
  if let Some(found) = finish(shell, report).await {
    extrude_ring(shell, report, found).await;
  }
}

pub async fn run(shell: &Shell, report: &Report) {
  let loaded = crate::smoke::fresh_demo(shell, "sketch").await;
  if !loaded || !start(shell, report).await {
    report.borrow_mut().check("sketch: the sketch mode started", false);
    return;
  }
  draw(shell, report).await;
  check_marker(shell, report).await;
  finish_and_extrude(shell, report).await;
}
