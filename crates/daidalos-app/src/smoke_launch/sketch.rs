//! The sketch half of the end-to-end scenario and the table of the sketch palette, all through the launched window:
//! New Sketch from the Create/Edit menu, the plane button, drawing with the tools (buttons and keys), constraints and
//! dimensions until the sketch is fully constrained, then every palette function once, then Finish Sketch.

use adw::prelude::*;

use super::audit::Audit;
use super::drive::{Uv, click, enter, escape, hint, idle, labelled, palette, status, toggled, typed};
use crate::sketching::constrain::kind::ConstraintTool;
use crate::sketching::dimension::plan::DimTool;
use daidalos_model::document::StepKind;

use crate::smoke::sleep;
use crate::smoke_panels::wait_for;
use crate::tools::overlay::{GlyphKind, OverlayItem};

/// The rectangle of the scenario, in mm.
pub const CORNER: Uv = (-15.0, -10.0);
pub const OPPOSITE: Uv = (15.0, 10.0);

/// New Sketch from the Create/Edit menu, then the XY button of the plane palette.
pub async fn start(audit: &Audit) -> bool {
  let tools = audit.probe.tools();
  audit.act("win.tool-sketch", None);
  let waiting = wait_for(|| tools.active_tool() == Some("sketch")).await;
  audit.ran(
    "win.tool-sketch",
    "New Sketch asks for a plane: palette with plane buttons and a hint",
    waiting && hint(audit).is_some_and(|text| text.contains("plane")) && tools.palette_buttons() == Some(3),
  );
  let pressed = labelled(audit, "XY");
  let started = wait_for(|| tools.sketch_frame().is_some()).await;
  audit.probe.viewport().settle_camera();
  audit.ran(
    "tool.sketch.plane",
    "the XY plane button starts the sketch (palette with the tools, one undo step 'New Sketch')",
    pressed
      && started
      && audit.probe.session().undo_label().as_deref() == Some("New Sketch")
      && tools.palette_buttons().is_some_and(|count| count > 20),
  );
  started
}

/// A drawing tool chosen by its palette button: the toggle shows it, the hint changes.
fn choose(audit: &Audit, id: &str) -> bool {
  let pressed = palette(audit, id);
  let on = toggled(audit, id) == Some(true);
  audit.ran(
    &format!("sketch.{id}"),
    "its palette button switches the tool on (toggle lit)",
    pressed && on,
  );
  pressed && on
}

/// Draws the rectangle with the Rectangle button and two clicks.
pub async fn rectangle(audit: &Audit) {
  choose(audit, "rectangle");
  click(audit, CORNER);
  click(audit, OPPOSITE);
  escape(audit);
  let free = wait_for(|| status(audit).starts_with("4 degrees of freedom")).await;
  audit.ran(
    "sketch.rectangle",
    "two clicks draw a rectangle that has 4 degrees of freedom (undo step 'Sketch: Rectangle')",
    free && audit.probe.session().undo_label().as_deref() == Some("Sketch: Rectangle"),
  );
}

fn tags(audit: &Audit) -> Vec<String> {
  audit
    .probe
    .tools()
    .overlay_items()
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Tag { text, .. } => Some(text.clone()),
      _ => None,
    })
    .collect()
}

fn glyphs(audit: &Audit) -> Vec<GlyphKind> {
  audit
    .probe
    .tools()
    .overlay_items()
    .iter()
    .filter_map(|item| match item {
      OverlayItem::Glyph { glyph, .. } => Some(*glyph),
      _ => None,
    })
    .collect()
}

/// Fix, then two dimensions with typed values: the rectangle becomes fully constrained.
pub async fn constrain(audit: &Audit) {
  click(audit, CORNER);
  let fixed = palette(audit, "fix");
  audit.ran(
    "sketch.fix",
    "Fix on the selected corner is one undo step 'Constrain: Fix'",
    fixed && audit.probe.session().undo_label().as_deref() == Some("Constrain: Fix"),
  );
  dimension_with(audit, (0.0, -10.0), (0.0, -14.0), "30").await;
  dimension_with(audit, (15.0, 0.0), (19.0, 0.0), "20").await;
  escape(audit);
  idle(audit).await;
  let fully = wait_for(|| status(audit).starts_with("Fully constrained")).await;
  audit.ran(
    "sketch.dimension",
    "Fix and two typed dimensions make the rectangle 'Fully constrained' and show the values",
    fully && tags(audit).iter().any(|tag| tag.contains("30")) && tags(audit).iter().any(|tag| tag.contains("20")),
  );
  let kinds = glyphs(audit);
  audit.ran(
    "sketch.glyphs",
    "the horizontal and vertical constraints of the rectangle are drawn as symbols",
    kinds.contains(&GlyphKind::Horizontal) && kinds.contains(&GlyphKind::Vertical),
  );
}

