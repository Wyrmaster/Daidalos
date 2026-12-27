//! The sketch operation part of the smoke run (T-37): a rectangle, a line across it and a circle are trimmed, offset,
//! mirrored, patterned (through the form in the properties panel), filleted and extended with pointer events at projected
//! pixels; the sketch is finished, two of its profiles are picked in the viewport with the `Profiles` filter and the
//! Extrude dialog takes them (analytic volume); a sketch on the top face of the new body projects its edges. Screenshots
//! `edit-{trim,offset,pattern,profiles,project}-{dark,light}.png`.

use daidalos_kernel::Kernel;
use daidalos_model::document::{OriginPlane, PlaneRef, StepKind};
use daidalos_sketch::{EntityId, EntityKind, Sketch};
use glam::Vec2;
use gtk::gio::prelude::ActionGroupExt;

use crate::forms::extrude::{DISTANCE, PROFILE};
use crate::forms::preview::PreviewStatus;
use crate::session::RowKey;
use crate::sketching::commit::load;
use crate::sketching::tool::SketchTool;
use crate::smoke::{Report, screenshot_retry, sleep};
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, click, dismiss_toasts, pointer, wait_idle};
use crate::tools::event::{Modifiers, PointerPhase, ToolEvent, ToolKey};
use crate::tools::overlay::{OverlayItem, Stroke};
use crate::tools::tool::ToolState;
use crate::viewport::selection::{ClickMode, PickFilter, SelectionItem};
use crate::window::Shell;
use daidalos_model::document::StepId;

type Uv = (f64, f64);

fn key(shell: &Shell, key: ToolKey) {
  shell.tools.dispatch(&ToolEvent::Key {
    key,
    modifiers: Modifiers::default(),
  });
}

fn type_text(shell: &Shell, text: &str) {
  text.chars().for_each(|c| key(shell, ToolKey::Char(c)));
}

fn stored(shell: &Shell, step: StepId) -> Option<Sketch> {
  load(&shell.session.document(), step).map(|(sketch, _)| sketch)
}

fn near(a: f64, b: f64) -> bool {
  (a - b).abs() < 1e-3
}

fn lines(sketch: &Sketch) -> Vec<(Uv, Uv)> {
  sketch
    .entities()
    .filter_map(|(_, entity)| match entity.kind {
      EntityKind::Line { a, b } => Some((sketch.point(a).ok()?, sketch.point(b).ok()?)),
      _ => None,
    })
    .collect()
}

fn circles(sketch: &Sketch) -> Vec<(Uv, f64)> {
  sketch
    .entities()
    .filter_map(|(id, entity)| match entity.kind {
      EntityKind::Circle { center, .. } => Some((sketch.point(center).ok()?, sketch.radius(id).ok()?)),
      _ => None,
    })
    .collect()
}

fn has_line(sketch: &Sketch, from: Uv, to: Uv) -> bool {
  let same = |p: Uv, q: Uv| near(p.0, q.0) && near(p.1, q.1);
  lines(sketch)
    .iter()
    .any(|(a, b)| same(*a, from) && same(*b, to) || same(*a, to) && same(*b, from))
}

fn arcs(sketch: &Sketch) -> Vec<EntityId> {
  sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Arc { .. }))
    .map(|(id, _)| id)
    .collect()
}

