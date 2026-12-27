//! Projecting the edges of bodies into the plane of a sketch (FR-3, AC-3.7). The edge is found again by its stable
//! reference on every rebuild, so the projected curves follow the body; a vanished edge fails the sketch step with the
//! reason.
//!
//! A straight edge becomes a line, a circle or arc that lies parallel to the plane a circle or arc, and any other
//! curve (a tilted circle, a spline) a chain of short lines through its tessellation (0.01 mm deviation).

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use daidalos_kernel::{EdgeInfo, Plane, Shape};
use daidalos_sketch::ProjectedCurve;

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};

type Pt = (f64, f64);

/// How far (mm) the tessellation of a curve may be from the curve.
const DEVIATION: f64 = 0.01;
/// The largest angle (radians) between neighbouring segments of a tessellated curve.
const ANGLE: f64 = 0.05;
/// Shorter than this (mm) is a point.
const MIN_LENGTH: f64 = 1e-6;

/// Where a point of space is in the plane: x along `x_dir`, y along `normal x x_dir`.
fn to_plane(plane: &Plane, p: [f64; 3]) -> Pt {
  let rel = [p[0] - plane.origin[0], p[1] - plane.origin[1], p[2] - plane.origin[2]];
  let n = plane.normal;
  let y = [
    n[1] * plane.x_dir[2] - n[2] * plane.x_dir[1],
    n[2] * plane.x_dir[0] - n[0] * plane.x_dir[2],
    n[0] * plane.x_dir[1] - n[1] * plane.x_dir[0],
  ];
  let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  (dot(rel, plane.x_dir), dot(rel, y))
}

fn distance(a: Pt, b: Pt) -> f64 {
  (a.0 - b.0).hypot(a.1 - b.1)
}

fn distance3(a: [f64; 3], b: [f64; 3]) -> f64 {
  ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn angle(center: Pt, p: Pt) -> f64 {
  (p.1 - center.1).atan2(p.0 - center.0)
}

/// The circle through three points; `None` when they are on a line.
fn circumcircle(a: Pt, b: Pt, c: Pt) -> Option<(Pt, f64)> {
  let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
  if d.abs() < 1e-12 {
    return None;
  }
  let (a2, b2, c2) = (a.0 * a.0 + a.1 * a.1, b.0 * b.0 + b.1 * b.1, c.0 * c.0 + c.1 * c.1);
  let x = (a2 * (b.1 - c.1) + b2 * (c.1 - a.1) + c2 * (a.1 - b.1)) / d;
  let y = (a2 * (c.0 - b.0) + b2 * (a.0 - c.0) + c2 * (b.0 - a.0)) / d;
  Some(((x, y), distance((x, y), a)))
}

/// A line, or a point when the edge is seen end on.
fn line_or_point(a: Pt, b: Pt) -> ProjectedCurve {
  if distance(a, b) < MIN_LENGTH {
    ProjectedCurve::Point(a)
  } else {
    ProjectedCurve::Line { a, b }
  }
}

/// The total turn (radians, signed) of a polyline around `center`.
fn total_turn(center: Pt, polyline: &[Pt]) -> f64 {
  polyline
    .windows(2)
    .map(|pair| {
      let step = angle(center, pair[1]) - angle(center, pair[0]);
      (step + PI).rem_euclid(TAU) - PI
    })
    .sum()
}

/// A circle or arc through the polyline, when every point of it lies on the circle of the three exact points.
fn circular(info: &EdgeInfo, plane: &Plane, polyline: &[Pt]) -> Option<ProjectedCurve> {
  let (start, end) = (to_plane(plane, info.start), to_plane(plane, info.end));
  let closed = distance3(info.start, info.end) < 1e-7 * info.length.max(1.0);
  let (center, radius) = if closed {
    let center = to_plane(plane, info.centroid);
    (center, distance(center, start))
  } else {
    circumcircle(start, to_plane(plane, info.midpoint), end)?
  };
  let tolerance = 1e-3 + 1e-5 * radius;
  if radius < MIN_LENGTH
    || polyline
      .iter()
      .any(|p| (distance(*p, center) - radius).abs() > tolerance)
  {
    return None;
  }
  if closed {
    return Some(ProjectedCurve::Circle { center, radius });
  }
  let (from, to) = (angle(center, start), angle(center, end));
  Some(if total_turn(center, polyline) >= 0.0 {
    ProjectedCurve::Arc {
      center,
      radius,
      start_angle: from,
      sweep: (to - from).rem_euclid(TAU),
    }
  } else {
    ProjectedCurve::Arc {
      center,
      radius,
      start_angle: to,
      sweep: (from - to).rem_euclid(TAU),
    }
  })
}

/// The two extreme points of a polyline when all of it lies on one line (a circle seen edge on goes there and back).
fn straight(polyline: &[Pt]) -> Option<(Pt, Pt)> {
  let far = |from: Pt| {
    polyline
      .iter()
      .copied()
      .max_by(|a, b| distance(from, *a).total_cmp(&distance(from, *b)))
  };
  let a = far(polyline[0])?;
  let b = far(a)?;
  let length = distance(a, b);
  if length < MIN_LENGTH {
    return None;
  }
  let off_line = |p: &Pt| ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)).abs() / length;
  polyline.iter().all(|p| off_line(p) <= 1e-3).then_some((a, b))
}

