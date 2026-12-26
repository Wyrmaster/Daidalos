//! Snapping candidates for a cursor position.

use std::collections::HashSet;
use std::f64::consts::{PI, TAU};

use super::invalid;
use crate::entity::{EntityId, EntityKind};
use crate::error::SketchResult;
use crate::geometry::{Curve, Pt, TOL, add, angle_of, distance, dot, on_circle, scaled, sub, unit};
use crate::sketch::{Sketch, finite};

/// The most candidates returned.
pub const MAX_SNAP_CANDIDATES: usize = 64;
/// The most curves near the cursor whose pairs are intersected.
const MAX_INTERSECTING_CURVES: usize = 64;

/// What a snap candidate is, in the order of preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SnapKind {
  /// A point entity (a line or arc end, or a free point).
  Endpoint,
  /// The centre of a circle, arc or ellipse.
  Center,
  /// The middle of a line or arc.
  Midpoint,
  /// Where two curves cross or touch.
  Intersection,
  /// The foot of the perpendicular from the `from` point onto a curve.
  Perpendicular,
  /// Where a line from the `from` point touches a circle or arc.
  Tangent,
  /// The nearest point of a curve.
  OnCurve,
  /// Level with a point entity: the cursor snapped to its y coordinate.
  AlignHorizontal,
  /// Straight above or below a point entity: the cursor snapped to its x coordinate.
  AlignVertical,
}

/// What to snap and where.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapQuery {
  /// The cursor position in sketch coordinates.
  pub cursor: (f64, f64),
  /// How far (in sketch units) a candidate may be from the cursor; positive.
  pub tolerance: f64,
  /// The start of the line being drawn: enables perpendicular and tangent hints.
  pub from: Option<(f64, f64)>,
}

/// One place the cursor can snap to.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapCandidate {
  /// What it is.
  pub kind: SnapKind,
  /// Where it is.
  pub point: (f64, f64),
  /// The entities it comes from (two for an intersection).
  pub entities: Vec<EntityId>,
  /// The distance from the cursor.
  pub distance: f64,
}

struct Finder<'a> {
  sketch: &'a Sketch,
  query: SnapQuery,
  found: Vec<SnapCandidate>,
  centers: HashSet<EntityId>,
}

impl Finder<'_> {
  fn offer(&mut self, kind: SnapKind, point: Pt, entities: &[EntityId]) {
    let apart = distance(point, self.query.cursor);
    if apart <= self.query.tolerance {
      self.found.push(SnapCandidate {
        kind,
        point,
        entities: entities.to_vec(),
        distance: apart,
      });
    }
  }

  fn points(&mut self) {
    for (id, entity) in self.sketch.entities() {
      let EntityKind::Point { .. } = entity.kind else {
        continue;
      };
      let Ok(p) = self.sketch.point(id) else { continue };
      let kind = if self.is_center(id) {
        SnapKind::Center
      } else {
        SnapKind::Endpoint
      };
      self.offer(kind, p, &[id]);
      self.alignments(id, p);
    }
  }

  fn is_center(&self, point: EntityId) -> bool {
    self.centers.contains(&point)
  }

  fn alignments(&mut self, id: EntityId, p: Pt) {
    let (cursor, tolerance) = (self.query.cursor, self.query.tolerance);
    if distance(p, cursor) <= tolerance {
      return;
    }
    if (p.1 - cursor.1).abs() <= tolerance {
      self.offer(SnapKind::AlignHorizontal, (cursor.0, p.1), &[id]);
    }
    if (p.0 - cursor.0).abs() <= tolerance {
      self.offer(SnapKind::AlignVertical, (p.0, cursor.1), &[id]);
    }
  }

  fn curves(&mut self) {
    let mut near: Vec<(EntityId, Curve)> = Vec::new();
    for (id, _) in self.sketch.entities() {
      let Ok(curve) = self.sketch.curve(id) else { continue };
      if curve.distance_to(self.query.cursor) > self.query.tolerance {
        continue;
      }
      self.offer(SnapKind::OnCurve, curve.closest_point(self.query.cursor), &[id]);
      if let Curve::Line { a, b } = curve {
        self.offer(SnapKind::Midpoint, scaled(add(a, b), 0.5), &[id]);
      } else if let Curve::Arc { c, r, start, sweep } = curve {
        self.offer(SnapKind::Midpoint, on_circle(c, r, start + sweep / 2.0), &[id]);
      }
      near.push((id, curve));
    }
    self.hints(&near);
    self.intersections(&near);
  }

  fn intersections(&mut self, near: &[(EntityId, Curve)]) {
    let cursor = self.query.cursor;
    let mut near = near.to_vec();
    near.sort_by(|a, b| a.1.distance_to(cursor).total_cmp(&b.1.distance_to(cursor)));
    near.truncate(MAX_INTERSECTING_CURVES);
    near.sort_by_key(|(id, _)| *id);
    let near = &near[..];
    for (i, (first, a)) in near.iter().enumerate() {
      for (second, b) in &near[i + 1..] {
        for p in a.hits(b, TOL) {
          self.offer(SnapKind::Intersection, p, &[*first, *second]);
        }
      }
    }
  }

  fn hints(&mut self, near: &[(EntityId, Curve)]) {
    let Some(from) = self.query.from else { return };
    for (id, curve) in near {
      for p in perpendicular_feet(curve, from) {
        self.offer(SnapKind::Perpendicular, p, &[*id]);
      }
      for p in tangent_points(curve, from) {
        self.offer(SnapKind::Tangent, p, &[*id]);
      }
    }
  }
}

