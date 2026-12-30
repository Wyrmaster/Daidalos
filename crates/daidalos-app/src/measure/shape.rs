//! What the measure tool works on: points, edges, faces and bodies as plain 3D data (no GTK, no kernel), and the
//! calculations on them: distance, angle, radius and size. Everything is in millimetres.

use glam::DVec3;

use super::geom::{Closest, Segment, Triangle, point_segment, point_triangle, segment_segment};
use super::geom::{segment_triangle, triangle_triangle};

/// What an edge is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
  /// A straight edge with this unit direction.
  Line {
    direction: DVec3,
  },
  /// A circle or an arc of one.
  Circle {
    center: DVec3,
    radius: f64,
    normal: DVec3,
  },
  Other,
}

/// What a face lies on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
  /// A plane with this unit normal.
  Plane {
    normal: DVec3,
  },
  /// A cylinder (a bore or a boss) with its radius and axis direction.
  Cylinder {
    radius: f64,
    axis: DVec3,
  },
  Other,
}

/// A selected thing.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape3 {
  Point(DVec3),
  /// The polyline of the edge and, when the kernel knows it, the exact length.
  Edge {
    points: Vec<DVec3>,
    curve: Curve,
    length: Option<f64>,
  },
  /// The tessellation of the face and, when the kernel knows it, the exact area.
  Face {
    triangles: Vec<Triangle>,
    surface: Surface,
    area: Option<f64>,
  },
  /// A closed region of a sketch: its plane normal, exact area and perimeter, and the box around its outline. It has no
  /// tessellation, so a distance to it is only a bound (the boxes).
  Region {
    normal: DVec3,
    area: f64,
    perimeter: f64,
    min: DVec3,
    max: DVec3,
  },
  /// A body: its bounding box and (when known) its tessellation.
  Body {
    min: DVec3,
    max: DVec3,
    triangles: Vec<Triangle>,
  },
}

/// How far a distance can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accuracy {
  /// Exact: between flat things, straight edges and points, or from the kernel.
  Exact,
  /// Measured on the tessellation of a curved thing: off by at most the mesh deviation.
  Approximate,
  /// Only the bounding boxes were compared: the true distance is not smaller.
  AtLeast,
}

/// A distance with the points that make it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distance {
  pub closest: Closest,
  pub accuracy: Accuracy,
}

/// The most pairs of mesh pieces compared before the bounding boxes are used instead.
const MAX_PAIRS: usize = 20_000_000;

#[derive(Clone, Copy)]
enum Piece {
  Point(DVec3),
  Segment(Segment),
  Triangle(Triangle),
}

type Bounds = (DVec3, DVec3);

fn piece_bounds(piece: &Piece) -> Bounds {
  let points: &[DVec3] = match piece {
    Piece::Point(p) => std::slice::from_ref(p),
    Piece::Segment(s) => s,
    Piece::Triangle(t) => t,
  };
  points_bounds(points.iter().copied()).unwrap_or((DVec3::ZERO, DVec3::ZERO))
}

fn points_bounds(points: impl IntoIterator<Item = DVec3>) -> Option<Bounds> {
  points.into_iter().fold(None, |bounds, p| {
    Some(bounds.map_or((p, p), |(min, max)| (min.min(p), max.max(p))))
  })
}

/// The distance between two boxes (0 when they overlap).
fn box_gap(a: &Bounds, b: &Bounds) -> f64 {
  let gap = (a.0 - b.1).max(b.0 - a.1).max(DVec3::ZERO);
  gap.length()
}

/// The nearest points of two boxes: on each axis the facing faces, or the middle of the overlap.
fn box_closest(a: &Bounds, b: &Bounds) -> Closest {
  let pick = |lo_a: f64, hi_a: f64, lo_b: f64, hi_b: f64| -> (f64, f64) {
    if hi_a < lo_b {
      (hi_a, lo_b)
    } else if hi_b < lo_a {
      (lo_a, hi_b)
    } else {
      let middle = (lo_a.max(lo_b) + hi_a.min(hi_b)) * 0.5;
      (middle, middle)
    }
  };
  let x = pick(a.0.x, a.1.x, b.0.x, b.1.x);
  let y = pick(a.0.y, a.1.y, b.0.y, b.1.y);
  let z = pick(a.0.z, a.1.z, b.0.z, b.1.z);
  let (pa, pb) = (DVec3::new(x.0, y.0, z.0), DVec3::new(x.1, y.1, z.1));
  Closest {
    distance: pa.distance(pb),
    a: pa,
    b: pb,
  }
}

