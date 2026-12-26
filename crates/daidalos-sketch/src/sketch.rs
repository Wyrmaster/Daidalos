//! The sketch: entities in a flat parameter vector plus constraints.

use crate::constraint::{Constraint, ConstraintId};
use crate::entity::{Entity, EntityId, EntityKind, SplineKind};
use crate::error::{SketchError, SketchResult};
use crate::resolve::resolve;
use crate::term::Term;
use crate::{Dimension, Position};

/// The most entities a sketch accepts (bounds memory use).
pub const MAX_ENTITIES: usize = 10_000;
/// The most constraints a sketch accepts.
pub const MAX_CONSTRAINTS: usize = 20_000;
/// The most points one spline accepts.
pub const MAX_SPLINE_POINTS: usize = 256;
/// The highest spline degree.
pub const MAX_SPLINE_DEGREE: usize = 7;

/// A circle or arc seen by the constraints: the x index of its centre and the index of its radius.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Round {
  pub center: usize,
  pub radius: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct ConstraintEntry {
  pub(crate) constraint: Constraint,
  pub(crate) terms: Vec<Term>,
}

/// One row of the Jacobian: a residual of one constraint with its partial derivatives.
#[derive(Debug, Clone, PartialEq)]
pub struct JacobianRow {
  /// The constraint the residual belongs to (a constraint may own several rows).
  pub constraint: ConstraintId,
  /// The residual at the current parameters.
  pub residual: f64,
  /// Non-zero partial derivatives as `(parameter index, value)`.
  pub entries: Vec<(usize, f64)>,
}

/// What `remove_entity` took out of the sketch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
  /// The removed entity and everything that referenced it (lines of a point, arcs of a centre, and so on).
  pub entities: Vec<EntityId>,
  /// The removed constraints: every constraint that touched a removed entity, including internal ones.
  pub constraints: Vec<ConstraintId>,
}

/// A 2D sketch. All numbers (coordinates, radii) live in one parameter vector so the solver can address every
/// unknown by an index. Units are millimetres.
///
/// Entity and constraint ids are never reused: removing leaves a gap, so ids held elsewhere (the timeline, the UI)
/// stay valid or become unknown, never silently point at something else. The limits count live entities and
/// constraints; the parameters of removed entities stay in the vector (unused) until the sketch is rebuilt.
#[derive(Debug, Clone, Default)]
pub struct Sketch {
  pub(crate) params: Vec<f64>,
  pub(crate) entities: Vec<Option<Entity>>,
  pub(crate) constraints: Vec<Option<ConstraintEntry>>,
  pub(crate) live_entities: usize,
  pub(crate) live_constraints: usize,
}

fn require_finite(values: &[f64]) -> SketchResult<()> {
  if values.iter().all(|value| value.is_finite()) {
    Ok(())
  } else {
    Err(SketchError::NonFinite)
  }
}

fn require_positive(value: f64, what: &'static str) -> SketchResult<()> {
  require_finite(&[value])?;
  if value > 0.0 {
    Ok(())
  } else {
    Err(SketchError::InvalidValue {
      what,
      requirement: "greater than zero",
    })
  }
}

impl Sketch {
  /// An empty sketch.
  pub fn new() -> Self {
    Self::default()
  }

  /// The flat parameter vector (coordinates and radii).
  pub fn params(&self) -> &[f64] {
    &self.params
  }

  #[cfg(test)]
  pub(crate) fn params_mut(&mut self) -> &mut [f64] {
    &mut self.params
  }

  pub(crate) fn params_set(&mut self, index: usize, value: f64) {
    self.params[index] = value;
  }

  /// The live entities with their ids, in creation order.
  pub fn entities(&self) -> impl Iterator<Item = (EntityId, &Entity)> {
    self
      .entities
      .iter()
      .enumerate()
      .filter_map(|(index, entity)| entity.as_ref().map(|e| (EntityId(index), e)))
  }

  /// Number of live entities.
  pub fn entity_count(&self) -> usize {
    self.live_entities
  }