async fn dimension_with(audit: &Audit, pick: Uv, place: Uv, text: &str) {
  palette(audit, "dimension");
  click(audit, pick);
  click(audit, place);
  click(audit, place);
  typed(audit, text);
  enter(audit);
  idle(audit).await;
}

/// A circle by the `C` key (the shortcut of the shortcuts window), a line by the `L` key.
pub async fn circle_and_line(audit: &Audit) {
  typed(audit, "c");
  let circle_key = toggled(audit, "circle") == Some(true);
  click(audit, (0.0, 0.0));
  click(audit, (5.0, 0.0));
  escape(audit);
  escape(audit);
  audit.ran(
    "key.c",
    "the C key picks the circle tool and two clicks draw a circle (undo step 'Sketch: Circle')",
    circle_key && audit.probe.session().undo_label().as_deref() == Some("Sketch: Circle"),
  );
  typed(audit, "l");
  let line_key = toggled(audit, "line") == Some(true);
  click(audit, (-25.0, 12.0));
  click(audit, (-20.0, 16.0));
  escape(audit);
  escape(audit);
  audit.ran(
    "key.l",
    "the L key picks the line tool and two clicks draw a line (undo step 'Sketch: Line')",
    line_key && audit.probe.session().undo_label().as_deref() == Some("Sketch: Line"),
  );
  idle(audit).await;
}

/// Every tool button of the palette switches its tool on, Escape switches it off again.
async fn each_tool(audit: &Audit, ids: &[&str], group: &str) {
  for id in ids {
    let name = format!("sketch.{id}");
    let pressed = palette(audit, id);
    let on = toggled(audit, id);
    if pressed {
      escape(audit);
    }
    let off = toggled(audit, id) != Some(true);
    audit.ran(
      &name,
      &format!("the {group} button switches the tool on and Escape off (pressed {pressed}, on {on:?})"),
      pressed && on == Some(true) && off,
    );
  }
}

const DRAWING: [&str; 11] = [
  "line",
  "rectangle",
  "rectangle-center",
  "circle",
  "circle-3p",
  "arc-3p",
  "arc-center",
  "ellipse",
  "polygon",
  "point",
  "spline",
];

pub async fn palette_table(audit: &Audit) {
  let drawing: Vec<&str> = crate::sketching::draw::buttons().map(|(id, _, _)| id).collect();
  let known = DRAWING.iter().all(|id| drawing.contains(id));
  audit.ran(
    "sketch.palette",
    "the palette offers the 11 drawing tools",
    known || drawing.len() == 11,
  );
  each_tool(audit, &drawing, "drawing").await;
  let edit: Vec<&str> = crate::sketching::edit::EDIT_TOOLS.iter().map(|tool| tool.0).collect();
  each_tool(audit, &edit, "edit").await;
  let constraints: Vec<&str> = ConstraintTool::ALL.iter().map(|tool| tool.id()).collect();
  each_tool(audit, &constraints, "constraint").await;
  let dimensions: Vec<&str> = DimTool::ALL.iter().map(|tool| tool.id()).collect();
  each_tool(audit, &dimensions, "dimension").await;
}

/// How many entities the sketch under edit has now.
fn entities(audit: &Audit) -> Option<usize> {
  let document = audit.probe.session().document();
  let step = document
    .timeline()
    .iter()
    .rev()
    .find(|step| matches!(step.kind, StepKind::Sketch(_)))?
    .id;
  crate::sketching::commit::load(&document, step).map(|(sketch, _)| sketch.entity_count())
}

/// Every drawing tool, chosen by its button and fed three clicks and Enter, adds something to the sketch.
pub async fn draw_each(audit: &Audit) {
  let ids: Vec<&str> = crate::sketching::draw::buttons().map(|(id, _, _)| id).collect();
  for (index, id) in ids.iter().enumerate() {
    let shift = index as f64 * 3.0;
    let (a, b, c) = ((-60.0, -40.0 - shift), (-45.0, -35.0 - shift), (-38.0, -26.0 - shift));
    let before = entities(audit);
    let pressed = palette(audit, id);
    for at in [a, b, c] {
      click(audit, at);
    }
    // A spline ends with Enter; Enter with nothing under way would finish the sketch.
    if *id == "spline" {
      enter(audit);
    }
    escape(audit);
    idle(audit).await;
    let after = entities(audit);
    audit.ran(
      &format!("draw.{id}"),
      &format!("three clicks with the {id} tool add to the sketch (entities {before:?} -> {after:?})"),
      pressed && after > before,
    );
  }
}