/// A chain of lines through the polyline, without zero-length pieces; one line when it is straight.
fn chain(polyline: &[Pt]) -> Vec<ProjectedCurve> {
  if let Some((a, b)) = straight(polyline) {
    return vec![ProjectedCurve::Line { a, b }];
  }
  let mut curves = Vec::new();
  let mut last = polyline[0];
  for &next in &polyline[1..] {
    if distance(last, next) >= MIN_LENGTH {
      curves.push(ProjectedCurve::Line { a: last, b: next });
      last = next;
    }
  }
  if curves.is_empty() {
    curves.push(ProjectedCurve::Point(last));
  }
  curves
}

/// Projects edges onto one plane; the tessellation of a body is made once per rebuild of the step.
pub struct Projector<'a, 'b> {
  cx: &'a Exec<'b>,
  plane: Plane,
  polylines: HashMap<usize, Vec<Vec<[f32; 3]>>>,
}

impl<'a, 'b> Projector<'a, 'b> {
  pub fn new(cx: &'a Exec<'b>, plane: Plane) -> Self {
    Self {
      cx,
      plane,
      polylines: HashMap::new(),
    }
  }

  /// The curves an edge becomes in the plane; the error says which edge could not be found and why.
  pub fn project(
    &mut self,
    number: usize,
    located: StepResult<(Arc<Shape>, usize)>,
  ) -> StepResult<Vec<ProjectedCurve>> {
    let (shape, index) = located.map_err(|error| error.context(&format!("projected edge {}", number + 1)))?;
    let info = self.cx.kernel.edge_info(&shape, index)?;
    if info.degenerate {
      return Ok(vec![ProjectedCurve::Point(to_plane(&self.plane, info.start))]);
    }
    if distance3(info.start, info.end) >= info.length * (1.0 - 1e-9) {
      let (a, b) = (to_plane(&self.plane, info.start), to_plane(&self.plane, info.end));
      return Ok(vec![line_or_point(a, b)]);
    }
    let polyline = self.polyline(&shape, index)?;
    Ok(circular(&info, &self.plane, &polyline).map_or_else(|| chain(&polyline), |curve| vec![curve]))
  }

  /// The tessellation of the edge in plane coordinates.
  fn polyline(&mut self, shape: &Arc<Shape>, index: usize) -> StepResult<Vec<Pt>> {
    let key = Arc::as_ptr(shape) as usize;
    if !self.polylines.contains_key(&key) {
      let mesh = self.cx.kernel.mesh_with(shape, DEVIATION, ANGLE)?;
      self.polylines.insert(key, mesh.edge_polylines);
    }
    let points = self.polylines.get(&key).and_then(|all| all.get(index));
    let points = points.filter(|points| points.len() >= 2);
    let points = points.ok_or_else(|| StepError::failed(format!("projected edge {} has no curve", index + 1)))?;
    Ok(
      points
        .iter()
        .map(|p| to_plane(&self.plane, [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]))
        .collect(),
    )
  }
}