async fn shots(shell: &Shell, report: &Report, what: &str) {
  dismiss_toasts();
  for (scheme, name) in [
    (adw::ColorScheme::ForceDark, "dark"),
    (adw::ColorScheme::ForceLight, "light"),
  ] {
    adw::StyleManager::default().set_color_scheme(scheme);
    sleep(900).await;
    shell.viewport.queue_render();
    sleep(300).await;
    screenshot_retry(shell, report, &format!("edit-{what}-{name}")).await;
  }
  adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

/// Zooms to a fixed scale (0.08 mm per pixel), so that the pick radius is the same whatever the camera was before.
fn frame_sketch(shell: &Shell) {
  let scale = shell.viewport.camera().pixel_size();
  if scale > 0.0 {
    shell.viewport.zoom_by(0.08 / scale);
    shell.viewport.settle_camera();
  }
}

async fn start(shell: &Shell, report: &Report) -> Option<StepId> {
  if !crate::smoke::fresh_demo(shell, "sketch").await {
    report.borrow_mut().check("edit: the sketch demo is loaded", false);
    return None;
  }
  if let Some(model) = shell.session.model() {
    for id in model.bodies().keys() {
      shell.session.set_visible(&RowKey::Body(*id), false);
    }
  }
  for earlier in shell.session.document().timeline() {
    shell.session.set_visible(&RowKey::Step(earlier.id), false);
  }
  shell
    .tools
    .start_boxed(SketchTool::on_plane(PlaneRef::Origin { plane: OriginPlane::Xy }));
  let active = wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  shell.viewport.settle_camera();
  frame_sketch(shell);
  sleep(50).await;
  action(shell, "grid");
  let step = shell.session.document().timeline().last().map(|step| step.id);
  report.borrow_mut().check(
    "edit: a new sketch is started for the edit tools",
    active && step.is_some(),
  );
  step.filter(|_| active)
}

fn leave_tool(shell: &Shell) {
  key(shell, ToolKey::Escape);
  key(shell, ToolKey::Escape);
}

async fn draw_base(shell: &Shell) {
  action(shell, "rectangle");
  click(shell, (-12.0, -7.0));
  click(shell, (12.0, 7.0));
  leave_tool(shell);
  action(shell, "line");
  click(shell, (0.0, -10.0));
  click(shell, (0.0, 10.0));
  leave_tool(shell);
  action(shell, "circle");
  click(shell, (-6.0, 0.0));
  click(shell, (-4.0, 0.0));
  leave_tool(shell);
  wait_idle(shell).await;
}

fn removal_shown(shell: &Shell) -> bool {
  shell.tools.overlay_items().iter().any(|item| {
    matches!(
      item,
      OverlayItem::Curve {
        stroke: Stroke::Removal,
        ..
      }
    )
  })
}

async fn trim(shell: &Shell, report: &Report, step: StepId) {
  action(shell, "trim");
  pointer(shell, PointerPhase::Move, 0, (6.0, 7.0));
  sleep(300).await;
  let shown = removal_shown(shell);
  shots(shell, report, "trim").await;
  click(shell, (6.0, 7.0));
  leave_tool(shell);
  let sketch = stored(shell, step);
  report.borrow_mut().check(
    "edit: Trim shows the part that would go in red, removes the top edge right of the line, one undo step 'Sketch: Trim'",
    shown
      && shell.session.undo_label().as_deref() == Some("Sketch: Trim")
      && sketch
        .as_ref()
        .is_some_and(|sketch| has_line(sketch, (-12.0, 7.0), (0.0, 7.0)) && !has_line(sketch, (-12.0, 7.0), (12.0, 7.0))),
  );
}

async fn offset(shell: &Shell, report: &Report, step: StepId) {
  action(shell, "offset");
  click(shell, (-12.0, 0.0));
  pointer(shell, PointerPhase::Move, 0, (-15.5, 0.0));
  sleep(300).await;
  let both = {
    let items = shell.tools.overlay_items();
    let strokes: Vec<Stroke> = items
      .iter()
      .filter_map(|item| match item {
        OverlayItem::Curve { stroke, .. } => Some(*stroke),
        _ => None,
      })
      .collect();
    strokes.contains(&Stroke::Preview) && strokes.contains(&Stroke::Guide)
  };
  shots(shell, report, "offset").await;
  click(shell, (-15.5, 0.0));
  leave_tool(shell);
  wait_idle(shell).await;
  let sketch = stored(shell, step);
  report.borrow_mut().check(
    "edit: Offset previews both sides, places the chain 3.5 mm to the left (constrained) as one undo step 'Sketch: Offset'",
    both
      && shell.session.undo_label().as_deref() == Some("Sketch: Offset")
      && sketch
        .as_ref()
        .is_some_and(|sketch| lines(sketch).iter().any(|(a, b)| near(a.0, -15.5) && near(b.0, -15.5))),
  );
}

async fn mirror(shell: &Shell, report: &Report, step: StepId) {
  action(shell, "mirror");
  click(shell, (-4.0, 0.0));
  key(shell, ToolKey::Enter);
  click(shell, (0.0, 9.0));
  leave_tool(shell);
  wait_idle(shell).await;
  let sketch = stored(shell, step);
  report.borrow_mut().check(
    "edit: Mirror copies the circle about the vertical line (one undo step 'Sketch: Mirror')",
    shell.session.undo_label().as_deref() == Some("Sketch: Mirror")
      && sketch.as_ref().is_some_and(|sketch| {
        circles(sketch)
          .iter()
          .any(|(c, r)| near(c.0, 6.0) && near(c.1, 0.0) && near(*r, 2.0))
      }),
  );
}

/// Whether the sketch tool draws a preview curve.
fn preview_shown(shell: &Shell) -> bool {
  shell.tools.overlay_items().iter().any(|item| {
    matches!(
      item,
      OverlayItem::Curve {
        stroke: Stroke::Preview,
        ..
      }
    )
  })
}

/// Opens the pattern panel on the circle, sets two rows 4.5 mm apart and says whether the preview curve shows.
async fn pattern_preview(shell: &Shell, report: &Report) -> Option<bool> {
  action(shell, "pattern-rect");
  // The top of the circle (the zoom of `start` keeps the pick radius under the circle's radius).
  click(shell, (-6.0, 2.0));
  key(shell, ToolKey::Enter);
  let opened = wait_for(|| shell.tools.form().is_some()).await;
  let Some(form) = shell.tools.form().filter(|_| opened) else {
    report.borrow_mut().check("edit: the pattern panel opens", false);
    return None;
  };
  form.set_text("count-x", "1");
  form.set_text("count-y", "2");
  form.set_text("spacing-y", "4.5 mm");
  sleep(400).await;
  let shown = preview_shown(shell);
  shots(shell, report, "pattern").await;
  Some(shown)
}

async fn press_ok(shell: &Shell) {
  if let Some(panel) = shell.tools.form_panel() {
    wait_for(|| panel.ok_enabled()).await;
    panel.press_ok();
  }
  wait_for(|| shell.tools.form().is_none()).await;
  wait_idle(shell).await;
}

async fn pattern(shell: &Shell, report: &Report, step: StepId) {
  let Some(preview) = pattern_preview(shell, report).await else {
    return;
  };
  press_ok(shell).await;
  let sketch = stored(shell, step);
  report.borrow_mut().check(
    "edit: the rectangular pattern panel previews the copy and OK stores one undo step 'Sketch: Rectangular Pattern'",
    preview
      && shell.session.undo_label().as_deref() == Some("Sketch: Rectangular Pattern")
      && sketch
        .as_ref()
        .is_some_and(|sketch| circles(sketch).iter().any(|(c, _)| near(c.0, -6.0) && near(c.1, 4.5))),
  );
}

async fn fillet_and_extend(shell: &Shell, report: &Report, step: StepId) {
  action(shell, "fillet");
  click(shell, (12.0, -7.0));
  pointer(shell, PointerPhase::Move, 0, (10.0, -5.0));
  type_text(shell, "3");
  key(shell, ToolKey::Enter);
  leave_tool(shell);
  wait_idle(shell).await;
  let rounded = stored(shell, step).is_some_and(|sketch| {
    let arcs = arcs(&sketch);
    arcs.len() == 1 && sketch.radius(arcs[0]).is_ok_and(|radius| near(radius, 3.0))
  });
  report.borrow_mut().check(
    "edit: Fillet rounds the corner with the typed radius 3 mm (one undo step 'Sketch: Fillet')",
    rounded && shell.session.undo_label().as_deref() == Some("Sketch: Fillet"),
  );
  action(shell, "extend");
  click(shell, (-1.0, 7.0));
  leave_tool(shell);
  wait_idle(shell).await;
  let extended = stored(shell, step).is_some_and(|sketch| has_line(&sketch, (-12.0, 7.0), (12.0, 7.0)));
  report.borrow_mut().check(
    "edit: Extend runs the trimmed top edge on to the next curve it meets (one undo step 'Sketch: Extend')",
    extended && shell.session.undo_label().as_deref() == Some("Sketch: Extend"),
  );
}

/// The pixel of a point of the sketch plane.
fn pixel(shell: &Shell, uv: Uv) -> Vec2 {
  let Some(frame) = shell.tools.sketch_frame().or_else(|| frame_of_step(shell)) else {
    return Vec2::ZERO;
  };
  shell
    .viewport
    .project(frame.to_world(uv.0, uv.1).as_vec3())
    .unwrap_or_default()
}

/// The frame of the newest sketch of the model (after the tool ended).
fn frame_of_step(shell: &Shell) -> Option<crate::tools::overlay::SketchFrame> {
  let step = shell
    .session
    .document()
    .timeline()
    .iter()
    .rev()
    .find(|step| matches!(step.kind, StepKind::Sketch(_)))?
    .id;
  let model = shell.session.model()?;
  Some(crate::tools::overlay::SketchFrame::from_plane(
    &model.sketch_output(step)?.plane,
  ))
}

fn picked_profiles(shell: &Shell) -> Vec<(u64, u64)> {
  shell
    .viewport
    .selection()
    .items()
    .iter()
    .filter_map(|item| match item {
      SelectionItem::Profile { sketch, profile } => Some((*sketch, *profile)),
      _ => None,
    })
    .collect()
}

/// Finishes the sketch and picks two profiles with the `Profiles` filter (the second with Ctrl).
async fn pick_profiles(shell: &Shell, report: &Report, step: StepId) -> Vec<(u64, u64)> {
  action(shell, "finish");
  wait_for(|| shell.tools.last_end() == Some(("sketch", ToolState::Committed))).await;
  wait_idle(shell).await;
  shell.viewport.set_pick_filter(PickFilter::Profiles);
  let (right, left) = (pixel(shell, (6.0, 3.0)), pixel(shell, (-10.0, -5.0)));
  shell.viewport.hover_at(Some(right));
  sleep(300).await;
  let first = shell.viewport.click_at(right, ClickMode::Replace, false);
  let second = shell.viewport.click_at(left, ClickMode::Toggle, false);
  sleep(300).await;
  let picked = picked_profiles(shell);
  report.borrow_mut().check(
    "edit: with the Profiles filter a click in a finished sketch selects the profile under it, Ctrl adds another",
    first && second && picked.len() == 2 && picked.iter().all(|(sketch, _)| *sketch == step.0),
  );
  shots(shell, report, "profiles").await;
  shell.viewport.set_pick_filter(PickFilter::Smart);
  picked
}

/// The area of the picked profiles of a sketch.
fn area_of(shell: &Shell, step: StepId, picked: &[(u64, u64)]) -> Option<f64> {
  let model = shell.session.model()?;
  let output = model.sketch_output(step)?;
  picked
    .iter()
    .map(|(_, id)| output.profiles.iter().find(|p| p.id.value() == *id).map(|p| p.area))
    .sum()
}

async fn pick_and_extrude(shell: &Shell, report: &Report, step: StepId) {
  let picked = pick_profiles(shell, report, step).await;
  let area = area_of(shell, step, &picked);
  ActionGroupExt::activate_action(&shell.window, "tool-extrude", None);
  wait_for(|| shell.tools.form().is_some()).await;
  let Some(form) = shell.tools.form() else {
    return;
  };
  let taken = form.values().refs(PROFILE).len();
  form.set_text(DISTANCE, "5 mm");
  if let Some(panel) = shell.tools.form_panel() {
    sleep(200).await;
    wait_for(|| matches!(form.preview_status(), PreviewStatus::Ready) && panel.ok_enabled()).await;
    panel.press_ok();
  }
  wait_for(|| shell.tools.last_end() == Some(("extrude", ToolState::Committed))).await;
  wait_idle(shell).await;
  let volume = shell.session.model().and_then(|model| {
    let id = *model.bodies().keys().last()?;
    model.measure(&Kernel::lock(), id).ok()?.volume
  });
  report.borrow_mut().check(
    "edit: the Extrude dialog opens with both picked profiles and extrudes them to the analytic volume",
    taken == 2
      && area
        .zip(volume)
        .is_some_and(|(area, volume)| (volume - area * 5.0).abs() < 1e-3),
  );
}

/// A click at the pixel of a point in space, with the sketch point the camera ray gives (the way the application does it).
fn click_at_world(shell: &Shell, world: glam::Vec3) {
  let Some(frame) = shell.tools.sketch_frame() else {
    return;
  };
  let at = shell.viewport.project(world).unwrap_or_default();
  let ray = shell.viewport.camera().ray(at);
  let sketch = frame.intersect(ray.origin, ray.direction);
  for (phase, button) in [
    (PointerPhase::Move, 0),
    (PointerPhase::Press, 1),
    (PointerPhase::Release, 1),
  ] {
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
}

/// The face of the newest body at the point (6, 3, 5): the top of the extrusion (both halves are one solid).
fn face_at_top(shell: &Shell) -> Option<SelectionItem> {
  let at = shell.viewport.project(glam::Vec3::new(6.0, 3.0, 5.0))?;
  shell.viewport.item_with_filter(at, PickFilter::Faces)
}

/// Shows only the newest body and starts a sketch on its top face; returns the step of the sketch.
async fn sketch_on_top(shell: &Shell, report: &Report) -> Option<StepId> {
  if let Some(model) = shell.session.model() {
    let newest = model.bodies().keys().last().copied();
    for id in model.bodies().keys() {
      shell.session.set_visible(&RowKey::Body(*id), Some(*id) == newest);
    }
  }
  wait_idle(shell).await;
  shell.viewport.settle_camera();
  sleep(300).await;
  let Some(face) = face_at_top(shell) else {
    report
      .borrow_mut()
      .check("edit: the extruded body has a top face under the pointer", false);
    return None;
  };
  shell.viewport.selection().set([face]);
  shell.tools.start_boxed(SketchTool::create());
  wait_for(|| shell.tools.active_tool() == Some("sketch") && shell.tools.sketch_frame().is_some()).await;
  shell.viewport.settle_camera();
  sleep(200).await;
  shell.session.document().timeline().last().map(|step| step.id)
}

fn projected_count(shell: &Shell, step: StepId) -> usize {
  match shell.session.document().step(step).map(|found| found.kind.clone()) {
    Some(StepKind::Sketch(sketch)) => sketch.projected_edges.len(),
    _ => 0,
  }
}

fn projected_curves(shell: &Shell) -> usize {
  let projected = |item: &&OverlayItem| {
    matches!(
      item,
      OverlayItem::Curve {
        stroke: Stroke::Projected,
        ..
      }
    )
  };
  shell.tools.overlay_items().iter().filter(projected).count()
}

async fn project(shell: &Shell, report: &Report) {
  let Some(step) = sketch_on_top(shell, report).await else {
    return;
  };
  action(shell, "project");
  click_at_world(shell, glam::Vec3::new(6.0, 3.0, 5.0));
  wait_idle(shell).await;
  sleep(300).await;
  report.borrow_mut().check(
    "edit: the Project tool takes the edges of a face of the body into the sketch (one undo step 'Sketch: Project') and draws them violet",
    shell.session.undo_label().as_deref() == Some("Sketch: Project")
      && projected_count(shell, step) == 8
      && projected_curves(shell) >= 8,
  );
  // The pointer moves off the face so that the screenshot shows the projected curves and not the highlight.
  pointer(shell, PointerPhase::Move, 0, (40.0, 40.0));
  sleep(300).await;
  shots(shell, report, "project").await;
  key(shell, ToolKey::Escape);
  action(shell, "finish");
  wait_for(|| shell.tools.last_end() == Some(("sketch", ToolState::Committed))).await;
  wait_idle(shell).await;
  let profiles = shell
    .session
    .model()
    .and_then(|model| model.sketch_output(step).map(|output| output.profiles.len()))
    .unwrap_or(0);
  report.borrow_mut().check(
    "edit: the rebuilt sketch has the profiles of the projected edges (the face with its three holes and the three disks in them)",
    profiles == 4,
  );
}

pub async fn run(shell: &Shell, report: &Report) {
  let Some(step) = start(shell, report).await else {
    return;
  };
  draw_base(shell).await;
  trim(shell, report, step).await;
  offset(shell, report, step).await;
  mirror(shell, report, step).await;
  pattern(shell, report, step).await;
  fillet_and_extend(shell, report, step).await;
  pick_and_extrude(shell, report, step).await;
  project(shell, report).await;
}