  /// One entity.
  pub fn entity(&self, id: EntityId) -> SketchResult<&Entity> {
    self
      .entities
      .get(id.0)
      .and_then(Option::as_ref)
      .ok_or(SketchError::UnknownEntity(id.0))
  }

  pub(crate) fn entry(&self, id: ConstraintId) -> SketchResult<&ConstraintEntry> {
    self
      .constraints
      .get(id.0)
      .and_then(Option::as_ref)
      .ok_or(SketchError::UnknownConstraint(id.0))
  }

  /// The constraint with its id.
  pub fn constraint(&self, id: ConstraintId) -> SketchResult<&Constraint> {
    self.entry(id).map(|entry| &entry.constraint)
  }

  /// The live constraints with their ids, internal ones included (see [`Constraint::is_internal`]).
  pub fn constraints(&self) -> impl Iterator<Item = (ConstraintId, &Constraint)> {
    self
      .constraints
      .iter()
      .enumerate()
      .filter_map(|(index, entry)| entry.as_ref().map(|e| (ConstraintId(index), &e.constraint)))
  }

  /// Number of live constraints the user can see: internal ones (the end points of arcs) are not counted.
  pub fn constraint_count(&self) -> usize {
    self
      .constraints()
      .filter(|(_, constraint)| !constraint.is_internal())
      .count()
  }

  /// Whether the constraint is internal bookkeeping (added by `add_arc`) that must not be shown or removed.
  pub fn is_internal(&self, id: ConstraintId) -> SketchResult<bool> {
    self.constraint(id).map(Constraint::is_internal)
  }

  fn push_entity(&mut self, kind: EntityKind) -> SketchResult<EntityId> {
    let id = EntityId(self.entities.len());
    self.entities.push(Some(Entity {
      kind,
      construction: false,
    }));
    self.live_entities += 1;
    Ok(id)
  }

  fn reserve_entity(&self) -> SketchResult<()> {
    if self.live_entities >= MAX_ENTITIES {
      Err(SketchError::TooManyEntities(MAX_ENTITIES))
    } else {
      Ok(())
    }
  }

  fn push_param(&mut self, value: f64) -> usize {
    self.params.push(value);
    self.params.len() - 1
  }

  /// Adds a point.
  pub fn add_point(&mut self, x: f64, y: f64) -> SketchResult<EntityId> {
    self.reserve_entity()?;
    require_finite(&[x, y])?;
    let index = self.push_param(x);
    self.push_param(y);
    self.push_entity(EntityKind::Point { x: index })
  }

  /// Adds a line from point `a` to point `b`.
  pub fn add_line(&mut self, a: EntityId, b: EntityId) -> SketchResult<EntityId> {
    self.reserve_entity()?;
    self.point_var(a)?;
    self.point_var(b)?;
    self.push_entity(EntityKind::Line { a, b })
  }

  /// Adds a circle around a point.
  pub fn add_circle(&mut self, center: EntityId, radius: f64) -> SketchResult<EntityId> {
    self.reserve_entity()?;
    self.point_var(center)?;
    require_positive(radius, "radius")?;
    let radius = self.push_param(radius);
    self.push_entity(EntityKind::Circle { center, radius })
  }

  /// Adds a counter-clockwise arc from `start` to `end` around `center`. Its radius starts as the distance of
  /// `start` from `center` (which must be greater than zero); the end points are tied to the circle by an internal
  /// constraint. A point "on" an arc (coincident) is on its full circle, not limited to the angular range.
  pub fn add_arc(&mut self, center: EntityId, start: EntityId, end: EntityId) -> SketchResult<EntityId> {
    self.reserve_entity()?;
    self.reserve_constraint()?;
    let (cx, sx) = (self.point_var(center)?, self.point_var(start)?);
    self.point_var(end)?;
    let radius = (self.params[sx] - self.params[cx]).hypot(self.params[sx + 1] - self.params[cx + 1]);
    require_positive(radius, "arc radius")?;
    let radius = self.push_param(radius);
    let id = self.push_entity(EntityKind::Arc {
      center,
      start,
      end,
      radius,
    })?;
    self.add_constraint(Position::ArcEnds { arc: id })?;
    Ok(id)
  }

