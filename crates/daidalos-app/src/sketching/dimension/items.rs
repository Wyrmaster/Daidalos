//! A dimension as overlay items (pure): its lines in the sketch plane, the arc of an angle and the value in a tag.

use super::layout::Layout;
use crate::tools::overlay::{Anchor, OverlayItem, SketchFrame, Stroke};

/// The items of one laid out dimension with the text of its label.
pub fn dimension_items(layout: &Layout, frame: SketchFrame, text: String, stroke: Stroke) -> Vec<OverlayItem> {
  let anchor = |(u, v): (f64, f64)| Anchor::Sketch { frame, u, v };
  let mut items: Vec<OverlayItem> = layout
    .lines
    .iter()
    .map(|line| OverlayItem::Polyline {
      points: line.iter().map(|p| anchor(*p)).collect(),
      closed: false,
      stroke,
    })
    .collect();
  if let Some(arc) = layout.arc {
    items.push(OverlayItem::Arc {
      frame,
      center: arc.center,
      radius: arc.radius,
      start: arc.start,
      sweep: arc.sweep,
      stroke,
    });
  }
  items.push(OverlayItem::Tag {
    at: anchor(layout.label),
    text,
    stroke,
  });
  items
}
