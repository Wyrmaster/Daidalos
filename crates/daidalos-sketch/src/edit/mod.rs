//! Sketch operations: trim, extend, offset, mirror, patterns, fillet and chamfer, and snapping.
//!
//! Operations change the sketch and return an [`EditResult`] that lists what was created and removed, so the model
//! can update the UI and its undo history. They check everything that can fail (kinds, values, size limits) before the
//! first change, so a refused operation leaves the sketch untouched. They do not solve: the new geometry is placed
//! exactly, and the constraints they add hold at the placed geometry; call [`Sketch::solve`](crate::Sketch::solve)
//! afterwards.
//!
//! Operations that shorten or lengthen a line or arc keep the entity (and the constraints on it that still hold):
//! its end point is replaced by a new point instead of moving the old one, so other geometry that shares the old
//! point stays where it is. Constraints that were satisfied before and are violated afterwards (a length dimension on
//! a trimmed line) are removed and listed in the result.

mod copy;
mod corner;
mod offset;
mod pattern;
mod snap;
mod trim;

pub use pattern::{CircularPattern, MAX_PATTERN_COPIES, RectangularPattern};
pub use snap::{MAX_SNAP_CANDIDATES, SnapCandidate, SnapKind, SnapQuery};

use crate::constraint::{Constraint, ConstraintId, Position};
use crate::entity::{EntityId, EntityKind};
use crate::error::{SketchError, SketchResult};
use crate::geometry::{Pt, TOL};
use crate::sketch::{MAX_CONSTRAINTS, MAX_ENTITIES, Removal, Sketch};

/// What an operation changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditResult {
  /// New entities (points, curves), in creation order.
  pub created_entities: Vec<EntityId>,
  /// Removed entities (including points that became unused).
  pub removed_entities: Vec<EntityId>,
  /// New constraints the user can see.
  pub created_constraints: Vec<ConstraintId>,
  /// Removed constraints, internal ones included: constraints of removed entities and constraints that no longer hold.
  pub removed_constraints: Vec<ConstraintId>,
}

impl EditResult {
  pub(crate) fn absorb(&mut self, removal: Removal) {
    self.removed_entities.extend(removal.entities);
    self.removed_constraints.extend(removal.constraints);
  }
}

/// Which end of a line or arc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
  /// The first point (`a` of a line, the start of an arc).
  Start,
  /// The last point (`b` of a line, the end of an arc).
  End,
}

pub(crate) fn invalid(what: &'static str, requirement: &'static str) -> SketchError {
  SketchError::InvalidValue { what, requirement }
}

impl Sketch {
  /// Runs an edit and restores the sketch when it fails, so a refused operation changes nothing.
  pub(crate) fn atomically<T>(&mut self, edit: impl FnOnce(&mut Self) -> SketchResult<T>) -> SketchResult<T> {
    let backup = self.clone();
    let outcome = edit(self);
    if outcome.is_err() {
      *self = backup;
    }
    outcome
  }

  /// Fails when `entities` more entities or `constraints` more constraints would not fit.
  pub(crate) fn ensure_room(&self, entities: usize, constraints: usize) -> SketchResult<()> {
    if self.entity_count() + entities > MAX_ENTITIES {
      return Err(SketchError::TooManyEntities(MAX_ENTITIES));
    }
    if self.constraints().count() + constraints > MAX_CONSTRAINTS {
      return Err(SketchError::TooManyConstraints(MAX_CONSTRAINTS));
    }
    Ok(())
  }

  /// The point entity at one end of a line or arc.
  pub(crate) fn end_point_of(&self, entity: EntityId, end: End) -> SketchResult<EntityId> {
    match (&self.entity(entity)?.kind, end) {
      (EntityKind::Line { a, .. }, End::Start) | (EntityKind::Arc { start: a, .. }, End::Start) => Ok(*a),
      (EntityKind::Line { b, .. }, End::End) | (EntityKind::Arc { end: b, .. }, End::End) => Ok(*b),
      _ => Err(crate::sketch::wrong_kind(entity, "a line or arc")),
    }
  }

