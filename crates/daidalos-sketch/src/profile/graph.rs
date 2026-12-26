//! The planar graph of pieces: bridge removal and tracing of faces (loops that have no edge inside).

use std::f64::consts::{PI, TAU};

use super::geo::Seg;
use super::pieces::Edge;
use crate::geometry::Pt;

/// A closed walk of half-edges (edge `e` forwards is `2 e`, backwards `2 e + 1`).
#[derive(Debug, Clone)]
pub(super) struct Face {
  pub halves: Vec<usize>,
  /// Signed area: positive for a bounded face (walked counter-clockwise), negative for the outside of a component.
  pub area: f64,
  /// The connected component the walk belongs to.
  pub component: usize,
}

struct BridgeSearch {
  adjacent: Vec<Vec<(usize, usize)>>,
  order: Vec<usize>,
  low: Vec<usize>,
  bridge: Vec<bool>,
  clock: usize,
}

impl BridgeSearch {
  /// A depth-first search from `root`; entries on the stack are (node, edge to the parent, next neighbour).
  fn run(&mut self, root: usize) {
    self.clock += 1;
    self.order[root] = self.clock;
    self.low[root] = self.clock;
    let mut stack = vec![(root, usize::MAX, 0usize)];
    while let Some(&(node, parent_edge, next)) = stack.last() {
      if let Some(&(edge, other)) = self.adjacent[node].get(next) {
        let top = stack.len() - 1;
        stack[top].2 += 1;
        if edge != parent_edge {
          self.visit(&mut stack, node, edge, other);
        }
      } else {
        stack.pop();
        self.finish(&stack, node, parent_edge);
      }
    }
  }

  fn visit(&mut self, stack: &mut Vec<(usize, usize, usize)>, node: usize, edge: usize, other: usize) {
    if self.order[other] == 0 {
      self.clock += 1;
      self.order[other] = self.clock;
      self.low[other] = self.clock;
      stack.push((other, edge, 0));
    } else {
      self.low[node] = self.low[node].min(self.order[other]);
    }
  }

  fn finish(&mut self, stack: &[(usize, usize, usize)], node: usize, parent_edge: usize) {
    if let Some(&(parent, ..)) = stack.last() {
      self.low[parent] = self.low[parent].min(self.low[node]);
      if self.low[node] > self.order[parent] {
        self.bridge[parent_edge] = true;
      }
    }
  }
}

/// The edges that lie on a cycle: every bridge (an edge whose removal disconnects the graph, such as a dangling line)
/// is dropped. Loops (edges from a node to itself) are cycles.
pub(super) fn without_bridges(node_count: usize, edges: &[Edge]) -> Vec<Edge> {
  let mut adjacent = vec![Vec::new(); node_count];
  for (index, edge) in edges.iter().enumerate().filter(|(_, edge)| edge.a != edge.b) {
    adjacent[edge.a].push((index, edge.b));
    adjacent[edge.b].push((index, edge.a));
  }
  let mut search = BridgeSearch {
    adjacent,
    order: vec![0; node_count],
    low: vec![0; node_count],
    bridge: vec![false; edges.len()],
    clock: 0,
  };
  for root in 0..node_count {
    if search.order[root] == 0 {
      search.run(root);
    }
  }
  edges
    .iter()
    .zip(&search.bridge)
    .filter(|(_, bridge)| !**bridge)
    .map(|(edge, _)| *edge)
    .collect()
}

/// The half-edges leaving each node in counter-clockwise order.
struct Rotation {
  origin: Vec<usize>,
  position: Vec<usize>,
  outgoing: Vec<Vec<usize>>,
}

/// The direction angle of a leaving half-edge in `(-pi, pi]`, with angles just below `-pi` counted as `pi`.
fn angle_key(direction: Pt) -> f64 {
  let angle = direction.1.atan2(direction.0);
  if angle < -PI + 1e-9 { angle + TAU } else { angle }
}

/// Edges leaving in the same direction are ordered by curvature: the one that bends further to the left comes later
/// counter-clockwise.
fn by_direction(a: (f64, f64), b: (f64, f64)) -> std::cmp::Ordering {
  if (a.0 - b.0).abs() < 1e-9 {
    a.1.total_cmp(&b.1)
  } else {
    a.0.total_cmp(&b.0)
  }
}

impl Rotation {
  fn new(node_count: usize, edges: &[Edge]) -> Self {
    let mut origin = Vec::with_capacity(edges.len() * 2);
    let mut keyed: Vec<Vec<(usize, (f64, f64))>> = vec![Vec::new(); node_count];
    for (index, edge) in edges.iter().enumerate() {
      for (half, node, forward) in [(2 * index, edge.a, true), (2 * index + 1, edge.b, false)] {
        origin.push(node);
        let (direction, curvature) = edge.geo.leaving(forward);
        keyed[node].push((half, (angle_key(direction), curvature)));
      }
    }
    let mut position = vec![0; edges.len() * 2];
    let mut outgoing = Vec::with_capacity(node_count);
    for mut list in keyed {
      list.sort_by(|a, b| by_direction(a.1, b.1));
      for (slot, (half, _)) in list.iter().enumerate() {
        position[*half] = slot;
      }
      outgoing.push(list.into_iter().map(|(half, _)| half).collect());
    }
    Self {
      origin,
      position,
      outgoing,
    }
  }

  /// The half-edge that follows `half` along the face on its left: at the end node, the first one clockwise from the
  /// way back.
  fn next(&self, half: usize) -> usize {
    let back = half ^ 1;
    let list = &self.outgoing[self.origin[back]];
    list[(self.position[back] + list.len() - 1) % list.len()]
  }
}

fn components(node_count: usize, edges: &[Edge]) -> Vec<usize> {
  let mut parent: Vec<usize> = (0..node_count).collect();
  fn find(parent: &mut [usize], mut node: usize) -> usize {
    while parent[node] != node {
      parent[node] = parent[parent[node]];
      node = parent[node];
    }
    node
  }
  for edge in edges {
    let (a, b) = (find(&mut parent, edge.a), find(&mut parent, edge.b));
    parent[a] = b;
  }
  (0..node_count).map(|node| find(&mut parent, node)).collect()
}

/// The oriented segment of a half-edge.
pub(super) fn segment(edges: &[Edge], half: usize) -> Seg {
  Seg {
    geo: edges[half / 2].geo,
    forward: half % 2 == 0,
  }
}

/// Traces every face of the graph (edges must all lie on cycles).
pub(super) fn trace_faces(node_count: usize, edges: &[Edge]) -> Vec<Face> {
  let rotation = Rotation::new(node_count, edges);
  let component = components(node_count, edges);
  let mut seen = vec![false; edges.len() * 2];
  let mut faces = Vec::new();
  for first in 0..seen.len() {
    if seen[first] {
      continue;
    }
    let mut halves = Vec::new();
    let mut half = first;
    while !seen[half] {
      seen[half] = true;
      halves.push(half);
      half = rotation.next(half);
    }
    let area = halves.iter().map(|&half| segment(edges, half).area()).sum();
    faces.push(Face {
      component: component[rotation.origin[first]],
      halves,
      area,
    });
  }
  faces
}
