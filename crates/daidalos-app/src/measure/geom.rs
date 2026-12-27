//! Distances between points, segments and triangles in 3D (closest points included). The measure tool takes the
//! distance between two faces, edges or bodies as the distance between their tessellations: exact for flat faces and
//! straight edges, the chordal error of the mesh for curved ones.

use glam::DVec3;

pub type Triangle = [DVec3; 3];
pub type Segment = [DVec3; 2];

/// Closest points on two things and their distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
  pub distance: f64,
  pub a: DVec3,
  pub b: DVec3,
}

impl Closest {
  fn new(a: DVec3, b: DVec3) -> Self {
    Self {
      distance: a.distance(b),
      a,
      b,
    }
  }

  fn swapped(self) -> Self {
    Self {
      distance: self.distance,
      a: self.b,
      b: self.a,
    }
  }

  fn nearer(self, other: Self) -> Self {
    if other.distance < self.distance { other } else { self }
  }
}

const EPSILON: f64 = 1e-12;

/// The point of segment `s` nearest to `p`.
pub fn closest_on_segment(p: DVec3, s: Segment) -> DVec3 {
  let edge = s[1] - s[0];
  let length_squared = edge.length_squared();
  if length_squared < EPSILON {
    return s[0];
  }
  s[0] + edge * ((p - s[0]).dot(edge) / length_squared).clamp(0.0, 1.0)
}

/// The dot products of the edges of a triangle with the vectors from its corners to a point (the names of Ericson,
/// Real-Time Collision Detection, 5.1.5).
struct Dots {
  d1: f64,
  d2: f64,
  d3: f64,
  d4: f64,
  d5: f64,
  d6: f64,
}

impl Dots {
  fn new(p: DVec3, [a, b, c]: Triangle) -> Self {
    let (ab, ac) = (b - a, c - a);
    let (ap, bp, cp) = (p - a, p - b, p - c);
    Self {
      d1: ab.dot(ap),
      d2: ac.dot(ap),
      d3: ab.dot(bp),
      d4: ac.dot(bp),
      d5: ab.dot(cp),
      d6: ac.dot(cp),
    }
  }

  /// The corner when the point is in the region of one of the corners.
  fn corner(&self, [a, b, c]: Triangle) -> Option<DVec3> {
    let region_a = self.d1 <= 0.0 && self.d2 <= 0.0;
    let region_b = self.d3 >= 0.0 && self.d4 <= self.d3;
    let region_c = self.d6 >= 0.0 && self.d5 <= self.d6;
    [(region_a, a), (region_b, b), (region_c, c)]
      .into_iter()
      .find_map(|(inside, corner)| inside.then_some(corner))
  }

  /// The point of an edge when the point is in the region of one of the edges.
  fn edge(&self, [a, b, c]: Triangle) -> Option<DVec3> {
    let vc = self.d1 * self.d4 - self.d3 * self.d2;
    if vc <= 0.0 && self.d1 >= 0.0 && self.d3 <= 0.0 {
      return Some(a + (b - a) * (self.d1 / (self.d1 - self.d3)));
    }
    let vb = self.d5 * self.d2 - self.d1 * self.d6;
    if vb <= 0.0 && self.d2 >= 0.0 && self.d6 <= 0.0 {
      return Some(a + (c - a) * (self.d2 / (self.d2 - self.d6)));
    }
    let va = self.d3 * self.d6 - self.d5 * self.d4;
    let (up, down) = (self.d4 - self.d3, self.d5 - self.d6);
    (va <= 0.0 && up >= 0.0 && down >= 0.0).then(|| b + (c - b) * (up / (up + down)))
  }

  /// The point inside the triangle (barycentric).
  fn inside(&self, [a, b, c]: Triangle) -> DVec3 {
    let vc = self.d1 * self.d4 - self.d3 * self.d2;
    let vb = self.d5 * self.d2 - self.d1 * self.d6;
    let va = self.d3 * self.d6 - self.d5 * self.d4;
    let denominator = 1.0 / (va + vb + vc);
    a + (b - a) * (vb * denominator) + (c - a) * (vc * denominator)
  }
}