  /// Adds an ellipse; there are no constraints on the curve itself yet, only on its points. `major` is the vertex of the major axis, `minor` the half minor axis.
  pub fn add_ellipse(&mut self, center: EntityId, major: EntityId, minor: f64) -> SketchResult<EntityId> {
    self.reserve_entity()?;
    self.point_var(center)?;
    self.point_var(major)?;
    require_positive(minor, "minor radius")?;
    let minor = self.push_param(minor);
    self.push_entity(EntityKind::Ellipse { center, major, minor })
  }

  /// Adds a B-spline over existing points. A control-point spline needs more than `degree` points, a fit-point
  /// spline at least two.
  pub fn add_spline(&mut self, kind: SplineKind, points: &[EntityId], degree: usize) -> SketchResult<EntityId> {
    self.reserve_entity()?;
    if points.len() > MAX_SPLINE_POINTS {
      return Err(SketchError::TooManySplinePoints(MAX_SPLINE_POINTS));
    }
    for &point in points {
      self.point_var(point)?;
    }
    let needed = if kind == SplineKind::Control { degree + 1 } else { 2 };
    if !(1..=MAX_SPLINE_DEGREE).contains(&degree) || points.len() < needed {
      return Err(SketchError::InvalidValue {
        what: "spline",
        requirement: "of degree 1 to 7 with enough points",
      });
    }
    self.push_entity(EntityKind::Spline {
      kind,
      points: points.to_vec(),
      degree,
    })
  }

  /// Marks an entity as construction geometry (or not).
  pub fn set_construction(&mut self, id: EntityId, construction: bool) -> SketchResult<()> {
    self
      .entities
      .get_mut(id.0)
      .and_then(Option::as_mut)
      .ok_or(SketchError::UnknownEntity(id.0))?
      .construction = construction;
    Ok(())
  }

  /// The position of a point.
  pub fn point(&self, id: EntityId) -> SketchResult<(f64, f64)> {
    let x = self.point_var(id)?;
    Ok((self.params[x], self.params[x + 1]))
  }

  /// Moves a point without solving.
  pub fn set_point(&mut self, id: EntityId, x: f64, y: f64) -> SketchResult<()> {
    let index = self.point_var(id)?;
    require_finite(&[x, y])?;
    self.params[index] = x;
    self.params[index + 1] = y;
    Ok(())
  }

  /// The radius of a circle or arc.
  pub fn radius(&self, id: EntityId) -> SketchResult<f64> {
    Ok(self.params[self.round(id)?.radius])
  }

  fn reserve_constraint(&self) -> SketchResult<()> {
    if self.live_constraints >= MAX_CONSTRAINTS {
      Err(SketchError::TooManyConstraints(MAX_CONSTRAINTS))
    } else {
      Ok(())
    }
  }

  /// Adds a constraint or dimension and returns its id. Fails (leaving the sketch unchanged) for unknown entities,
  /// entities of the wrong kind and non-finite or out-of-range values. The constraint is resolved against the
  /// geometry as it is now: whether a tangent between two circles is external or internal is fixed here and does
  /// not change when the circles move.
  pub fn add_constraint(&mut self, constraint: impl Into<Constraint>) -> SketchResult<ConstraintId> {
    self.reserve_constraint()?;
    let constraint = constraint.into();
    let id = self.constraints.len();
    let terms = self.owned_terms(&constraint, id)?;
    self.constraints.push(Some(ConstraintEntry { constraint, terms }));
    self.live_constraints += 1;
    Ok(ConstraintId(id))
  }

  pub(crate) fn owned_terms(&self, constraint: &Constraint, id: usize) -> SketchResult<Vec<Term>> {
    Ok(
      resolve(self, constraint)?
        .into_iter()
        .map(|term| term.owned_by(id))
        .collect(),
    )
  }

  pub(crate) fn replace_constraint(&mut self, id: ConstraintId, constraint: Constraint) -> SketchResult<()> {
    let terms = self.owned_terms(&constraint, id.0)?;
    self.constraints[id.0] = Some(ConstraintEntry { constraint, terms });
    Ok(())
  }

