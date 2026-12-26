//! Evaluated 2D geometry of lines, circles and arcs and the intersections between them. Sketch operations, snapping
//! and the profile finder work on these values instead of on parameter indices.
//!
//! Every curve has an arc-length coordinate `s` in millimetres: along a line from its start, along an arc from its
//! start (counter-clockwise), around a circle from the angle zero (the point right of the centre). Tolerances are
//! lengths in millimetres, so they behave the same for lines and arcs.

use std::f64::consts::{PI, TAU};

use crate::entity::{EntityId, EntityKind};
use crate::error::{SketchError, SketchResult};
use crate::sketch::{Sketch, wrong_kind};

/// A point in sketch coordinates.
pub(crate) type Pt = (f64, f64);

/// The length below which two points count as the same one (millimetres).
pub(crate) const TOL: f64 = 1e-6;

/// An evaluated curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Curve {
  /// A segment.
  Line { a: Pt, b: Pt },
  /// A full circle.
  Circle { c: Pt, r: f64 },
  /// A counter-clockwise arc from the angle `start` over `sweep` (0 to 2 pi) radians.
  Arc { c: Pt, r: f64, start: f64, sweep: f64 },
}

pub(crate) fn sub(a: Pt, b: Pt) -> Pt {
  (a.0 - b.0, a.1 - b.1)
}

pub(crate) fn add(a: Pt, b: Pt) -> Pt {
  (a.0 + b.0, a.1 + b.1)
}

pub(crate) fn scaled(a: Pt, factor: f64) -> Pt {
  (a.0 * factor, a.1 * factor)
}

pub(crate) fn dot(a: Pt, b: Pt) -> f64 {
  a.0 * b.0 + a.1 * b.1
}

pub(crate) fn cross(a: Pt, b: Pt) -> f64 {
  a.0 * b.1 - a.1 * b.0
}

pub(crate) fn length(a: Pt) -> f64 {
  a.0.hypot(a.1)
}

pub(crate) fn distance(a: Pt, b: Pt) -> f64 {
  length(sub(a, b))
}

/// The unit vector of `a`, or the x axis for a (nearly) zero vector.
pub(crate) fn unit(a: Pt) -> Pt {
  let size = length(a);
  if size < 1e-12 {
    (1.0, 0.0)
  } else {
    scaled(a, 1.0 / size)
  }
}

/// The point at `angle` on the circle with centre `c` and radius `r`.
pub(crate) fn on_circle(c: Pt, r: f64, angle: f64) -> Pt {
  (c.0 + r * angle.cos(), c.1 + r * angle.sin())
}

/// The angle of `p` around `c` in `[0, 2 pi)`.
pub(crate) fn angle_of(c: Pt, p: Pt) -> f64 {
  let angle = (p.1 - c.1).atan2(p.0 - c.0);
  if angle < 0.0 { angle + TAU } else { angle }
}

fn dedupe(points: Vec<Pt>) -> Vec<Pt> {
  let mut unique: Vec<Pt> = Vec::with_capacity(points.len());
  for point in points {
    if unique.iter().all(|known| distance(*known, point) > TOL) {
      unique.push(point);
    }
  }
  unique
}

impl Curve {
  /// The extent of the arc-length coordinate.
  pub(crate) fn extent(&self) -> f64 {
    match *self {
      Self::Line { a, b } => distance(a, b),
      Self::Circle { r, .. } => TAU * r,
      Self::Arc { r, sweep, .. } => r * sweep,
    }
  }

  /// Whether the curve is closed on itself.
  pub(crate) fn is_closed(&self) -> bool {
    matches!(self, Self::Circle { .. })
  }

  /// The point at the arc-length coordinate `s` (a line continues straight beyond its ends, an arc around its circle).
  pub(crate) fn point_at(&self, s: f64) -> Pt {
    match *self {
      Self::Line { a, b } => add(a, scaled(unit(sub(b, a)), s)),
      Self::Circle { c, r } => on_circle(c, r, s / r),
      Self::Arc { c, r, start, .. } => on_circle(c, r, start + s / r),
    }
  }

  /// The first point (for a circle the one at angle zero).
  pub(crate) fn start_point(&self) -> Pt {
    self.point_at(0.0)
  }

  /// The last point (for a circle the one at angle zero).
  pub(crate) fn end_point(&self) -> Pt {
    match *self {
      Self::Line { b, .. } => b,
      Self::Circle { .. } => self.point_at(0.0),
      Self::Arc { .. } => self.point_at(self.extent()),
    }
  }

