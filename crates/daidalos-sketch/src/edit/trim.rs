//! Trim and extend.

use std::f64::consts::TAU;

use super::{EditResult, End, invalid};
use crate::constraint::Orientation;
use crate::entity::{EntityId, EntityKind};
use crate::error::{SketchError, SketchResult};
use crate::geometry::{Curve, Pt, TOL, distance};
use crate::sketch::{Sketch, finite};

/// The span (arc-length coordinates, `to` may exceed the extent for a circle) that trimming an open curve removes.
fn open_span(cuts: &[Cut], click: f64, extent: f64) -> (f64, f64) {
  let inner = || cuts.iter().filter(|cut| cut.s > TOL && cut.s < extent - TOL);
  let before = inner()
    .filter(|cut| cut.s < click)
    .map(|cut| cut.s)
    .next_back()
    .unwrap_or(0.0);
  let after = inner().find(|cut| cut.s > click).map_or(extent, |cut| cut.s);
  (before, after)
}

/// The span that trimming a circle removes: between the cuts around the click, going round the circle.
fn circle_span(cuts: &[Cut], click: f64, extent: f64) -> SketchResult<(f64, f64)> {
  if cuts.is_empty() {
    return Ok((0.0, extent));
  }
  if cuts.len() < 2 {
    return Err(invalid("trim", "a circle cut at two places at least"));
  }
  let before = cuts
    .iter()
    .rev()
    .find(|cut| cut.s <= click)
    .map_or(cuts[cuts.len() - 1].s - extent, |cut| cut.s);
  let after = cuts
    .iter()
    .find(|cut| cut.s > click)
    .map_or(cuts[0].s + extent, |cut| cut.s);
  Ok((before, after))
}

/// A point where another entity cuts the curve being trimmed.
#[derive(Debug, Clone, Copy)]
struct Cut {
  /// Arc-length coordinate on the trimmed curve.
  s: f64,
  point: Pt,
  cutter: EntityId,
}

impl Sketch {
  /// Every line, circle and arc other than `entity` that meets it, as cuts in the order along the curve.
  fn cuts_of(&self, entity: EntityId, curve: &Curve) -> Vec<Cut> {
    let mut cuts = Vec::new();
    for (other, _) in self.entities() {
      let Some(candidate) = (other != entity).then(|| self.curve(other).ok()).flatten() else {
        continue;
      };
      for point in curve.hits(&candidate, TOL) {
        if let Some(s) = curve.clamped_coordinate(point, TOL) {
          cuts.push(Cut {
            s,
            point,
            cutter: other,
          });
        }
      }
    }
    cuts.sort_by(|a, b| a.s.total_cmp(&b.s));
    cuts.dedup_by(|b, a| (b.s - a.s).abs() <= TOL);
    // On a circle the end of the range is the start again: a cut at s = 0 and one at s = 2 pi r are the same.
    if curve.is_closed() && cuts.len() > 1 && cuts[0].s + curve.extent() - cuts[cuts.len() - 1].s <= TOL {
      cuts.pop();
    }
    cuts
  }

  /// Trims the line, circle or arc `entity` at the place `at` (the click): the part between the two nearest cuts by
  /// other entities around the click is removed.
  ///
  /// - A line or arc cut on one side only is shortened (the entity and its remaining constraints stay), cut on both
  ///   sides it is split in two (the second piece is a new entity; an arc piece gets an `Equal` radius constraint to
  ///   the first), without any cut it is deleted. The new end points are constrained to lie on the entities that
  ///   cut.
  /// - A circle with at least two cuts becomes an arc (the circle is removed together with its constraints; its
  ///   centre point is kept); without a cut it is deleted. One cut cannot be trimmed and is an error.
  /// - Tangent contact with another curve counts as a cut. Cuts are found against all other lines, circles and arcs, construction geometry included. A cut at an end
  ///   point of the entity does not split it.
  pub fn trim(&mut self, entity: EntityId, at: (f64, f64)) -> SketchResult<EditResult> {
    self.atomically(|sketch| sketch.trim_entity(entity, at))
  }