  /// Changes the value of a dimension (for example after a parameter changed).
  pub fn set_dimension_value(&mut self, id: ConstraintId, value: f64) -> SketchResult<()> {
    let Constraint::Dimension(dimension) = *self.constraint(id)? else {
      return Err(SketchError::NotADimension(id.0));
    };
    self.replace_constraint(id, Constraint::Dimension(dimension.with_value(value)))
  }

  /// Moves the target of a `Fix` constraint.
  pub fn set_fix_position(&mut self, id: ConstraintId, x: f64, y: f64) -> SketchResult<()> {
    let Constraint::Position(Position::Fix { point, .. }) = *self.constraint(id)? else {
      return Err(SketchError::NotAFix(id.0));
    };
    self.replace_constraint(id, Constraint::Position(Position::Fix { point, x, y }))
  }

  /// Drops a constraint without the internal check, keeping the live count right (for operations that rebuild
  /// geometry).
  pub(crate) fn drop_constraint(&mut self, id: ConstraintId) {
    if self.constraints.get_mut(id.0).and_then(Option::take).is_some() {
      self.live_constraints -= 1;
    }
  }

  /// Removes a constraint. Internal constraints (see [`Sketch::is_internal`]) go with their entity only.
  pub fn remove_constraint(&mut self, id: ConstraintId) -> SketchResult<()> {
    if self.is_internal(id)? {
      return Err(SketchError::InternalConstraint(id.0));
    }
    self.drop_constraint(id);
    Ok(())
  }

  /// Removes an entity together with everything that depends on it: entities that reference it (the lines of a
  /// point, an arc of its centre) and every constraint that touches a removed entity.
  pub fn remove_entity(&mut self, id: EntityId) -> SketchResult<Removal> {
    self.entity(id)?;
    let entities = self.dependents_of(id);
    let constraints: Vec<ConstraintId> = self
      .constraints()
      .filter(|(_, constraint)| constraint.entities().iter().any(|entity| entities.contains(entity)))
      .map(|(constraint_id, _)| constraint_id)
      .collect();
    for removed in &entities {
      self.entities[removed.0] = None;
    }
    for removed in &constraints {
      self.constraints[removed.0] = None;
    }
    self.live_entities -= entities.len();
    self.live_constraints -= constraints.len();
    Ok(Removal { entities, constraints })
  }

  /// The value of a dimension, `None` for other constraints.
  pub fn dimension_value(&self, id: ConstraintId) -> SketchResult<Option<f64>> {
    Ok(match self.constraint(id)? {
      Constraint::Dimension(dimension) => Some(dimension_value(dimension)),
      _ => None,
    })
  }

  /// The entity and, sorted by id, every entity that references it directly or through others.
  fn dependents_of(&self, id: EntityId) -> Vec<EntityId> {
    let mut found = vec![id];
    loop {
      let known = found.len();
      for (candidate, entity) in self.entities() {
        if !found.contains(&candidate)
          && entity
            .kind
            .references()
            .iter()
            .any(|reference| found.contains(reference))
        {
          found.push(candidate);
        }
      }
      if found.len() == known {
        break;
      }
    }
    found.sort_unstable();
    found
  }

  /// All terms of all live constraints.
  pub(crate) fn terms(&self) -> Vec<Term> {
    self
      .constraints
      .iter()
      .flatten()
      .flat_map(|entry| entry.terms.iter().copied())
      .collect()
  }

  /// The Jacobian of all constraints at the current parameters as sparse rows, each with the id of the constraint
  /// it belongs to. This is the matrix the solver works on; rank analysis and conflict detection start from it.
  pub fn jacobian(&self) -> Vec<JacobianRow> {
    let mut rows = Vec::new();
    for term in self.terms() {
      let Some(owner) = term.owner() else { continue };
      for (residual, entries) in term.linearize(&self.params) {
        rows.push(JacobianRow {
          constraint: ConstraintId(owner),
          residual,
          entries,
        });
      }
    }
    rows
  }

