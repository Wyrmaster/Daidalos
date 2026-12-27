//! Where the parts of a dimension are (pure): extension lines, the dimension line with its arrows, the leader of a radius
//! or diameter, the arc of an angle, and the point of the label. The `offset` says where the user put the label: for a
//! length or distance the signed distance of the dimension line from the measured segment (mm), for a radius or diameter
//! the angle of the leader (radians), for an angle the radius of the arc (mm). Sizes of arrows and gaps are given in
//! pixels, so `px` (mm per pixel) turns them into the plane.

use daidalos_sketch::{Dimension, EntityId, EntityKind, Sketch};
use glam::Vec2;

use super::plan::{angle_between, line_ends};
use crate::sketching::geom::{Pt, add, arc_points, cross, distance, perp, scale, sub, unit};

/// The arrow heads are this long (pixels).
const ARROW: f64 = 9.0;
/// Extension lines reach this far past the dimension line.
const REACH: f64 = 5.0;
/// A radius or diameter leader goes this far beyond the circle.
const LEADER: f64 = 26.0;
/// The label sits this far from its line.
const GAP: f64 = 11.0;
/// The label is hit within this many pixels of its centre.
const LABEL_HIT: f64 = 14.0;

/// The circular arc of an angle dimension.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcSpec {
  pub center: Pt,
  pub radius: f64,
  pub start: f64,
  pub sweep: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
  /// The extension lines, dimension line, leader and arrow heads.
  pub lines: Vec<Vec<Pt>>,
  pub arc: Option<ArcSpec>,
  /// The middle of the label.
  pub label: Pt,
}

fn mid(a: Pt, b: Pt) -> Pt {
  scale(add(a, b), 0.5)
}

/// An arrow head with its tip at `tip`, opening towards `inward`.
fn arrow(tip: Pt, inward: Pt, size: f64) -> Vec<Pt> {
  let side = scale(perp(inward), size * 0.32);
  let back = add(tip, scale(inward, size));
  vec![add(back, side), tip, sub(back, side)]
}

/// The two ends of the segment a linear dimension measures, and the direction the offset is measured in.
fn linear_ends(sketch: &Sketch, dimension: &Dimension) -> Option<(Pt, Pt)> {
  match *dimension {
    Dimension::Length { line, .. } => line_ends(sketch, line),
    Dimension::Distance { a, b, .. } => {
      let from = sketch.point(a).ok()?;
      match sketch.entity(b).map(|entity| &entity.kind) {
        Ok(EntityKind::Line { .. }) => {
          let (l0, l1) = line_ends(sketch, b)?;
          let u = unit(sub(l1, l0));
          let foot = add(l0, scale(u, crate::sketching::geom::dot(sub(from, l0), u)));
          Some((from, foot))
        }
        _ => Some((from, sketch.point(b).ok()?)),
      }
    }
    _ => None,
  }
}

fn linear((p, q): (Pt, Pt), offset: f64, px: f64) -> Layout {
  let u = unit(sub(q, p));
  let n = perp(u);
  let sign = if offset < 0.0 { -1.0 } else { 1.0 };
  let shift = scale(n, offset);
  let (p2, q2) = (add(p, shift), add(q, shift));
  let reach = scale(n, sign * REACH * px);
  let size = ARROW * px;
  Layout {
    lines: vec![
      vec![p, add(p2, reach)],
      vec![q, add(q2, reach)],
      vec![p2, q2],
      arrow(p2, u, size),
      arrow(q2, scale(u, -1.0), size),
    ],
    arc: None,
    label: add(mid(p2, q2), scale(n, sign * GAP * px)),
  }
}

fn round_center(sketch: &Sketch, circle: EntityId) -> Option<(Pt, f64)> {
  let center = match sketch.entity(circle).map(|entity| &entity.kind) {
    Ok(EntityKind::Circle { center, .. } | EntityKind::Arc { center, .. }) => *center,
    _ => return None,
  };
  Some((sketch.point(center).ok()?, sketch.radius(circle).ok()?))
}

fn radial((center, radius): (Pt, f64), (angle, diameter): (f64, bool), px: f64) -> Layout {
  let direction = (angle.cos(), angle.sin());
  let on_circle = add(center, scale(direction, radius));
  let end = add(center, scale(direction, radius + LEADER * px));
  let size = (ARROW * px).min(radius * 0.6);
  let mut lines = vec![vec![
    if diameter {
      sub(center, scale(direction, radius))
    } else {
      center
    },
    end,
  ]];
  lines.push(arrow(on_circle, scale(direction, -1.0), size));
  if diameter {
    lines.push(arrow(sub(center, scale(direction, radius)), direction, size));
  }
  Layout {
    lines,
    arc: None,
    label: add(end, scale(direction, GAP * px)),
  }
}

/// Where the infinite lines of two lines meet.
fn intersection(a: (Pt, Pt), b: (Pt, Pt)) -> Option<Pt> {
  let (da, db) = (sub(a.1, a.0), sub(b.1, b.0));
  let denominator = cross(da, db);
  if denominator.abs() < 1e-12 {
    return None;
  }
  let t = cross(sub(b.0, a.0), db) / denominator;
  Some(add(a.0, scale(da, t)))
}

