//! CPU side of a body for the GPU: interleaved vertices, triangle indices and edge segments, built from the kernel's
//! tessellation of a solid or from an imported mesh.

use std::collections::HashMap;

use daidalos_kernel::Mesh;
use daidalos_model::mesh::MeshData;
use glam::Vec3;

use super::bounds::Aabb;

/// Imported meshes are smoothed across edges that bend less than this (cosine of 35 degrees); sharper edges stay sharp
/// and are drawn as edge lines.
pub const CREASE_COS: f32 = 0.819_152;

/// A vertex as the shader reads it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
#[repr(C)]
pub struct Vertex {
  pub position: [f32; 3],
  pub normal: [f32; 3],
}

/// An edge piece from `a` to `b`, drawn as a line.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Segment {
  pub a: [f32; 3],
  pub b: [f32; 3],
}

/// What kind of body the geometry belongs to; the renderer tints them differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind {
  Solid,
  Mesh,
}

/// The drawable form of one body. `revision` is unique per tessellation, so a GPU buffer is up to date when its
/// revision equals this one.
#[derive(Clone, Debug)]
pub struct BodyGeometry {
  pub revision: u64,
  pub kind: BodyKind,
  pub vertices: Vec<Vertex>,
  pub indices: Vec<u32>,
  pub segments: Vec<Segment>,
  pub bounds: Aabb,
}

impl BodyGeometry {
  pub fn triangle_count(&self) -> usize {
    self.indices.len() / 3
  }

  /// A solid from the kernel's tessellation. Triangles with an index out of range are dropped, as are non-finite
  /// vertices' contributions to the bounds.
  pub fn from_solid(mesh: &Mesh, revision: u64) -> Self {
    let count = mesh.positions.len().min(mesh.normals.len());
    let vertices: Vec<Vertex> = (0..count)
      .map(|i| Vertex {
        position: mesh.positions[i],
        normal: mesh.normals[i],
      })
      .collect();
    let indices = valid_triangles(&mesh.indices, count);
    let segments = polyline_segments(&mesh.edge_polylines);
    Self {
      revision,
      kind: BodyKind::Solid,
      bounds: Aabb::from_points(vertices.iter().map(|v| v.position)),
      vertices,
      indices,
      segments,
    }
  }

  /// An imported mesh: creased normals and the edges that bend more than the crease angle plus the open boundary.
  pub fn from_mesh(data: &MeshData, revision: u64) -> Self {
    let triangles = valid_triangles(data.indices(), data.positions().len());
    let normals = TriangleNormals::new(data.positions(), &triangles);
    let (vertices, indices) = creased_vertices(data.positions(), &triangles, &normals, CREASE_COS);
    Self {
      revision,
      kind: BodyKind::Mesh,
      bounds: Aabb::from_points(data.positions().iter().copied()),
      segments: feature_edges(data.positions(), &triangles, &normals, CREASE_COS),
      vertices,
      indices,
    }
  }
}

/// The index triples whose three indices are below `vertex_count`.
fn valid_triangles(indices: &[u32], vertex_count: usize) -> Vec<u32> {
  indices
    .as_chunks::<3>()
    .0
    .iter()
    .filter(|triple| triple.iter().all(|&i| (i as usize) < vertex_count))
    .flatten()
    .copied()
    .collect()
}

/// Consecutive pairs of every polyline; a piece without length is dropped.
pub fn polyline_segments(polylines: &[Vec<[f32; 3]>]) -> Vec<Segment> {
  polylines
    .iter()
    .flat_map(|line| line.windows(2))
    .filter(|pair| pair[0] != pair[1])
    .map(|pair| Segment { a: pair[0], b: pair[1] })
    .collect()
}

/// Area weighted and unit normals per triangle.
pub struct TriangleNormals {
  weighted: Vec<Vec3>,
  unit: Vec<Vec3>,
}

impl TriangleNormals {
  pub fn new(positions: &[[f32; 3]], indices: &[u32]) -> Self {
    let weighted: Vec<Vec3> = indices
      .as_chunks::<3>()
      .0
      .iter()
      .map(|t| {
        let p = |i: u32| Vec3::from_array(positions[i as usize]);
        (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]))
      })
      .collect();
    let unit = weighted.iter().map(|w| w.normalize_or_zero()).collect();
    Self { weighted, unit }
  }
}