  /// All residuals of all constraints at the current parameters (zero when everything is satisfied).
  pub fn residuals(&self) -> Vec<f64> {
    let mut residuals = Vec::new();
    for term in self.terms() {
      let local = term.evaluate(&self.params);
      residuals.extend_from_slice(&local.res[..local.rows]);
    }
    residuals
  }

  /// The largest absolute residual (zero for a sketch without constraints).
  pub fn max_residual(&self) -> f64 {
    self
      .residuals()
      .iter()
      .fold(0.0, |max, residual| max.max(residual.abs()))
  }

  pub(crate) fn point_var(&self, id: EntityId) -> SketchResult<usize> {
    match &self.entity(id)?.kind {
      EntityKind::Point { x } => Ok(*x),
      _ => Err(wrong_kind(id, "a point")),
    }
  }

  /// The x indices of the two end points of a line.
  pub(crate) fn line_vars(&self, id: EntityId) -> SketchResult<(usize, usize)> {
    match &self.entity(id)?.kind {
      EntityKind::Line { a, b } => Ok((self.point_var(*a)?, self.point_var(*b)?)),
      _ => Err(wrong_kind(id, "a line")),
    }
  }

  pub(crate) fn round(&self, id: EntityId) -> SketchResult<Round> {
    match &self.entity(id)?.kind {
      EntityKind::Circle { center, radius } | EntityKind::Arc { center, radius, .. } => Ok(Round {
        center: self.point_var(*center)?,
        radius: *radius,
      }),
      _ => Err(wrong_kind(id, "a circle or arc")),
    }
  }

  /// The x index of the centre of a point, circle, arc or ellipse.
  pub(crate) fn center_var(&self, id: EntityId) -> SketchResult<usize> {
    match &self.entity(id)?.kind {
      EntityKind::Point { x } => Ok(*x),
      EntityKind::Circle { center, .. } | EntityKind::Arc { center, .. } | EntityKind::Ellipse { center, .. } => {
        self.point_var(*center)
      }
      _ => Err(wrong_kind(id, "a point, circle, arc or ellipse")),
    }
  }

  /// The x indices of the end points of an arc: centre, start, end, and the radius index.
  pub(crate) fn arc_vars(&self, id: EntityId) -> SketchResult<(usize, usize, usize, usize)> {
    match &self.entity(id)?.kind {
      EntityKind::Arc {
        center,
        start,
        end,
        radius,
      } => Ok((
        self.point_var(*center)?,
        self.point_var(*start)?,
        self.point_var(*end)?,
        *radius,
      )),
      _ => Err(wrong_kind(id, "an arc")),
    }
  }

  pub(crate) fn is_line(&self, id: EntityId) -> bool {
    matches!(
      self.entity(id),
      Ok(Entity {
        kind: EntityKind::Line { .. },
        ..
      })
    )
  }

  pub(crate) fn is_point(&self, id: EntityId) -> bool {
    matches!(
      self.entity(id),
      Ok(Entity {
        kind: EntityKind::Point { .. },
        ..
      })
    )
  }
}

fn dimension_value(dimension: &Dimension) -> f64 {
  match *dimension {
    Dimension::Length { value, .. }
    | Dimension::Distance { value, .. }
    | Dimension::Radius { value, .. }
    | Dimension::Diameter { value, .. }
    | Dimension::Angle { value, .. } => value,
  }
}

pub(crate) fn wrong_kind(id: EntityId, expected: &'static str) -> SketchError {
  SketchError::WrongKind { id: id.0, expected }
}

pub(crate) fn require_value(value: f64, what: &'static str, allow_zero: bool) -> SketchResult<()> {
  if allow_zero {
    require_finite(&[value])?;
    if value < 0.0 {
      return Err(SketchError::InvalidValue {
        what,
        requirement: "not negative",
      });
    }
    Ok(())
  } else {
    require_positive(value, what)
  }
}

pub(crate) fn finite(values: &[f64]) -> SketchResult<()> {
  require_finite(values)
}