fn angular(sketch: &Sketch, (a, b): (EntityId, EntityId), radius: f64, px: f64) -> Option<Layout> {
  let (la, lb) = (line_ends(sketch, a)?, line_ends(sketch, b)?);
  let vertex = intersection(la, lb)?;
  let sweep = angle_between(sketch, a, b)?;
  let da = unit(sub(la.1, la.0));
  let start = da.1.atan2(da.0);
  let radius = radius.max(2.0 * px);
  let ray = |angle: f64| {
    let direction = (angle.cos(), angle.sin());
    vec![
      add(vertex, scale(direction, radius)),
      add(vertex, scale(direction, radius + REACH * px)),
    ]
  };
  let middle = start + sweep / 2.0;
  Some(Layout {
    lines: vec![ray(start), ray(start + sweep)],
    arc: Some(ArcSpec {
      center: vertex,
      radius,
      start,
      sweep,
    }),
    label: add(vertex, scale((middle.cos(), middle.sin()), radius + GAP * px)),
  })
}

/// The layout of a dimension with the label offset the user chose (or `default_offset`).
pub fn layout(sketch: &Sketch, dimension: &Dimension, offset: f64, px: f64) -> Option<Layout> {
  match *dimension {
    Dimension::Length { .. } | Dimension::Distance { .. } => Some(linear(linear_ends(sketch, dimension)?, offset, px)),
    Dimension::Radius { circle, .. } => Some(radial(round_center(sketch, circle)?, (offset, false), px)),
    Dimension::Diameter { circle, .. } => Some(radial(round_center(sketch, circle)?, (offset, true), px)),
    Dimension::Angle { a, b, .. } => angular(sketch, (a, b), offset, px),
  }
}

/// The size of the sketch: the diagonal of the box of its points, at least 10 mm.
fn extent(sketch: &Sketch) -> f64 {
  let mut low = (f64::INFINITY, f64::INFINITY);
  let mut high = (f64::NEG_INFINITY, f64::NEG_INFINITY);
  for (id, _) in sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Point { .. }))
  {
    if let Ok(p) = sketch.point(id) {
      low = (low.0.min(p.0), low.1.min(p.1));
      high = (high.0.max(p.0), high.1.max(p.1));
    }
  }
  let size = distance(low, high);
  if size.is_finite() { size.max(10.0) } else { 10.0 }
}

/// Where a label goes when the user did not place it.
pub fn default_offset(sketch: &Sketch, dimension: &Dimension) -> f64 {
  match *dimension {
    Dimension::Length { .. } | Dimension::Distance { .. } => extent(sketch) * 0.08,
    Dimension::Radius { .. } | Dimension::Diameter { .. } => std::f64::consts::FRAC_PI_4,
    Dimension::Angle { a, b, .. } => {
      let long = |id| line_ends(sketch, id).map_or(2.0, |(p, q)| distance(p, q));
      (long(a).min(long(b)) * 0.5).max(1.0)
    }
  }
}

/// The offset that puts the label at the pointer `p`.
pub fn offset_for(sketch: &Sketch, dimension: &Dimension, p: Pt) -> Option<f64> {
  match *dimension {
    Dimension::Length { .. } | Dimension::Distance { .. } => {
      let (from, to) = linear_ends(sketch, dimension)?;
      Some(crate::sketching::geom::dot(sub(p, from), perp(unit(sub(to, from)))))
    }
    Dimension::Radius { circle, .. } | Dimension::Diameter { circle, .. } => {
      let (center, _) = round_center(sketch, circle)?;
      let d = sub(p, center);
      Some(d.1.atan2(d.0))
    }
    Dimension::Angle { a, b, .. } => {
      let vertex = intersection(line_ends(sketch, a)?, line_ends(sketch, b)?)?;
      Some(distance(p, vertex))
    }
  }
}

/// The distance of `p` from the segment `a`-`b`, in pixels.
fn segment_pixels(p: Vec2, a: Vec2, b: Vec2) -> f64 {
  let ab = b - a;
  let squared = ab.length_squared();
  let t = if squared < 1e-12 {
    0.0
  } else {
    ((p - a).dot(ab) / squared).clamp(0.0, 1.0)
  };
  f64::from(p.distance(a + ab * t))
}

impl Layout {
  /// How far (in pixels) `pixel` is from the dimension as it is drawn: from its lines, its arc, or its label (a disc of a few
  /// pixels). `project` gives the pixel of a point of the sketch plane, so this holds in any view of the plane.
  pub fn screen_distance(&self, pixel: Vec2, project: &dyn Fn(Pt) -> Option<Vec2>) -> f64 {
    let polyline = |points: &[Pt]| {
      let screen: Vec<Vec2> = points.iter().filter_map(|p| project(*p)).collect();
      screen
        .windows(2)
        .map(|pair| segment_pixels(pixel, pair[0], pair[1]))
        .fold(f64::INFINITY, f64::min)
    };
    let lines = self.lines.iter().map(|line| polyline(line));
    let arc = self
      .arc
      .iter()
      .map(|arc| polyline(&arc_points(arc.center, arc.radius, arc.start, arc.sweep)));
    let label = project(self.label).map(|at| (f64::from(at.distance(pixel)) - LABEL_HIT).max(0.0));
    lines.chain(arc).chain(label).fold(f64::INFINITY, f64::min)
  }
}