/// Where a line from `from` meets the curve at a right angle.
fn perpendicular_feet(curve: &Curve, from: Pt) -> Vec<Pt> {
  let candidates = match *curve {
    Curve::Line { a, b } => {
      let n = unit(sub(b, a));
      vec![add(a, scaled(n, dot(sub(from, a), n)))]
    }
    Curve::Circle { c, r } | Curve::Arc { c, r, .. } => {
      let toward = angle_of(c, from);
      vec![on_circle(c, r, toward), on_circle(c, r, toward + PI)]
    }
  };
  candidates.into_iter().filter(|&p| curve.contains(p, TOL)).collect()
}

/// Where a line from `from` touches a circle or arc.
fn tangent_points(curve: &Curve, from: Pt) -> Vec<Pt> {
  let (Curve::Circle { c, r } | Curve::Arc { c, r, .. }) = *curve else {
    return Vec::new();
  };
  let d = distance(c, from);
  if d <= r + TOL {
    return Vec::new();
  }
  let (toward, spread) = (angle_of(c, from), (r / d).acos());
  [toward - spread, toward + spread]
    .into_iter()
    .map(|angle| on_circle(c, r, angle.rem_euclid(TAU)))
    .filter(|&p| curve.contains(p, TOL))
    .collect()
}

impl Sketch {
  /// The points that are the centre of a circle, arc or ellipse.
  fn center_points(&self) -> HashSet<EntityId> {
    self
      .entities()
      .filter_map(|(_, entity)| match entity.kind {
        EntityKind::Circle { center, .. } | EntityKind::Arc { center, .. } | EntityKind::Ellipse { center, .. } => {
          Some(center)
        }
        _ => None,
      })
      .collect()
  }

  /// The places the cursor can snap to within the tolerance: points, centres, midpoints, intersections, the
  /// nearest points of curves, alignments with points (the cursor snapped to the x or y coordinate of a point) and,
  /// when `from` is given, perpendicular and tangent hints. Sorted by preference (kind first, then the distance from
  /// the cursor) and capped at 64. Construction geometry takes part; ellipses and splines only through their points.
  pub fn snap(&self, query: &SnapQuery) -> SketchResult<Vec<SnapCandidate>> {
    finite(&[query.cursor.0, query.cursor.1])?;
    if let Some(from) = query.from {
      finite(&[from.0, from.1])?;
    }
    finite(&[query.tolerance])?;
    if query.tolerance <= 0.0 {
      return Err(invalid("snap tolerance", "greater than zero"));
    }
    let mut finder = Finder {
      sketch: self,
      query: *query,
      found: Vec::new(),
      centers: self.center_points(),
    };
    finder.points();
    finder.curves();
    let mut found = finder.found;
    found.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.distance.total_cmp(&b.distance)));
    found.dedup_by(|b, a| a.kind == b.kind && distance(a.point, b.point) <= TOL && a.entities == b.entities);
    found.truncate(MAX_SNAP_CANDIDATES);
    Ok(found)
  }
}
