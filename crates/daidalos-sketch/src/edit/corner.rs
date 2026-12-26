//! Fillet and chamfer at the corner of two lines.

use super::{EditResult, End, invalid};
use crate::constraint::Orientation;
use crate::entity::EntityId;
use crate::error::SketchResult;
use crate::geometry::{Curve, Pt, TOL, add, cross, distance, dot, scaled, sub, unit};
use crate::sketch::{Sketch, finite};

/// The corner where two lines meet.
struct Corner {
  point: Pt,
  first_end: End,
  second_end: End,
  /// Unit directions from the corner along the lines, and their lengths.
  first: (Pt, f64),
  second: (Pt, f64),
}

fn ends(curve: &Curve) -> [(End, Pt); 2] {
  [(End::Start, curve.start_point()), (End::End, curve.end_point())]
}

impl Sketch {
  fn corner_of(&self, first: EntityId, second: EntityId) -> SketchResult<Corner> {
    let (Curve::Line { a: a1, b: b1 }, Curve::Line { a: a2, b: b2 }) = (self.curve(first)?, self.curve(second)?) else {
      return Err(invalid("corner", "made of two lines"));
    };
    if first == second {
      return Err(invalid("corner", "made of two different lines"));
    }
    let (c1, c2) = (Curve::Line { a: a1, b: b1 }, Curve::Line { a: a2, b: b2 });
    for (first_end, p) in ends(&c1) {
      for (second_end, q) in ends(&c2) {
        if distance(p, q) <= TOL {
          return Ok(far_sides(p, (first_end, &c1), (second_end, &c2)));
        }
      }
    }
    Err(invalid("corner", "where the two lines meet at an end point"))
  }

  /// Rounds the corner of two lines that meet at an end point with an arc of `radius` that touches both lines. Both
  /// lines keep their entity (and the constraints that still hold); each ends in the tangent point instead of the
  /// corner, which is removed when nothing else uses it, together with the constraints on it. With `constrain` the
  /// arc is `Tangent` to both lines.
  ///
  /// Refused: lines that are not connected at an end point, parallel lines, and a radius whose tangent points would
  /// reach the far end of a line (a line must keep some length). Fillets at both ends of one line are checked one at a
  /// time, so two large fillets can leave a line of almost no length between them.
  pub fn fillet(
    &mut self,
    first: EntityId,
    second: EntityId,
    radius: f64,
    constrain: bool,
  ) -> SketchResult<EditResult> {
    self.atomically(|sketch| sketch.fillet_corner(first, second, radius, constrain))
  }

  fn fillet_corner(
    &mut self,
    first: EntityId,
    second: EntityId,
    radius: f64,
    constrain: bool,
  ) -> SketchResult<EditResult> {
    finite(&[radius])?;
    let corner = self.corner_of(first, second)?;
    let (tangents, center) = fillet_shape(&corner, radius)?;
    self.require_inside(&corner, tangents.2, tangents.2)?;
    let tangents = (tangents.0, tangents.1);
    self.ensure_room(4, 5)?;
    let mut result = EditResult::default();
    let (t1, t2) = self.cut_corner(first, second, &corner, tangents, &mut result)?;
    let arc = self.add_fillet_arc(center, tangents, (t1, t2), &mut result)?;
    if constrain {
      for line in [first, second] {
        let id = self.add_constraint(Orientation::Tangent { a: line, b: arc })?;
        result.created_constraints.push(id);
      }
    }
    Ok(result)
  }

  /// The arc around `center` from one tangent point to the other, counter-clockwise.
  fn add_fillet_arc(
    &mut self,
    center: Pt,
    tangents: (Pt, Pt),
    points: (EntityId, EntityId),
    result: &mut EditResult,
  ) -> SketchResult<EntityId> {
    let c = self.add_point_on(center, None, result)?;
    let (start, end) = if cross(sub(tangents.0, center), sub(tangents.1, center)) > 0.0 {
      points
    } else {
      (points.1, points.0)
    };
    let arc = self.add_arc(c, start, end)?;
    result.created_entities.push(arc);
    Ok(arc)
  }

