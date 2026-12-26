//! Offset of a chain of lines and arcs, or of one circle.

use std::f64::consts::{PI, TAU};

use super::{EditResult, invalid};
use crate::constraint::{Dimension, Orientation};
use crate::entity::{EntityId, EntityKind};
use crate::error::SketchResult;
use crate::geometry::{Curve, Pt, TOL, add, angle_of, distance, scaled, sub, unit};
use crate::sketch::{Sketch, finite};

/// The most elements of one offset chain.
const MAX_CHAIN: usize = 1000;
/// A corner of the offset may lie this many offset distances away from the offset of the corner (a sharper corner
/// would send the mitre far away and is refused).
const MITER_LIMIT: f64 = 10.0;

/// A curve of the chain seen in the direction of travel.
#[derive(Debug, Clone, Copy)]
struct Link {
  curve: Curve,
  reversed: bool,
}

impl Link {
  fn first(&self) -> Pt {
    if self.reversed {
      self.curve.end_point()
    } else {
      self.curve.start_point()
    }
  }

  fn last(&self) -> Pt {
    if self.reversed {
      self.curve.start_point()
    } else {
      self.curve.end_point()
    }
  }

  /// The curve offset to the left of the direction of travel (to the right for a negative distance).
  fn shifted(&self, distance: f64) -> SketchResult<Curve> {
    match self.curve {
      Curve::Line { a, b } => {
        let normal = self.left_normal();
        Ok(Curve::Line {
          a: add(a, scaled(normal, distance)),
          b: add(b, scaled(normal, distance)),
        })
      }
      Curve::Arc { c, r, start, sweep } => {
        let radius = if self.reversed { r + distance } else { r - distance };
        if radius <= TOL {
          return Err(invalid(
            "offset",
            "smaller than the radius of the arcs it turns inwards on",
          ));
        }
        Ok(Curve::Arc {
          c,
          r: radius,
          start,
          sweep,
        })
      }
      Curve::Circle { .. } => Err(invalid("offset", "applied to lines and arcs in a chain")),
    }
  }

  fn left_normal(&self) -> Pt {
    let Curve::Line { a, b } = self.curve else {
      return (0.0, 0.0);
    };
    let direction = unit(sub(b, a));
    let direction = if self.reversed {
      scaled(direction, -1.0)
    } else {
      direction
    };
    (-direction.1, direction.0)
  }

  /// The place where the offset curve starts or ends when the chain is offset without mitring.
  fn offset_of(&self, point: Pt, distance: f64, shifted: &Curve) -> Pt {
    match (self.curve, shifted) {
      (Curve::Arc { c, .. }, Curve::Arc { r, .. }) => add(c, scaled(unit(sub(point, c)), *r)),
      _ => add(point, scaled(self.left_normal(), distance)),
    }
  }
}

fn check_input(chain: &[EntityId], distance: f64) -> SketchResult<()> {
  finite(&[distance])?;
  if distance.abs() <= TOL || chain.is_empty() || chain.len() > MAX_CHAIN {
    return Err(invalid("offset", "a non-zero distance of a chain of 1 to 1000 curves"));
  }
  Ok(())
}

/// Orients the curves along the chain. Returns the `reversed` flag of every curve and whether the chain closes.
fn orient(curves: &[Curve]) -> SketchResult<(Vec<bool>, bool)> {
  let mut reversed = vec![false; curves.len()];
  if curves.len() > 1 {
    let (first_end, _) =
      touching(&curves[0], &curves[1]).ok_or_else(|| invalid("chain", "connected end to end in the given order"))?;
    reversed[0] = first_end == 0;
  }
  for index in 1..curves.len() {
    let previous = Link {
      curve: curves[index - 1],
      reversed: reversed[index - 1],
    };
    let current = &curves[index];
    reversed[index] = if distance(previous.last(), current.start_point()) <= TOL {
      false
    } else if distance(previous.last(), current.end_point()) <= TOL {
      true
    } else {
      return Err(invalid("chain", "connected end to end in the given order"));
    };
  }
  let (first, last) = (link(curves, &reversed, 0), link(curves, &reversed, curves.len() - 1));
  Ok((
    reversed,
    curves.len() > 1 && distance(last.last(), first.first()) <= TOL,
  ))
}

fn link(curves: &[Curve], reversed: &[bool], index: usize) -> Link {
  Link {
    curve: curves[index],
    reversed: reversed[index],
  }
}

