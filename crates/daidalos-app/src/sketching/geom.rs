//! Plane geometry for the sketch tools (pure): vector helpers on `(f64, f64)`, circles through points, angles,
//! sampling of every kind of entity into polylines (for drawing and for distances), and the distance of a point from
//! an entity (for picking).

use std::f64::consts::TAU;

use daidalos_sketch::{EntityId, EntityKind, Sketch, SplineKind};

pub type Pt = (f64, f64);

/// Segments of a full circle or ellipse when it is drawn.
pub const FULL_TURN_SEGMENTS: usize = 96;
/// Segments between two fit points or per span of a control polygon.
const SPLINE_SEGMENTS: usize = 16;

pub fn sub(a: Pt, b: Pt) -> Pt {
  (a.0 - b.0, a.1 - b.1)
}

pub fn add(a: Pt, b: Pt) -> Pt {
  (a.0 + b.0, a.1 + b.1)
}

pub fn scale(a: Pt, factor: f64) -> Pt {
  (a.0 * factor, a.1 * factor)
}

pub fn dot(a: Pt, b: Pt) -> f64 {
  a.0 * b.0 + a.1 * b.1
}

/// The z component of the cross product: positive when `b` is counter-clockwise from `a`.
pub fn cross(a: Pt, b: Pt) -> f64 {
  a.0 * b.1 - a.1 * b.0
}

pub fn length(a: Pt) -> f64 {
  a.0.hypot(a.1)
}

pub fn distance(a: Pt, b: Pt) -> f64 {
  length(sub(a, b))
}

/// The unit vector, or the x axis for a zero vector.
pub fn unit(a: Pt) -> Pt {
  let l = length(a);
  if l < 1e-12 { (1.0, 0.0) } else { scale(a, 1.0 / l) }
}

/// `a` turned a quarter counter-clockwise.
pub fn perp(a: Pt) -> Pt {
  (-a.1, a.0)
}

/// The angle of `p` seen from `center`, in radians.
pub fn angle_of(center: Pt, p: Pt) -> f64 {
  let d = sub(p, center);
  d.1.atan2(d.0)
}

pub fn on_circle(center: Pt, radius: f64, angle: f64) -> Pt {
  (center.0 + radius * angle.cos(), center.1 + radius * angle.sin())
}

/// The counter-clockwise angle from `from` to `to`, in `[0, 2 pi)`.
pub fn ccw_sweep(from: f64, to: f64) -> f64 {
  (to - from).rem_euclid(TAU)
}

/// Centre and radius of the circle through three points; `None` when they are (nearly) on a line.
pub fn circumcircle(a: Pt, b: Pt, c: Pt) -> Option<(Pt, f64)> {
  let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
  let scale_of_input = distance(a, b).max(distance(b, c)).max(distance(a, c));
  if d.abs() < 1e-9 * scale_of_input * scale_of_input.max(1.0) {
    return None;
  }
  let (a2, b2, c2) = (dot(a, a), dot(b, b), dot(c, c));
  let ux = (a2 * (b.1 - c.1) + b2 * (c.1 - a.1) + c2 * (a.1 - b.1)) / d;
  let uy = (a2 * (c.0 - b.0) + b2 * (a.0 - c.0) + c2 * (b.0 - a.0)) / d;
  let center = (ux, uy);
  Some((center, distance(center, a)))
}

/// Points along an arc from `start` angle, sweeping `sweep` radians (negative is clockwise).
pub fn arc_points(center: Pt, radius: f64, start: f64, sweep: f64) -> Vec<Pt> {
  let steps = ((sweep.abs() / TAU) * FULL_TURN_SEGMENTS as f64).ceil().max(2.0) as usize;
  (0..=steps)
    .map(|step| on_circle(center, radius, start + sweep * step as f64 / steps as f64))
    .collect()
}

/// The shortest distance from `p` to the segment `a`-`b`.
pub fn segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
  let ab = sub(b, a);
  let squared = dot(ab, ab);
  if squared < 1e-18 {
    return distance(p, a);
  }
  let t = (dot(sub(p, a), ab) / squared).clamp(0.0, 1.0);
  distance(p, add(a, scale(ab, t)))
}

/// The shortest distance from `p` to a polyline.
pub fn polyline_distance(p: Pt, points: &[Pt]) -> f64 {
  points
    .windows(2)
    .map(|pair| segment_distance(p, pair[0], pair[1]))
    .fold(f64::INFINITY, f64::min)
}