  /// The part of the curve that [`trim`](Self::trim) at `at` would remove, as a polyline (a line has two points, an
  /// arc or circle is sampled), for a hover preview. Errors like `trim` does when there is nothing to trim (a circle
  /// with one cut).
  pub fn trim_preview(&self, entity: EntityId, at: (f64, f64)) -> SketchResult<Vec<(f64, f64)>> {
    finite(&[at.0, at.1])?;
    let curve = self.curve(entity)?;
    let click = curve.clamped_coordinate(curve.closest_point(at), TOL).unwrap_or(0.0);
    let cuts = self.cuts_of(entity, &curve);
    let extent = curve.extent();
    let (from, to) = if let Curve::Circle { .. } = curve {
      circle_span(&cuts, click, extent)?
    } else {
      open_span(&cuts, click, extent)
    };
    let steps = if matches!(curve, Curve::Line { .. }) { 1 } else { 48 };
    Ok(
      (0..=steps)
        .map(|step| curve.point_at(from + (to - from) * step as f64 / steps as f64))
        .collect(),
    )
  }

  fn trim_entity(&mut self, entity: EntityId, at: (f64, f64)) -> SketchResult<EditResult> {
    finite(&[at.0, at.1])?;
    let curve = self.curve(entity)?;
    let click = curve.clamped_coordinate(curve.closest_point(at), TOL).unwrap_or(0.0);
    let cuts = self.cuts_of(entity, &curve);
    if let Curve::Circle { .. } = curve {
      return self.trim_circle(entity, &cuts, click);
    }
    self.trim_open(entity, &curve, cuts, click)
  }

  /// Trims a line or arc: the part between the nearest inner cuts around the click goes.
  fn trim_open(&mut self, entity: EntityId, curve: &Curve, cuts: Vec<Cut>, click: f64) -> SketchResult<EditResult> {
    let extent = curve.extent();
    let inner: Vec<Cut> = cuts
      .into_iter()
      .filter(|cut| cut.s > TOL && cut.s < extent - TOL)
      .collect();
    let before = inner.iter().rev().find(|cut| cut.s < click).copied();
    let after = inner.iter().find(|cut| cut.s > click).copied();
    self.ensure_room(4, 6)?;
    match (before, after) {
      (None, None) => self.delete_curve(entity),
      (Some(before), None) => self.cut_end(entity, End::End, before),
      (None, Some(after)) => self.cut_end(entity, End::Start, after),
      (Some(before), Some(after)) => self.split(entity, before, after),
    }
  }

  fn delete_curve(&mut self, entity: EntityId) -> SketchResult<EditResult> {
    let points = self.entity(entity)?.kind.references();
    let mut result = EditResult::default();
    result.absorb(self.remove_entity(entity)?);
    for point in points {
      self.prune_point(point, &mut result);
    }
    Ok(result)
  }

  /// Replaces one end of the curve by a new point at the cut.
  fn cut_end(&mut self, entity: EntityId, end: End, cut: Cut) -> SketchResult<EditResult> {
    let mut result = EditResult::default();
    let old = self.end_point_of(entity, end)?;
    let point = self.add_point_on(cut.point, Some(cut.cutter), &mut result)?;
    self.replace_end(entity, end, point, &mut result)?;
    self.prune_point(old, &mut result);
    Ok(result)
  }

  /// Keeps the part before `before` on the entity and moves the part after `after` into a new entity.
  fn split(&mut self, entity: EntityId, before: Cut, after: Cut) -> SketchResult<EditResult> {
    let mut result = EditResult::default();
    let old_end = self.end_point_of(entity, End::End)?;
    let first_end = self.add_point_on(before.point, Some(before.cutter), &mut result)?;
    let second_start = self.add_point_on(after.point, Some(after.cutter), &mut result)?;
    let second = match self.entity(entity)?.kind.clone() {
      EntityKind::Arc { center, .. } => {
        let arc = self.add_arc(center, second_start, old_end)?;
        let equal = self.add_constraint(Orientation::Equal { a: entity, b: arc })?;
        result.created_constraints.push(equal);
        arc
      }
      _ => self.add_line(second_start, old_end)?,
    };
    result.created_entities.push(second);
    self.replace_end(entity, End::End, first_end, &mut result)?;
    Ok(result)
  }

