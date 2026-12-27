//! Projected geometry: curves of other bodies lying in the sketch plane, added to a sketch as reference curves.
//!
//! The model layer computes them from the edges of bodies (they follow the bodies, so they are never stored in the
//! sketch data) and adds them to a sketch after it was solved. They are plain, unconstrained entities, so the solver
//! never moves them, and profiles, snapping and the tools see them like any other curve. The entities are placed
//! behind a gap in the id range ([`PROJECTED_BASE`]) so that adding entities to the sketch later does not change the
//! ids of the projected ones, and with them the ids of the profiles that use them.

use crate::entity::EntityId;
use crate::error::SketchResult;
use crate::geometry::Pt;
use crate::sketch::{MAX_ENTITIES, Sketch};

/// The first entity id of projected geometry. It is the most slots a stored sketch table may have (`4 * MAX_ENTITIES`, ids
/// are never reused, so the table only grows), so adding or removing own entities can never move a projected id.
/// A table that has grown past it (more than 30 000 removed entities in one session) puts them after its end instead.
pub const PROJECTED_BASE: usize = 4 * MAX_ENTITIES;

/// A curve in the plane of a sketch (mm, radians).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProjectedCurve {
  /// A single point (an edge seen end on).
  Point(Pt),
  /// A straight segment.
  Line { a: Pt, b: Pt },
  /// A full circle.
  Circle { center: Pt, radius: f64 },
  /// A counter-clockwise arc from `start_angle` over `sweep` (positive, less than a full turn).
  Arc {
    center: Pt,
    radius: f64,
    start_angle: f64,
    sweep: f64,
  },
}

impl Sketch {
  /// Adds projected curves and returns the id of the entity of each (a point for a point, else the curve; end points
  /// and centres are entities of their own). A line that starts where the previous line ended shares that end point,
  /// so a polyline is one connected chain.
  ///
  /// The entity table is padded up to [`PROJECTED_BASE`] first. The new entities have no constraints.
  pub fn add_projected(&mut self, curves: &[ProjectedCurve]) -> SketchResult<Vec<EntityId>> {
    if self.entities.len() < PROJECTED_BASE {
      self.entities.resize(PROJECTED_BASE, None);
    }
    let mut ids = Vec::new();
    let mut last_end: Option<EntityId> = None;
    for curve in curves {
      let (id, end) = self.add_projected_curve(curve, last_end)?;
      ids.push(id);
      last_end = end;
    }
    Ok(ids)
  }

  /// Adds one curve; `previous` is the end point of the curve before it, shared when a line starts there. Returns the
  /// entity and the end point a following line may share.
  fn add_projected_curve(
    &mut self,
    curve: &ProjectedCurve,
    previous: Option<EntityId>,
  ) -> SketchResult<(EntityId, Option<EntityId>)> {
    match *curve {
      ProjectedCurve::Point(p) => Ok((self.add_point(p.0, p.1)?, None)),
      ProjectedCurve::Line { a, b } => self.add_projected_line(a, b, previous),
      ProjectedCurve::Circle { center, radius } => {
        let c = self.add_point(center.0, center.1)?;
        Ok((self.add_circle(c, radius)?, None))
      }
      ProjectedCurve::Arc {
        center,
        radius,
        start_angle,
        sweep,
      } => Ok((self.add_projected_arc(center, radius, (start_angle, sweep))?, None)),
    }
  }

  fn add_projected_line(
    &mut self,
    a: Pt,
    b: Pt,
    previous: Option<EntityId>,
  ) -> SketchResult<(EntityId, Option<EntityId>)> {
    let start = self.reuse_or_add(previous, a)?;
    let end = self.add_point(b.0, b.1)?;
    Ok((self.add_line(start, end)?, Some(end)))
  }

  fn add_projected_arc(&mut self, center: Pt, radius: f64, (start_angle, sweep): (f64, f64)) -> SketchResult<EntityId> {
    let at = |angle: f64| (center.0 + radius * angle.cos(), center.1 + radius * angle.sin());
    let c = self.add_point(center.0, center.1)?;
    let (first, last) = (at(start_angle), at(start_angle + sweep));
    let start = self.add_point(first.0, first.1)?;
    let end = self.add_point(last.0, last.1)?;
    self.add_arc(c, start, end)
  }

  /// The previous end point when it lies at `p` (within a micrometre), else a new point.
  fn reuse_or_add(&mut self, previous: Option<EntityId>, p: Pt) -> SketchResult<EntityId> {
    if let Some(known) = previous
      && let Ok(at) = self.point(known)
      && (at.0 - p.0).hypot(at.1 - p.1) <= 1e-6
    {
      return Ok(known);
    }
    self.add_point(p.0, p.1)
  }
}