  /// The unsigned distance of the infinite carrier (line or full circle) from `p`.
  fn carrier_distance(&self, p: Pt) -> f64 {
    match *self {
      Self::Line { a, b } => cross(unit(sub(b, a)), sub(p, a)).abs(),
      Self::Circle { c, r } | Self::Arc { c, r, .. } => (distance(c, p) - r).abs(),
    }
  }

  /// The arc-length coordinate of the projection of `p` onto the carrier: unbounded for a line, in `[0, 2 pi r)` for a
  /// circle or arc.
  pub(crate) fn coordinate_of(&self, p: Pt) -> f64 {
    match *self {
      Self::Line { a, b } => dot(sub(p, a), unit(sub(b, a))),
      Self::Circle { c, r } => r * angle_of(c, p),
      Self::Arc { c, r, start, .. } => r * (angle_of(c, p) - start).rem_euclid(TAU),
    }
  }

  /// The coordinate of `p` clamped into the curve, or `None` when it lies beyond an end by more than `tolerance`.
  pub(crate) fn clamped_coordinate(&self, p: Pt, tolerance: f64) -> Option<f64> {
    let s = self.coordinate_of(p);
    let extent = self.extent();
    match self {
      Self::Circle { .. } => Some(s),
      Self::Line { .. } if s >= -tolerance && s <= extent + tolerance => Some(s.clamp(0.0, extent)),
      Self::Arc { .. } if s <= extent + tolerance => Some(s.min(extent)),
      Self::Arc { r, .. } if s >= TAU * r - tolerance => Some(0.0),
      _ => None,
    }
  }

  /// The nearest point of the (bounded) curve.
  pub(crate) fn closest_point(&self, p: Pt) -> Pt {
    match *self {
      Self::Circle { c, r } => add(c, scaled(unit(sub(p, c)), r)),
      Self::Line { .. } => self.point_at(self.coordinate_of(p).clamp(0.0, self.extent())),
      Self::Arc { .. } => match self.clamped_coordinate(p, 0.0) {
        Some(s) => self.point_at(s),
        None => self.nearer_end(p),
      },
    }
  }

  fn nearer_end(&self, p: Pt) -> Pt {
    let (start, end) = (self.start_point(), self.end_point());
    if distance(start, p) <= distance(end, p) {
      start
    } else {
      end
    }
  }

  /// The distance from `p` to the (bounded) curve.
  pub(crate) fn distance_to(&self, p: Pt) -> f64 {
    distance(self.closest_point(p), p)
  }

  /// Whether `p`, which lies on the carrier, is within the bounds of the curve.
  pub(crate) fn contains(&self, p: Pt, tolerance: f64) -> bool {
    self.clamped_coordinate(p, tolerance).is_some()
  }

  /// Whether `p` lies on the curve itself within `tolerance`.
  pub(crate) fn passes_through(&self, p: Pt, tolerance: f64) -> bool {
    self.carrier_distance(p) <= tolerance && self.contains(p, tolerance)
  }

  /// The intersections of the infinite carriers (lines unbounded, arcs as full circles). Tangent contact gives one
  /// point; concentric or collinear carriers give none.
  pub(crate) fn carrier_hits(&self, other: &Self, tolerance: f64) -> Vec<Pt> {
    let hits = match (*self, *other) {
      (Self::Line { a, b }, Self::Line { a: c, b: d }) => line_line(a, b, c, d),
      (Self::Line { a, b }, Self::Circle { c, r } | Self::Arc { c, r, .. })
      | (Self::Circle { c, r } | Self::Arc { c, r, .. }, Self::Line { a, b }) => line_circle(a, b, c, r, tolerance),
      (
        Self::Circle { c, r } | Self::Arc { c, r, .. },
        Self::Circle { c: c2, r: r2 } | Self::Arc { c: c2, r: r2, .. },
      ) => circle_circle(c, r, c2, r2, tolerance),
    };
    dedupe(hits)
  }

  /// The points where the two bounded curves meet (end points included, within `tolerance`).
  pub(crate) fn hits(&self, other: &Self, tolerance: f64) -> Vec<Pt> {
    self
      .carrier_hits(other, tolerance)
      .into_iter()
      .filter(|&p| self.contains(p, tolerance) && other.contains(p, tolerance))
      .collect()
  }