  fn trim_circle(&mut self, entity: EntityId, cuts: &[Cut], click: f64) -> SketchResult<EditResult> {
    if cuts.is_empty() {
      return self.delete_curve(entity);
    }
    if cuts.len() < 2 {
      return Err(invalid("trim", "a circle cut at two places at least"));
    }
    self.ensure_room(3, 6)?;
    let EntityKind::Circle { center, .. } = self.entity(entity)?.kind else {
      return Err(invalid("trim", "applied to a circle"));
    };
    let before = cuts
      .iter()
      .rev()
      .find(|cut| cut.s <= click)
      .unwrap_or(&cuts[cuts.len() - 1]);
    let after = cuts.iter().find(|cut| cut.s > click).unwrap_or(&cuts[0]);
    let mut result = EditResult::default();
    let start = self.add_point_on(after.point, Some(after.cutter), &mut result)?;
    let end = self.add_point_on(before.point, Some(before.cutter), &mut result)?;
    let arc = self.add_arc(center, start, end)?;
    result.created_entities.push(arc);
    result.absorb(self.remove_entity(entity)?);
    Ok(result)
  }

  /// Extends the line or arc `entity` at the end nearer to `near` until it meets the nearest other line, circle or
  /// arc (the meeting point has to lie on that entity itself, not on its extension). The end point is replaced by a
  /// new point constrained to lie on the entity that is met. A circle cannot be extended.
  pub fn extend(&mut self, entity: EntityId, near: (f64, f64)) -> SketchResult<EditResult> {
    self.atomically(|sketch| sketch.extend_entity(entity, near))
  }

  fn extend_entity(&mut self, entity: EntityId, near: (f64, f64)) -> SketchResult<EditResult> {
    finite(&[near.0, near.1])?;
    let curve = self.curve(entity)?;
    if curve.is_closed() {
      return Err(invalid("extend", "applied to a line or arc"));
    }
    let end = if distance(curve.start_point(), near) < distance(curve.end_point(), near) {
      End::Start
    } else {
      End::End
    };
    let (point, cutter) = self
      .nearest_extension(entity, &curve, end)
      .ok_or(SketchError::NothingToExtendTo(entity.index()))?;
    self.ensure_room(1, 2)?;
    let mut result = EditResult::default();
    let old = self.end_point_of(entity, end)?;
    let new = self.add_point_on(point, Some(cutter), &mut result)?;
    self.replace_end(entity, end, new, &mut result)?;
    self.prune_point(old, &mut result);
    Ok(result)
  }

  /// The nearest place beyond `end` where the curve, continued, meets another entity.
  fn nearest_extension(&self, entity: EntityId, curve: &Curve, end: End) -> Option<(Pt, EntityId)> {
    let mut best: Option<(f64, Pt, EntityId)> = None;
    for (other, _) in self.entities().filter(|(other, _)| *other != entity) {
      let Ok(candidate) = self.curve(other) else { continue };
      for point in curve.carrier_hits(&candidate, TOL) {
        let Some(beyond) = overshoot(curve, point, end).filter(|beyond| *beyond > TOL) else {
          continue;
        };
        if candidate.contains(point, TOL) && best.is_none_or(|(known, ..)| beyond < known) {
          best = Some((beyond, point, other));
        }
      }
    }
    best.map(|(_, point, cutter)| (point, cutter))
  }
}

/// How far beyond `end` the carrier point `p` lies, measured along the curve; `None` when it is not on the
/// extension (a point of an arc's own circle behind the arc's other end is not).
fn overshoot(curve: &Curve, p: Pt, end: End) -> Option<f64> {
  let s = curve.coordinate_of(p);
  let extent = curve.extent();
  match (curve, end) {
    (Curve::Line { .. }, End::End) => Some(s - extent),
    (Curve::Line { .. }, End::Start) => Some(-s),
    (Curve::Arc { r, .. }, End::End) => within_gap((s - extent).rem_euclid(TAU * r), curve, *r),
    (Curve::Arc { r, .. }, End::Start) => within_gap((-s).rem_euclid(TAU * r), curve, *r),
    (Curve::Circle { .. }, _) => None,
  }
}

/// A distance around the circle is on the extension when it does not run into the arc again.
fn within_gap(around: f64, curve: &Curve, r: f64) -> Option<f64> {
  (around < TAU * r - curve.extent() - TOL).then_some(around)
}