fn pieces(shape: &Shape3) -> Vec<Piece> {
  match shape {
    Shape3::Point(p) => vec![Piece::Point(*p)],
    Shape3::Edge { points, .. } => match points.as_slice() {
      [only] => vec![Piece::Point(*only)],
      many => many.windows(2).map(|pair| Piece::Segment([pair[0], pair[1]])).collect(),
    },
    Shape3::Face { triangles, .. } | Shape3::Body { triangles, .. } => {
      triangles.iter().map(|t| Piece::Triangle(*t)).collect()
    }
    Shape3::Region { .. } => Vec::new(),
  }
}

fn piece_distance(a: &Piece, b: &Piece) -> Closest {
  match (a, b) {
    (Piece::Point(p), Piece::Point(q)) => Closest {
      distance: p.distance(*q),
      a: *p,
      b: *q,
    },
    (Piece::Point(p), Piece::Segment(s)) => point_segment(*p, *s),
    (Piece::Point(p), Piece::Triangle(t)) => point_triangle(*p, *t),
    (Piece::Segment(s), Piece::Segment(t)) => segment_segment(*s, *t),
    (Piece::Segment(s), Piece::Triangle(t)) => segment_triangle(*s, *t),
    (Piece::Triangle(s), Piece::Triangle(t)) => triangle_triangle(*s, *t),
    (first, second) => swap(piece_distance(second, first)),
  }
}

fn swap(closest: Closest) -> Closest {
  Closest {
    distance: closest.distance,
    a: closest.b,
    b: closest.a,
  }
}

impl Shape3 {
  /// The box around the thing; `None` for an edge or face without geometry.
  pub fn bounds(&self) -> Option<Bounds> {
    match self {
      Self::Point(p) => Some((*p, *p)),
      Self::Edge { points, .. } => points_bounds(points.iter().copied()),
      Self::Face { triangles, .. } => points_bounds(triangles.iter().flatten().copied()),
      Self::Body { min, max, .. } | Self::Region { min, max, .. } => Some((*min, *max)),
    }
  }

  /// Whether the pieces of this thing are its true shape (flat, straight, a point) and not an approximation of a curve.
  fn is_precise(&self) -> bool {
    match self {
      Self::Point(_) => true,
      Self::Edge { curve, .. } => matches!(curve, Curve::Line { .. }),
      Self::Face { surface, .. } => matches!(surface, Surface::Plane { .. }) && self.mesh_is_faithful(),
      Self::Body { .. } | Self::Region { .. } => false,
    }
  }