/// The shape of a round entity as the sketch stores it.
pub struct Round {
  pub center: Pt,
  pub radius: f64,
  /// Start angle and counter-clockwise sweep; a circle sweeps a full turn.
  pub start: f64,
  pub sweep: f64,
}

fn arc_round(sketch: &Sketch, id: EntityId) -> Option<Round> {
  let EntityKind::Arc { center, start, end, .. } = sketch.entity(id).ok()?.kind else {
    return None;
  };
  let (c, s, e) = (
    sketch.point(center).ok()?,
    sketch.point(start).ok()?,
    sketch.point(end).ok()?,
  );
  let start_angle = angle_of(c, s);
  let sweep = ccw_sweep(start_angle, angle_of(c, e));
  Some(Round {
    center: c,
    radius: sketch.radius(id).ok()?,
    start: start_angle,
    sweep: if sweep < 1e-9 { TAU } else { sweep },
  })
}

/// The centre, radius and span of a circle or an arc; `None` for any other entity.
pub fn round(sketch: &Sketch, id: EntityId) -> Option<Round> {
  let entity = sketch.entity(id).ok()?;
  match entity.kind {
    EntityKind::Arc { .. } => arc_round(sketch, id),
    EntityKind::Circle { center, .. } => Some(Round {
      center: sketch.point(center).ok()?,
      radius: sketch.radius(id).ok()?,
      start: 0.0,
      sweep: TAU,
    }),
    _ => None,
  }
}

fn ellipse_points(sketch: &Sketch, id: EntityId) -> Option<Vec<Pt>> {
  let EntityKind::Ellipse { center, major, minor } = sketch.entity(id).ok()?.kind else {
    return None;
  };
  let (c, m) = (sketch.point(center).ok()?, sketch.point(major).ok()?);
  Some(ellipse_ring(c, m, *sketch.params().get(minor)?))
}

/// The outline of an ellipse around `center` whose major axis ends at `major`, with the half minor axis `minor`.
pub fn ellipse_ring(center: Pt, major: Pt, minor: f64) -> Vec<Pt> {
  let axis = sub(major, center);
  let (a, u) = (length(axis), unit(axis));
  let v = perp(u);
  (0..=FULL_TURN_SEGMENTS)
    .map(|step| {
      let t = TAU * step as f64 / FULL_TURN_SEGMENTS as f64;
      add(center, add(scale(u, a * t.cos()), scale(v, minor * t.sin())))
    })
    .collect()
}

/// A centripetal Catmull-Rom curve through the points (a drawing approximation of a fit-point spline).
fn fit_curve(points: &[Pt]) -> Vec<Pt> {
  let n = points.len();
  let mut out = Vec::new();
  for index in 0..n.saturating_sub(1) {
    let p1 = points[index];
    let p2 = points[index + 1];
    let p0 = if index == 0 {
      sub(scale(p1, 2.0), p2)
    } else {
      points[index - 1]
    };
    let p3 = if index + 2 >= n {
      sub(scale(p2, 2.0), p1)
    } else {
      points[index + 2]
    };
    for step in 0..SPLINE_SEGMENTS {
      let t = step as f64 / SPLINE_SEGMENTS as f64;
      out.push(catmull_rom([p0, p1, p2, p3], t));
    }
  }
  if let Some(last) = points.last() {
    out.push(*last);
  }
  out
}

fn catmull_rom([p0, p1, p2, p3]: [Pt; 4], t: f64) -> Pt {
  let (t2, t3) = (t * t, t * t * t);
  let term = |a: f64, b: f64, c: f64, d: f64| {
    0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3)
  };
  (term(p0.0, p1.0, p2.0, p3.0), term(p0.1, p1.1, p2.1, p3.1))
}

/// A clamped uniform B-spline of `degree` over the control points (Cox-de Boor).
fn control_curve(points: &[Pt], degree: usize) -> Vec<Pt> {
  let n = points.len();
  if n <= degree {
    return points.to_vec();
  }
  let mut knots = vec![0.0; degree + 1];
  knots.extend((1..n - degree).map(|index| index as f64));
  knots.extend(vec![(n - degree) as f64; degree + 1]);
  let end = (n - degree) as f64;
  let steps = (n - degree) * SPLINE_SEGMENTS;
  (0..=steps)
    .map(|step| {
      let t = (end * step as f64 / steps as f64).min(end - 1e-9);
      de_boor(points, &knots, degree, t)
    })
    .collect()
}