  /// Cuts the corner off with a straight line `first_distance` along the first line and `second_distance` along the
  /// second, from the corner. Both lines keep their entity (and the constraints that still hold) and end in the new
  /// line's end points. Refused for lines that are not connected at an end point, parallel lines, and distances that
  /// leave a line without length.
  pub fn chamfer(
    &mut self,
    first: EntityId,
    second: EntityId,
    first_distance: f64,
    second_distance: f64,
  ) -> SketchResult<EditResult> {
    self.atomically(|sketch| sketch.chamfer_corner(first, second, first_distance, second_distance))
  }

  fn chamfer_corner(
    &mut self,
    first: EntityId,
    second: EntityId,
    first_distance: f64,
    second_distance: f64,
  ) -> SketchResult<EditResult> {
    finite(&[first_distance, second_distance])?;
    let corner = self.corner_of(first, second)?;
    if first_distance <= TOL || second_distance <= TOL || cross(corner.first.0, corner.second.0).abs() < 1e-6 {
      return Err(invalid(
        "chamfer",
        "positive distances at a corner of two lines that are not parallel",
      ));
    }
    self.require_inside(&corner, first_distance, second_distance)?;
    let tangents = (
      add(corner.point, scaled(corner.first.0, first_distance)),
      add(corner.point, scaled(corner.second.0, second_distance)),
    );
    self.ensure_room(3, 2)?;
    let mut result = EditResult::default();
    let (t1, t2) = self.cut_corner(first, second, &corner, tangents, &mut result)?;
    let line = self.add_line(t1, t2)?;
    result.created_entities.push(line);
    Ok(result)
  }

  fn require_inside(&self, corner: &Corner, first: f64, second: f64) -> SketchResult<()> {
    if first >= corner.first.1 - TOL || second >= corner.second.1 - TOL {
      return Err(invalid("corner cut", "shorter than the lines it is cut from"));
    }
    Ok(())
  }

  /// Moves the ends of both lines from the corner to new points and removes the corner when it is no longer used.
  fn cut_corner(
    &mut self,
    first: EntityId,
    second: EntityId,
    corner: &Corner,
    points: (Pt, Pt),
    result: &mut EditResult,
  ) -> SketchResult<(EntityId, EntityId)> {
    let old = (
      self.end_point_of(first, corner.first_end)?,
      self.end_point_of(second, corner.second_end)?,
    );
    let t1 = self.add_point_on(points.0, None, result)?;
    let t2 = self.add_point_on(points.1, None, result)?;
    self.replace_end(first, corner.first_end, t1, result)?;
    self.replace_end(second, corner.second_end, t2, result)?;
    self.prune_point(old.0, result);
    self.prune_point(old.1, result);
    Ok((t1, t2))
  }
}

/// The tangent points, the reach along the lines (third) and the centre of the fillet arc.
fn fillet_shape(corner: &Corner, radius: f64) -> SketchResult<((Pt, Pt, f64), Pt)> {
  let (u, v) = (corner.first.0, corner.second.0);
  let half = dot(u, v).clamp(-1.0, 1.0).acos() / 2.0;
  if radius <= TOL || half.sin() < 1e-6 || half.cos() < 1e-6 {
    return Err(invalid(
      "fillet",
      "a positive radius at a corner that is neither straight nor folded back",
    ));
  }
  let reach = radius / half.tan();
  let tangents = (
    add(corner.point, scaled(u, reach)),
    add(corner.point, scaled(v, reach)),
    reach,
  );
  Ok((
    tangents,
    add(corner.point, scaled(unit(add(u, v)), radius / half.sin())),
  ))
}

/// The corner with the directions and lengths of both lines seen from it.
fn far_sides(point: Pt, first: (End, &Curve), second: (End, &Curve)) -> Corner {
  let side = |(end, curve): (End, &Curve)| {
    let far = if end == End::Start {
      curve.end_point()
    } else {
      curve.start_point()
    };
    (unit(sub(far, point)), distance(far, point))
  };
  Corner {
    point,
    first_end: first.0,
    second_end: second.0,
    first: side(first),
    second: side(second),
  }
}
