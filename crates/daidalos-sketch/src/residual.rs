//! Residual functions with analytic Jacobians. Every function takes the local values of its unknowns (points first as
//! x/y pairs, then scalars such as radii; the layout is documented per function) and the value of the dimension, and
//! returns at most two residuals with their partial derivatives with respect to the local values.
//!
//! Residuals are measured in millimetres (or radians for angles) and their partials stay of order one at any sketch
//! size, so one absolute tolerance and one damping fit sketches of any size. Degenerate input
//! (zero-length lines, coincident points) never produces NaN: lengths are clamped, and where a direction is undefined
//! the derivative uses the x axis.

use std::f64::consts::{PI, TAU};

/// The most unknowns one residual function reads.
pub(crate) const MAX_VARS: usize = 8;
/// The most residuals one function returns.
pub(crate) const MAX_ROWS: usize = 2;

const LENGTH_EPS: f64 = 1e-12;
const LENGTH2_EPS: f64 = 1e-18;

/// Signature shared by all residual functions.
pub(crate) type LocalFn = fn(&[f64; MAX_VARS], f64) -> Local;

/// Residuals and their Jacobian rows (dense over the local values).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Local {
  pub res: [f64; MAX_ROWS],
  pub rows: usize,
  pub jac: [[f64; MAX_VARS]; MAX_ROWS],
}

impl Local {
  fn push(mut self, residual: f64, gradient: &[(usize, f64)]) -> Self {
    self.res[self.rows] = residual;
    for &(index, partial) in gradient {
      self.jac[self.rows][index] += partial;
    }
    self.rows += 1;
    self
  }
}

fn indexed<const N: usize>(values: [f64; N]) -> [(usize, f64); N] {
  std::array::from_fn(|i| (i, values[i]))
}

/// Length and unit direction of `(dx, dy)`; the x axis when the vector is (nearly) zero.
fn unit(dx: f64, dy: f64) -> (f64, f64, f64) {
  let length = dx.hypot(dy);
  if length < LENGTH_EPS {
    (length, 1.0, 0.0)
  } else {
    (length, dx / length, dy / length)
  }
}

/// Maps an angle difference to [-pi, pi).
fn wrap(angle: f64) -> f64 {
  (angle + PI).rem_euclid(TAU) - PI
}

/// `[x1, y1, x2, y2]`: both points are equal.
pub(crate) fn coincident(v: &[f64; MAX_VARS], _value: f64) -> Local {
  Local::default()
    .push(v[0] - v[2], &[(0, 1.0), (2, -1.0)])
    .push(v[1] - v[3], &[(1, 1.0), (3, -1.0)])
}

/// `[a, b]`: two scalars are equal (same y of two points, same x, same radius).
pub(crate) fn difference(v: &[f64; MAX_VARS], _value: f64) -> Local {
  Local::default().push(v[0] - v[1], &[(0, 1.0), (1, -1.0)])
}

/// `[a]`: the scalar equals the value (fixed coordinate, radius).
pub(crate) fn scaled_by_one(v: &[f64; MAX_VARS], value: f64) -> Local {
  Local::default().push(v[0] - value, &[(0, 1.0)])
}

/// `[a]`: twice the scalar equals the value (diameter).
pub(crate) fn scaled_by_two(v: &[f64; MAX_VARS], value: f64) -> Local {
  Local::default().push(2.0 * v[0] - value, &[(0, 2.0)])
}

/// Direction vectors of the two lines `[a1, a2, b1, b2]` (points as x/y pairs).
fn directions(v: &[f64; MAX_VARS]) -> [f64; 4] {
  [v[2] - v[0], v[3] - v[1], v[6] - v[4], v[7] - v[5]]
}

/// Chain rule from the four direction components to the eight point coordinates.
fn direction_gradient(p: [f64; 4]) -> [(usize, f64); 8] {
  [
    (0, -p[0]),
    (2, p[0]),
    (1, -p[1]),
    (3, p[1]),
    (4, -p[2]),
    (6, p[2]),
    (5, -p[3]),
    (7, p[3]),
  ]
}

/// Cross product of the directions and its partials with respect to them.
fn cross_parts(d: [f64; 4]) -> (f64, [f64; 4]) {
  (d[0] * d[3] - d[1] * d[2], [d[3], -d[2], -d[1], d[0]])
}

/// Dot product of the directions and its partials with respect to them.
fn dot_parts(d: [f64; 4]) -> (f64, [f64; 4]) {
  (d[0] * d[2] + d[1] * d[3], [d[2], d[3], d[0], d[1]])
}

/// Length of `(dx, dy)` and its gradient (zero for a degenerate vector, where the length has no direction).
fn length_slope(dx: f64, dy: f64) -> (f64, [f64; 2]) {
  let length = dx.hypot(dy);
  if length < LENGTH_EPS {
    (length, [0.0, 0.0])
  } else {
    (length, [dx / length, dy / length])
  }
}