/// The end of `a` (0 start, 1 end) and of `b` that touch each other, if any.
fn touching(a: &Curve, b: &Curve) -> Option<(usize, usize)> {
  let ends = |curve: &Curve| [curve.start_point(), curve.end_point()];
  for (i, p) in ends(a).into_iter().enumerate() {
    for (j, q) in ends(b).into_iter().enumerate() {
      if distance(p, q) <= TOL {
        return Some((i, j));
      }
    }
  }
  None
}

/// The corner of two consecutive offset curves.
fn joint(left: &Link, right: &Link, shifted: (&Curve, &Curve), distance_: f64) -> SketchResult<Pt> {
  let end = left.offset_of(left.last(), distance_, shifted.0);
  let start = right.offset_of(right.first(), distance_, shifted.1);
  if distance(end, start) <= TOL {
    return Ok(end);
  }
  let reach = MITER_LIMIT * distance_.abs();
  shifted
    .0
    .carrier_hits(shifted.1, TOL)
    .into_iter()
    .filter(|&p| distance(p, end) <= reach && distance(p, start) <= reach)
    .min_by(|&p, &q| distance(p, end).total_cmp(&distance(q, end)))
    .ok_or_else(|| invalid("offset", "of a chain whose offset curves meet at every corner"))
}

/// What the chain offsets to: corner points and, per curve, the offset curve.
struct Plan {
  joints: Vec<Pt>,
  closed: bool,
}

fn plan(links: &[Link], closed: bool, distance_: f64) -> SketchResult<Plan> {
  let shifted: Vec<Curve> = links
    .iter()
    .map(|link| link.shifted(distance_))
    .collect::<SketchResult<_>>()?;
  let count = links.len();
  let mut joints = Vec::with_capacity(count + 1);
  let first = &links[0];
  if !closed {
    joints.push(first.offset_of(first.first(), distance_, &shifted[0]));
  }
  for index in 0..count - 1 + usize::from(closed) {
    let next = (index + 1) % count;
    joints.push(joint(
      &links[index],
      &links[next],
      (&shifted[index], &shifted[next]),
      distance_,
    )?);
  }
  if closed {
    joints.rotate_right(1);
  } else {
    let last = &links[count - 1];
    joints.push(last.offset_of(last.last(), distance_, &shifted[count - 1]));
  }
  check_arcs(links, &shifted, &joints, closed)?;
  check_lines(links, &joints, closed)?;
  Ok(Plan { joints, closed })
}

/// An offset line has to keep its direction and some length: an inward offset that is too deep collapses or inverts
/// it.
fn check_lines(links: &[Link], joints: &[Pt], closed: bool) -> SketchResult<()> {
  for (index, link) in links.iter().enumerate() {
    if !matches!(link.curve, Curve::Line { .. }) {
      continue;
    }
    let (from, to) = ends_of(index, closed, links.len());
    let along = unit(sub(link.last(), link.first()));
    let moved = sub(joints[to], joints[from]);
    if moved.0 * along.0 + moved.1 * along.1 <= TOL {
      return Err(invalid("offset", "small enough that no line collapses or turns around"));
    }
  }
  Ok(())
}

/// An offset arc has to keep its direction: its new end points may not swap or sweep much more or less.
fn check_arcs(links: &[Link], shifted: &[Curve], joints: &[Pt], closed: bool) -> SketchResult<()> {
  for (index, (link, offset)) in links.iter().zip(shifted).enumerate() {
    let (Curve::Arc { c, sweep, .. }, Curve::Arc { .. }) = (link.curve, offset) else {
      continue;
    };
    let (from, to) = ends_of(index, closed, links.len());
    let (first, second) = if link.reversed { (to, from) } else { (from, to) };
    let new_sweep = (angle_of(c, joints[second]) - angle_of(c, joints[first])).rem_euclid(TAU);
    if (new_sweep - sweep).abs() >= PI {
      return Err(invalid(
        "offset",
        "small enough that no arc collapses or turns inside out",
      ));
    }
  }
  Ok(())
}

/// The joint indices at the start and end (in the direction of travel) of curve `index`.
fn ends_of(index: usize, closed: bool, count: usize) -> (usize, usize) {
  if closed {
    (index, (index + 1) % count)
  } else {
    (index, index + 1)
  }
}