/// For every vertex the triangles that use it, in one flat list (offsets per vertex).
struct Adjacency {
  offsets: Vec<usize>,
  triangles: Vec<u32>,
}

impl Adjacency {
  fn new(vertex_count: usize, indices: &[u32]) -> Self {
    let mut offsets = vec![0_usize; vertex_count + 1];
    for &i in indices {
      offsets[i as usize + 1] += 1;
    }
    for v in 0..vertex_count {
      offsets[v + 1] += offsets[v];
    }
    let mut fill = offsets.clone();
    let mut triangles = vec![0_u32; indices.len()];
    for (corner, &i) in indices.iter().enumerate() {
      triangles[fill[i as usize]] = (corner / 3) as u32;
      fill[i as usize] += 1;
    }
    Self { offsets, triangles }
  }

  fn around(&self, vertex: u32) -> &[u32] {
    &self.triangles[self.offsets[vertex as usize]..self.offsets[vertex as usize + 1]]
  }
}

/// Unwelded vertices (three per triangle) whose normal averages the neighbouring triangles that bend less than the
/// crease angle away from this one.
pub fn creased_vertices(
  positions: &[[f32; 3]],
  indices: &[u32],
  normals: &TriangleNormals,
  crease_cos: f32,
) -> (Vec<Vertex>, Vec<u32>) {
  let adjacency = Adjacency::new(positions.len(), indices);
  let mut vertices = Vec::with_capacity(indices.len());
  for (corner, &index) in indices.iter().enumerate() {
    let own = normals.unit[corner / 3];
    let sum: Vec3 = adjacency
      .around(index)
      .iter()
      .filter(|&&other| normals.unit[other as usize].dot(own) >= crease_cos)
      .map(|&other| normals.weighted[other as usize])
      .sum();
    let normal = if sum.length_squared() > 0.0 {
      sum.normalize()
    } else {
      own
    };
    vertices.push(Vertex {
      position: positions[index as usize],
      normal: normal.to_array(),
    });
  }
  (vertices, (0..indices.len() as u32).collect())
}

/// Edges used by one triangle (open boundary), by more than two (non-manifold), or by two triangles that bend more than
/// the crease angle.
pub fn feature_edges(
  positions: &[[f32; 3]],
  indices: &[u32],
  normals: &TriangleNormals,
  crease_cos: f32,
) -> Vec<Segment> {
  let mut users: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
  for (triangle, t) in indices.as_chunks::<3>().0.iter().enumerate() {
    for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
      users.entry((a.min(b), a.max(b))).or_default().push(triangle as u32);
    }
  }
  let mut edges: Vec<(&(u32, u32), &Vec<u32>)> = users
    .iter()
    .filter(|(_, tris)| is_feature(tris, normals, crease_cos))
    .collect();
  edges.sort_by_key(|(key, _)| **key);
  edges
    .into_iter()
    .map(|(&(a, b), _)| Segment {
      a: positions[a as usize],
      b: positions[b as usize],
    })
    .collect()
}

fn is_feature(triangles: &[u32], normals: &TriangleNormals, crease_cos: f32) -> bool {
  match triangles {
    [first, second] => normals.unit[*first as usize].dot(normals.unit[*second as usize]) < crease_cos,
    _ => true,
  }
}