  /// Whether the triangles cover as much as the face does: a flat face with a curved boundary is cut by a polyline, so
  /// its mesh is a little smaller than the face and distances to it are not exact.
  fn mesh_is_faithful(&self) -> bool {
    match self {
      Self::Face {
        triangles,
        area: Some(exact),
        ..
      } => {
        let mesh: f64 = triangles
          .iter()
          .map(|t| (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5)
          .sum();
        (mesh - exact).abs() <= exact.abs() * 1e-4 + 1e-9
      }
      _ => true,
    }
  }

  /// The direction that counts for an angle: the normal of a flat face or the direction of a straight edge.
  fn direction(&self) -> Option<Direction> {
    match self {
      Self::Face {
        surface: Surface::Plane { normal },
        ..
      } => Some(Direction::Normal(*normal)),
      Self::Edge {
        curve: Curve::Line { direction },
        ..
      } => Some(Direction::Line(*direction)),
      Self::Region { normal, .. } => Some(Direction::Normal(*normal)),
      _ => None,
    }
  }

  /// The radius of a circular edge or a cylindrical face.
  pub fn radius(&self) -> Option<f64> {
    match self {
      Self::Edge {
        curve: Curve::Circle { radius, .. },
        ..
      }
      | Self::Face {
        surface: Surface::Cylinder { radius, .. },
        ..
      } => Some(*radius),
      _ => None,
    }
  }

  /// Length of an edge: the kernel's, else that of its polyline.
  pub fn length(&self) -> Option<f64> {
    match self {
      Self::Edge {
        length: Some(exact), ..
      } => Some(*exact),
      Self::Edge { points, .. } => Some(points.windows(2).map(|pair| pair[0].distance(pair[1])).sum()),
      _ => None,
    }
  }

  /// The length of the boundary of a sketch region.
  pub fn perimeter(&self) -> Option<f64> {
    match self {
      Self::Region { perimeter, .. } => Some(*perimeter),
      _ => None,
    }
  }

  /// Area of a face: the kernel's, else that of its triangles.
  pub fn area(&self) -> Option<f64> {
    match self {
      Self::Region { area, .. } => Some(*area),
      Self::Face { area: Some(exact), .. } => Some(*exact),
      Self::Face { triangles, .. } => Some(
        triangles
          .iter()
          .map(|t| (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5)
          .sum(),
      ),
      _ => None,
    }
  }
}

/// The kinds of direction an angle is taken between.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Direction {
  /// The normal of a flat face (has a sense).
  Normal(DVec3),
  /// The direction of a straight edge (no sense).
  Line(DVec3),
}

fn angle_between(a: DVec3, b: DVec3) -> f64 {
  a.normalize_or_zero()
    .dot(b.normalize_or_zero())
    .clamp(-1.0, 1.0)
    .acos()
    .to_degrees()
}

/// An angle between two things.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Angle {
  /// The angle in degrees. Two flat faces: the angle of the material between them as the faces of one body are seen
  /// (the dihedral angle, from the outward normals: 90 for the adjacent faces of a box, 135 for the faces either side
  /// of a 45 degree chamfer, 0 for parallel faces looking away from each other, 180 for a flat continuation). Two
  /// straight edges: 0 to 90 (an edge has no sense). A straight edge and a flat face: 0 (in the plane) to 90.
  pub degrees: f64,
  /// Two flat faces: the plain angle between their outward normals (the supplement of `degrees`).
  pub normals: Option<f64>,
}

/// The angle between two things; `None` when one of them has no direction (a curved face or edge, a point, a body).
pub fn angle(first: &Shape3, second: &Shape3) -> Option<Angle> {
  let plain = |degrees| Angle { degrees, normals: None };
  match (first.direction()?, second.direction()?) {
    (Direction::Normal(a), Direction::Normal(b)) => {
      let between = angle_between(a, b);
      Some(Angle {
        degrees: 180.0 - between,
        normals: Some(between),
      })
    }
    (Direction::Line(a), Direction::Line(b)) => {
      let between = angle_between(a, b);
      Some(plain(between.min(180.0 - between)))
    }
    (Direction::Normal(n), Direction::Line(d)) | (Direction::Line(d), Direction::Normal(n)) => {
      Some(plain((90.0 - angle_between(n, d)).abs()))
    }
  }
}

/// The distance between two things and the points that make it. Bodies without a tessellation, and pairs too large to
/// compare piece by piece, are compared by their bounding boxes (`Accuracy::AtLeast`). `cancelled` is asked between
/// pieces; when it says yes the result is `None`.
pub fn distance(first: &Shape3, second: &Shape3, cancelled: &dyn Fn() -> bool) -> Option<Distance> {
  let (a, b) = (pieces(first), pieces(second));
  if a.is_empty() || b.is_empty() || a.len().saturating_mul(b.len()) > MAX_PAIRS {
    return boxes(first, second);
  }
  let closest = nearest(&a, &b, cancelled)?;
  let accuracy = if first.is_precise() && second.is_precise() {
    Accuracy::Exact
  } else {
    Accuracy::Approximate
  };
  Some(Distance { closest, accuracy })
}

fn boxes(first: &Shape3, second: &Shape3) -> Option<Distance> {
  let (a, b) = (first.bounds()?, second.bounds()?);
  Some(Distance {
    closest: box_closest(&a, &b),
    accuracy: Accuracy::AtLeast,
  })
}