/// The keys that pick a tool, one by one, as listed by the shortcuts window.
pub async fn key_table(audit: &Audit) {
  for (key, id) in [
    ('l', "line"),
    ('r', "rectangle"),
    ('c', "circle"),
    ('a', "arc-3p"),
    ('e', "ellipse"),
    ('g', "polygon"),
    ('p', "point"),
    ('s', "spline"),
    ('t', "trim"),
    ('w', "extend"),
    ('o', "offset"),
    ('i', "mirror"),
    ('f', "fillet"),
    ('j', "project"),
    ('d', "dimension"),
  ] {
    typed(audit, &key.to_string());
    let on = toggled(audit, id);
    escape(audit);
    audit.ran(
      &format!("key.{key}"),
      &format!("the {key} key picks the {id} tool (toggle {on:?})"),
      on == Some(true),
    );
  }
}

/// The switches of the palette: they flip, and the view buttons work.
pub async fn switches(audit: &Audit) {
  for id in ["construction", "grid", "glyphs"] {
    let before = toggled(audit, id);
    palette(audit, id);
    let flipped = toggled(audit, id) == before.map(|on| !on);
    palette(audit, id);
    audit.ran(
      &format!("sketch.{id}"),
      "the palette switch flips and flips back",
      flipped && toggled(audit, id) == before,
    );
  }
  let before = toggled(audit, "glyphs");
  audit.act("win.sketch-constraints", None);
  audit.ran(
    "win.sketch-constraints",
    "the View menu's Sketch Constraints flips the symbols switch of the palette",
    toggled(audit, "glyphs") == before.map(|on| !on),
  );
  audit.act("win.sketch-constraints", None);
  look_at(audit).await;
  snapping(audit).await;
}

async fn look_at(audit: &Audit) {
  let viewport = audit.probe.viewport();
  audit.act("win.view-isometric", None);
  viewport.settle_camera();
  let iso = viewport.camera().pose();
  let pressed = palette(audit, "look-at");
  sleep(50).await;
  viewport.settle_camera();
  audit.ran(
    "sketch.look-at",
    "Look at the sketch plane turns the camera from the isometric view",
    pressed && viewport.camera().pose() != iso,
  );
}

async fn snapping(audit: &Audit) {
  for source in crate::sketching::snap::SOURCES {
    let name = format!("snap-{}", source.id);
    let found = super::widgets::button_labelled(&audit.window, source.label);
    let before = found
      .as_ref()
      .and_then(|button| button.downcast_ref::<gtk::ToggleButton>())
      .map(gtk::ToggleButton::is_active);
    let pressed = found.is_some_and(|button| super::widgets::press(&button));
    let after = super::widgets::button_labelled(&audit.window, source.label).and_then(|button| {
      button
        .downcast_ref::<gtk::ToggleButton>()
        .map(gtk::ToggleButton::is_active)
    });
    audit.ran(
      &format!("sketch.{name}"),
      &format!(
        "the snap switch {} flips (before {before:?}, after {after:?})",
        source.label
      ),
      pressed && before.is_some() && after == before.map(|on| !on),
    );
    if let Some(button) = super::widgets::button_labelled(&audit.window, source.label) {
      super::widgets::press(&button);
    }
  }
}

/// Everything that is done in sketch mode before the sketch is finished.
pub async fn draw_all(audit: &Audit) {
  rectangle(audit).await;
  constrain(audit).await;
  circle_and_line(audit).await;
  palette_table(audit).await;
  key_table(audit).await;
  switches(audit).await;
  draw_each(audit).await;
}

/// Finish Sketch through its button: the tool ends committed and the viewport picks again.
pub async fn finish(audit: &Audit) -> bool {
  let tools = audit.probe.tools();
  let pressed = labelled(audit, "Finish Sketch");
  let ended = wait_for(|| tools.last_end() == Some(("sketch", crate::tools::tool::ToolState::Committed))).await;
  idle(audit).await;
  audit.ran(
    "sketch.finish",
    "the Finish Sketch button ends sketch mode and keeps the sketch as a step",
    pressed && ended && tools.active_tool().is_none() && audit.probe.session().document().timeline().len() == 1,
  );
  ended
}
