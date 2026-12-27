//! Paints the overlay items of the active tool with cairo on the drawing area over the viewport.

use glam::Vec2;

use super::overlay::{OverlayItem, Stroke, screen_position};
use crate::viewport::colors::ViewportColors;
use crate::viewport::widget::Viewport;

fn colour(colors: &ViewportColors, stroke: Stroke) -> [f64; 4] {
  match stroke {
    Stroke::Normal => colors.selection.map(f64::from),
    Stroke::Error => [0.88, 0.25, 0.22, 1.0],
  }
}

fn set_source(cr: &gtk::cairo::Context, [r, g, b, a]: [f64; 4]) {
  cr.set_source_rgba(r, g, b, a);
}

fn polyline(cr: &gtk::cairo::Context, points: &[Vec2], closed: bool) {
  let Some((first, rest)) = points.split_first() else {
    return;
  };
  cr.move_to(f64::from(first.x), f64::from(first.y));
  for point in rest {
    cr.line_to(f64::from(point.x), f64::from(point.y));
  }
  if closed {
    cr.close_path();
  }
  let _ = cr.stroke();
}

fn label(cr: &gtk::cairo::Context, colors: &ViewportColors, at: Vec2, text: &str, stroke: Stroke) {
  cr.set_font_size(13.0);
  let Ok(extents) = cr.text_extents(text) else {
    return;
  };
  let pad = 5.0;
  let (x, y) = (f64::from(at.x) + 10.0, f64::from(at.y) - 10.0);
  cr.rectangle(
    x,
    y - extents.height() - pad,
    extents.width() + 2.0 * pad,
    extents.height() + 2.0 * pad,
  );
  let [r, g, b, _] = colors.background.map(f64::from);
  cr.set_source_rgba(r, g, b, 0.88);
  let _ = cr.fill_preserve();
  set_source(cr, colour(colors, stroke));
  cr.set_line_width(1.0);
  let _ = cr.stroke();
  let [tr, tg, tb, _] = colors.cube_text.map(f64::from);
  cr.set_source_rgba(tr, tg, tb, 1.0);
  cr.move_to(
    x + pad - extents.x_bearing(),
    y - extents.height() - extents.y_bearing(),
  );
  let _ = cr.show_text(text);
}

/// Draws `items`; anchors in space go through the viewport's projection.
pub fn paint(cr: &gtk::cairo::Context, items: &[OverlayItem], viewport: &Viewport) {
  let colors = viewport.colors();
  let project = |point| viewport.project(point);
  cr.set_line_width(2.0);
  for item in items {
    match item {
      OverlayItem::Polyline { points, closed, stroke } => {
        let screen: Option<Vec<Vec2>> = points.iter().map(|at| screen_position(at, &project)).collect();
        set_source(cr, colour(&colors, *stroke));
        polyline(cr, &screen.unwrap_or_default(), *closed);
      }
      OverlayItem::Point { at, stroke } => {
        if let Some(at) = screen_position(at, &project) {
          set_source(cr, colour(&colors, *stroke));
          cr.arc(f64::from(at.x), f64::from(at.y), 4.0, 0.0, std::f64::consts::TAU);
          let _ = cr.fill();
        }
      }
      OverlayItem::Circle { at, radius, stroke } => {
        if let Some(at) = screen_position(at, &project) {
          set_source(cr, colour(&colors, *stroke));
          cr.arc(
            f64::from(at.x),
            f64::from(at.y),
            f64::from(*radius),
            0.0,
            std::f64::consts::TAU,
          );
          let _ = cr.stroke();
        }
      }
      OverlayItem::Label { at, text, stroke } => {
        if let Some(at) = screen_position(at, &project) {
          label(cr, &colors, at, text, *stroke);
        }
      }
    }
  }
}
