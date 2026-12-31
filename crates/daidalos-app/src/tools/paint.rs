//! Paints the overlay items of the active tool with cairo on the drawing area over the viewport.

use glam::Vec2;

use super::overlay::{Anchor, FieldBox, FieldState, OverlayItem, SketchFrame, Stroke, screen_position};
use crate::viewport::colors::ViewportColors;
use crate::viewport::widget::Viewport;

/// Colour, line width and dashes of a stroke.
struct Style {
  colour: [f64; 4],
  width: f64,
  dash: &'static [f64],
}

fn rgba(colour: [f32; 4], alpha: f32) -> [f64; 4] {
  [colour[0], colour[1], colour[2], alpha].map(f64::from)
}

/// The sketch colours: a blue that reads on the light and on the dark background.
fn sketch_blue(colors: &ViewportColors) -> [f32; 4] {
  if colors.dark {
    [0.48, 0.78, 1.0, 1.0]
  } else {
    [0.02, 0.30, 0.78, 1.0]
  }
}

/// The colours of the constraint states: green, red and orange, light enough on the dark background and dark enough on the
/// light one.
fn state_colour(colors: &ViewportColors, stroke: Stroke) -> [f64; 4] {
  let (light, dark) = match stroke {
    Stroke::Fixed => ([0.08, 0.52, 0.22], [0.42, 0.88, 0.52]),
    Stroke::Conflict | Stroke::Removal => ([0.86, 0.14, 0.14], [1.0, 0.40, 0.38]),
    Stroke::Projected => ([0.58, 0.16, 0.70], [0.82, 0.56, 0.96]),
    _ => ([0.88, 0.50, 0.02], [1.0, 0.70, 0.28]),
  };
  let [r, g, b] = if colors.dark { dark } else { light };
  [r, g, b, 1.0]
}

