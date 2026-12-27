//! CPU side of a body for the GPU: interleaved vertices, triangle indices and edge segments, built from the kernel's
//! tessellation of a solid or from an imported mesh.

use std::collections::HashMap;
use std::ops::Range;

use daidalos_kernel::Mesh;
use daidalos_model::document::{GeometryHint, GeometryKind};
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

/// Bits of an item index in a picking id, and the index that means "no item" (so a body can have up to
/// `NO_INDEX` = 1 048 575 faces, edges or vertices that can be picked; further ones are drawn but not pickable).
pub const INDEX_BITS: u32 = 20;
pub const NO_INDEX: u32 = (1 << INDEX_BITS) - 1;

/// A face or edge index as it goes into a picking id: indices that do not fit become `NO_INDEX`.
pub fn pick_index(index: usize) -> u32 {
  u32::try_from(index).map_or(NO_INDEX, |index| index.min(NO_INDEX))
}

/// Where a face or an edge is and how big: the centre (area weighted, or the mean of the polyline) and the area or
/// length. Used to find the same face or edge again after a rebuild.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Mark {
  pub center: [f32; 3],
  pub size: f32,
  /// The kind of surface or curve, when the kernel told (`with_signatures`).
  pub kind: Option<GeometryKind>,
  /// The unit normal of a flat face (the area weighted mean normal of its triangles, or the kernel's).
  pub normal: Option<[f32; 3]>,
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
  /// Per face of the kernel (its index): the range in `indices`. Empty for imported meshes, whose faces are not
  /// topological.
  pub face_ranges: Vec<Range<u32>>,
  /// Per edge of the kernel (its index): the range in `segments`.
  pub edge_ranges: Vec<Range<u32>>,
  /// The corner points of the edges, each once: the vertices that can be picked. The kernel has no vertex list, so
  /// a vertex index is the position in this list.
  pub points: Vec<[f32; 3]>,
  pub face_marks: Vec<Mark>,
  pub edge_marks: Vec<Mark>,
  /// Identity of the kernel shape the geometry was made from (the address of its `Arc`, which the tessellation cache
  /// keeps alive); 0 when unknown. Two geometries with the same value have the same topology and indices, only the
  /// tessellation differs; a tool compares it with the model's current shape to reject a stale index.
  pub shape: u64,
}

impl BodyGeometry {
  /// A geometry without anything in it.
  pub fn blank(revision: u64, kind: BodyKind) -> Self {
    Self {
      revision,
      kind,
      vertices: Vec::new(),
      indices: Vec::new(),
      segments: Vec::new(),
      bounds: Aabb::EMPTY,
      face_ranges: Vec::new(),
      edge_ranges: Vec::new(),
      points: Vec::new(),
      face_marks: Vec::new(),
      edge_marks: Vec::new(),
      shape: 0,
    }
  }

  /// Takes the exact signatures of the kernel (centre, area or length, kind, normal) for the marks, when there is one per
  /// face and per edge.
  pub fn with_signatures(mut self, faces: &[GeometryHint], edges: &[GeometryHint]) -> Self {
    if faces.len() == self.face_marks.len() && edges.len() == self.edge_marks.len() {
      self.face_marks = faces.iter().map(mark_of).collect();
      self.edge_marks = edges.iter().map(mark_of).collect();
    }
    self
  }

  /// Records which kernel shape this was made from.
  pub fn with_shape(mut self, shape: u64) -> Self {
    self.shape = shape;
    self
  }

  pub fn triangle_count(&self) -> usize {
    self.indices.len() / 3
  }

  /// The face index of every vertex, as the picking pass writes it (`NO_INDEX` where the vertex belongs to no face
  /// of the kernel; an imported mesh is one face, index 0).
  pub fn vertex_faces(&self) -> Vec<u32> {
    if self.kind == BodyKind::Mesh {
      return vec![0; self.vertices.len()];
    }
    let mut faces = vec![NO_INDEX; self.vertices.len()];
    for (face, range) in self.face_ranges.iter().enumerate() {
      for &vertex in &self.indices[range.start as usize..range.end as usize] {
        faces[vertex as usize] = pick_index(face);
      }
    }
    faces
  }

  /// The edge index of every segment, as the picking pass writes it (`NO_INDEX` for the feature edges of a mesh).
  pub fn segment_edges(&self) -> Vec<u32> {
    let mut edges = vec![NO_INDEX; self.segments.len()];
    for (edge, range) in self.edge_ranges.iter().enumerate() {
      edges[range.start as usize..range.end as usize].fill(pick_index(edge));
    }
    edges
  }