/// The nearest pair of pieces; pieces whose boxes are farther apart than the best so far are skipped.
fn nearest(a: &[Piece], b: &[Piece], cancelled: &dyn Fn() -> bool) -> Option<Closest> {
  let boxes_b: Vec<Bounds> = b.iter().map(piece_bounds).collect();
  let mut best: Option<Closest> = None;
  for first in a {
    if cancelled() {
      return None;
    }
    let first_box = piece_bounds(first);
    for (second, second_box) in b.iter().zip(&boxes_b) {
      let limit = best.map_or(f64::INFINITY, |best| best.distance);
      if box_gap(&first_box, second_box) >= limit {
        continue;
      }
      let found = piece_distance(first, second);
      if found.distance < limit {
        best = Some(found);
      }
    }
  }
  best
}

/// The box around several things; `None` when none has geometry.
pub fn union_bounds(shapes: &[Shape3]) -> Option<Bounds> {
  shapes
    .iter()
    .filter_map(Shape3::bounds)
    .fold(None, |union, (min, max)| match union {
      None => Some((min, max)),
      Some((lo, hi)) => Some((lo.min(min), hi.max(max))),
    })
}

/// The circle through the polyline of an edge, when the edge is one: all points on a circle of one plane.
pub fn fit_circle(points: &[DVec3]) -> Option<(DVec3, f64, DVec3)> {
  let count = points.len();
  if count < 4 {
    return None;
  }
  let closed = points[0].distance(points[count - 1]) < 1e-9;
  let picks = if closed {
    [0, count / 3, 2 * count / 3]
  } else {
    [0, count / 2, count - 1]
  };
  let (a, b, c) = (points[picks[0]], points[picks[1]], points[picks[2]]);
  let (center, radius, normal) = circumcircle(a, b, c)?;
  let tolerance = radius * 1e-3 + 1e-6;
  let on_circle = points
    .iter()
    .all(|p| ((*p - center).length() - radius).abs() < tolerance && (*p - center).dot(normal).abs() < tolerance);
  on_circle.then_some((center, radius, normal))
}

/// Centre, radius and unit normal of the circle through three points.
fn circumcircle(a: DVec3, b: DVec3, c: DVec3) -> Option<(DVec3, f64, DVec3)> {
  let (ab, ac) = (b - a, c - a);
  let cross = ab.cross(ac);
  let cross_squared = cross.length_squared();
  if cross_squared < 1e-18 {
    return None;
  }
  let to_center =
    (cross.cross(ab) * ac.length_squared() + ac.cross(cross) * ab.length_squared()) / (2.0 * cross_squared);
  Some((a + to_center, to_center.length(), cross.normalize()))
}

/// The radius and axis of a cylinder from points on it with their normals (which are perpendicular to the axis, and
/// point away from it on a boss and towards it in a bore). `None` when the normals are all alike (a flat patch) or the
/// points do not lie on one cylinder.
pub fn fit_cylinder(samples: &[(DVec3, DVec3)]) -> Option<(f64, DVec3)> {
  let (first_point, first_normal) = *samples.first()?;
  let (second_point, second_normal) = samples.iter().copied().max_by(|a, b| {
    first_normal
      .cross(a.1)
      .length()
      .total_cmp(&first_normal.cross(b.1).length())
  })?;
  let cross = first_normal.cross(second_normal);
  if cross.length() < 0.2 {
    return None;
  }
  let normal_gap = first_normal - second_normal;
  let axis = cross.normalize();
  let signed = (first_point - second_point).dot(normal_gap) / normal_gap.length_squared();
  let radius = signed.abs();
  let origin = first_point - first_normal * signed;
  let on_cylinder = |(point, normal): &(DVec3, DVec3)| {
    let offset = *point - origin;
    let across = offset - axis * offset.dot(axis);
    normal.dot(axis).abs() < 0.02 && (across.length() - radius).abs() < radius * 0.02 + 1e-6
  };
  (radius > 0.0 && samples.iter().all(on_cylinder)).then_some((radius, axis))
}

#[cfg(test)]
mod tests {
  use std::f64::consts::TAU;

  use super::*;

  fn circle_points(center: DVec3, radius: f64, from: f64, to: f64, count: usize) -> Vec<DVec3> {
    (0..=count)
      .map(|i| {
        let angle = from + (to - from) * i as f64 / count as f64;
        center + DVec3::new(radius * angle.cos(), radius * angle.sin(), 0.0)
      })
      .collect()
  }

