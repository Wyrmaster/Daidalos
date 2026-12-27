//! What the feature dialogs draw over the viewport (pure): the axis a revolve turns about, the path of a sweep and the
//! numbers of the profiles of a loft. Only sketches on an origin plane (or an offset of one) have a frame without a rebuild, so geometry of
//! other sketches is not drawn.

use daidalos_model::document::{AxisRef, Document, OriginAxis, PathRef, StepKind};
use glam::Vec3;

use super::candidates::{line_ends, path_points};
use super::field::{RefValue, axis_label};
use super::profiles::{find, plane_frame};
use crate::tools::overlay::{Anchor, OverlayItem, SketchFrame, Stroke};

/// How far an origin axis is drawn to either side of the origin, in mm.
const AXIS_REACH: f32 = 60.0;

/// The frame of a sketch on an origin plane.
fn frame_of(document: &Document, sketch: daidalos_model::document::StepId) -> Option<SketchFrame> {
  match &document.step(sketch)?.kind {
    StepKind::Sketch(step) => plane_frame(document, &step.plane),
    _ => None,
  }
}

/// The axis as a line with its name at one end.
pub fn axis(document: &Document, axis: &AxisRef) -> Vec<OverlayItem> {
  let Some(points) = axis_points(document, axis) else {
    return Vec::new();
  };
  let tip = points[1];
  vec![
    OverlayItem::Polyline {
      points: points.to_vec(),
      closed: false,
      stroke: Stroke::Normal,
    },
    OverlayItem::Label {
      at: tip,
      text: axis_label(document, axis),
      stroke: Stroke::Normal,
    },
  ]
}

fn axis_points(document: &Document, axis: &AxisRef) -> Option<[Anchor; 2]> {
  match axis {
    AxisRef::Origin { axis } => {
      let direction = match axis {
        OriginAxis::X => Vec3::X,
        OriginAxis::Y => Vec3::Y,
        OriginAxis::Z => Vec3::Z,
      };
      Some([
        Anchor::World(-direction * AXIS_REACH),
        Anchor::World(direction * AXIS_REACH),
      ])
    }
    AxisRef::SketchLine { sketch, entity } => {
      let frame = frame_of(document, *sketch)?;
      let (a, b) = line_ends(document, *sketch, *entity)?;
      let at = |(u, v): (f64, f64)| Anchor::Sketch { frame, u, v };
      Some([at(a), at(b)])
    }
    _ => None,
  }
}

/// The path as a highlighted polyline.
pub fn path(document: &Document, path: &PathRef) -> Vec<OverlayItem> {
  let Some(frame) = frame_of(document, path.sketch) else {
    return Vec::new();
  };
  let points: Vec<Anchor> = path_points(document, path)
    .into_iter()
    .map(|(u, v)| Anchor::Sketch { frame, u, v })
    .collect();
  if points.len() < 2 {
    return Vec::new();
  }
  vec![OverlayItem::Polyline {
    points,
    closed: false,
    stroke: Stroke::Normal,
  }]
}

/// `1`, `2`, `3` at the centres of the profiles, in the order they are lofted.
pub fn numbers(document: &Document, profiles: &[RefValue]) -> Vec<OverlayItem> {
  profiles
    .iter()
    .enumerate()
    .filter_map(|(index, value)| {
      let RefValue::Profile(profile) = value else {
        return None;
      };
      let info = find(document, profile)?;
      let frame = info.frame?;
      Some(OverlayItem::Label {
        at: Anchor::Sketch {
          frame,
          u: info.centroid.0,
          v: info.centroid.1,
        },
        text: (index + 1).to_string(),
        stroke: Stroke::Normal,
      })
    })
    .collect()
}
