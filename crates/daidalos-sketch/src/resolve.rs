//! Turns constraints into terms (residual functions bound to parameter indices) and validates their arguments.

use crate::constraint::{Constraint, Dimension, Orientation, Position};
use crate::entity::EntityId;
use crate::error::SketchResult;
use crate::residual::{self as r, LocalFn};
use crate::sketch::{Sketch, finite, require_value, wrong_kind};
use crate::term::Term;

/// Resolves a constraint against the current geometry of the sketch.
pub(crate) fn resolve(sketch: &Sketch, constraint: &Constraint) -> SketchResult<Vec<Term>> {
  match constraint {
    Constraint::Position(position) => position_terms(sketch, position),
    Constraint::Orientation(orientation) => orientation_terms(sketch, orientation),
    Constraint::Dimension(dimension) => dimension_terms(sketch, dimension),
  }
}

/// The two parameter indices of a point.
fn xy(x: usize) -> [usize; 2] {
  [x, x + 1]
}

/// The coordinates of the given points followed by the scalars, the layout the residual functions expect.
fn gather(points: &[usize], scalars: &[usize]) -> Vec<usize> {
  points
    .iter()
    .flat_map(|&x| xy(x))
    .chain(scalars.iter().copied())
    .collect()
}

fn position_terms(sketch: &Sketch, position: &Position) -> SketchResult<Vec<Term>> {
  match *position {
    Position::Coincident { a, b } => coincident(sketch, a, b),
    Position::Concentric { a, b } => concentric(sketch, a, b),
    Position::Midpoint { point, line } => midpoint(sketch, point, line),
    Position::Symmetric { a, b, axis } => symmetric(sketch, a, b, axis),
    Position::Fix { point, x, y } => fix(sketch, point, x, y),
    Position::ArcEnds { arc } => arc_ends(sketch, arc),
  }
}

fn concentric(sketch: &Sketch, a: EntityId, b: EntityId) -> SketchResult<Vec<Term>> {
  let (a, b) = (sketch.center_var(a)?, sketch.center_var(b)?);
  Ok(vec![Term::new(r::coincident, &gather(&[a, b], &[]), 0.0)])
}

fn midpoint(sketch: &Sketch, point: EntityId, line: EntityId) -> SketchResult<Vec<Term>> {
  let p = sketch.point_var(point)?;
  let (a, b) = sketch.line_vars(line)?;
  Ok(vec![Term::new(r::midpoint, &gather(&[p, a, b], &[]), 0.0)])
}

fn symmetric(sketch: &Sketch, a: EntityId, b: EntityId, axis: EntityId) -> SketchResult<Vec<Term>> {
  let (p1, p2) = (sketch.point_var(a)?, sketch.point_var(b)?);
  let (start, end) = sketch.line_vars(axis)?;
  Ok(vec![Term::new(r::symmetric, &gather(&[p1, p2, start, end], &[]), 0.0)])
}

fn fix(sketch: &Sketch, point: EntityId, x: f64, y: f64) -> SketchResult<Vec<Term>> {
  finite(&[x, y])?;
  let p = sketch.point_var(point)?;
  Ok(vec![
    Term::new(r::scaled_by_one, &[p], x),
    Term::new(r::scaled_by_one, &[p + 1], y),
  ])
}

fn arc_ends(sketch: &Sketch, arc: EntityId) -> SketchResult<Vec<Term>> {
  let (center, start, end, radius) = sketch.arc_vars(arc)?;
  Ok(vec![
    Term::new(r::point_on_circle, &gather(&[start, center], &[radius]), 0.0),
    Term::new(r::point_on_circle, &gather(&[end, center], &[radius]), 0.0),
  ])
}

fn coincident(sketch: &Sketch, a: EntityId, b: EntityId) -> SketchResult<Vec<Term>> {
  let (point, other) = if sketch.is_point(a) { (a, b) } else { (b, a) };
  let p = sketch.point_var(point)?;
  if sketch.is_point(other) {
    return Ok(vec![Term::new(
      r::coincident,
      &gather(&[p, sketch.point_var(other)?], &[]),
      0.0,
    )]);
  }
  if sketch.is_line(other) {
    let (start, end) = sketch.line_vars(other)?;
    return Ok(vec![Term::new(r::point_on_line, &gather(&[p, start, end], &[]), 0.0)]);
  }
  let round = sketch.round(other)?;
  Ok(vec![Term::new(
    r::point_on_circle,
    &gather(&[p, round.center], &[round.radius]),
    0.0,
  )])
}

/// The two points a horizontal or vertical constraint relates: a line's end points, or two given points.
fn endpoints(sketch: &Sketch, a: EntityId, b: Option<EntityId>) -> SketchResult<(usize, usize)> {
  match b {
    Some(b) => Ok((sketch.point_var(a)?, sketch.point_var(b)?)),
    None => sketch.line_vars(a),
  }
}