fn de_boor(points: &[Pt], knots: &[f64], degree: usize, t: f64) -> Pt {
  let span = (degree..points.len()).rev().find(|&k| knots[k] <= t).unwrap_or(degree);
  let mut d: Vec<Pt> = (0..=degree).map(|j| points[j + span - degree]).collect();
  for r in 1..=degree {
    for j in (r..=degree).rev() {
      let (left, right) = (knots[j + span - degree], knots[j + 1 + span - r]);
      let alpha = if right > left { (t - left) / (right - left) } else { 0.0 };
      d[j] = add(scale(d[j - 1], 1.0 - alpha), scale(d[j], alpha));
    }
  }
  d[degree]
}

fn spline_points(sketch: &Sketch, id: EntityId) -> Option<Vec<Pt>> {
  let EntityKind::Spline { kind, points, degree } = &sketch.entity(id).ok()?.kind else {
    return None;
  };
  let coordinates: Vec<Pt> = points.iter().filter_map(|point| sketch.point(*point).ok()).collect();
  Some(match kind {
    SplineKind::Fit => fit_curve(&coordinates),
    SplineKind::Control => control_curve(&coordinates, *degree),
  })
}

/// The entity as a polyline: a line has two points, a circle a closed ring, an arc its points, a point itself.
pub fn sample(sketch: &Sketch, id: EntityId) -> Vec<Pt> {
  let Ok(entity) = sketch.entity(id) else {
    return Vec::new();
  };
  match &entity.kind {
    EntityKind::Point { .. } => sketch.point(id).map(|p| vec![p]).unwrap_or_default(),
    EntityKind::Line { a, b } => [a, b].iter().filter_map(|point| sketch.point(**point).ok()).collect(),
    EntityKind::Circle { .. } | EntityKind::Arc { .. } => round(sketch, id)
      .map(|r| arc_points(r.center, r.radius, r.start, r.sweep))
      .unwrap_or_default(),
    EntityKind::Ellipse { .. } => ellipse_points(sketch, id).unwrap_or_default(),
    EntityKind::Spline { .. } => spline_points(sketch, id).unwrap_or_default(),
  }
}

/// The distance of `p` from the entity (from its curve, not its inside).
pub fn entity_distance(sketch: &Sketch, id: EntityId, p: Pt) -> f64 {
  let Ok(entity) = sketch.entity(id) else {
    return f64::INFINITY;
  };
  match &entity.kind {
    EntityKind::Point { .. } => sketch.point(id).map_or(f64::INFINITY, |at| distance(p, at)),
    EntityKind::Circle { .. } => round(sketch, id).map_or(f64::INFINITY, |r| (distance(p, r.center) - r.radius).abs()),
    EntityKind::Arc { .. } => round(sketch, id).map_or(f64::INFINITY, |r| arc_distance(&r, p)),
    _ => polyline_distance(p, &sample(sketch, id)),
  }
}

