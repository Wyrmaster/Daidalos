//! Splitting the curves of a sketch at their intersections into pieces, and merging the piece ends into nodes.

use std::collections::HashMap;

use super::geo::Geo;
use crate::entity::EntityId;
use crate::error::{SketchError, SketchResult};
use crate::geometry::{Curve, Pt, distance};

/// The most pieces (edges of the graph) a sketch may be split into.
pub const MAX_PROFILE_PIECES: usize = 50_000;

/// A piece of a curve between two nodes.
#[derive(Debug, Clone, Copy)]
pub(super) struct Edge {
  pub a: usize,
  pub b: usize,
  /// The lowest id of the entities that lie on this piece.
  pub entity: EntityId,
  pub geo: Geo,
}

/// The graph a sketch makes: node positions and edges between them.
#[derive(Debug)]
pub(super) struct Pieces {
  pub nodes: Vec<Pt>,
  pub edges: Vec<Edge>,
}

/// Where every curve is cut: arc-length coordinates per curve.
fn find_cuts(curves: &[(EntityId, Curve)], tolerance: f64) -> Vec<Vec<f64>> {
  let boxes: Vec<(Pt, Pt)> = curves.iter().map(|(_, curve)| curve.bounds(tolerance)).collect();
  let mut order: Vec<usize> = (0..curves.len()).collect();
  order.sort_by(|&i, &j| boxes[i].0.0.total_cmp(&boxes[j].0.0));
  let mut cuts = vec![Vec::new(); curves.len()];
  for (position, &i) in order.iter().enumerate() {
    for &j in order[position + 1..]
      .iter()
      .take_while(|&&j| boxes[j].0.0 <= boxes[i].1.0)
    {
      if boxes[j].0.1 <= boxes[i].1.1 && boxes[i].0.1 <= boxes[j].1.1 {
        meet(curves, (i, j), tolerance, &mut cuts);
      }
    }
  }
  cuts
}

/// Records where two curves meet: crossings and touches, and the ends of one lying on the other (which also covers
/// overlapping collinear segments and arcs on the same circle).
fn meet(curves: &[(EntityId, Curve)], pair: (usize, usize), tolerance: f64, cuts: &mut [Vec<f64>]) {
  let (a, b) = (&curves[pair.0].1, &curves[pair.1].1);
  let mut touch = |at: Pt| {
    for (index, curve) in [(pair.0, a), (pair.1, b)] {
      if let Some(s) = curve.clamped_coordinate(at, tolerance) {
        cuts[index].push(s);
      }
    }
  };
  a.hits(b, tolerance).into_iter().for_each(&mut touch);
  for (curve, other, index) in [(a, b, pair.0), (b, a, pair.1)] {
    if !other.is_closed() {
      for end in [other.start_point(), other.end_point()] {
        if curve.passes_through(end, tolerance)
          && let Some(s) = curve.clamped_coordinate(end, tolerance)
        {
          cuts[index].push(s);
        }
      }
    }
  }
}

/// The arc-length ranges a curve is cut into.
fn ranges(curve: &Curve, mut cuts: Vec<f64>, tolerance: f64) -> Vec<(f64, f64)> {
  let extent = curve.extent();
  if !curve.is_closed() {
    cuts.retain(|&s| s > tolerance && s < extent - tolerance);
  }
  cuts.sort_by(f64::total_cmp);
  cuts.dedup_by(|b, a| (*b - *a).abs() <= tolerance);
  let mut bounds: Vec<f64> = Vec::with_capacity(cuts.len() + 2);
  if curve.is_closed() {
    match cuts.first() {
      None => bounds.extend([0.0, extent]),
      Some(&first) => {
        bounds.extend(&cuts);
        bounds.push(first + extent);
      }
    }
  } else {
    bounds.push(0.0);
    bounds.extend(&cuts);
    bounds.push(extent);
  }
  bounds
    .windows(2)
    .map(|pair| (pair[0], pair[1]))
    .filter(|(from, to)| to - from > tolerance)
    .collect()
}

