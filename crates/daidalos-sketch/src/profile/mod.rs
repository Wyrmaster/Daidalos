//! The profile finder: closed regions of the non-construction lines, arcs and circles of a sketch, with holes, ready
//! to extrude (AC-3.9).
//!
//! How it works:
//!
//! 1. Every curve is cut where other curves cross or touch it, where the end of another curve lies on it (T-junctions,
//!    collinear overlaps, arcs on the same circle) and at its own tangent contacts. Piece ends closer than the
//!    tolerance are one node. Pieces that lie on top of each other (duplicate curves) become one edge that carries the
//!    lowest entity id.
//! 2. Edges that are not on a cycle (dangling lines, open chains, a bridge between two loops) are dropped.
//! 3. The faces of the remaining planar graph are traced: at every node the next edge is the first one clockwise from
//!    the way back, with edges that leave in the same direction ordered by curvature (so tangent circles work). A
//!    walk with positive area is a bounded face, a walk with negative area is the outside of a connected component.
//! 4. The outside of every component becomes a hole in the smallest bounded face of another component that encloses it
//!    (exact ray crossing counts on lines and arcs, no sampling). A bounded face with its holes is a [`Profile`]; a
//!    circle inside a rectangle gives the ring (rectangle with the circle as a hole) and the disc.
//!
//! # Profile ids
//!
//! [`Profile::id`] is a 64-bit FNV-1a hash of the entity indices that make up the profile: the sorted, unique
//! indices of its outer loop, then those of every hole (holes sorted). Geometry is not part of it, so ids survive
//! moving, resizing and solving, adding or removing unrelated entities, and adding a duplicate curve with a higher
//! id. They change when the profile is made of other entities (a line that now cuts it, a deleted edge). Regions that
//! consist of the same entities (the two lunes and the lens of two overlapping circles) share the hash and are told
//! apart by the rank of their centroid (x, then y): the first keeps the plain hash, the others hash it again with
//! their rank. Centroids are compared with a tolerance of 1e-5 mm, so float noise does not swap ids, but a real move that swaps their order does swap them; profiles with the same entities and the same centroid share one id. the model layer can match by [`Profile::centroid`] when
//! an id disappears.

mod geo;
mod graph;
mod ident;
mod nesting;
mod pieces;

pub use pieces::MAX_PROFILE_PIECES;

use geo::{Geo, Seg};

use crate::entity::EntityId;
use crate::error::{SketchError, SketchResult};
use crate::geometry::{Curve, TOL};
use crate::sketch::{Sketch, finite};

/// Stable identifier of a profile; see the module documentation for how it is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProfileId(pub(crate) u64);

impl ProfileId {
  /// The numeric value, for storing in a project file.
  pub fn value(self) -> u64 {
    self.0
  }

  /// A profile id read back from a stored value.
  pub fn from_value(value: u64) -> Self {
    Self(value)
  }
}

/// The geometry of one curve of a profile loop, in the direction the loop runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProfileShape {
  /// A straight segment.
  Line {
    /// Where it starts.
    start: (f64, f64),
    /// Where it ends.
    end: (f64, f64),
  },
  /// An arc (or a whole circle with a sweep of plus or minus 2 pi).
  Arc {
    /// The centre.
    center: (f64, f64),
    /// The radius.
    radius: f64,
    /// The angle of the start point in radians.
    start_angle: f64,
    /// The signed angle swept: positive counter-clockwise, negative clockwise.
    sweep: f64,
  },
}

impl ProfileShape {
  /// The first point.
  pub fn start(&self) -> (f64, f64) {
    match *self {
      Self::Line { start, .. } => start,
      Self::Arc {
        center,
        radius,
        start_angle,
        ..
      } => (
        center.0 + radius * start_angle.cos(),
        center.1 + radius * start_angle.sin(),
      ),
    }
  }