  /// The triangles (corner positions) of face `index`; none for a face that does not exist.
  pub fn face_triangles(&self, index: u32) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    let range = self.face_ranges.get(index as usize).cloned().unwrap_or(0..0);
    self.indices[range.start as usize..range.end as usize]
      .as_chunks::<3>()
      .0
      .iter()
      .map(|t| t.map(|i| Vec3::from_array(self.vertices[i as usize].position)))
  }

  /// The segments of edge `index`; none for an edge that does not exist.
  pub fn edge_segments(&self, index: u32) -> &[Segment] {
    let range = self.edge_ranges.get(index as usize).cloned().unwrap_or(0..0);
    &self.segments[range.start as usize..range.end as usize]
  }

  /// The box around face `index` (empty when it has no triangles).
  pub fn face_bounds(&self, index: u32) -> Aabb {
    let corners = self.face_triangles(index).flatten().map(|corner| corner.to_array());
    Aabb::from_points(corners)
  }

  /// The box around edge `index` (empty when it has no segments).
  pub fn edge_bounds(&self, index: u32) -> Aabb {
    Aabb::from_points(self.edge_segments(index).iter().flat_map(|s| [s.a, s.b]))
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
    let (indices, face_ranges) = valid_face_triangles(&mesh.indices, count, &mesh.face_ranges);
    let (segments, edge_ranges) = polyline_segments(&mesh.edge_polylines);
    let face_marks = face_marks(&vertices, &indices, &face_ranges);
    Self {
      bounds: Aabb::from_points(vertices.iter().map(|v| v.position)),
      points: corner_points(&mesh.edge_polylines),
      edge_marks: edge_marks(&segments, &edge_ranges),
      vertices,
      indices,
      segments,
      face_ranges,
      edge_ranges,
      face_marks,
      ..Self::blank(revision, BodyKind::Solid)
    }
  }

  /// An imported mesh: creased normals and the edges that bend more than the crease angle plus the open boundary.
  pub fn from_mesh(data: &MeshData, revision: u64) -> Self {
    let triangles = valid_triangles(data.indices(), data.positions().len());
    let normals = TriangleNormals::new(data.positions(), &triangles);
    let (vertices, indices) = creased_vertices(data.positions(), &triangles, &normals, CREASE_COS);
    Self {
      bounds: Aabb::from_points(data.positions().iter().copied()),
      segments: feature_edges(data.positions(), &triangles, &normals, CREASE_COS),
      vertices,
      indices,
      ..Self::blank(revision, BodyKind::Mesh)
    }
  }
}

/// The index triples of the faces whose three indices are below `vertex_count`, face by face, with the new range of
/// every face (so a dropped triangle shifts the ranges after it).
fn valid_face_triangles(indices: &[u32], vertex_count: usize, faces: &[Range<u32>]) -> (Vec<u32>, Vec<Range<u32>>) {
  let mut kept = Vec::with_capacity(indices.len());
  let mut ranges = Vec::with_capacity(faces.len());
  for face in faces {
    let start = kept.len() as u32;
    let end = (face.end as usize).min(indices.len());
    let slice = indices.get(face.start as usize..end).unwrap_or(&[]);
    kept.extend(valid_triangles(slice, vertex_count));
    ranges.push(start..kept.len() as u32);
  }
  (kept, ranges)
}

fn quantized(point: [f32; 3]) -> [i64; 3] {
  point.map(|c| (f64::from(c) * 1000.0).round() as i64)
}

/// The first and last point of every polyline, each position once (two points closer than 0.001 mm are one).
fn corner_points(polylines: &[Vec<[f32; 3]>]) -> Vec<[f32; 3]> {
  let mut seen: HashMap<[i64; 3], ()> = HashMap::new();
  let mut points = Vec::new();
  for line in polylines.iter().filter(|line| line.len() >= 2) {
    for point in [line[0], line[line.len() - 1]] {
      if seen.insert(quantized(point), ()).is_none() {
        points.push(point);
      }
    }
  }
  points
}

fn mark_of(hint: &GeometryHint) -> Mark {
  Mark {
    center: hint.centroid.map(|c| c as f32),
    size: hint.measure as f32,
    kind: hint.kind,
    normal: hint.normal.map(|n| n.map(|c| c as f32)),
  }
}

/// Faces whose triangles' normals add up to at least this share of their area count as flat.
const FLAT: f32 = 0.99;

/// Area weighted centre, area and (for a flat face) normal of every face.
fn face_marks(vertices: &[Vertex], indices: &[u32], faces: &[Range<u32>]) -> Vec<Mark> {
  faces
    .iter()
    .map(|face| {
      let (mut sum, mut area, mut normal) = (Vec3::ZERO, 0.0_f32, Vec3::ZERO);
      for triangle in indices[face.start as usize..face.end as usize].as_chunks::<3>().0 {
        let p = |i: u32| Vec3::from_array(vertices[i as usize].position);
        let (a, b, c) = (p(triangle[0]), p(triangle[1]), p(triangle[2]));
        let cross = (b - a).cross(c - a);
        let size = cross.length() * 0.5;
        sum += (a + b + c) / 3.0 * size;
        area += size;
        normal += cross * 0.5;
      }
      let center = if area > 0.0 { sum / area } else { Vec3::ZERO };
      let flat = area > 0.0 && normal.length() >= FLAT * area;
      Mark {
        center: center.to_array(),
        size: area,
        kind: None,
        normal: flat.then(|| normal.normalize().to_array()),
      }
    })
    .collect()
}