  /// A box `(min, max)` around the curve, grown by `margin`.
  pub(crate) fn bounds(&self, margin: f64) -> (Pt, Pt) {
    let corners: Vec<Pt> = match *self {
      Self::Line { a, b } => vec![a, b],
      Self::Circle { c, r } => vec![(c.0 - r, c.1 - r), (c.0 + r, c.1 + r)],
      Self::Arc { c, r, .. } => arc_box_points(self, c, r),
    };
    let min = corners
      .iter()
      .fold((f64::MAX, f64::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
    let max = corners
      .iter()
      .fold((f64::MIN, f64::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
    ((min.0 - margin, min.1 - margin), (max.0 + margin, max.1 + margin))
  }
}

/// Extreme points of an arc: its end points and the axis extremes of its circle that it passes.
fn arc_box_points(arc: &Curve, c: Pt, r: f64) -> Vec<Pt> {
  let mut points = vec![arc.start_point(), arc.end_point()];
  for quarter in 0..4 {
    let angle = f64::from(quarter) * PI / 2.0;
    let p = on_circle(c, r, angle);
    if arc.contains(p, 0.0) {
      points.push(p);
    }
  }
  points
}

fn line_line(a: Pt, b: Pt, c: Pt, d: Pt) -> Vec<Pt> {
  let (u, v) = (sub(b, a), sub(d, c));
  let denominator = cross(u, v);
  if length(u) < 1e-12 || length(v) < 1e-12 || denominator.abs() <= 1e-12 * length(u) * length(v) {
    return Vec::new();
  }
  let t = cross(sub(c, a), v) / denominator;
  vec![add(a, scaled(u, t))]
}

fn line_circle(a: Pt, b: Pt, c: Pt, r: f64, tolerance: f64) -> Vec<Pt> {
  if length(sub(b, a)) < 1e-12 {
    return Vec::new();
  }
  let n = unit(sub(b, a));
  let foot_at = dot(sub(c, a), n);
  let foot = add(a, scaled(n, foot_at));
  let offset = distance(foot, c);
  if offset > r + tolerance {
    Vec::new()
  } else if (offset - r).abs() <= tolerance {
    vec![foot]
  } else {
    let half = (r * r - offset * offset).sqrt();
    vec![sub(foot, scaled(n, half)), add(foot, scaled(n, half))]
  }
}

fn circle_circle(c1: Pt, r1: f64, c2: Pt, r2: f64, tolerance: f64) -> Vec<Pt> {
  let d = distance(c1, c2);
  let far = d > r1 + r2 + tolerance;
  let nested = d < (r1 - r2).abs() - tolerance;
  if d < 1e-12 || far || nested {
    return Vec::new();
  }
  let along = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
  let axis = unit(sub(c2, c1));
  let base = add(c1, scaled(axis, along));
  let touching = (d - (r1 + r2)).abs() <= tolerance || (d - (r1 - r2).abs()).abs() <= tolerance;
  if touching {
    return vec![base];
  }
  let half = (r1 * r1 - along * along).max(0.0).sqrt();
  let normal = (-axis.1, axis.0);
  vec![add(base, scaled(normal, half)), sub(base, scaled(normal, half))]
}

impl Sketch {
  /// The evaluated geometry of a line, circle or arc.
  pub(crate) fn curve(&self, id: EntityId) -> SketchResult<Curve> {
    match &self.entity(id)?.kind {
      EntityKind::Line { a, b } => Ok(Curve::Line {
        a: self.point(*a)?,
        b: self.point(*b)?,
      }),
      EntityKind::Circle { center, .. } => Ok(Curve::Circle {
        c: self.point(*center)?,
        r: self.radius(id)?,
      }),
      EntityKind::Arc { center, start, end, .. } => self.arc_curve(id, (*center, *start, *end)),
      _ => Err(wrong_kind(id, "a line, circle or arc")),
    }
  }

  fn arc_curve(&self, id: EntityId, points: (EntityId, EntityId, EntityId)) -> SketchResult<Curve> {
    let c = self.point(points.0)?;
    let (start, end) = (angle_of(c, self.point(points.1)?), angle_of(c, self.point(points.2)?));
    let sweep = (end - start).rem_euclid(TAU);
    Ok(Curve::Arc {
      c,
      r: self.radius(id)?,
      start,
      sweep: if sweep < 1e-12 { TAU } else { sweep },
    })
  }

  /// The points where two lines, circles or arcs meet: segments and arcs only within their ends (end points
  /// included), circles all around. Tangent contact counts as one point; collinear or concentric curves give none.
  pub fn intersections(&self, a: EntityId, b: EntityId) -> SketchResult<Vec<(f64, f64)>> {
    if a == b {
      return Err(SketchError::InvalidValue {
        what: "intersection",
        requirement: "between two different entities",
      });
    }
    Ok(self.curve(a)?.hits(&self.curve(b)?, TOL))
  }
}