  /// The last point.
  pub fn end(&self) -> (f64, f64) {
    match *self {
      Self::Line { end, .. } => end,
      Self::Arc {
        center,
        radius,
        start_angle,
        sweep,
      } => {
        let angle = start_angle + sweep;
        (center.0 + radius * angle.cos(), center.1 + radius * angle.sin())
      }
    }
  }
}

/// One curve of a loop: the piece of a sketch entity between two nodes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileCurve {
  /// The sketch entity (of several that lie on top of each other, the one with the lowest id).
  pub entity: EntityId,
  /// The geometry in loop direction.
  pub shape: ProfileShape,
}

/// A closed loop of curves, each starting where the previous one ends.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileLoop {
  /// The curves in order.
  pub curves: Vec<ProfileCurve>,
  /// Signed area enclosed: positive for an outer loop (counter-clockwise), negative for a hole (clockwise).
  pub area: f64,
}

/// A closed region of a sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
  /// Stable id.
  pub id: ProfileId,
  /// The outer boundary, counter-clockwise.
  pub outer: ProfileLoop,
  /// The holes, clockwise: loops inside the region that do not belong to it.
  pub holes: Vec<ProfileLoop>,
  /// The area of the region: the outer area minus the holes.
  pub area: f64,
  /// The centre of the region (arcs approximated by 10 degree polylines), useful for matching profiles after edits.
  pub centroid: (f64, f64),
}

/// Options of the profile finder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileOptions {
  /// Points closer than this (millimetres) are the same point, and a curve ends on another when it is this close.
  /// Default 1e-6.
  pub tolerance: f64,
}

impl Default for ProfileOptions {
  fn default() -> Self {
    Self { tolerance: TOL }
  }
}

fn shape_of(seg: Seg) -> ProfileShape {
  match (seg.geo, seg.forward) {
    (Geo::Line { .. }, _) => ProfileShape::Line {
      start: seg.start(),
      end: seg.end(),
    },
    (Geo::Arc { c, r, a0, sweep }, true) => ProfileShape::Arc {
      center: c,
      radius: r,
      start_angle: a0,
      sweep,
    },
    (Geo::Arc { c, r, a0, sweep }, false) => ProfileShape::Arc {
      center: c,
      radius: r,
      start_angle: a0 + sweep,
      sweep: -sweep,
    },
  }
}

/// Whether `next` continues `previous` along the same entity and carrier in the same direction.
fn continues(previous: &ProfileCurve, next: &ProfileCurve) -> bool {
  if previous.entity != next.entity {
    return false;
  }
  match (previous.shape, next.shape) {
    (ProfileShape::Line { start, end }, ProfileShape::Line { end: far, .. }) => {
      let (before, after) = ((end.0 - start.0, end.1 - start.1), (far.0 - end.0, far.1 - end.1));
      let size = before.0.hypot(before.1) * after.0.hypot(after.1);
      (before.0 * after.1 - before.1 * after.0).abs() <= 1e-9 * size && before.0 * after.0 + before.1 * after.1 > 0.0
    }
    (
      ProfileShape::Arc {
        center, radius, sweep, ..
      },
      ProfileShape::Arc {
        center: c2,
        radius: r2,
        sweep: s2,
        ..
      },
    ) => center == c2 && radius == r2 && sweep.signum() == s2.signum(),
    _ => false,
  }
}

/// Joins `next` onto `previous` (which it continues).
fn joined(previous: ProfileCurve, next: ProfileCurve) -> ProfileCurve {
  let shape = match (previous.shape, next.shape) {
    (ProfileShape::Line { start, .. }, ProfileShape::Line { end, .. }) => ProfileShape::Line { start, end },
    (
      ProfileShape::Arc {
        center,
        radius,
        start_angle,
        sweep,
      },
      ProfileShape::Arc { sweep: more, .. },
    ) => ProfileShape::Arc {
      center,
      radius,
      start_angle,
      sweep: sweep + more,
    },
    (shape, _) => shape,
  };
  ProfileCurve {
    entity: previous.entity,
    shape,
  }
}