/// The bytes of a slice of plain `f32`/`u32` data, for uploading to the GPU.
pub fn as_bytes<T: Copy>(data: &[T]) -> &[u8] {
  // SAFETY: only used for `#[repr(C)]` types made of f32 or u32 (no padding, no pointers); the length covers exactly
  // the slice and the lifetime is that of the borrow.
  unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), std::mem::size_of_val(data)) }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// The unit cube as 8 welded vertices and 12 outward triangles.
  pub fn cube() -> (Vec<[f32; 3]>, Vec<u32>) {
    let positions = vec![
      [0.0, 0.0, 0.0],
      [1.0, 0.0, 0.0],
      [1.0, 1.0, 0.0],
      [0.0, 1.0, 0.0],
      [0.0, 0.0, 1.0],
      [1.0, 0.0, 1.0],
      [1.0, 1.0, 1.0],
      [0.0, 1.0, 1.0],
    ];
    let indices = vec![
      0, 2, 1, 0, 3, 2, // bottom
      4, 5, 6, 4, 6, 7, // top
      0, 1, 5, 0, 5, 4, // front
      2, 3, 7, 2, 7, 6, // back
      1, 2, 6, 1, 6, 5, // right
      3, 0, 4, 3, 4, 7, // left
    ];
    (positions, indices)
  }

  #[test]
  fn a_cube_keeps_flat_normals_and_has_twelve_feature_edges() {
    let (positions, indices) = cube();
    let normals = TriangleNormals::new(&positions, &indices);
    let (vertices, new_indices) = creased_vertices(&positions, &indices, &normals, CREASE_COS);
    assert_eq!(vertices.len(), 36);
    assert_eq!(new_indices.len(), 36);
    for (corner, vertex) in vertices.iter().enumerate() {
      let flat = normals.unit[corner / 3];
      assert!((Vec3::from_array(vertex.normal) - flat).length() < 1e-5);
    }
    let edges = feature_edges(&positions, &indices, &normals, CREASE_COS);
    assert_eq!(edges.len(), 12, "the diagonals of the faces are not edges");
  }

  #[test]
  fn nearly_coplanar_triangles_are_smoothed_together() {
    let positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.1]];
    let indices = vec![0, 1, 2, 0, 2, 3];
    let normals = TriangleNormals::new(&positions, &indices);
    let (vertices, _) = creased_vertices(&positions, &indices, &normals, CREASE_COS);
    let shared = Vec3::from_array(vertices[0].normal);
    assert!(
      (shared - normals.unit[0]).length() > 1e-4,
      "the shared corner is averaged"
    );
    assert!(
      feature_edges(&positions, &indices, &normals, CREASE_COS).len() == 4,
      "only the outline"
    );
  }

  #[test]
  fn an_open_boundary_is_an_edge_and_a_degenerate_triangle_has_a_normal() {
    let positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
    let indices = vec![0, 1, 2];
    let normals = TriangleNormals::new(&positions, &indices);
    let (vertices, _) = creased_vertices(&positions, &indices, &normals, CREASE_COS);
    assert!(vertices.iter().all(|v| v.normal.iter().all(|c| c.is_finite())));
    assert_eq!(feature_edges(&positions, &indices, &normals, CREASE_COS).len(), 3);
  }

  #[test]
  fn from_mesh_collects_bounds_and_drops_out_of_range_triangles() {
    let (positions, mut indices) = cube();
    indices.extend([0, 1, 99]);
    let (positions_ok, indices_ok) = (positions.clone(), indices.clone());
    let kernel_like = Mesh {
      positions: positions_ok,
      normals: vec![[0.0, 0.0, 1.0]; 8],
      indices: indices_ok,
      face_ranges: Vec::new(),
      edge_polylines: vec![vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]]],
    };
    let solid = BodyGeometry::from_solid(&kernel_like, 7);
    assert_eq!(solid.triangle_count(), 12);
    assert_eq!(solid.segments.len(), 2, "the repeated point makes no segment");
    assert_eq!(solid.bounds.max, Vec3::ONE);
    assert_eq!(solid.revision, 7);
    let data = MeshData::new(positions, indices[..36].to_vec()).unwrap();
    let mesh = BodyGeometry::from_mesh(&data, 8);
    assert_eq!(
      (mesh.kind, mesh.triangle_count(), mesh.segments.len()),
      (BodyKind::Mesh, 12, 12)
    );
  }

  #[test]
  fn bytes_have_the_size_of_the_data() {
    let vertices = [Vertex::default(); 3];
    assert_eq!(as_bytes(&vertices).len(), 3 * 24);
    assert_eq!(
      as_bytes(&[Segment {
        a: [0.0; 3],
        b: [1.0; 3]
      }])
      .len(),
      24
    );
  }
}