/// Length weighted centre and length of every edge.
fn edge_marks(segments: &[Segment], edges: &[Range<u32>]) -> Vec<Mark> {
  edges
    .iter()
    .map(|edge| {
      let (mut sum, mut length) = (Vec3::ZERO, 0.0_f32);
      for segment in &segments[edge.start as usize..edge.end as usize] {
        let (a, b) = (Vec3::from_array(segment.a), Vec3::from_array(segment.b));
        sum += (a + b) * 0.5 * a.distance(b);
        length += a.distance(b);
      }
      let center = if length > 0.0 { sum / length } else { Vec3::ZERO };
      Mark {
        center: center.to_array(),
        size: length,
        ..Mark::default()
      }
    })
    .collect()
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

/// Consecutive pairs of every polyline (a piece without length is dropped) and the range of segments of each polyline.
pub fn polyline_segments(polylines: &[Vec<[f32; 3]>]) -> (Vec<Segment>, Vec<Range<u32>>) {
  let mut segments = Vec::new();
  let mut ranges = Vec::with_capacity(polylines.len());
  for line in polylines {
    let start = segments.len() as u32;
    segments.extend(
      line
        .windows(2)
        .filter(|pair| pair[0] != pair[1])
        .map(|pair| Segment { a: pair[0], b: pair[1] }),
    );
    ranges.push(start..segments.len() as u32);
  }
  (segments, ranges)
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
      face_ranges: vec![0..36, 36..39],
      edge_polylines: vec![vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]]],
    };
    let solid = BodyGeometry::from_solid(&kernel_like, 7);
    assert_eq!(solid.triangle_count(), 12);
    assert_eq!(
      solid.face_ranges,
      vec![0..36, 36..36],
      "the dropped triangle leaves an empty face"
    );
    assert_eq!(solid.segments.len(), 2, "the repeated point makes no segment");
    assert_eq!(solid.edge_ranges, vec![0..2]);
    assert_eq!(solid.bounds.max, Vec3::ONE);
    assert_eq!(solid.revision, 7);
    let data = MeshData::new(positions, indices[..36].to_vec()).unwrap();
    let mesh = BodyGeometry::from_mesh(&data, 8);
    assert_eq!(
      (mesh.kind, mesh.triangle_count(), mesh.segments.len()),
      (BodyKind::Mesh, 12, 12)
    );
  }

  /// A unit cube of two faces: the bottom (z = 0) and the rest, with one edge along x and a closed loop.
  fn two_faces() -> BodyGeometry {
    let (positions, indices) = cube();
    let mesh = Mesh {
      normals: vec![[0.0, 0.0, 1.0]; 8],
      positions,
      indices,
      face_ranges: vec![0..6, 6..36],
      edge_polylines: vec![
        vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
        vec![[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]],
        Vec::new(),
      ],
    };
    BodyGeometry::from_solid(&mesh, 1)
  }

  #[test]
  fn ranges_marks_and_corner_points_describe_faces_edges_and_vertices() {
    let g = two_faces();
    assert_eq!(g.face_ranges, vec![0..6, 6..36]);
    assert_eq!(
      g.edge_ranges,
      vec![0..1, 1..4, 4..4],
      "an empty polyline keeps its index"
    );
    assert_eq!(g.points.len(), 2, "the shared end points count once");
    assert!((g.face_marks[0].size - 1.0).abs() < 1e-5);
    assert!((g.face_marks[0].center[0] - 0.5).abs() < 1e-5 && g.face_marks[0].center[2].abs() < 1e-5);
    assert!((g.edge_marks[0].size - 1.0).abs() < 1e-5 && (g.edge_marks[1].size - 3.0).abs() < 1e-5);
    assert_eq!(g.face_bounds(0).max, Vec3::new(1.0, 1.0, 0.0));
    assert_eq!(g.edge_bounds(1).min, Vec3::ZERO);
    assert!(g.face_bounds(9).is_empty() && g.edge_bounds(9).is_empty());
  }

  #[test]
  fn picking_ids_per_vertex_and_segment_follow_the_ranges() {
    let g = two_faces();
    let faces = g.vertex_faces();
    assert_eq!(faces.len(), 8);
    assert!(faces.iter().all(|&f| f <= 1));
    assert_eq!(g.segment_edges(), vec![0, 1, 1, 1]);
    assert_eq!(g.face_triangles(0).count(), 2);
    assert_eq!(g.face_triangles(5).count(), 0);
    assert_eq!(pick_index(5), 5);
    assert_eq!(pick_index(usize::MAX), NO_INDEX);
    assert_eq!(pick_index(NO_INDEX as usize), NO_INDEX);
  }

  #[test]
  fn a_mesh_body_is_one_face_and_has_no_pickable_edges() {
    let (positions, indices) = cube();
    let mesh = BodyGeometry::from_mesh(&MeshData::new(positions, indices).unwrap(), 2);
    assert!(mesh.vertex_faces().iter().all(|&f| f == 0));
    assert!(mesh.segment_edges().iter().all(|&e| e == NO_INDEX));
    assert!(mesh.points.is_empty());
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
