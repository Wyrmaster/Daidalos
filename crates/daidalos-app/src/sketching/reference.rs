//! What a sketch sees of the bodies (T-37, pure): the projected edges the model made for it, drawn as reference
//! geometry and merged into the sketch for profiles, and the corners and edges of the bodies on screen in the plane of
//! the sketch, for snapping.

use std::f64::consts::TAU;
use std::sync::Arc;

use daidalos_model::document::BodyId;
use daidalos_model::rebuild::Projection;
use daidalos_sketch::{ProjectedCurve, Sketch};

use super::geom::{Pt, arc_points, polyline_distance};
use super::snap::BodyLines;
use crate::tools::overlay::{OverlayItem, SketchFrame, Stroke};
use crate::viewport::geometry::BodyGeometry;

/// A projected curve as a polyline in the plane.
pub fn sample(curve: &ProjectedCurve) -> Vec<Pt> {
  match *curve {
    ProjectedCurve::Point(p) => vec![p],
    ProjectedCurve::Line { a, b } => vec![a, b],
    ProjectedCurve::Circle { center, radius } => arc_points(center, radius, 0.0, TAU),
    ProjectedCurve::Arc {
      center,
      radius,
      start_angle,
      sweep,
    } => arc_points(center, radius, start_angle, sweep),
  }
}

/// The sketch with the projected curves added the way the rebuild adds them, so profiles and their ids are the same.
pub fn combine(sketch: &Sketch, projections: &[Projection]) -> Sketch {
  if projections.is_empty() {
    return sketch.clone();
  }
  let mut combined = sketch.clone();
  for projection in projections {
    // A projection that does not fit (the entity limit) is left out; the rebuild reports the real problem.
    let _ = combined.add_projected(&projection.curves);
  }
  combined
}

/// The overlay curves of the projections; the one at `lit` is drawn with `lit_stroke`.
pub fn items(projections: &[Projection], frame: SketchFrame, lit: Option<(usize, Stroke)>) -> Vec<OverlayItem> {
  let mut items = Vec::new();
  for projection in projections {
    let stroke = match lit {
      Some((source, stroke)) if source == projection.source => stroke,
      _ => Stroke::Projected,
    };
    for curve in &projection.curves {
      let points = sample(curve);
      match points.len() {
        0 => {}
        1 => items.push(OverlayItem::Point {
          at: crate::tools::overlay::Anchor::Sketch {
            frame,
            u: points[0].0,
            v: points[0].1,
          },
          stroke,
        }),
        _ => items.push(OverlayItem::Curve { frame, points, stroke }),
      }
    }
  }
  items
}

/// The projection whose curve is nearest to `p` within `tolerance`.
pub fn nearest(projections: &[Projection], p: Pt, tolerance: f64) -> Option<usize> {
  projections
    .iter()
    .filter_map(|projection| {
      projection
        .curves
        .iter()
        .map(|curve| polyline_distance(p, &sample(curve)))
        .min_by(f64::total_cmp)
        .filter(|distance| *distance <= tolerance)
        .map(|distance| (distance, projection.source))
    })
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(_, source)| source)
}

/// Pieces shorter than this (mm) seen in the plane are dropped (an edge seen end on).
const MIN_PIECE: f64 = 1e-4;

/// The corners and edge pieces of the bodies in the plane of the sketch.
pub fn body_lines(frame: &SketchFrame, bodies: &[(BodyId, Arc<BodyGeometry>)]) -> BodyLines {
  let local = |p: [f32; 3]| frame.local_of(glam::DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])));
  let mut lines = BodyLines::default();
  for (_, geometry) in bodies {
    lines.points.extend(geometry.points.iter().map(|p| local(*p)));
    for segment in &geometry.segments {
      let (a, b) = (local(segment.a), local(segment.b));
      if (a.0 - b.0).hypot(a.1 - b.1) >= MIN_PIECE {
        lines.segments.push((a, b));
      }
    }
  }
  lines
}

/// What `body_lines` was made from, to know when it is out of date: the geometry of every body by identity and revision.
pub fn body_key(bodies: &[(BodyId, Arc<BodyGeometry>)]) -> Vec<(usize, u64)> {
  bodies
    .iter()
    .map(|(_, geometry)| (Arc::as_ptr(geometry) as usize, geometry.revision))
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_kernel::Plane;
  use daidalos_sketch::ProfileOptions;

  fn square(offset: f64) -> Projection {
    let corners = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0, 0.0)];
    Projection {
      source: 0,
      curves: corners
        .windows(2)
        .map(|pair| ProjectedCurve::Line {
          a: (pair[0].0 + offset, pair[0].1),
          b: (pair[1].0 + offset, pair[1].1),
        })
        .collect(),
      entities: Vec::new(),
    }
  }

  #[test]
  fn the_combined_sketch_has_the_projected_profile_and_the_original_is_unchanged() {
    let sketch = Sketch::new();
    let combined = combine(&sketch, &[square(0.0)]);
    assert_eq!(sketch.entity_count(), 0);
    let profiles = combined.profiles(&ProfileOptions::default()).unwrap();
    assert_eq!(profiles.len(), 1);
    assert!((profiles[0].area - 100.0).abs() < 1e-9);
  }

  #[test]
  fn curves_are_sampled_and_the_nearest_projection_is_found() {
    let circle = ProjectedCurve::Circle {
      center: (0.0, 0.0),
      radius: 2.0,
    };
    assert!(sample(&circle).len() > 20);
    let projections = [
      square(0.0),
      Projection {
        source: 1,
        ..square(30.0)
      },
    ];
    assert_eq!(nearest(&projections, (31.0, 0.2), 0.5), Some(1));
    assert_eq!(nearest(&projections, (5.0, 0.2), 0.5), Some(0));
    assert_eq!(nearest(&projections, (20.0, 20.0), 0.5), None);
  }

  #[test]
  fn a_lit_projection_gets_its_own_stroke() {
    let frame = SketchFrame::from_plane(&Plane::XY);
    let made = items(
      &[
        square(0.0),
        Projection {
          source: 1,
          ..square(30.0)
        },
      ],
      frame,
      Some((1, Stroke::Hover)),
    );
    let strokes: Vec<Stroke> = made
      .iter()
      .filter_map(|item| match item {
        OverlayItem::Curve { stroke, .. } => Some(*stroke),
        _ => None,
      })
      .collect();
    assert_eq!(strokes.len(), 8);
    assert_eq!(strokes.iter().filter(|s| **s == Stroke::Hover).count(), 4);
  }

  #[test]
  fn body_edges_and_corners_are_seen_in_the_plane() {
    let frame = SketchFrame::from_plane(&Plane::XZ);
    let mut geometry = BodyGeometry::blank(1, crate::viewport::geometry::BodyKind::Solid);
    geometry.points = vec![[3.0, 7.0, 5.0]];
    geometry.segments = vec![
      crate::viewport::geometry::Segment {
        a: [0.0, 4.0, 0.0],
        b: [10.0, 4.0, 0.0],
      },
      crate::viewport::geometry::Segment {
        a: [1.0, 0.0, 0.0],
        b: [1.0, 5.0, 0.0],
      },
    ];
    let lines = body_lines(&frame, &[(BodyId(1), Arc::new(geometry))]);
    assert_eq!(lines.points, vec![(3.0, 5.0)]);
    assert_eq!(
      lines.segments,
      vec![((0.0, 0.0), (10.0, 0.0))],
      "the edge along the normal is a point and drops out"
    );
  }
}
