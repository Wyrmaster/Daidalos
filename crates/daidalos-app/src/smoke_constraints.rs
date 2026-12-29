//! The constraint part of the smoke run (T-36): a rectangle drawn in sketch mode is constrained with the tools by pointer
//! and key events at projected pixels (fix, an expression dimension, a plain dimension), checked for "Fully constrained"
//! and green curves; a tangent circle, a parallel and an equal line add glyphs; a dimension that contradicts the sketch is
//! refused; dragging; a conflict made through the document turns the status line red and a click on it selects the
//! offenders; a parameter change moves the profile after the sketch is finished. Screenshots in light and dark.

use adw::prelude::*;
use daidalos_model::document::{Document, StepId};
use daidalos_model::expr::Unit;
use daidalos_model::parameters::Parameter;
use daidalos_sketch::{Constraint, Dimension, EntityKind, Sketch};

use crate::session::RowKey;
use crate::sketching::commit::{bindings_of, load, set_sketch_data};
use crate::sketching::tool::SketchTool;
use crate::smoke::{Report, screenshot_retry, sleep};
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, click, dismiss_toasts, pointer, wait_idle};
use crate::tools::event::{Modifiers, PointerPhase, ToolEvent, ToolKey};
use crate::tools::overlay::{GlyphKind, OverlayItem, Stroke};
use crate::tools::tool::{StatusTone, ToolState};
use crate::window::Shell;
use daidalos_model::document::{OriginPlane, PlaneRef};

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

/// A drag with the button down: press, moves that count as dragged, release.
fn drag(shell: &Shell, from: Uv, to: Uv) {
  pointer(shell, PointerPhase::Move, 0, from);
  pointer(shell, PointerPhase::Press, 1, from);
  let Some(frame) = shell.tools.sketch_frame() else {
    return;
  };
  for step in 1..=4 {
    let t = f64::from(step) / 4.0;
    let at = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
    let pixel = shell
      .viewport
      .project(frame.to_world(at.0, at.1).as_vec3())
      .unwrap_or_default();
    shell.tools.dispatch(&ToolEvent::Pointer {
      phase: PointerPhase::Move,
      button: 0,
      clicks: 1,
      at: pixel,
      sketch: Some(at),
      dragged: true,
      modifiers: Modifiers::default(),
    });
  }
  let pixel = shell
    .viewport
    .project(frame.to_world(to.0, to.1).as_vec3())
    .unwrap_or_default();
  shell.tools.dispatch(&ToolEvent::Pointer {
    phase: PointerPhase::Release,
    button: 1,
    clicks: 1,
    at: pixel,
    sketch: Some(to),
    dragged: true,
    modifiers: Modifiers::default(),
  });
}

fn set_plate(shell: &Shell, expression: &str) {
  let result = shell.session.edit("Parameter", |document: &mut Document| {
    document
      .set_parameter(Parameter {
        name: "plate".into(),
        expression: expression.into(),
        unit: Unit::Mm,
        comment: String::new(),
      })
      .map_err(Into::into)
  });
  if let Err(error) = result {
    eprintln!("warning: the parameter could not be set: {error:?}");
  }
}

fn stored(shell: &Shell, step: StepId) -> Option<Sketch> {
  load(&shell.session.document(), step).map(|(sketch, _)| sketch)
}

fn curve_strokes(shell: &Shell) -> Vec<Stroke> {
  shell
    .tools
    .overlay_items()
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Curve { stroke, .. } => Some(*stroke),
      _ => None,
    })
    .collect()
}

fn tags(shell: &Shell) -> Vec<String> {
  shell
    .tools
    .overlay_items()
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Tag { text, .. } => Some(text.clone()),
      _ => None,
    })
    .collect()
}

fn glyph_kinds(shell: &Shell) -> Vec<GlyphKind> {
  shell
    .tools
    .overlay_items()
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Glyph { glyph, .. } => Some(*glyph),
      _ => None,
    })
    .collect()
}

fn status_text(shell: &Shell) -> String {
  shell.tools.status().map(|status| status.text).unwrap_or_default()
}