  #[test]
  fn a_full_circle_and_an_arc_give_their_radius_centre_and_normal() {
    let center = DVec3::new(10.0, -4.0, 2.0);
    let (found_center, radius, normal) = fit_circle(&circle_points(center, 3.5, 0.0, TAU, 24)).unwrap();
    assert!((radius - 3.5).abs() < 1e-9 && (found_center - center).length() < 1e-9);
    assert!((normal.z.abs() - 1.0).abs() < 1e-9);
    let (_, arc_radius, _) = fit_circle(&circle_points(center, 8.0, 0.3, 2.0, 12)).unwrap();
    assert!((arc_radius - 8.0).abs() < 1e-9);
  }

  #[test]
  fn a_polyline_that_is_not_a_circle_is_refused() {
    let spiral: Vec<DVec3> = (0..20)
      .map(|i| {
        let angle = i as f64 * 0.3;
        DVec3::new(angle.cos() * (1.0 + angle), angle.sin() * (1.0 + angle), 0.0)
      })
      .collect();
    assert!(fit_circle(&spiral).is_none());
    let line: Vec<DVec3> = (0..6).map(|i| DVec3::new(f64::from(i), 0.0, 0.0)).collect();
    assert!(fit_circle(&line).is_none());
    assert!(fit_circle(&line[..2]).is_none());
  }

  fn cylinder_samples(radius: f64, outward: bool) -> Vec<(DVec3, DVec3)> {
    let sign = if outward { 1.0 } else { -1.0 };
    (0..16)
      .flat_map(|i| {
        let angle = TAU * f64::from(i) / 16.0;
        let radial = DVec3::new(angle.cos(), angle.sin(), 0.0);
        [0.0, 7.0].map(|z| (DVec3::new(2.0, 3.0, z) + radial * radius, radial * sign))
      })
      .collect()
  }

  #[test]
  fn a_boss_and_a_bore_give_the_same_radius_and_the_axis() {
    for outward in [true, false] {
      let (radius, axis) = fit_cylinder(&cylinder_samples(3.5, outward)).unwrap();
      assert!((radius - 3.5).abs() < 1e-9, "{outward}");
      assert!((axis.z.abs() - 1.0).abs() < 1e-9);
    }
  }

  #[test]
  fn a_flat_patch_or_a_sphere_is_no_cylinder() {
    assert!(fit_cylinder(&[(DVec3::ZERO, DVec3::Z), (DVec3::X, DVec3::Z)]).is_none());
    let sphere: Vec<(DVec3, DVec3)> = [DVec3::X, DVec3::Y, DVec3::Z, -DVec3::X]
      .into_iter()
      .map(|normal| (normal * 5.0, normal))
      .collect();
    assert!(fit_cylinder(&sphere).is_none());
    assert!(fit_cylinder(&[]).is_none());
  }

  fn plane(normal: DVec3) -> Shape3 {
    Shape3::Face {
      triangles: Vec::new(),
      surface: Surface::Plane { normal },
      area: None,
    }
  }

  fn line(direction: DVec3) -> Shape3 {
    Shape3::Edge {
      points: vec![DVec3::ZERO, direction],
      curve: Curve::Line { direction },
      length: None,
    }
  }

  fn degrees(first: &Shape3, second: &Shape3) -> f64 {
    angle(first, second).unwrap().degrees
  }

  #[test]
  fn flat_faces_give_the_angle_of_the_material_and_the_angle_of_the_normals() {
    let tilted = DVec3::new(0.0, 1.0, 1.0).normalize();
    let chamfer = angle(&plane(DVec3::Z), &plane(tilted)).unwrap();
    assert!((chamfer.degrees - 135.0).abs() < 1e-9 && (chamfer.normals.unwrap() - 45.0).abs() < 1e-9);
    let box_corner = angle(&plane(DVec3::Z), &plane(DVec3::X)).unwrap();
    assert!((box_corner.degrees - 90.0).abs() < 1e-9 && (box_corner.normals.unwrap() - 90.0).abs() < 1e-9);
    let opposite = angle(&plane(DVec3::Z), &plane(-DVec3::Z)).unwrap();
    assert!(
      opposite.degrees.abs() < 1e-9,
      "parallel faces looking away from each other"
    );
    assert!((opposite.normals.unwrap() - 180.0).abs() < 1e-9);
    assert!(
      (degrees(&plane(DVec3::Z), &plane(DVec3::Z)) - 180.0).abs() < 1e-9,
      "a flat continuation"
    );
  }