impl Sketch {
  /// Offsets a chain of lines and arcs, given in order and connected end to end (the end point of one is the start or
  /// end point of the next; the last may meet the first to close the chain), by `distance` millimetres to the left of
  /// the direction of travel, to the right for a negative distance. The direction of travel follows the order of the
  /// chain. Corners are mitred: the offset curves are cut or extended to meet. Arcs keep their centre, a line
  /// offset to the left of a counter-clockwise arc shrinks its radius.
  ///
  /// A single circle is offset to a concentric circle of radius `r + distance` (a positive distance grows it).
  ///
  /// New geometry is created; the original is untouched. With `constrain` every new line is parallel to its original
  /// at the distance (`Parallel` and `Distance`), and new arcs and circles share the centre point of the original
  /// (so they stay concentric) instead of getting a copy of it. The radius difference of arcs has no constraint of
  /// its own.
  ///
  /// Refused: an empty or longer than 1000 element chain, a chain that is not connected in the given order, a
  /// distance of zero, arcs that would collapse, and corners sharper than ten times the distance.
  pub fn offset(&mut self, chain: &[EntityId], distance: f64, constrain: bool) -> SketchResult<EditResult> {
    self.atomically(|sketch| sketch.offset_chain(chain, distance, constrain))
  }

  fn offset_chain(&mut self, chain: &[EntityId], distance: f64, constrain: bool) -> SketchResult<EditResult> {
    check_input(chain, distance)?;
    let curves: Vec<Curve> = chain.iter().map(|&id| self.curve(id)).collect::<SketchResult<_>>()?;
    if let [Curve::Circle { r, .. }] = curves[..] {
      return self.offset_circle(chain[0], r + distance, constrain);
    }
    let (reversed, closed) = orient(&curves)?;
    let links: Vec<Link> = (0..curves.len()).map(|index| link(&curves, &reversed, index)).collect();
    let plan = plan(&links, closed, distance)?;
    self.ensure_room(2 * chain.len() + 1, 3 * chain.len())?;
    self.build_offset(chain, &links, &plan, distance, constrain)
  }

  fn offset_circle(&mut self, circle: EntityId, radius: f64, constrain: bool) -> SketchResult<EditResult> {
    if radius <= TOL {
      return Err(invalid(
        "offset",
        "smaller than the radius of the circle it turns inwards on",
      ));
    }
    self.ensure_room(2, 0)?;
    let mut result = EditResult::default();
    let EntityKind::Circle { center, .. } = self.entity(circle)?.kind else {
      return Err(invalid("offset", "applied to a circle"));
    };
    let center = self.copy_or_share(center, constrain, &mut result)?;
    let new = self.add_circle(center, radius)?;
    result.created_entities.push(new);
    Ok(result)
  }

  /// The centre to build an offset curve on: the original point, or (without `constrain`) a copy of it.
  fn copy_or_share(&mut self, point: EntityId, share: bool, result: &mut EditResult) -> SketchResult<EntityId> {
    if share {
      return Ok(point);
    }
    let (x, y) = self.point(point)?;
    let copy = self.add_point(x, y)?;
    result.created_entities.push(copy);
    Ok(copy)
  }

  fn build_offset(
    &mut self,
    chain: &[EntityId],
    links: &[Link],
    plan: &Plan,
    distance: f64,
    constrain: bool,
  ) -> SketchResult<EditResult> {
    let mut result = EditResult::default();
    let mut points = Vec::with_capacity(plan.joints.len());
    for &joint in &plan.joints {
      points.push(self.add_point_on(joint, None, &mut result)?);
    }
    let count = links.len();
    for index in 0..count {
      let (from, to) = ends_of(index, plan.closed, count);
      let created = self.offset_curve(
        chain[index],
        &links[index],
        (points[from], points[to]),
        constrain,
        &mut result,
      )?;
      result.created_entities.push(created);
      if constrain && matches!(links[index].curve, Curve::Line { .. }) {
        self.constrain_offset_line(chain[index], created, points[from], distance, &mut result)?;
      }
    }
    Ok(result)
  }

  fn offset_curve(
    &mut self,
    original: EntityId,
    link: &Link,
    ends: (EntityId, EntityId),
    constrain: bool,
    result: &mut EditResult,
  ) -> SketchResult<EntityId> {
    match self.entity(original)?.kind {
      EntityKind::Arc { center, .. } => {
        let center = self.copy_or_share(center, constrain, result)?;
        let (start, end) = if link.reversed { (ends.1, ends.0) } else { ends };
        self.add_arc(center, start, end)
      }
      _ => self.add_line(ends.0, ends.1),
    }
  }

  fn constrain_offset_line(
    &mut self,
    original: EntityId,
    created: EntityId,
    start: EntityId,
    distance: f64,
    result: &mut EditResult,
  ) -> SketchResult<()> {
    let parallel = self.add_constraint(Orientation::Parallel {
      a: created,
      b: original,
    })?;
    let apart = self.add_constraint(Dimension::Distance {
      a: start,
      b: original,
      value: distance.abs(),
    })?;
    result.created_constraints.extend([parallel, apart]);
    Ok(())
  }
}