async fn wait_status(shell: &Shell, wanted: &str) -> bool {
  wait_for(|| status_text(shell).starts_with(wanted)).await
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
    screenshot_retry(shell, report, &format!("constraints-{what}-{name}")).await;
  }
  adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

pub(crate) async fn start(shell: &Shell, report: &Report) -> Option<StepId> {
  if !crate::smoke::fresh_demo(shell, "sketch").await {
    report
      .borrow_mut()
      .check("constraints: the sketch demo is loaded", false);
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
  set_plate(shell, "20 mm");
  shell
    .tools
    .start_boxed(SketchTool::on_plane(PlaneRef::Origin { plane: OriginPlane::Xy }));
  let active = wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  shell.viewport.settle_camera();
  sleep(50).await;
  action(shell, "grid");
  let step = shell.session.document().timeline().last().map(|step| step.id);
  report.borrow_mut().check(
    "constraints: a new sketch is started for the constraint tools",
    active && step.is_some(),
  );
  step.filter(|_| active)
}

pub(crate) async fn draw_and_constrain(shell: &Shell, report: &Report, step: StepId) {
  action(shell, "rectangle");
  click(shell, (-10.0, -6.0));
  click(shell, (10.0, 6.0));
  key(shell, ToolKey::Escape);
  let free = wait_status(shell, "4 degrees of freedom").await;
  report
    .borrow_mut()
    .check("constraints: a new rectangle has 4 degrees of freedom", free);
  click(shell, (-10.0, -6.0));
  action(shell, "fix");
  report.borrow_mut().check(
    "constraints: Fix on the selected corner is one undo step 'Constrain: Fix'",
    shell.session.undo_label().as_deref() == Some("Constrain: Fix"),
  );
  action(shell, "dimension");
  click(shell, (0.0, -6.0));
  click(shell, (0.0, -10.0));
  click(shell, (0.0, -10.0));
  type_text(shell, "plate");
  key(shell, ToolKey::Enter);
  wait_idle(shell).await;
  let bound = bindings_of(&shell.session.document(), step);
  report.borrow_mut().check(
    "constraints: a dimension typed as the parameter 'plate' keeps its expression and shows 'fx 20 mm'",
    bound.values().map(String::as_str).eq(["plate"]) && tags(shell).contains(&"fx 20 mm".to_string()),
  );
  action(shell, "dimension");
  click(shell, (10.0, 0.0));
  click(shell, (14.0, 0.0));
  click(shell, (14.0, 0.0));
  type_text(shell, "12");
  key(shell, ToolKey::Enter);
  key(shell, ToolKey::Escape);
  wait_idle(shell).await;
  let fully = wait_status(shell, "Fully constrained").await;
  let strokes = curve_strokes(shell);
  report.borrow_mut().check(
    "constraints: Fix and two dimensions make the rectangle 'Fully constrained' (green), through scripted events",
    fully
      && shell
        .tools
        .status()
        .is_some_and(|status| status.tone == StatusTone::Good)
      && strokes.iter().filter(|stroke| **stroke == Stroke::Fixed).count() == 4,
  );
}

pub(crate) async fn more_constraints(shell: &Shell, report: &Report) {
  action(shell, "circle");
  click(shell, (-17.0, 0.0));
  type_text(shell, "3");
  key(shell, ToolKey::Enter);
  key(shell, ToolKey::Escape);
  key(shell, ToolKey::Escape);
  action(shell, "tangent");
  click(shell, (-14.0, 0.0));
  click(shell, (-10.0, 3.0));
  key(shell, ToolKey::Escape);
  action(shell, "line");
  click(shell, (-9.0, 10.0));
  click(shell, (6.0, 11.0));
  key(shell, ToolKey::Escape);
  key(shell, ToolKey::Escape);
  action(shell, "parallel");
  click(shell, (-1.5, 10.5));
  click(shell, (0.0, 6.0));
  key(shell, ToolKey::Escape);
  action(shell, "equal");
  click(shell, (-1.5, 10.5));
  click(shell, (0.0, 6.0));
  key(shell, ToolKey::Escape);
  sleep(300).await;
  let kinds = glyph_kinds(shell);
  report.borrow_mut().check(
    "constraints: tangent, parallel and equal glyphs are drawn next to the fixed rectangle's horizontal and vertical ones",
    [GlyphKind::Tangent, GlyphKind::Parallel, GlyphKind::Equal, GlyphKind::Horizontal, GlyphKind::Vertical]
      .iter()
      .all(|kind| kinds.contains(kind))
      && shell.session.undo_label().as_deref() == Some("Constrain: Equal"),
  );
}

/// The popovers of the palette open with their buttons (a popover is a surface of its own, so it is not in the window
/// pictures).
async fn popovers(shell: &Shell, report: &Report) {
  // A popover only maps in an active window, and a part that ran before this one may have left it without the focus.
  shell.window.present();
  if !wait_for(|| shell.window.is_active()).await {
    // A compositor may refuse the focus to a process that was started without a user action (the test harness).
    report
      .borrow_mut()
      .note("constraints: palette popovers SKIPPED (the window did not become active, so a popover cannot map)");
    return;
  }
  let mut shown = 0;
  for index in 0..2 {
    let Some(popover) = shell.tools.palette_popover(index) else {
      continue;
    };
    popover.popup();
    sleep(400).await;
    shown += usize::from(popover.is_mapped() && popover.child().is_some_and(|child| child.width() > 40));
    popover.popdown();
    sleep(200).await;
  }
  report.borrow_mut().check(
    "constraints: the palette has two popovers (constraints and dimensions) that open with their buttons",
    shown == 2,
  );
}

async fn refusal(shell: &Shell, report: &Report) {
  let before = shell.session.undo_label();
  action(shell, "dimension");
  click(shell, (0.0, -6.0));
  click(shell, (0.0, -13.0));
  click(shell, (0.0, -13.0));
  type_text(shell, "55");
  key(shell, ToolKey::Enter);
  // The refused dimension stays in the entry: Escape clears the text, goes back to the label, forgets the line, leaves.
  for _ in 0..4 {
    key(shell, ToolKey::Escape);
  }
  report.borrow_mut().check(
    "constraints: a second length that contradicts the fixed one is refused (the sketch and its undo step are unchanged)",
    shell.session.undo_label() == before && tags(shell).iter().all(|text| text != "55 mm"),
  );
}

/// The centre of the first circle of a sketch.
fn circle_centre(sketch: &Sketch) -> Option<(f64, f64)> {
  sketch.entities().find_map(|(_, entity)| match entity.kind {
    EntityKind::Circle { center, .. } => sketch.point(center).ok(),
    _ => None,
  })
}

async fn drag_circle(shell: &Shell, report: &Report, step: StepId) {
  drag(shell, (-16.0, 0.0), (-16.0, 5.0));
  sleep(200).await;
  let moved = stored(shell, step).and_then(|sketch| circle_centre(&sketch));
  report.borrow_mut().check(
    "constraints: dragging the tangent circle slides it along the line and is one undo step 'Sketch: Drag'",
    shell.session.undo_label().as_deref() == Some("Sketch: Drag")
      && moved.is_some_and(|(x, y)| (x + 13.0).abs() < 1e-4 && (y - 5.0).abs() < 0.2),
  );
}

async fn drag_pinned(shell: &Shell, report: &Report, step: StepId) {
  let steps_before = shell.session.undo_label();
  drag(shell, (10.0, 6.0), (14.0, 10.0));
  sleep(200).await;
  let corner_stays = stored(shell, step).is_some_and(|sketch| {
    sketch.entities().any(|(id, _)| {
      sketch
        .point(id)
        .is_ok_and(|p| (p.0 - 10.0).abs() < 1e-3 && (p.1 - 6.0).abs() < 1e-3)
    })
  });
  report.borrow_mut().check(
    "constraints: the fixed rectangle cannot be dragged and leaves no undo step",
    shell.session.undo_label() == steps_before && corner_stays,
  );
}

async fn refusal_and_drag(shell: &Shell, report: &Report, step: StepId) {
  refusal(shell, report).await;
  drag_circle(shell, report, step).await;
  drag_pinned(shell, report, step).await;
}

/// Adds a second, different length to the first dimensioned line through the document (the tools refuse that).
fn contradict(shell: &Shell, step: StepId) -> bool {
  let Some(mut sketch) = stored(shell, step) else {
    return false;
  };
  let line = sketch.constraints().find_map(|(_, constraint)| match constraint {
    Constraint::Dimension(Dimension::Length { line, .. }) => Some(*line),
    _ => None,
  });
  let Some(line) = line else {
    return false;
  };
  let _ = sketch.add_constraint(Dimension::Length { line, value: 21.0 });
  let data = sketch.to_data();
  shell
    .session
    .edit("Conflict", |document| set_sketch_data(document, step, data))
    .is_ok()
}

async fn conflict(shell: &Shell, report: &Report, step: StepId) {
  if !contradict(shell, step) {
    report
      .borrow_mut()
      .check("constraints: the sketch has a length to contradict", false);
    return;
  }
  let shown = wait_status(shell, "Conflict:").await;
  sleep(300).await;
  report.borrow_mut().check(
    "constraints: a conflict turns the status line red and its curves red, naming the lengths",
    shown
      && shell
        .tools
        .status()
        .is_some_and(|status| status.tone == StatusTone::Bad && status.clickable)
      && status_text(shell).contains("Length 20 mm")
      && curve_strokes(shell).contains(&Stroke::Conflict),
  );
  shots(shell, report, "conflict").await;
  shell.tools.dispatch(&ToolEvent::Action("status".into()));
  sleep(200).await;
  let selected = shell.tools.overlay_items().iter().any(|item| {
    matches!(
      item,
      OverlayItem::Polyline {
        stroke: Stroke::Selected,
        ..
      }
    )
  });
  report.borrow_mut().check(
    "constraints: a click on the conflict selects the offending constraints",
    selected,
  );
  shell.session.undo();
  sleep(300).await;
  let cleared = !status_text(shell).starts_with("Conflict");
  report.borrow_mut().check(
    "constraints: undoing the conflicting edit clears the status again",
    cleared,
  );
}

/// Finishes the sketch that is being edited (Escape leaves the tool, Finish commits it).
pub(crate) async fn leave(shell: &Shell) {
  key(shell, ToolKey::Escape);
  action(shell, "finish");
  wait_for(|| shell.tools.last_end() == Some(("sketch", ToolState::Committed))).await;
  wait_idle(shell).await;
}

async fn finish_and_follow(shell: &Shell, report: &Report, step: StepId) {
  key(shell, ToolKey::Escape);
  action(shell, "finish");
  let ended = wait_for(|| shell.tools.last_end() == Some(("sketch", ToolState::Committed))).await;
  wait_idle(shell).await;
  let area = |shell: &Shell| {
    shell.session.model().and_then(|model| {
      let output = model.sketch_output(step)?;
      output.profiles.iter().map(|profile| profile.area).reduce(f64::max)
    })
  };
  let first = area(shell);
  set_plate(shell, "16 mm");
  wait_idle(shell).await;
  let changed = area(shell);
  report.borrow_mut().check(
    "constraints: changing the parameter 'plate' re-solves the sketch and the profile area follows (20 x 12 -> 16 x 12)",
    ended
      && first.is_some_and(|area| (area - 240.0).abs() < 1e-3)
      && changed.is_some_and(|area| (area - 192.0).abs() < 1e-3),
  );
  set_plate(shell, "20 mm");
  wait_idle(shell).await;
}

pub async fn run(shell: &Shell, report: &Report) {
  let Some(step) = start(shell, report).await else {
    return;
  };
  draw_and_constrain(shell, report, step).await;
  more_constraints(shell, report).await;
  shots(shell, report, "state").await;
  popovers(shell, report).await;
  refusal_and_drag(shell, report, step).await;
  conflict(shell, report, step).await;
  finish_and_follow(shell, report, step).await;
}