  /// Adds a point; with a `cutter` it is also constrained to lie on that entity.
  pub(crate) fn add_point_on(
    &mut self,
    at: Pt,
    cutter: Option<EntityId>,
    result: &mut EditResult,
  ) -> SketchResult<EntityId> {
    let point = self.add_point(at.0, at.1)?;
    result.created_entities.push(point);
    if let Some(cutter) = cutter {
      let id = self.add_constraint(Position::Coincident { a: point, b: cutter })?;
      result.created_constraints.push(id);
    }
    Ok(point)
  }

  /// Whether a live entity is built on the point.
  fn is_used(&self, point: EntityId) -> bool {
    self
      .entities()
      .any(|(_, entity)| entity.kind.references().contains(&point))
  }

  /// Removes a point that no entity uses any more (with the constraints that only concern it).
  pub(crate) fn prune_point(&mut self, point: EntityId, result: &mut EditResult) {
    if self.entity(point).is_ok()
      && !self.is_used(point)
      && let Ok(removal) = self.remove_entity(point)
    {
      result.absorb(removal);
    }
  }

  /// The user-visible and internal constraints that name the entity.
  fn constraints_on(&self, entity: EntityId) -> Vec<ConstraintId> {
    self
      .constraints()
      .filter(|(_, constraint)| constraint.entities().contains(&entity))
      .map(|(id, _)| id)
      .collect()
  }

  /// The largest absolute residual of a constraint.
  fn constraint_error(&self, id: ConstraintId) -> f64 {
    let Ok(entry) = self.entry(id) else { return 0.0 };
    entry.terms.iter().fold(0.0, |worst, term| {
      let local = term.evaluate(self.params());
      local.res[..local.rows]
        .iter()
        .fold(worst, |max, residual| max.max(residual.abs()))
    })
  }

  /// Makes `point` the end of a line or arc. Constraints on the entity are resolved again against the new point;
  /// those that held before and fail now are removed (internal ones never are).
  pub(crate) fn replace_end(
    &mut self,
    entity: EntityId,
    end: End,
    point: EntityId,
    result: &mut EditResult,
  ) -> SketchResult<()> {
    self.point_var(point)?;
    let touching = self.constraints_on(entity);
    let held: Vec<ConstraintId> = touching
      .iter()
      .copied()
      .filter(|&id| self.constraint_error(id) <= TOL)
      .collect();
    set_end(self, entity, end, point)?;
    for id in touching {
      if self.refresh_constraint(id, held.contains(&id))? {
        self.drop_constraint(id);
        result.removed_constraints.push(id);
      }
    }
    Ok(())
  }

  /// Resolves a constraint again after its entity changed. `Ok(true)` when it has to go: it no longer resolves, or it
  /// held before (`held`) and is violated now. An internal constraint is never dropped: its failure is an error.
  fn refresh_constraint(&mut self, id: ConstraintId, held: bool) -> SketchResult<bool> {
    let constraint: Constraint = *self.constraint(id)?;
    let resolved = self.replace_constraint(id, constraint);
    if constraint.is_internal() {
      return resolved.map(|()| false);
    }
    Ok(resolved.is_err() || (held && self.constraint_error(id) > TOL))
  }
}

fn set_end(sketch: &mut Sketch, entity: EntityId, end: End, point: EntityId) -> SketchResult<()> {
  let slot = sketch.entities.get_mut(entity.index()).and_then(Option::as_mut);
  match (slot.map(|slot| &mut slot.kind), end) {
    (Some(EntityKind::Line { a, .. }), End::Start) | (Some(EntityKind::Arc { start: a, .. }), End::Start) => *a = point,
    (Some(EntityKind::Line { b, .. }), End::End) | (Some(EntityKind::Arc { end: b, .. }), End::End) => *b = point,
    _ => return Err(crate::sketch::wrong_kind(entity, "a line or arc")),
  }
  Ok(())
}