fn geo_of(curve: &Curve, from: f64, to: f64) -> Geo {
  match *curve {
    Curve::Line { .. } => Geo::Line {
      p: curve.point_at(from),
      q: curve.point_at(to),
    },
    Curve::Circle { c, r } => Geo::Arc {
      c,
      r,
      a0: from / r,
      sweep: (to - from) / r,
    },
    Curve::Arc { c, r, start, .. } => Geo::Arc {
      c,
      r,
      a0: start + from / r,
      sweep: (to - from) / r,
    },
  }
}

/// Merges points closer than the tolerance into numbered nodes.
struct NodeIndex {
  tolerance: f64,
  cells: HashMap<(i64, i64), Vec<usize>>,
  points: Vec<Pt>,
}

impl NodeIndex {
  fn cell(&self, p: Pt) -> (i64, i64) {
    (
      (p.0 / self.tolerance).floor() as i64,
      (p.1 / self.tolerance).floor() as i64,
    )
  }

  fn node(&mut self, p: Pt) -> usize {
    let (cx, cy) = self.cell(p);
    for dx in -1..=1 {
      for dy in -1..=1 {
        let known = self
          .cells
          .get(&(cx.saturating_add(dx), cy.saturating_add(dy)))
          .into_iter()
          .flatten();
        if let Some(&node) = known
          .into_iter()
          .find(|&&node| distance(self.points[node], p) <= self.tolerance)
        {
          return node;
        }
      }
    }
    self.points.push(p);
    self.cells.entry((cx, cy)).or_default().push(self.points.len() - 1);
    self.points.len() - 1
  }
}

/// Whether two edges between the same nodes are the same piece of geometry.
fn same_shape(first: &Edge, second: &Edge, tolerance: f64) -> bool {
  match (first.geo, second.geo) {
    (Geo::Line { .. }, Geo::Line { .. }) => true,
    (Geo::Arc { c, r, .. }, Geo::Arc { c: c2, r: r2, .. }) => {
      let direction = first.a == second.a;
      let alike = distance(c, c2) <= tolerance && (r - r2).abs() <= tolerance;
      alike && direction && (first.geo.is_loop() || distance(first.geo.midpoint(), second.geo.midpoint()) <= tolerance)
    }
    _ => false,
  }
}

/// Splits the curves at every intersection and builds the edges; pieces that lie on top of each other become one edge
/// (carrying the lowest entity id).
pub(super) fn build(curves: &[(EntityId, Curve)], tolerance: f64) -> SketchResult<Pieces> {
  let cuts = find_cuts(curves, tolerance);
  let mut nodes = NodeIndex {
    tolerance,
    cells: HashMap::new(),
    points: Vec::new(),
  };
  let mut edges: Vec<Edge> = Vec::new();
  let mut by_nodes: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
  for ((entity, curve), curve_cuts) in curves.iter().zip(cuts) {
    for (from, to) in ranges(curve, curve_cuts, tolerance) {
      let geo = geo_of(curve, from, to);
      let (a, b) = (nodes.node(geo.start()), nodes.node(geo.end()));
      if a == b && !geo.is_loop() {
        continue;
      }
      let edge = Edge {
        a,
        b,
        entity: *entity,
        geo,
      };
      let group = by_nodes.entry((a.min(b), a.max(b))).or_default();
      match group.iter().find(|&&index| same_shape(&edges[index], &edge, tolerance)) {
        Some(&index) => edges[index].entity = edges[index].entity.min(*entity),
        None => {
          group.push(edges.len());
          edges.push(edge);
        }
      }
      if edges.len() > MAX_PROFILE_PIECES {
        return Err(SketchError::TooManyPieces(MAX_PROFILE_PIECES));
      }
    }
  }
  Ok(Pieces {
    nodes: nodes.points,
    edges,
  })
}