fn line_pair(sketch: &Sketch, a: EntityId, b: EntityId) -> SketchResult<Vec<usize>> {
  let ((a1, a2), (b1, b2)) = (sketch.line_vars(a)?, sketch.line_vars(b)?);
  Ok(gather(&[a1, a2, b1, b2], &[]))
}

fn orientation_terms(sketch: &Sketch, orientation: &Orientation) -> SketchResult<Vec<Term>> {
  let term = match *orientation {
    Orientation::Horizontal { a, b } => aligned(sketch, a, b, 1),
    Orientation::Vertical { a, b } => aligned(sketch, a, b, 0),
    Orientation::Parallel { a, b } => line_pair(sketch, a, b).map(|vars| Term::new(r::parallel, &vars, 0.0)),
    Orientation::Perpendicular { a, b } => line_pair(sketch, a, b).map(|vars| Term::new(r::perpendicular, &vars, 0.0)),
    Orientation::Tangent { a, b } => tangent(sketch, a, b),
    Orientation::Equal { a, b } => equal(sketch, a, b),
  };
  term.map(|term| vec![term])
}

/// Two points share one coordinate: `offset` 1 for the same y (horizontal), 0 for the same x (vertical).
fn aligned(sketch: &Sketch, a: EntityId, b: Option<EntityId>, offset: usize) -> SketchResult<Term> {
  let (p, q) = endpoints(sketch, a, b)?;
  Ok(Term::new(r::difference, &[p + offset, q + offset], 0.0))
}

fn tangent(sketch: &Sketch, a: EntityId, b: EntityId) -> SketchResult<Term> {
  let (line, circle) = if sketch.is_line(b) { (b, a) } else { (a, b) };
  let round = sketch.round(circle)?;
  if sketch.is_line(line) {
    let (start, end) = sketch.line_vars(line)?;
    return Ok(Term::new(
      r::tangent_line_circle,
      &gather(&[round.center, start, end], &[round.radius]),
      0.0,
    ));
  }
  let other = sketch.round(line)?;
  let params = sketch.params();
  let distance =
    (params[other.center] - params[round.center]).hypot(params[other.center + 1] - params[round.center + 1]);
  let internal = distance < params[round.radius].max(params[other.radius]);
  let func = if internal {
    r::tangent_circles_internal
  } else {
    r::tangent_circles_external
  };
  Ok(Term::new(
    func,
    &gather(&[round.center, other.center], &[round.radius, other.radius]),
    0.0,
  ))
}

fn equal(sketch: &Sketch, a: EntityId, b: EntityId) -> SketchResult<Term> {
  if sketch.is_line(a) {
    return Ok(Term::new(r::equal_length, &line_pair(sketch, a, b)?, 0.0));
  }
  let (first, second) = (sketch.round(a)?, sketch.round(b)?);
  Ok(Term::new(r::difference, &[first.radius, second.radius], 0.0))
}

fn dimension_terms(sketch: &Sketch, dimension: &Dimension) -> SketchResult<Vec<Term>> {
  let term = match *dimension {
    Dimension::Length { line, value } => length(sketch, line, value),
    Dimension::Distance { a, b, value } => distance(sketch, a, b, value),
    Dimension::Radius { circle, value } => radial(sketch, circle, value, r::scaled_by_one),
    Dimension::Diameter { circle, value } => radial(sketch, circle, value, r::scaled_by_two),
    Dimension::Angle { a, b, value } => angle(sketch, a, b, value),
  };
  term.map(|term| vec![term])
}

fn length(sketch: &Sketch, line: EntityId, value: f64) -> SketchResult<Term> {
  require_value(value, "length", false)?;
  let (a, b) = sketch.line_vars(line)?;
  Ok(Term::new(r::distance, &gather(&[a, b], &[]), value))
}

/// Radius or diameter: `func` relates the radius to the value.
fn radial(sketch: &Sketch, circle: EntityId, value: f64, func: LocalFn) -> SketchResult<Term> {
  require_value(value, "radius or diameter", false)?;
  Ok(Term::new(func, &[sketch.round(circle)?.radius], value))
}

fn angle(sketch: &Sketch, a: EntityId, b: EntityId, value: f64) -> SketchResult<Term> {
  finite(&[value])?;
  Ok(Term::new(r::angle, &line_pair(sketch, a, b)?, value))
}

fn distance(sketch: &Sketch, a: EntityId, b: EntityId, value: f64) -> SketchResult<Term> {
  require_value(value, "distance", true)?;
  let p = sketch.point_var(a)?;
  if sketch.is_line(b) {
    let (start, end) = sketch.line_vars(b)?;
    return Ok(Term::new(r::point_line_distance, &gather(&[p, start, end], &[]), value));
  }
  if !sketch.is_point(b) {
    return Err(wrong_kind(b, "a point or a line"));
  }
  Ok(Term::new(r::distance, &gather(&[p, sketch.point_var(b)?], &[]), value))
}
