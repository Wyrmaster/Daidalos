//! Rectangular and circular patterns.

use std::f64::consts::TAU;

use super::{EditResult, invalid};
use crate::constraint::Orientation;
use crate::entity::{EntityId, EntityKind};
use crate::error::SketchResult;
use crate::geometry::{Pt, sub};
use crate::sketch::{Sketch, finite};

/// The most copies one pattern may create.
pub const MAX_PATTERN_COPIES: usize = 1000;

/// A grid of copies. The original is instance (0, 0); instance `(i, j)` is moved by `i * x_step + j * y_step`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectangularPattern {
  /// Instances along the x direction, the original included (at least 1).
  pub x_count: usize,
  /// Offset between neighbours in the x direction.
  pub x_step: (f64, f64),
  /// Instances along the y direction, the original included (at least 1).
  pub y_count: usize,
  /// Offset between neighbours in the y direction.
  pub y_step: (f64, f64),
}

/// Copies around a centre. The original is instance 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CircularPattern {
  /// The centre of rotation.
  pub center: (f64, f64),
  /// Instances, the original included (at least 2).
  pub count: usize,
  /// The angle in radians the instances are spread over (positive counter-clockwise). A full turn (or more) spreads
  /// them evenly around, so the last one is not on top of the original; a smaller angle puts the last instance at
  /// exactly that angle.
  pub angle: f64,
}

impl CircularPattern {
  fn step(&self) -> f64 {
    if self.angle.abs() >= TAU - 1e-9 {
      self.angle.signum() * TAU / self.count as f64
    } else {
      self.angle / (self.count - 1) as f64
    }
  }
}

fn rotate_about(center: Pt, angle: f64) -> impl Fn(Pt) -> Pt {
  let (sin, cos) = angle.sin_cos();
  move |p| {
    let d = sub(p, center);
    (center.0 + d.0 * cos - d.1 * sin, center.1 + d.0 * sin + d.1 * cos)
  }
}

impl Sketch {
  /// Copies entities in a grid. Every copied circle gets an `Equal` radius constraint to its original when
  /// `constrain` is set; there is no constraint that keeps the spacing (yet).
  pub fn rectangular_pattern(
    &mut self,
    entities: &[EntityId],
    pattern: &RectangularPattern,
    constrain: bool,
  ) -> SketchResult<EditResult> {
    self.atomically(|sketch| sketch.grid_copies(entities, pattern, constrain))
  }

  fn grid_copies(
    &mut self,
    entities: &[EntityId],
    pattern: &RectangularPattern,
    constrain: bool,
  ) -> SketchResult<EditResult> {
    finite(&[pattern.x_step.0, pattern.x_step.1, pattern.y_step.0, pattern.y_step.1])?;
    let total = pattern.x_count.saturating_mul(pattern.y_count);
    if pattern.x_count == 0 || pattern.y_count == 0 || total > MAX_PATTERN_COPIES + 1 {
      return Err(invalid("pattern", "1 to 1000 copies per direction pair"));
    }
    self.ensure_pattern_room(entities, total - 1)?;
    let mut result = EditResult::default();
    for index in 1..total {
      let (i, j) = ((index % pattern.x_count) as f64, (index / pattern.x_count) as f64);
      let shift = (
        i * pattern.x_step.0 + j * pattern.y_step.0,
        i * pattern.x_step.1 + j * pattern.y_step.1,
      );
      self.copy_shifted(
        entities,
        &move |p| (p.0 + shift.0, p.1 + shift.1),
        constrain,
        &mut result,
      )?;
    }
    Ok(result)
  }

  /// Copies entities around a centre. Equal-radius constraints for circles as in
  /// [`rectangular_pattern`](Self::rectangular_pattern).
  pub fn circular_pattern(
    &mut self,
    entities: &[EntityId],
    pattern: &CircularPattern,
    constrain: bool,
  ) -> SketchResult<EditResult> {
    self.atomically(|sketch| sketch.ring_copies(entities, pattern, constrain))
  }

  fn ring_copies(
    &mut self,
    entities: &[EntityId],
    pattern: &CircularPattern,
    constrain: bool,
  ) -> SketchResult<EditResult> {
    finite(&[pattern.center.0, pattern.center.1, pattern.angle])?;
    if !(2..=MAX_PATTERN_COPIES + 1).contains(&pattern.count) || pattern.angle == 0.0 {
      return Err(invalid("pattern", "2 to 1001 instances over a non-zero angle"));
    }
    self.ensure_pattern_room(entities, pattern.count - 1)?;
    let mut result = EditResult::default();
    for index in 1..pattern.count {
      let turn = rotate_about(pattern.center, pattern.step() * index as f64);
      self.copy_shifted(entities, &turn, constrain, &mut result)?;
    }
    Ok(result)
  }

  fn ensure_pattern_room(&self, entities: &[EntityId], copies: usize) -> SketchResult<()> {
    let size = self.selection(entities)?.len();
    self.ensure_room(size.saturating_mul(copies), size.saturating_mul(copies))
  }

  fn copy_shifted(
    &mut self,
    entities: &[EntityId],
    place: &dyn Fn(Pt) -> Pt,
    constrain: bool,
    result: &mut EditResult,
  ) -> SketchResult<()> {
    let copies = self.copy_entities(entities, place, false, result)?;
    for (old, new) in copies {
      if constrain && matches!(self.entity(old)?.kind, EntityKind::Circle { .. }) {
        let id = self.add_constraint(Orientation::Equal { a: old, b: new })?;
        result.created_constraints.push(id);
      }
    }
    Ok(())
  }
}