/// Merges the consecutive pieces of one entity back into one curve (a side that a dangling line or a neighbour only
/// touched stays a single curve), also across the start of the walk.
fn merged(curves: Vec<ProfileCurve>) -> Vec<ProfileCurve> {
  let mut result: Vec<ProfileCurve> = Vec::with_capacity(curves.len());
  for curve in curves {
    match result.last_mut() {
      Some(last) if continues(last, &curve) => *last = joined(*last, curve),
      _ => result.push(curve),
    }
  }
  while result.len() > 1 && continues(&result[result.len() - 1], &result[0]) {
    let last = result.pop().unwrap_or(result[0]);
    result[0] = joined(last, result[0]);
  }
  result
}

fn loop_of(edges: &[pieces::Edge], face: &graph::Face) -> ProfileLoop {
  let curves = face
    .halves
    .iter()
    .map(|&half| ProfileCurve {
      entity: edges[half / 2].entity,
      shape: shape_of(graph::segment(edges, half)),
    })
    .collect();
  ProfileLoop {
    curves: merged(curves),
    area: face.area,
  }
}

impl Sketch {
  /// The evaluated, non-degenerate curves of the sketch that take part in profiles.
  fn profile_curves(&self, tolerance: f64) -> Vec<(EntityId, Curve)> {
    self
      .entities()
      .filter(|(_, entity)| !entity.construction)
      .filter_map(|(id, _)| self.curve(id).ok().map(|curve| (id, curve)))
      .filter(|(_, curve)| curve.extent() > tolerance)
      .collect()
  }

  /// Finds the closed profiles of the sketch: regions bounded by non-construction lines, arcs and circles, with
  /// holes (see the module documentation of the profile finder for the method and the ids). Open chains and
  /// dangling curves are ignored; ellipses and splines do not take part yet. The order is deterministic: by the
  /// lowest entity id of the outer loop, then by centroid. The geometry is read as it is; solve first.
  ///
  /// `Err` for an invalid tolerance and for sketches that split into more than [`MAX_PROFILE_PIECES`] pieces.
  pub fn profiles(&self, options: &ProfileOptions) -> SketchResult<Vec<Profile>> {
    finite(&[options.tolerance])?;
    if options.tolerance <= 0.0 || options.tolerance > 1.0 {
      return Err(SketchError::InvalidValue {
        what: "profile tolerance",
        requirement: "between 0 (exclusive) and 1 millimetre",
      });
    }
    let tolerance = options.tolerance;
    let built = pieces::build(&self.profile_curves(tolerance), tolerance)?;
    let edges = graph::without_bridges(built.nodes.len(), &built.edges);
    let faces = graph::trace_faces(built.nodes.len(), &edges);
    let mut profiles: Vec<Profile> = nesting::regions(&edges, &faces, tolerance)
      .iter()
      .map(|region| {
        let outer = loop_of(&edges, &faces[region.outer]);
        let holes: Vec<ProfileLoop> = region.holes.iter().map(|&hole| loop_of(&edges, &faces[hole])).collect();
        Profile {
          id: ProfileId(0),
          area: outer.area + holes.iter().map(|hole| hole.area).sum::<f64>(),
          centroid: ident::centroid(&outer, &holes),
          outer,
          holes,
        }
      })
      .collect();
    ident::assign_ids(&mut profiles);
    profiles.sort_by(|a, b| {
      order_key(a)
        .cmp(&order_key(b))
        .then(a.centroid.0.total_cmp(&b.centroid.0))
        .then(a.centroid.1.total_cmp(&b.centroid.1))
    });
    Ok(profiles)
  }
}

fn order_key(profile: &Profile) -> usize {
  profile
    .outer
    .curves
    .iter()
    .map(|curve| curve.entity.index())
    .min()
    .unwrap_or(usize::MAX)
}
