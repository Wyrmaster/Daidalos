//! Measuring a mesh: bounds, area, volume and the edge check.

use std::collections::HashMap;

use daidalos_kernel::BoundingBox;

use super::data::{MeshData, cross, dot, length, sub};

/// The result of pairing the edges of a mesh. Vertices at the same position count as one (STL files repeat them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MeshTopology {
  /// The number of different edges.
  pub edges: usize,
  /// Edges of one triangle only (holes).
  pub open_edges: usize,
  /// Edges shared by more than two triangles.
  pub non_manifold_edges: usize,
  /// Edges of two triangles that run the same way (flipped neighbours).
  pub inconsistent_edges: usize,
}

impl MeshTopology {
  /// Every edge belongs to exactly two triangles.
  pub fn is_watertight(&self) -> bool {
    self.open_edges == 0 && self.non_manifold_edges == 0
  }

  /// Watertight and every triangle winds the same way as its neighbours, so the signed volume is meaningful.
  pub fn is_oriented(&self) -> bool {
    self.is_watertight() && self.inconsistent_edges == 0
  }
}

/// Everything the properties panel needs about a mesh body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshMeasure {
  /// Axis-aligned bounding box in mm.
  pub bounds: BoundingBox,
  /// Surface area in mm^2.
  pub area: f64,
  /// Signed volume in mm^3: positive when the triangles face outward. Only meaningful when the mesh is oriented and
  /// closed (see [`MeshTopology::is_oriented`]).
  pub signed_volume: f64,
  /// Open, non-manifold and flipped edges.
  pub topology: MeshTopology,
  /// Triangles that repeat a vertex or have no area.
  pub degenerate_triangles: usize,
}

impl MeshMeasure {
  /// The enclosed volume (mm^3), or `None` when the mesh is open, non-manifold or inconsistently wound.
  pub fn volume(&self) -> Option<f64> {
    self.topology.is_oriented().then_some(self.signed_volume.abs())
  }
}

impl MeshData {
  /// The bounding box in mm.
  pub fn bounds(&self) -> BoundingBox {
    let mut bounds = BoundingBox {
      min: [f64::INFINITY; 3],
      max: [f64::NEG_INFINITY; 3],
    };
    for position in self.positions() {
      for axis in 0..3 {
        let value = f64::from(position[axis]);
        bounds.min[axis] = bounds.min[axis].min(value);
        bounds.max[axis] = bounds.max[axis].max(value);
      }
    }
    bounds
  }

  /// The surface area in mm^2.
  pub fn surface_area(&self) -> f64 {
    (0..self.triangle_count())
      .map(|triangle| {
        let [a, b, c] = self.corners(triangle);
        0.5 * length(cross(sub(b, a), sub(c, a)))
      })
      .sum()
  }

  /// The signed volume by the divergence theorem (sum of tetrahedra to a reference point), in mm^3. The reference
  /// point is the first vertex, which keeps the sum accurate for a part far from the origin.
  pub fn signed_volume(&self) -> f64 {
    let origin = self.corners(0)[0];
    (0..self.triangle_count())
      .map(|triangle| {
        let [a, b, c] = self.corners(triangle);
        dot(sub(a, origin), cross(sub(b, origin), sub(c, origin))) / 6.0
      })
      .sum()
  }

  /// Pairs the edges: counts open, non-manifold and inconsistently wound ones. Computed once per mesh and kept.
  pub fn topology(&self) -> MeshTopology {
    *self.topology.get_or_init(|| {
      let ids = welded_ids(self);
      let mut edges = directed_edges(self, &ids);
      edges.sort_unstable();
      classify(&edges)
    })
  }

  /// Bounds, area, volume and the edge check in one go.
  pub fn measure(&self) -> MeshMeasure {
    MeshMeasure {
      bounds: self.bounds(),
      area: self.surface_area(),
      signed_volume: self.signed_volume(),
      topology: self.topology(),
      degenerate_triangles: self.degenerate_triangles(),
    }
  }
}

/// One id per vertex, equal for vertices at the same position.
fn welded_ids(mesh: &MeshData) -> Vec<u32> {
  let mut seen: HashMap<[u32; 3], u32> = HashMap::with_capacity(mesh.vertex_count());
  mesh
    .positions()
    .iter()
    .map(|position| {
      // Adding 0.0 turns -0.0 into 0.0, so both zeros weld.
      let key = position.map(|value| (value + 0.0).to_bits());
      let next = seen.len() as u32;
      *seen.entry(key).or_insert(next)
    })
    .collect()
}

/// Every edge of every triangle as one u64: the two vertex ids (31 bits each, the limit is 15 million vertices) and
/// the direction in bit 0 (set when it runs from the lower to the higher id). Collapsed triangles (two equal ids) are
/// skipped whole.
fn directed_edges(mesh: &MeshData, ids: &[u32]) -> Vec<u64> {
  let mut edges = Vec::with_capacity(mesh.indices().len());
  for triangle in mesh.indices().as_chunks::<3>().0 {
    let corners = triangle.map(|index| ids[index as usize]);
    // A collapsed triangle (a repeated vertex, such as at a pole or an apex) has no area; leave it out whole, or its
    // edges would be counted a second time next to the real neighbour's.
    if corners[0] == corners[1] || corners[1] == corners[2] || corners[2] == corners[0] {
      continue;
    }
    for corner in 0..3 {
      let (from, to) = (corners[corner], corners[(corner + 1) % 3]);
      let (low, high) = (u64::from(from.min(to)), u64::from(from.max(to)));
      edges.push((((low << 31) | high) << 1) | u64::from(from < to));
    }
  }
  edges
}

fn classify(sorted: &[u64]) -> MeshTopology {
  let mut topology = MeshTopology::default();
  for group in sorted.chunk_by(|a, b| a >> 1 == b >> 1) {
    topology.edges += 1;
    match group {
      [_] => topology.open_edges += 1,
      [first, second] => topology.inconsistent_edges += usize::from(first & 1 == second & 1),
      _ => topology.non_manifold_edges += 1,
    }
  }
  topology
}