fn arc_distance(arc: &Round, p: Pt) -> f64 {
  let inside = ccw_sweep(arc.start, angle_of(arc.center, p)) <= arc.sweep;
  if inside {
    return (distance(p, arc.center) - arc.radius).abs();
  }
  let ends = [arc.start, arc.start + arc.sweep].map(|angle| on_circle(arc.center, arc.radius, angle));
  distance(p, ends[0]).min(distance(p, ends[1]))
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::f64::consts::{FRAC_PI_2, PI};

  fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
  }

  #[test]
  fn a_circle_through_three_points_is_found_and_a_line_is_refused() {
    let (center, radius) = circumcircle((5.0, 0.0), (0.0, 5.0), (-5.0, 0.0)).unwrap();
    assert!(near(center.0, 0.0) && near(center.1, 0.0) && near(radius, 5.0));
    assert!(circumcircle((0.0, 0.0), (1.0, 1.0), (2.0, 2.0)).is_none());
    assert!(circumcircle((0.0, 0.0), (0.0, 0.0), (1.0, 0.0)).is_none());
  }

  #[test]
  fn sweeps_wrap_counter_clockwise() {
    assert!(near(ccw_sweep(0.0, FRAC_PI_2), FRAC_PI_2));
    assert!(near(ccw_sweep(FRAC_PI_2, 0.0), 3.0 * FRAC_PI_2));
    assert!(near(angle_of((1.0, 1.0), (0.0, 1.0)), PI.copysign(1.0)));
  }

  #[test]
  fn distances_to_segments_and_polylines() {
    assert!(near(segment_distance((5.0, 3.0), (0.0, 0.0), (10.0, 0.0)), 3.0));
    assert!(near(segment_distance((-3.0, 4.0), (0.0, 0.0), (10.0, 0.0)), 5.0));
    let line = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
    assert!(near(polyline_distance((9.0, 5.0), &line), 1.0));
  }

  fn sketch_with_everything() -> (Sketch, Vec<EntityId>) {
    let mut sketch = Sketch::new();
    let (a, b) = (
      sketch.add_point(0.0, 0.0).unwrap(),
      sketch.add_point(10.0, 0.0).unwrap(),
    );
    let line = sketch.add_line(a, b).unwrap();
    let center = sketch.add_point(0.0, 20.0).unwrap();
    let circle = sketch.add_circle(center, 5.0).unwrap();
    let (s, e) = (
      sketch.add_point(5.0, 20.0).unwrap(),
      sketch.add_point(0.0, 25.0).unwrap(),
    );
    let arc = sketch.add_arc(center, s, e).unwrap();
    let major = sketch.add_point(30.0, 0.0).unwrap();
    let ellipse_center = sketch.add_point(20.0, 0.0).unwrap();
    let ellipse = sketch.add_ellipse(ellipse_center, major, 5.0).unwrap();
    (sketch, vec![line, circle, arc, ellipse])
  }

  #[test]
  fn entities_are_sampled_and_measured() {
    let (sketch, ids) = sketch_with_everything();
    let [line, circle, arc, ellipse] = [ids[0], ids[1], ids[2], ids[3]];
    assert_eq!(sample(&sketch, line).len(), 2);
    let ring = sample(&sketch, circle);
    assert!(near(ring[0].0, ring[ring.len() - 1].0));
    assert!(ring.iter().all(|p| near(distance(*p, (0.0, 20.0)), 5.0)));
    let quarter = sample(&sketch, arc);
    assert!(near(quarter[0].0, 5.0) && near(quarter[0].1, 20.0));
    let last = quarter.last().unwrap();
    assert!(near(last.0, 0.0) && near(last.1, 25.0));
    assert!(!sample(&sketch, ellipse).is_empty());
    assert!(sample(&sketch, ellipse).iter().all(|p| p.0 >= 9.99 && p.0 <= 30.01));
    assert!(near(entity_distance(&sketch, line, (5.0, 2.0)), 2.0));
    assert!(near(entity_distance(&sketch, circle, (0.0, 28.0)), 3.0));
    assert!(near(entity_distance(&sketch, arc, (0.0, 28.0)), 3.0));
    // Beside the arc's span the nearest part is an end.
    assert!(near(
      entity_distance(&sketch, arc, (0.0, 15.0)),
      (25.0f64 + 25.0).sqrt()
    ));
    assert!(entity_distance(&sketch, ellipse, (25.0, 4.33)) < 0.1);
  }

  #[test]
  fn splines_are_drawn_through_their_fit_points_and_inside_their_control_polygon() {
    let mut sketch = Sketch::new();
    let ids: Vec<EntityId> = [(0.0, 0.0), (10.0, 10.0), (20.0, -5.0), (30.0, 0.0)]
      .iter()
      .map(|p| sketch.add_point(p.0, p.1).unwrap())
      .collect();
    let fit = sketch.add_spline(SplineKind::Fit, &ids, 3).unwrap();
    let control = sketch.add_spline(SplineKind::Control, &ids, 3).unwrap();
    let curve = sample(&sketch, fit);
    for point in [(0.0, 0.0), (10.0, 10.0), (20.0, -5.0), (30.0, 0.0)] {
      assert!(polyline_distance(point, &curve) < 1e-9, "{point:?}");
    }
    let basis = sample(&sketch, control);
    assert!(basis[0].0.abs() < 1e-6 && (basis.last().unwrap().0 - 30.0).abs() < 1e-6);
    assert!(basis.iter().all(|p| p.1 <= 10.0 + 1e-9 && p.1 >= -5.0 - 1e-9));
  }
}
