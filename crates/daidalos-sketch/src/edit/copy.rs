//! Copying entities with a transformation, and mirroring.

use std::collections::{BTreeMap, BTreeSet};

use super::{EditResult, invalid};
use crate::constraint::{Constraint, Orientation, Position};
use crate::entity::{EntityId, EntityKind};
use crate::error::SketchResult;
use crate::geometry::{Pt, TOL, add, dot, length, scaled, sub, unit};
use crate::sketch::Sketch;

/// Old entity and its copy.
pub(crate) type Copies = Vec<(EntityId, EntityId)>;

impl Sketch {
  /// Copies the entities (and the points they are built from) with every point moved by `place`. `flip` is true for a
  /// transformation that reverses the direction of rotation (a mirror): arcs then swap their end points so they stay
  /// counter-clockwise. The copies are not constrained; the copied construction flags are kept.
  pub(crate) fn copy_entities(
    &mut self,
    ids: &[EntityId],
    place: &dyn Fn(Pt) -> Pt,
    flip: bool,
    result: &mut EditResult,
  ) -> SketchResult<Copies> {
    let selected = self.selection(ids)?;
    self.ensure_room(selected.len(), selected.len())?;
    let (points, curves): (Vec<EntityId>, Vec<EntityId>) = selected.iter().partition(|&&id| self.is_point(id));
    let mut copies: BTreeMap<EntityId, EntityId> = BTreeMap::new();
    for old in points {
      let (x, y) = place(self.point(old)?);
      let new = self.add_point(x, y)?;
      result.created_entities.push(new);
      copies.insert(old, new);
    }
    for old in curves {
      let new = self.copy_curve(old, &copies, flip)?;
      result.created_entities.push(new);
      copies.insert(old, new);
    }
    Ok(copies.into_iter().collect())
  }

  /// The entities and the points they are built from.
  pub(crate) fn selection(&self, ids: &[EntityId]) -> SketchResult<BTreeSet<EntityId>> {
    let mut selected = BTreeSet::new();
    for &id in ids {
      selected.insert(id);
      selected.extend(self.entity(id)?.kind.references());
    }
    Ok(selected)
  }

  fn copy_curve(&mut self, old: EntityId, copies: &BTreeMap<EntityId, EntityId>, flip: bool) -> SketchResult<EntityId> {
    let entity = self.entity(old)?.clone();
    let at = |id: &EntityId| copies[id];
    let new = match &entity.kind {
      EntityKind::Line { a, b } => self.add_line(at(a), at(b)),
      EntityKind::Circle { .. } | EntityKind::Arc { .. } => self.copy_round(old, &entity.kind, copies, flip),
      kind => self.copy_other(kind, copies),
    }?;
    self.set_construction(new, entity.construction)?;
    Ok(new)
  }

  /// Copies a circle or an arc (a flipped arc swaps its end points).
  fn copy_round(
    &mut self,
    old: EntityId,
    kind: &EntityKind,
    copies: &BTreeMap<EntityId, EntityId>,
    flip: bool,
  ) -> SketchResult<EntityId> {
    let at = |id: &EntityId| copies[id];
    match kind {
      EntityKind::Arc { center, start, end, .. } if flip => self.add_arc(at(center), at(end), at(start)),
      EntityKind::Arc { center, start, end, .. } => self.add_arc(at(center), at(start), at(end)),
      EntityKind::Circle { center, .. } => self.add_circle(at(center), self.radius(old)?),
      _ => Err(invalid("copy", "applied to circles and arcs here")),
    }
  }

  /// Copies an ellipse or a spline.
  fn copy_other(&mut self, kind: &EntityKind, copies: &BTreeMap<EntityId, EntityId>) -> SketchResult<EntityId> {
    let at = |id: &EntityId| copies[id];
    match kind {
      EntityKind::Ellipse { center, major, minor } => {
        let minor = self.params()[*minor];
        self.add_ellipse(at(center), at(major), minor)
      }
      EntityKind::Spline { kind, points, degree } => {
        let points: Vec<EntityId> = points.iter().map(at).collect();
        self.add_spline(*kind, &points, *degree)
      }
      _ => Err(invalid("copy", "applied to curves here")),
    }
  }

  /// Mirrors entities about the line `axis`: the copies are placed as mirror images and arcs keep their counter-
  /// clockwise direction. The axis itself is skipped when it is among the entities.
  ///
  /// With `constrain` every copied point is `Symmetric` to its original about the axis, and a copied circle gets an
  /// `Equal` radius constraint (arcs get theirs from their end points).
  pub fn mirror(&mut self, entities: &[EntityId], axis: EntityId, constrain: bool) -> SketchResult<EditResult> {
    self.atomically(|sketch| sketch.mirror_entities(entities, axis, constrain))
  }

  fn mirror_entities(&mut self, entities: &[EntityId], axis: EntityId, constrain: bool) -> SketchResult<EditResult> {
    let crate::geometry::Curve::Line { a, b } = self.curve(axis)? else {
      return Err(crate::sketch::wrong_kind(axis, "a line"));
    };
    if length(sub(b, a)) <= TOL {
      return Err(invalid("mirror axis", "longer than zero"));
    }
    let ids: Vec<EntityId> = entities.iter().copied().filter(|&id| id != axis).collect();
    let n = unit(sub(b, a));
    let place = move |p: Pt| {
      let along = dot(sub(p, a), n);
      let foot = add(a, scaled(n, along));
      sub(scaled(foot, 2.0), p)
    };
    let mut result = EditResult::default();
    let copies = self.copy_entities(&ids, &place, true, &mut result)?;
    if constrain {
      self.constrain_mirror(&copies, axis, &mut result)?;
    }
    Ok(result)
  }

  fn constrain_mirror(&mut self, copies: &Copies, axis: EntityId, result: &mut EditResult) -> SketchResult<()> {
    for &(old, new) in copies {
      let constraint = match self.entity(old)?.kind {
        EntityKind::Point { .. } => Some(Constraint::from(Position::Symmetric { a: old, b: new, axis })),
        EntityKind::Circle { .. } => Some(Constraint::from(Orientation::Equal { a: old, b: new })),
        _ => None,
      };
      if let Some(constraint) = constraint {
        let id = self.add_constraint(constraint)?;
        result.created_constraints.push(id);
      }
    }
    Ok(())
  }
}