/// `q / length` with partials; `length` is clamped, and its gradient ignored while clamped.
fn quotient<const N: usize>(q: f64, dq: [f64; N], length: f64, dlength: [f64; N]) -> (f64, [f64; N]) {
  if length < LENGTH_EPS {
    return (q / LENGTH_EPS, dq.map(|partial| partial / LENGTH_EPS));
  }
  (
    q / length,
    std::array::from_fn(|i| dq[i] / length - q / (length * length) * dlength[i]),
  )
}

/// `q / sqrt(|d1| |d2|)` for the two directions, with partials with respect to them. Dividing by the geometric mean
/// of the lengths (not by their product) leaves a value in millimetres whose partials stay of order one, so these
/// rows weigh the same as length rows for the solver at any sketch size.
fn normalized_by_directions(q: f64, dq: [f64; 4], d: [f64; 4]) -> (f64, [f64; 4]) {
  let ((l1, g1), (l2, g2)) = (length_slope(d[0], d[1]), length_slope(d[2], d[3]));
  let mean = (l1 * l2).sqrt();
  let scale = if mean < LENGTH_EPS { 0.0 } else { 0.5 / mean };
  let dmean = [
    l2 * g1[0] * scale,
    l2 * g1[1] * scale,
    l1 * g2[0] * scale,
    l1 * g2[1] * scale,
  ];
  quotient(q, dq, mean, dmean)
}

/// `[a1, a2, b1, b2]`: `sqrt(|d1| |d2|) * sin(angle)` is zero (the lateral offset of the lines, in millimetres).
pub(crate) fn parallel(v: &[f64; MAX_VARS], _value: f64) -> Local {
  let d = directions(v);
  let (cross, partials) = cross_parts(d);
  let (sine, gradient) = normalized_by_directions(cross, partials, d);
  Local::default().push(sine, &direction_gradient(gradient))
}

/// `[a1, a2, b1, b2]`: `sqrt(|d1| |d2|) * cos(angle)` is zero.
pub(crate) fn perpendicular(v: &[f64; MAX_VARS], _value: f64) -> Local {
  let d = directions(v);
  let (dot, partials) = dot_parts(d);
  let (cosine, gradient) = normalized_by_directions(dot, partials, d);
  Local::default().push(cosine, &direction_gradient(gradient))
}

/// `[a1, a2, b1, b2]`: both lines have the same length.
pub(crate) fn equal_length(v: &[f64; MAX_VARS], _value: f64) -> Local {
  let d = directions(v);
  let ((first, ux, uy), (second, wx, wy)) = (unit(d[0], d[1]), unit(d[2], d[3]));
  Local::default().push(first - second, &direction_gradient([ux, uy, -wx, -wy]))
}

/// `[a1, a2, b1, b2]`: the angle from direction a to direction b equals the value (modulo a full turn).
pub(crate) fn angle(v: &[f64; MAX_VARS], value: f64) -> Local {
  let d = directions(v);
  let (cross, cross_partials) = cross_parts(d);
  let (dot, dot_partials) = dot_parts(d);
  let denominator = cross * cross + dot * dot;
  let mut partials = [0.0; 4];
  if denominator >= LENGTH2_EPS * LENGTH2_EPS {
    partials = std::array::from_fn(|i| (dot * cross_partials[i] - cross * dot_partials[i]) / denominator);
  }
  Local::default().push(wrap(cross.atan2(dot) - value), &direction_gradient(partials))
}

/// `[p1, p2]`: the distance of the points equals the value.
pub(crate) fn distance(v: &[f64; MAX_VARS], value: f64) -> Local {
  let (length, ux, uy) = unit(v[2] - v[0], v[3] - v[1]);
  Local::default().push(length - value, &[(0, -ux), (1, -uy), (2, ux), (3, uy)])
}

/// `[p, c, r]`: the distance of the point from the centre equals the radius.
pub(crate) fn point_on_circle(v: &[f64; MAX_VARS], _value: f64) -> Local {
  let (length, ux, uy) = unit(v[0] - v[2], v[1] - v[3]);
  Local::default().push(length - v[4], &[(0, ux), (1, uy), (2, -ux), (3, -uy), (4, -1.0)])
}

/// `[p, a, b]`: the cross product of `b - a` and `p - a` and its partials.
fn cross_to_line(v: &[f64; MAX_VARS]) -> (f64, [f64; 6]) {
  let (dx, dy) = (v[4] - v[2], v[5] - v[3]);
  let (wx, wy) = (v[0] - v[2], v[1] - v[3]);
  (dx * wy - dy * wx, [-dy, dx, dy - wy, wx - dx, wy, -wx])
}