type Look = ([f64; 4], f64, &'static [f64]);

/// The strokes of tools and of the curves of a sketch.
fn curve_look(colors: &ViewportColors, stroke: Stroke) -> Option<Look> {
  Some(match stroke {
    Stroke::Normal => (colors.selection.map(f64::from), 2.0, &[]),
    Stroke::Error => ([0.88, 0.25, 0.22, 1.0], 2.0, &[]),
    Stroke::Sketch => (rgba(sketch_blue(colors), 0.65), 1.2, &[]),
    Stroke::Active => (sketch_blue(colors).map(f64::from), 2.2, &[]),
    Stroke::Construction => (rgba(sketch_blue(colors), 0.85), 1.5, &[7.0, 4.0]),
    Stroke::Hover => (colors.hover.map(f64::from), 3.2, &[]),
    Stroke::Selected => (colors.selection.map(f64::from), 3.2, &[]),
    _ => return state_look(colors, stroke),
  })
}

/// The strokes of constraint states and of dimensions.
fn state_look(colors: &ViewportColors, stroke: Stroke) -> Option<Look> {
  Some(match stroke {
    Stroke::Fixed => (state_colour(colors, Stroke::Fixed), 2.2, &[]),
    Stroke::Conflict => (state_colour(colors, Stroke::Conflict), 2.6, &[]),
    Stroke::Redundant => (state_colour(colors, Stroke::Redundant), 2.4, &[]),
    Stroke::Dimension => (rgba(colors.cube_text, 0.85), 1.1, &[]),
    Stroke::Projected => (state_colour(colors, Stroke::Projected), 1.9, &[9.0, 3.0, 2.0, 3.0]),
    Stroke::Removal => (state_colour(colors, Stroke::Removal), 3.6, &[6.0, 4.0]),
    _ => return None,
  })
}

/// The helper strokes: rubber band, guides, grid and axes.
fn helper_look(colors: &ViewportColors, stroke: Stroke) -> Look {
  match stroke {
    Stroke::Guide => (rgba(colors.selection, 0.75), 1.0, &[3.0, 3.0]),
    Stroke::Grid => (rgba(colors.grid, 0.35), 1.0, &[]),
    Stroke::GridMajor => (rgba(colors.grid, 0.7), 1.0, &[]),
    Stroke::AxisX => (rgba(colors.axes[0], 0.9), 1.4, &[]),
    Stroke::AxisY => (rgba(colors.axes[1], 0.9), 1.4, &[]),
    _ => (rgba(colors.selection, 0.9), 1.8, &[]),
  }
}

fn style(colors: &ViewportColors, stroke: Stroke) -> Style {
  let (colour, width, dash) = curve_look(colors, stroke).unwrap_or_else(|| helper_look(colors, stroke));
  Style { colour, width, dash }
}

fn apply(cr: &gtk::cairo::Context, colors: &ViewportColors, stroke: Stroke) {
  let style = style(colors, stroke);
  let [r, g, b, a] = style.colour;
  cr.set_source_rgba(r, g, b, a);
  cr.set_line_width(style.width);
  cr.set_dash(style.dash, 0.0);
}

/// Draws the points as lines; a point that is behind the camera (`None`) breaks the line there, the rest is still drawn.
fn path(cr: &gtk::cairo::Context, points: &[Option<Vec2>], closed: bool) {
  let mut pen_down = false;
  for point in points {
    match point {
      Some(point) if pen_down => cr.line_to(f64::from(point.x), f64::from(point.y)),
      Some(point) => {
        cr.move_to(f64::from(point.x), f64::from(point.y));
        pen_down = true;
      }
      None => pen_down = false,
    }
  }
  if closed && points.iter().all(Option::is_some) {
    cr.close_path();
  }
}

fn polyline(cr: &gtk::cairo::Context, points: &[Option<Vec2>], closed: bool) {
  path(cr, points, closed);
  let _ = cr.stroke();
}

/// Draws `text` in a box whose top left corner is at (`x`, `y` - height), with the colours of the stroke.
fn boxed(cr: &gtk::cairo::Context, colors: &ViewportColors, (x, y): (f64, f64), text: &str, stroke: Stroke) {
  let Ok(extents) = cr.text_extents(text) else {
    return;
  };
  let pad = 5.0;
  cr.rectangle(
    x,
    y - extents.height() - pad,
    extents.width() + 2.0 * pad,
    extents.height() + 2.0 * pad,
  );
  let [r, g, b, _] = colors.background.map(f64::from);
  cr.set_source_rgba(r, g, b, 0.88);
  let _ = cr.fill_preserve();
  apply(cr, colors, stroke);
  cr.set_line_width(1.0);
  cr.set_dash(&[], 0.0);
  let _ = cr.stroke();
  let [tr, tg, tb, _] = colors.cube_text.map(f64::from);
  cr.set_source_rgba(tr, tg, tb, 1.0);
  cr.move_to(
    x + pad - extents.x_bearing(),
    y - extents.height() - extents.y_bearing(),
  );
  let _ = cr.show_text(text);
}

fn label(cr: &gtk::cairo::Context, colors: &ViewportColors, at: Vec2, text: &str, stroke: Stroke) {
  cr.set_font_size(13.0);
  let Ok(extents) = cr.text_extents(text) else {
    return;
  };
  let pad = 5.0;
  let right = cr.clip_extents().map_or(f64::INFINITY, |(_, _, right, _)| right);
  let x = (f64::from(at.x) + 10.0).min(right - extents.width() - 2.0 * pad - 4.0);
  boxed(cr, colors, (x, f64::from(at.y) - 10.0), text, stroke);
}

/// Text centred on a point.
fn tag(cr: &gtk::cairo::Context, colors: &ViewportColors, at: Vec2, text: &str, stroke: Stroke) {
  cr.set_font_size(13.0);
  let Ok(extents) = cr.text_extents(text) else {
    return;
  };
  let x = f64::from(at.x) - extents.width() / 2.0 - 5.0;
  boxed(cr, colors, (x, f64::from(at.y) + extents.height() / 2.0), text, stroke);
}

/// The smallest width of a text box in pixels, so an empty or short one still reads as a box to type into.
const FIELD_MIN_WIDTH: f64 = 58.0;
/// The widest a box gets; a longer text shows its end (where the typing is) and loses its start.
const FIELD_MAX_WIDTH: f64 = 150.0;
const FIELD_HEIGHT: f64 = 24.0;
const FIELD_PAD: f64 = 6.0;
const FIELD_GAP: f64 = 10.0;

/// The widths of the label and of the box of one field.
fn field_widths(cr: &gtk::cairo::Context, field: &FieldBox) -> (f64, f64) {
  let width = |text: &str| cr.text_extents(text).map_or(0.0, |extents| extents.x_advance());
  let label = width(&field.label) + 6.0;
  (
    label,
    (width(&field.text) + 2.0 * FIELD_PAD + 3.0).clamp(FIELD_MIN_WIDTH, FIELD_MAX_WIDTH),
  )
}

/// The row of text boxes of the typed sizes: the name, a framed box with the value, and a cursor line in the active box
/// while `cursor` is on. The frame of the active box is thick and in the accent colour, a box with a wrong text is red and
/// its reason stands under the row.
fn fields(cr: &gtk::cairo::Context, colors: &ViewportColors, at: Vec2, (boxes, cursor): (&[FieldBox], bool)) {
  cr.set_font_size(13.0);
  let widths: Vec<(f64, f64)> = boxes.iter().map(|field| field_widths(cr, field)).collect();
  let total: f64 = widths.iter().map(|(label, body)| label + body + FIELD_GAP).sum::<f64>() - FIELD_GAP;
  let right = cr.clip_extents().map_or(f64::INFINITY, |(_, _, right, _)| right);
  let mut x = (f64::from(at.x)).min(right - total - 4.0).max(2.0);
  let top = f64::from(at.y);
  for (field, (label, body)) in boxes.iter().zip(widths) {
    field_label(cr, colors, (x, top), &field.label);
    x += label;
    field_body(cr, colors, (x, top, body), (field, cursor));
    x += body + FIELD_GAP;
  }
  let reason = boxes.iter().find_map(|field| match &field.state {
    FieldState::Error(reason) => Some(reason.as_str()),
    _ => None,
  });
  if let Some(reason) = reason {
    boxed(
      cr,
      colors,
      (
        f64::from(at.x).min(right - total - 4.0).max(2.0),
        top + FIELD_HEIGHT + 24.0,
      ),
      reason,
      Stroke::Conflict,
    );
  }
}

fn field_label(cr: &gtk::cairo::Context, colors: &ViewportColors, (x, top): (f64, f64), label: &str) {
  let [r, g, b, _] = colors.cube_text.map(f64::from);
  cr.set_source_rgba(r, g, b, 0.75);
  cr.move_to(x, top + FIELD_HEIGHT / 2.0 + 4.5);
  let _ = cr.show_text(label);
}

fn field_body(
  cr: &gtk::cairo::Context,
  colors: &ViewportColors,
  (x, top, width): (f64, f64, f64),
  (field, cursor): (&FieldBox, bool),
) {
  cr.rectangle(x, top, width, FIELD_HEIGHT);
  let [r, g, b, _] = colors.background.map(f64::from);
  cr.set_source_rgba(r, g, b, 0.96);
  let _ = cr.fill_preserve();
  let (frame, line) = match (&field.state, field.active) {
    (FieldState::Error(_), _) => (state_colour(colors, Stroke::Conflict), 2.0),
    (_, true) => (colors.selection.map(f64::from), 2.0),
    _ => (rgba(colors.cube_text, 0.55), 1.0),
  };
  cr.set_source_rgba(frame[0], frame[1], frame[2], frame[3]);
  cr.set_line_width(line);
  cr.set_dash(&[], 0.0);
  let _ = cr.stroke();
  field_text(cr, colors, (x, top, width), (field, cursor));
}

/// The text of a box, clipped to it; a text that is too long shows its end, where the cursor is.
fn field_text(
  cr: &gtk::cairo::Context,
  colors: &ViewportColors,
  (x, top, width): (f64, f64, f64),
  (field, cursor): (&FieldBox, bool),
) {
  let live = field.state == FieldState::Live;
  let [tr, tg, tb, _] = colors.cube_text.map(f64::from);
  cr.set_source_rgba(tr, tg, tb, if live { 0.55 } else { 1.0 });
  let advance = cr.text_extents(&field.text).map_or(0.0, |extents| extents.x_advance());
  let room = width - 2.0 * FIELD_PAD - 3.0;
  let mut start = x + FIELD_PAD + if live && field.active { 3.0 } else { 0.0 };
  if advance > room {
    start = x + FIELD_PAD - (advance - room);
  }
  let _ = cr.save();
  cr.rectangle(x + 1.0, top, width - 2.0, FIELD_HEIGHT);
  cr.clip();
  cr.move_to(start, top + FIELD_HEIGHT / 2.0 + 4.5);
  let _ = cr.show_text(&field.text);
  let _ = cr.restore();
  if field.active && cursor {
    let caret = if live { x + FIELD_PAD } else { start + advance + 1.0 };
    cr.set_source_rgba(tr, tg, tb, 1.0);
    cr.set_line_width(1.6);
    cr.move_to(caret, top + 4.0);
    cr.line_to(caret, top + FIELD_HEIGHT - 4.0);
    let _ = cr.stroke();
  }
}

type Project<'a> = &'a dyn Fn(glam::Vec3) -> Option<Vec2>;

fn project_all(points: &[Anchor], project: Project) -> Vec<Option<Vec2>> {
  points.iter().map(|at| screen_position(at, project)).collect()
}

fn project_plane(frame: &SketchFrame, points: &[(f64, f64)], project: Project) -> Vec<Option<Vec2>> {
  points
    .iter()
    .map(|(u, v)| project(frame.to_world(*u, *v).as_vec3()))
    .collect()
}

fn fill(
  cr: &gtk::cairo::Context,
  colors: &ViewportColors,
  (frame, rings): (&SketchFrame, &[Vec<(f64, f64)>]),
  stroke: Stroke,
  project: Project,
) {
  let alpha = match stroke {
    Stroke::Hover | Stroke::Selected => 0.38,
    _ => 0.22,
  };
  for ring in rings {
    path(cr, &project_plane(frame, ring, project), true);
  }
  let [r, g, b, _] = style(colors, stroke).colour;
  cr.set_source_rgba(r, g, b, alpha);
  cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
  let _ = cr.fill();
}

/// The most grid lines drawn each way, however far out the view is zoomed.
const MAX_GRID_LINES: i64 = 400;

fn grid(
  cr: &gtk::cairo::Context,
  colors: &ViewportColors,
  (frame, spacing, bounds): (&SketchFrame, f64, (f64, f64, f64, f64)),
  project: Project,
) {
  let (u0, v0, u1, v1) = bounds;
  let line = |from: (f64, f64), to: (f64, f64)| {
    let points = project_plane(frame, &[from, to], project);
    path(cr, &points, false);
    let _ = cr.stroke();
  };
  let range = |low: f64, high: f64| {
    let first = (low / spacing).floor() as i64;
    let last = (high / spacing).ceil() as i64;
    first..=last.min(first + MAX_GRID_LINES)
  };
  for index in range(u0, u1) {
    apply(cr, colors, grid_stroke(index));
    line((spacing * index as f64, v0), (spacing * index as f64, v1));
  }
  for index in range(v0, v1) {
    apply(cr, colors, grid_stroke(index));
    line((u0, spacing * index as f64), (u1, spacing * index as f64));
  }
  apply(cr, colors, Stroke::AxisX);
  line((u0.min(0.0), 0.0), (u1.max(0.0), 0.0));
  apply(cr, colors, Stroke::AxisY);
  line((0.0, v0.min(0.0)), (0.0, v1.max(0.0)));
}

fn grid_stroke(index: i64) -> Stroke {
  if index % 5 == 0 {
    Stroke::GridMajor
  } else {
    Stroke::Grid
  }
}

fn veil(cr: &gtk::cairo::Context, colors: &ViewportColors) {
  let [r, g, b, _] = colors.background.map(f64::from);
  cr.set_source_rgba(r, g, b, 0.6);
  let _ = cr.paint();
}

fn mark(cr: &gtk::cairo::Context, colors: &ViewportColors, at: Vec2, ring: Option<f32>, stroke: Stroke) {
  apply(cr, colors, stroke);
  cr.arc(
    f64::from(at.x),
    f64::from(at.y),
    f64::from(ring.unwrap_or(3.5)),
    0.0,
    std::f64::consts::TAU,
  );
  let _ = if ring.is_some() { cr.stroke() } else { cr.fill() };
}

fn item(cr: &gtk::cairo::Context, colors: &ViewportColors, item: &OverlayItem, project: Project) {
  match item {
    OverlayItem::Polyline { points, closed, stroke } => {
      apply(cr, colors, *stroke);
      polyline(cr, &project_all(points, project), *closed);
    }
    OverlayItem::Curve { frame, points, stroke } => {
      apply(cr, colors, *stroke);
      polyline(cr, &project_plane(frame, points, project), false);
    }
    OverlayItem::Point { at, stroke } => {
      if let Some(at) = screen_position(at, project) {
        mark(cr, colors, at, None, *stroke);
      }
    }
    OverlayItem::Circle { at, radius, stroke } => {
      if let Some(at) = screen_position(at, project) {
        mark(cr, colors, at, Some(*radius), *stroke);
      }
    }
    OverlayItem::Label { at, text, stroke } => {
      if let Some(at) = screen_position(at, project) {
        label(cr, colors, at, text, *stroke);
      }
    }
    other => shapes(cr, colors, other, project),
  }
}

/// The glyphs and arcs of constraints and dimensions.
fn shapes(cr: &gtk::cairo::Context, colors: &ViewportColors, item: &OverlayItem, project: Project) {
  match item {
    OverlayItem::Arc {
      frame,
      center,
      radius,
      start,
      sweep,
      stroke,
    } => {
      apply(cr, colors, *stroke);
      let points = arc_points(*center, *radius, *start, *sweep);
      polyline(cr, &project_plane(frame, &points, project), false);
    }
    OverlayItem::Tag { at, text, stroke } => {
      if let Some(at) = screen_position(at, project) {
        tag(cr, colors, at, text, *stroke);
      }
    }
    OverlayItem::Fields { at, boxes, cursor } => {
      if let Some(at) = screen_position(at, project) {
        fields(cr, colors, at, (boxes, *cursor));
      }
    }
    OverlayItem::Glyph {
      at,
      glyph,
      offset,
      stroke,
    } => {
      if let Some(at) = screen_position(at, project) {
        let (x, y) = (f64::from(at.x + offset.0), f64::from(at.y + offset.1));
        let (colour, _, _) = style_look(colors, *stroke);
        let plate = rgba(colors.background, 0.92);
        super::glyph::draw(cr, *glyph, (x, y), (colour, plate));
      }
    }
    other => area(cr, colors, other, project),
  }
}

fn style_look(colors: &ViewportColors, stroke: Stroke) -> Look {
  let style = style(colors, stroke);
  (style.colour, style.width, style.dash)
}

/// Points along a circular arc in the plane, for the overlay (a full turn is 96 segments).
fn arc_points(center: (f64, f64), radius: f64, start: f64, sweep: f64) -> Vec<(f64, f64)> {
  let steps = ((sweep.abs() / std::f64::consts::TAU) * 96.0).ceil().max(2.0) as usize;
  (0..=steps)
    .map(|step| {
      let angle = start + sweep * step as f64 / steps as f64;
      (center.0 + radius * angle.cos(), center.1 + radius * angle.sin())
    })
    .collect()
}

/// The items that cover an area: fills, the veil and the grid.
fn area(cr: &gtk::cairo::Context, colors: &ViewportColors, item: &OverlayItem, project: Project) {
  match item {
    OverlayItem::Fill { frame, rings, stroke } => fill(cr, colors, (frame, rings), *stroke, project),
    OverlayItem::Veil => veil(cr, colors),
    OverlayItem::Grid { frame, spacing, bounds } => grid(cr, colors, (frame, *spacing, *bounds), project),
    _ => {}
  }
}

/// Draws the groups of items in order (the finished sketches, the sketch being edited, what the tool shows now); anchors in
/// space go through the viewport's projection. The veil that dims the model is drawn first, whatever group it is in.
pub fn paint(cr: &gtk::cairo::Context, groups: &[&[OverlayItem]], viewport: &Viewport) {
  let colors = viewport.colors();
  let project = |point| viewport.project(point);
  cr.set_line_join(gtk::cairo::LineJoin::Round);
  let all = || groups.iter().flat_map(|group| group.iter());
  for each in all().filter(|each| matches!(each, OverlayItem::Veil)) {
    item(cr, &colors, each, &project);
  }
  for each in all().filter(|each| !matches!(each, OverlayItem::Veil)) {
    item(cr, &colors, each, &project);
  }
}