/// The point of triangle `t` nearest to `p`.
pub fn closest_on_triangle(p: DVec3, t: Triangle) -> DVec3 {
  let dots = Dots::new(p, t);
  dots
    .corner(t)
    .or_else(|| dots.edge(t))
    .unwrap_or_else(|| dots.inside(t))
}

/// The nearest points of two segments (Ericson 5.1.9).
pub fn closest_segments(s: Segment, t: Segment) -> (DVec3, DVec3) {
  let (d1, d2, r) = (s[1] - s[0], t[1] - t[0], s[0] - t[0]);
  let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
  if a < EPSILON && e < EPSILON {
    return (s[0], t[0]);
  }
  if a < EPSILON {
    let v = (f / e).clamp(0.0, 1.0);
    return (s[0], t[0] + d2 * v);
  }
  let c = d1.dot(r);
  if e < EPSILON {
    let u = (-c / a).clamp(0.0, 1.0);
    return (s[0] + d1 * u, t[0]);
  }
  let (b, denominator) = (d1.dot(d2), a * e - d1.dot(d2) * d1.dot(d2));
  let mut u = if denominator > EPSILON {
    ((b * f - c * e) / denominator).clamp(0.0, 1.0)
  } else {
    0.0
  };
  let mut v = (b * u + f) / e;
  if v < 0.0 {
    v = 0.0;
    u = (-c / a).clamp(0.0, 1.0);
  } else if v > 1.0 {
    v = 1.0;
    u = ((b - c) / a).clamp(0.0, 1.0);
  }
  (s[0] + d1 * u, t[0] + d2 * v)
}

/// Where segment `s` pierces triangle `t`, if it does (Moller-Trumbore, with the segment as a ray of length 1).
pub fn segment_hits_triangle(s: Segment, t: Triangle) -> Option<DVec3> {
  let direction = s[1] - s[0];
  let (edge1, edge2) = (t[1] - t[0], t[2] - t[0]);
  let pvec = direction.cross(edge2);
  let determinant = edge1.dot(pvec);
  if determinant.abs() < EPSILON {
    return None;
  }
  let inverse = 1.0 / determinant;
  let tvec = s[0] - t[0];
  let u = tvec.dot(pvec) * inverse;
  let qvec = tvec.cross(edge1);
  let v = direction.dot(qvec) * inverse;
  let along = edge2.dot(qvec) * inverse;
  let inside = u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&along);
  inside.then(|| s[0] + direction * along)
}

pub fn point_segment(p: DVec3, s: Segment) -> Closest {
  Closest::new(p, closest_on_segment(p, s))
}

pub fn point_triangle(p: DVec3, t: Triangle) -> Closest {
  Closest::new(p, closest_on_triangle(p, t))
}

pub fn segment_segment(s: Segment, t: Segment) -> Closest {
  let (a, b) = closest_segments(s, t);
  Closest::new(a, b)
}

/// Closest points of a segment (`a`) and a triangle (`b`); distance 0 where the segment pierces it.
pub fn segment_triangle(s: Segment, t: Triangle) -> Closest {
  if let Some(hit) = segment_hits_triangle(s, t) {
    return Closest::new(hit, hit);
  }
  let mut best = point_triangle(s[0], t).nearer(point_triangle(s[1], t));
  for edge in triangle_edges(t) {
    best = best.nearer(segment_segment(s, edge));
  }
  best
}

pub fn triangle_edges(t: Triangle) -> [Segment; 3] {
  [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]
}

/// Closest points of two triangles: every edge of one against the other triangle covers vertices, edges and piercing.
pub fn triangle_triangle(a: Triangle, b: Triangle) -> Closest {
  let mut best = segment_triangle(triangle_edges(a)[0], b);
  for edge in triangle_edges(a) {
    best = best.nearer(segment_triangle(edge, b));
  }
  for edge in triangle_edges(b) {
    best = best.nearer(segment_triangle(edge, a).swapped());
  }
  best
}

#[cfg(test)]
mod tests {
  use super::*;

  const ORIGIN: DVec3 = DVec3::ZERO;