/// `[p, a, b]`: the signed distance from the point to the infinite line a-b (positive on the left of a to b).
fn signed_line_distance(v: &[f64; MAX_VARS]) -> (f64, [f64; 6]) {
  let (length, g) = length_slope(v[4] - v[2], v[5] - v[3]);
  let (cross, partials) = cross_to_line(v);
  quotient(cross, partials, length, [0.0, 0.0, -g[0], -g[1], g[0], g[1]])
}

/// The absolute value of a residual with its partials (the kink at zero uses the positive branch).
fn absolute<const N: usize>(value: f64, partials: [f64; N]) -> (f64, [f64; N]) {
  if value < 0.0 {
    (-value, partials.map(|partial| -partial))
  } else {
    (value, partials)
  }
}

/// `[p, a, b]`: the point lies on the infinite line through a and b (signed distance zero).
pub(crate) fn point_on_line(v: &[f64; MAX_VARS], _value: f64) -> Local {
  let (distance, partials) = signed_line_distance(v);
  Local::default().push(distance, &indexed(partials))
}

/// `[p, a, b]`: the (unsigned) distance from the point to the infinite line equals the value.
pub(crate) fn point_line_distance(v: &[f64; MAX_VARS], value: f64) -> Local {
  let (signed, signed_partials) = signed_line_distance(v);
  let (distance, partials) = absolute(signed, signed_partials);
  Local::default().push(distance - value, &indexed(partials))
}

/// `[c, a, b, r]`: the distance from the centre to the infinite line a-b equals the radius.
pub(crate) fn tangent_line_circle(v: &[f64; MAX_VARS], _value: f64) -> Local {
  let (signed, signed_partials) = signed_line_distance(v);
  let (distance, partials) = absolute(signed, signed_partials);
  let mut gradient = [0.0; 7];
  gradient[..6].copy_from_slice(&partials);
  gradient[6] = -1.0;
  Local::default().push(distance - v[6], &indexed(gradient))
}

/// `[c1, c2, r1, r2]`: the centre distance equals `r1 + r2` (outside) or `|r1 - r2|` (inside).
fn tangent_circles(v: &[f64; MAX_VARS], internal: bool) -> Local {
  let (length, ux, uy) = unit(v[2] - v[0], v[3] - v[1]);
  let sign = if internal && v[4] < v[5] { -1.0 } else { 1.0 };
  let (target, dr1, dr2) = match internal {
    true => (sign * (v[4] - v[5]), -sign, sign),
    false => (v[4] + v[5], -1.0, -1.0),
  };
  Local::default().push(length - target, &indexed([-ux, -uy, ux, uy, dr1, dr2]))
}

/// `[c1, c2, r1, r2]`: the circles touch from outside.
pub(crate) fn tangent_circles_external(v: &[f64; MAX_VARS], _value: f64) -> Local {
  tangent_circles(v, false)
}

/// `[c1, c2, r1, r2]`: the circles touch from inside.
pub(crate) fn tangent_circles_internal(v: &[f64; MAX_VARS], _value: f64) -> Local {
  tangent_circles(v, true)
}

/// `[p, a, b]`: the point is the midpoint of a and b.
pub(crate) fn midpoint(v: &[f64; MAX_VARS], _value: f64) -> Local {
  Local::default()
    .push(v[0] - (v[2] + v[4]) / 2.0, &[(0, 1.0), (2, -0.5), (4, -0.5)])
    .push(v[1] - (v[3] + v[5]) / 2.0, &[(1, 1.0), (3, -0.5), (5, -0.5)])
}

/// `[p1, p2, a, b]`: p1 and p2 are mirror images about the line a-b (the connecting vector is perpendicular to the
/// axis, and the midpoint has distance zero from it; both measured in millimetres).
pub(crate) fn symmetric(v: &[f64; MAX_VARS], _value: f64) -> Local {
  let (dx, dy) = (v[6] - v[4], v[7] - v[5]);
  let (ex, ey) = (v[2] - v[0], v[3] - v[1]);
  let (wx, wy) = ((v[0] + v[2]) / 2.0 - v[4], (v[1] + v[3]) / 2.0 - v[5]);
  let (length, g) = length_slope(dx, dy);
  let dlength = [0.0, 0.0, 0.0, 0.0, -g[0], -g[1], g[0], g[1]];
  let perpendicular = [-dx, -dy, dx, dy, -ex, -ey, ex, ey];
  let on_axis = [-dy / 2.0, dx / 2.0, -dy / 2.0, dx / 2.0, dy - wy, wx - dx, wy, -wx];
  let (across, across_partials) = quotient(ex * dx + ey * dy, perpendicular, length, dlength);
  let (offset, offset_partials) = quotient(dx * wy - dy * wx, on_axis, length, dlength);
  Local::default()
    .push(across, &indexed(across_partials))
    .push(offset, &indexed(offset_partials))
}
