//! Points along a path of sketch curves (for patterns along a path).

use daidalos_kernel::{Plane, ProfileCurve};

use super::super::datum::lift;
use super::super::error::{StepError, StepResult};

type Point = [f64; 2];

/// One curve of the path, walked forwards or backwards.
struct Segment {
  curve: ProfileCurve,
  reversed: bool,
  length: f64,
}

fn arc_point(center: Point, radius: f64, angle: f64) -> Point {
  [center[0] + radius * angle.cos(), center[1] + radius * angle.sin()]
}

fn length(curve: &ProfileCurve) -> StepResult<f64> {
  match curve {
    ProfileCurve::Line { start, end } => Ok((end[0] - start[0]).hypot(end[1] - start[1])),
    ProfileCurve::Circle { radius, .. } => Ok(std::f64::consts::TAU * radius),
    ProfileCurve::Arc {
      radius,
      start_angle,
      end_angle,
      ..
    } => Ok(radius * (end_angle - start_angle)),
    _ => Err(StepError::failed(
      "a pattern path can only hold lines, circles and arcs",
    )),
  }
}

/// Where the curve starts and ends when walked forwards.
fn ends(curve: &ProfileCurve) -> (Point, Point) {
  match *curve {
    ProfileCurve::Line { start, end } => (start, end),
    ProfileCurve::Circle { center, radius } => (arc_point(center, radius, 0.0), arc_point(center, radius, 0.0)),
    ProfileCurve::Arc {
      center,
      radius,
      start_angle,
      end_angle,
    } => (
      arc_point(center, radius, start_angle),
      arc_point(center, radius, end_angle),
    ),
    _ => ([0.0; 2], [0.0; 2]),
  }
}

fn gap(a: Point, b: Point) -> f64 {
  (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Whether `curve` should be walked backwards so it starts where `from` is (or ends nearest to `towards`).
fn should_reverse(curve: &ProfileCurve, from: Option<Point>, towards: Option<&ProfileCurve>) -> bool {
  let (start, end) = ends(curve);
  match (from, towards) {
    (Some(from), _) => gap(from, end) < gap(from, start),
    (None, Some(next)) => {
      let (next_start, next_end) = ends(next);
      let near = |point: Point| gap(point, next_start).min(gap(point, next_end));
      near(start) < near(end)
    }
    (None, None) => false,
  }
}

fn segments(curves: &[ProfileCurve]) -> StepResult<Vec<Segment>> {
  let mut segments: Vec<Segment> = Vec::with_capacity(curves.len());
  for (index, curve) in curves.iter().enumerate() {
    let from = segments.last().map(walked_end);
    let reversed = should_reverse(curve, from, curves.get(index + 1));
    segments.push(Segment {
      curve: curve.clone(),
      reversed,
      length: length(curve)?,
    });
  }
  Ok(segments)
}

fn walked_end(segment: &Segment) -> Point {
  let (start, end) = ends(&segment.curve);
  if segment.reversed { start } else { end }
}

/// The point `distance` along the curve, walked in the direction of the segment.
fn point_at(segment: &Segment, distance: f64) -> Point {
  let along = if segment.reversed {
    segment.length - distance
  } else {
    distance
  };
  match segment.curve {
    ProfileCurve::Line { start, end } => {
      let t = if segment.length > 0.0 {
        along / segment.length
      } else {
        0.0
      };
      [start[0] + (end[0] - start[0]) * t, start[1] + (end[1] - start[1]) * t]
    }
    ProfileCurve::Circle { center, radius } => arc_point(center, radius, along / radius),
    ProfileCurve::Arc {
      center,
      radius,
      start_angle,
      ..
    } => arc_point(center, radius, start_angle + along / radius),
    _ => ends(&segment.curve).0,
  }
}

fn locate(segments: &[Segment], mut distance: f64) -> Point {
  for segment in segments {
    if distance <= segment.length {
      return point_at(segment, distance.max(0.0));
    }
    distance -= segment.length;
  }
  segments.last().map_or([0.0; 2], |last| point_at(last, last.length))
}

/// `count` points spread evenly over `span` mm of the path (the whole path when `None`), the first at its start.
pub fn sample(plane: &Plane, curves: &[ProfileCurve], count: usize, span: Option<f64>) -> StepResult<Vec<[f64; 3]>> {
  let segments = segments(curves)?;
  let total: f64 = segments.iter().map(|segment| segment.length).sum();
  let span = span.unwrap_or(total).clamp(0.0, total);
  let step = if count > 1 { span / (count - 1) as f64 } else { 0.0 };
  Ok(
    (0..count)
      .map(|index| {
        let point = locate(&segments, step * index as f64);
        lift(plane, point[0], point[1])
      })
      .collect(),
  )
}