  fn square(z: f64, size: f64) -> [Triangle; 2] {
    let p = |x: f64, y: f64| DVec3::new(x, y, z);
    [
      [p(0.0, 0.0), p(size, 0.0), p(size, size)],
      [p(0.0, 0.0), p(size, size), p(0.0, size)],
    ]
  }

  #[test]
  fn a_point_above_a_triangle_is_at_its_height() {
    let [triangle, _] = square(0.0, 10.0);
    let found = point_triangle(DVec3::new(6.0, 2.0, 7.0), triangle);
    assert!((found.distance - 7.0).abs() < 1e-12);
    assert!((found.b - DVec3::new(6.0, 2.0, 0.0)).length() < 1e-12);
  }

  #[test]
  fn a_point_beside_a_triangle_finds_the_corner_and_the_edge() {
    let [triangle, _] = square(0.0, 10.0);
    let corner = point_triangle(DVec3::new(-3.0, -4.0, 0.0), triangle);
    assert!((corner.distance - 5.0).abs() < 1e-12 && corner.b == ORIGIN);
    let edge = point_triangle(DVec3::new(5.0, -2.0, 0.0), triangle);
    assert!((edge.distance - 2.0).abs() < 1e-12 && (edge.b - DVec3::new(5.0, 0.0, 0.0)).length() < 1e-12);
  }

  #[test]
  fn skew_segments_are_apart_by_the_gap_between_them() {
    let x_axis = [DVec3::new(-5.0, 0.0, 0.0), DVec3::new(5.0, 0.0, 0.0)];
    let skew = [DVec3::new(1.0, -5.0, 3.0), DVec3::new(1.0, 5.0, 3.0)];
    let found = segment_segment(x_axis, skew);
    assert!((found.distance - 3.0).abs() < 1e-12);
    assert!((found.a - DVec3::new(1.0, 0.0, 0.0)).length() < 1e-12);
    assert!((found.b - DVec3::new(1.0, 0.0, 3.0)).length() < 1e-12);
  }

  #[test]
  fn parallel_and_degenerate_segments_do_not_break_the_formula() {
    let a = [ORIGIN, DVec3::new(10.0, 0.0, 0.0)];
    let b = [DVec3::new(2.0, 4.0, 0.0), DVec3::new(8.0, 4.0, 0.0)];
    assert!((segment_segment(a, b).distance - 4.0).abs() < 1e-12);
    let dot = [DVec3::new(5.0, 3.0, 0.0); 2];
    assert!((segment_segment(a, dot).distance - 3.0).abs() < 1e-12);
    assert!((segment_segment(dot, a).distance - 3.0).abs() < 1e-12);
  }

  #[test]
  fn a_segment_through_a_triangle_touches_it() {
    let [triangle, _] = square(0.0, 10.0);
    let through = [DVec3::new(6.0, 2.0, -3.0), DVec3::new(6.0, 2.0, 3.0)];
    assert_eq!(segment_triangle(through, triangle).distance, 0.0);
    let short = [DVec3::new(6.0, 2.0, 2.0), DVec3::new(6.0, 2.0, 3.0)];
    assert!((segment_triangle(short, triangle).distance - 2.0).abs() < 1e-12);
  }

  #[test]
  fn parallel_squares_are_apart_by_their_spacing() {
    let low = square(0.0, 10.0);
    let high = square(4.0, 10.0);
    let best = low
      .iter()
      .flat_map(|a| high.iter().map(|b| triangle_triangle(*a, *b)))
      .fold(None::<Closest>, |best, next| {
        Some(best.map_or(next, |best| best.nearer(next)))
      })
      .unwrap();
    assert!((best.distance - 4.0).abs() < 1e-12);
    assert!((best.a.z - 0.0).abs() < 1e-12 && (best.b.z - 4.0).abs() < 1e-12);
  }

  #[test]
  fn crossing_triangles_have_distance_zero() {
    let [flat, _] = square(0.0, 10.0);
    let upright = [
      DVec3::new(5.0, 2.0, -2.0),
      DVec3::new(5.0, 2.0, 2.0),
      DVec3::new(5.0, 5.0, 0.0),
    ];
    assert_eq!(triangle_triangle(flat, upright).distance, 0.0);
  }
}