  #[test]
  fn angles_with_edges_follow_the_kind_of_the_things() {
    let tilted = DVec3::new(0.0, 1.0, 1.0).normalize();
    assert!(
      degrees(&line(DVec3::X), &line(-DVec3::X)).abs() < 1e-9,
      "an edge has no sense"
    );
    assert!((degrees(&line(DVec3::X), &line(tilted)) - 90.0).abs() < 1e-9);
    assert!(
      degrees(&plane(DVec3::Z), &line(DVec3::X)).abs() < 1e-9,
      "the edge lies in the plane"
    );
    assert!((degrees(&line(tilted), &plane(DVec3::Z)) - 45.0).abs() < 1e-9);
    assert!(angle(&line(DVec3::X), &line(DVec3::Y)).unwrap().normals.is_none());
    assert!(angle(&plane(DVec3::Z), &Shape3::Point(DVec3::ZERO)).is_none());
  }

  #[test]
  fn a_flat_face_with_a_curved_boundary_is_not_exact_and_a_cancelled_search_gives_nothing() {
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    let triangles = vec![
      [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)],
      [p(0.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)],
    ];
    let face = |area| Shape3::Face {
      triangles: triangles.clone(),
      surface: Surface::Plane { normal: DVec3::Z },
      area,
    };
    let point = Shape3::Point(DVec3::new(5.0, 5.0, 3.0));
    assert_eq!(
      distance(&face(Some(100.0)), &point, &|| false).unwrap().accuracy,
      Accuracy::Exact
    );
    assert_eq!(
      distance(&face(Some(100.5)), &point, &|| false).unwrap().accuracy,
      Accuracy::Approximate
    );
    assert!(distance(&face(None), &point, &|| true).is_none());
  }

  #[test]
  fn the_distance_of_a_point_to_a_straight_edge_is_exact_and_to_a_curved_one_is_not() {
    let edge = Shape3::Edge {
      points: vec![DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0)],
      curve: Curve::Line { direction: DVec3::X },
      length: None,
    };
    let found = distance(&edge, &Shape3::Point(DVec3::new(4.0, 3.0, 0.0)), &|| false).unwrap();
    assert!((found.closest.distance - 3.0).abs() < 1e-12 && found.accuracy == Accuracy::Exact);
    let curved = Shape3::Edge {
      points: vec![DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0)],
      curve: Curve::Other,
      length: None,
    };
    assert_eq!(
      distance(&curved, &Shape3::Point(DVec3::Y), &|| false).unwrap().accuracy,
      Accuracy::Approximate
    );
  }

  #[test]
  fn boxes_without_triangles_are_compared_by_their_faces_facing_each_other() {
    let body = |x: f64, y: f64| Shape3::Body {
      min: DVec3::new(x, y, 0.0),
      max: DVec3::new(x + 2.0, y + 2.0, 2.0),
      triangles: Vec::new(),
    };
    let found = distance(&body(0.0, 0.0), &body(5.0, 6.0), &|| false).unwrap();
    assert!(
      (found.closest.distance - 5.0).abs() < 1e-12,
      "3-4-5 between the corners"
    );
    assert_eq!(found.accuracy, Accuracy::AtLeast);
    assert_eq!(
      distance(&body(0.0, 0.0), &body(1.0, 1.0), &|| false)
        .unwrap()
        .closest
        .distance,
      0.0
    );
  }

  #[test]
  fn the_union_of_several_things_is_one_box() {
    let shapes = [
      Shape3::Point(DVec3::new(-1.0, 2.0, 3.0)),
      line(DVec3::new(4.0, 0.0, 0.0)),
    ];
    let (min, max) = union_bounds(&shapes).unwrap();
    assert_eq!((min, max), (DVec3::new(-1.0, 0.0, 0.0), DVec3::new(4.0, 2.0, 3.0)));
    assert!(union_bounds(&[]).is_none());
  }
}
