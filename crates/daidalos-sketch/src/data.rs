//! A plain-data form of a sketch for project files: every slot of the entity and constraint tables (removed ones
//! as `None`, so ids stay valid) and the parameter vector. Loading validates everything, so a hostile file cannot
//! build a sketch that the editing API would have refused.

use serde::{Deserialize, Serialize};

use crate::constraint::{Constraint, Position};
use crate::entity::{Entity, EntityId, EntityKind, SplineKind};
use crate::error::{SketchError, SketchResult};
use crate::sketch::{ConstraintEntry, MAX_CONSTRAINTS, MAX_ENTITIES, MAX_SPLINE_DEGREE, MAX_SPLINE_POINTS, Sketch};

/// The most parameters a stored sketch may hold (two per point plus radii, with room for removed entities).
pub const MAX_STORED_PARAMS: usize = 8 * MAX_ENTITIES;
/// The largest coordinate or radius a stored sketch may hold, in mm (the kernel accepts 1e9 as well).
pub const MAX_STORED_COORDINATE: f64 = 1e9;
/// The most table slots (live and removed) a stored sketch may hold.
const MAX_SLOTS: usize = 4 * MAX_ENTITIES;

/// The stored form of a [`Sketch`]; see [`Sketch::to_data`] and [`Sketch::from_data`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchData {
  /// The flat parameter vector (millimetres, radians).
  pub params: Vec<f64>,
  /// The entity table; `None` marks a removed entity (its id is never reused).
  pub entities: Vec<Option<Entity>>,
  /// The constraint table; `None` marks a removed constraint.
  pub constraints: Vec<Option<Constraint>>,
}

fn invalid(what: &'static str, requirement: &'static str) -> SketchError {
  SketchError::InvalidValue { what, requirement }
}

impl Sketch {
  /// The stored form of this sketch.
  pub fn to_data(&self) -> SketchData {
    SketchData {
      params: self.params.clone(),
      entities: self.entities.clone(),
      constraints: self
        .constraints
        .iter()
        .map(|entry| entry.as_ref().map(|e| e.constraint))
        .collect(),
    }
  }

  /// Rebuilds a sketch from stored data. Checks sizes, finiteness, parameter indices, entity references and that
  /// every constraint resolves against the geometry; the first problem is returned.
  pub fn from_data(data: &SketchData) -> SketchResult<Self> {
    check_sizes(data)?;
    let mut sketch = Sketch {
      params: data.params.clone(),
      entities: data.entities.clone(),
      live_entities: data.entities.iter().flatten().count(),
      ..Sketch::default()
    };
    if sketch.live_entities > MAX_ENTITIES {
      return Err(SketchError::TooManyEntities(MAX_ENTITIES));
    }
    let mut used = vec![false; sketch.params.len()];
    for index in 0..sketch.entities.len() {
      sketch.check_entity(EntityId(index), &mut used)?;
    }
    sketch.load_constraints(&data.constraints)?;
    sketch.check_arc_constraints()?;
    Ok(sketch)
  }

  fn load_constraints(&mut self, stored: &[Option<Constraint>]) -> SketchResult<()> {
    for (index, constraint) in stored.iter().enumerate() {
      let entry = match constraint {
        Some(constraint) => Some(ConstraintEntry {
          constraint: *constraint,
          terms: self.owned_terms(constraint, index)?,
        }),
        None => None,
      };
      self.live_constraints += usize::from(entry.is_some());
      self.constraints.push(entry);
    }
    Ok(())
  }

  fn check_entity(&self, id: EntityId, used: &mut [bool]) -> SketchResult<()> {
    let Some(Entity { kind, .. }) = self.entities[id.0].as_ref() else {
      return Ok(());
    };
    self.check_slots(kind, used)?;
    self.check_shape(kind)?;
    kind.references().into_iter().try_for_each(|reference| {
      if self.is_point(reference) {
        Ok(())
      } else {
        Err(crate::sketch::wrong_kind(reference, "a point"))
      }
    })
  }

  /// Checks the parameter slots of an entity: inside the vector, unused by another entity, radii positive.
  fn check_slots(&self, kind: &EntityKind, used: &mut [bool]) -> SketchResult<()> {
    let (index, width) = match kind {
      EntityKind::Point { x } => (*x, 2),
      EntityKind::Circle { radius, .. } | EntityKind::Arc { radius, .. } => (*radius, 1),
      EntityKind::Ellipse { minor, .. } => (*minor, 1),
      _ => return Ok(()),
    };
    let Some(slots) = index.checked_add(width).and_then(|end| used.get_mut(index..end)) else {
      return Err(invalid("a parameter index", "inside the parameter vector"));
    };
    if slots.iter().any(|taken| *taken) {
      return Err(invalid("a parameter index", "used by one entity only"));
    }
    slots.fill(true);
    if width == 1 && self.params[index] <= 0.0 {
      return Err(invalid("a radius", "greater than zero"));
    }
    Ok(())
  }

  fn check_shape(&self, kind: &EntityKind) -> SketchResult<()> {
    match kind {
      EntityKind::Line { a, b } if a == b => Err(invalid("a line", "between two different points")),
      EntityKind::Spline { kind, points, degree } => {
        let needed = if *kind == SplineKind::Control {
          degree.saturating_add(1)
        } else {
          2
        };
        if points.len() > MAX_SPLINE_POINTS || !(1..=MAX_SPLINE_DEGREE).contains(degree) || points.len() < needed {
          Err(invalid("a spline", "of degree 1 to 7 with enough points"))
        } else {
          Ok(())
        }
      }
      _ => Ok(()),
    }
  }

  /// Every arc needs its internal constraint (`add_arc` adds it; the solver relies on it).
  fn check_arc_constraints(&self) -> SketchResult<()> {
    let tied: std::collections::BTreeSet<usize> = self
      .constraints
      .iter()
      .flatten()
      .filter_map(|entry| match entry.constraint {
        Constraint::Position(Position::ArcEnds { arc }) => Some(arc.0),
        _ => None,
      })
      .collect();
    let loose = self
      .entities()
      .find(|(id, entity)| matches!(entity.kind, EntityKind::Arc { .. }) && !tied.contains(&id.0));
    match loose {
      Some(_) => Err(invalid("an arc", "tied to its circle by the arc-ends constraint")),
      None => Ok(()),
    }
  }
}

fn check_sizes(data: &SketchData) -> SketchResult<()> {
  if data.params.len() > MAX_STORED_PARAMS || data.entities.len() > MAX_SLOTS {
    return Err(SketchError::TooManyEntities(MAX_ENTITIES));
  }
  if data.constraints.len() > MAX_SLOTS || data.constraints.iter().flatten().count() > MAX_CONSTRAINTS {
    return Err(SketchError::TooManyConstraints(MAX_CONSTRAINTS));
  }
  if !data.params.iter().all(|value| value.is_finite()) {
    return Err(SketchError::NonFinite);
  }
  if data.params.iter().any(|value| value.abs() > MAX_STORED_COORDINATE) {
    return Err(invalid("a coordinate", "at most 1e9 mm in magnitude"));
  }
  Ok(())
}
