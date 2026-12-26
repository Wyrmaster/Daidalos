//! The mesh type and its validation.

use std::sync::OnceLock;

use daidalos_kernel::Mesh;
use thiserror::Error;

/// The most triangles a mesh holds (the same cap as the kernel's tessellation).
pub const MAX_MESH_TRIANGLES: usize = 5_000_000;
/// The most vertices a mesh holds.
pub const MAX_MESH_VERTICES: usize = 15_000_000;
/// Coordinates must lie within this distance (mm) of the origin, like sketch coordinates.
pub const MAX_COORDINATE: f32 = 1e9;

/// Why a mesh or a mesh operation was refused.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum MeshError {
  /// No triangles.
  #[error("the mesh has no triangles")]
  Empty,
  /// The index list is not made of triangles.
  #[error("the index count {0} is not a multiple of 3")]
  BadIndexCount(usize),
  /// More triangles than allowed.
  #[error("the mesh has {count} triangles, more than the limit of {limit}")]
  TooManyTriangles {
    /// What was given.
    count: usize,
    /// The limit.
    limit: usize,
  },
  /// More vertices than allowed.
  #[error("the mesh has {count} vertices, more than the limit of {limit}")]
  TooManyVertices {
    /// What was given.
    count: usize,
    /// The limit.
    limit: usize,
  },
  /// An index points past the vertices.
  #[error("index {index} (entry {at}) is out of range for {vertices} vertices")]
  IndexOutOfRange {
    /// The index.
    index: u32,
    /// Its position in the index list.
    at: usize,
    /// The number of vertices.
    vertices: usize,
  },
  /// A coordinate is NaN or infinite.
  #[error("vertex {0} has a coordinate that is not a finite number")]
  NotFinite(usize),
  /// A coordinate is beyond the limit.
  #[error("vertex {0} lies farther than 1e9 mm from the origin")]
  TooLarge(usize),
  /// A transform was refused.
  #[error("{0}")]
  BadTransform(String),
}

/// The result of a mesh operation.
pub type MeshResult<T> = Result<T, MeshError>;

/// A triangle mesh: positions and triangle indices, validated when it is made, so the fields cannot hold a NaN, an
/// index out of range or more than the limits. Degenerate triangles (a repeated vertex or no area) are allowed and
/// counted ([`MeshData::degenerate_triangles`]). Inside the model the unit is mm.
#[derive(Debug, Clone)]
pub struct MeshData {
  positions: Vec<[f32; 3]>,
  indices: Vec<u32>,
  degenerate: usize,
  pub(super) topology: OnceLock<super::measure::MeshTopology>,
}

impl PartialEq for MeshData {
  fn eq(&self, other: &Self) -> bool {
    self.positions == other.positions && self.indices == other.indices
  }
}

impl MeshData {
  /// Validates and keeps the mesh.
  pub fn new(positions: Vec<[f32; 3]>, indices: Vec<u32>) -> MeshResult<Self> {
    if positions.len() > MAX_MESH_VERTICES {
      return Err(MeshError::TooManyVertices {
        count: positions.len(),
        limit: MAX_MESH_VERTICES,
      });
    }
    check_indices(&indices, positions.len())?;
    check_positions(&positions)?;
    let mut mesh = Self {
      positions,
      indices,
      degenerate: 0,
      topology: OnceLock::new(),
    };
    mesh.degenerate = (0..mesh.triangle_count())
      .filter(|&triangle| mesh.is_degenerate(triangle))
      .count();
    Ok(mesh)
  }

  /// A mesh from the tessellation of a solid. Collapsed triangles (a repeated vertex position, as at the pole of a sphere
  /// or the apex of a cone) are dropped, so an exported file has none; positions are kept. Zero-area slivers with three
  /// different vertices stay (and are counted).
  pub fn from_kernel_mesh(mesh: &Mesh) -> MeshResult<Self> {
    let same = |a: u32, b: u32| mesh.positions[a as usize] == mesh.positions[b as usize];
    let indices: Vec<u32> = mesh
      .indices
      .as_chunks::<3>()
      .0
      .iter()
      .filter(|t| !(same(t[0], t[1]) || same(t[1], t[2]) || same(t[2], t[0])))
      .flatten()
      .copied()
      .collect();
    Self::new(mesh.positions.clone(), indices)
  }

  /// The vertex positions.
  pub fn positions(&self) -> &[[f32; 3]] {
    &self.positions
  }

  /// Three indices per triangle.
  pub fn indices(&self) -> &[u32] {
    &self.indices
  }

  /// The number of vertices.
  pub fn vertex_count(&self) -> usize {
    self.positions.len()
  }

  /// The number of triangles.
  pub fn triangle_count(&self) -> usize {
    self.indices.len() / 3
  }

  /// How many triangles repeat a vertex or have no area.
  pub fn degenerate_triangles(&self) -> usize {
    self.degenerate
  }

  /// A 64-bit FNV-1a hash of the positions and indices (never 0), to tell two files of the same name apart.
  pub fn content_hash(&self) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |word: u32| {
      for byte in word.to_le_bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
      }
    };
    self
      .positions
      .iter()
      .flatten()
      .for_each(|value| feed((value + 0.0).to_bits()));
    self.indices.iter().for_each(|&index| feed(index));
    hash.max(1)
  }

  /// The corners of a triangle in double precision.
  pub(super) fn corners(&self, triangle: usize) -> [[f64; 3]; 3] {
    let at = |corner: usize| {
      let [x, y, z] = self.positions[self.indices[triangle * 3 + corner] as usize];
      [f64::from(x), f64::from(y), f64::from(z)]
    };
    [at(0), at(1), at(2)]
  }

  fn is_degenerate(&self, triangle: usize) -> bool {
    let [a, b, c] = self.corners(triangle);
    let (u, v) = (sub(b, a), sub(c, a));
    let area = length(cross(u, v));
    let scale = dot(u, u).max(dot(v, v));
    area <= f64::EPSILON * scale
  }

  /// One unit normal per triangle (counter-clockwise winding is outward); a degenerate triangle gets `[0, 0, 0]`.
  pub fn triangle_normals(&self) -> Vec<[f32; 3]> {
    (0..self.triangle_count())
      .map(|triangle| to_f32(unit(self.face_vector(triangle))))
      .collect()
  }

  /// One unit normal per vertex: the sum of the normals of its triangles weighted by their area (computed on demand,
  /// not stored). A vertex no triangle uses gets `[0, 0, 0]`.
  pub fn vertex_normals(&self) -> Vec<[f32; 3]> {
    let mut sums = vec![[0.0_f64; 3]; self.positions.len()];
    for triangle in 0..self.triangle_count() {
      let weighted = self.face_vector(triangle);
      for corner in 0..3 {
        let sum = &mut sums[self.indices[triangle * 3 + corner] as usize];
        *sum = [sum[0] + weighted[0], sum[1] + weighted[1], sum[2] + weighted[2]];
      }
    }
    sums.into_iter().map(|sum| to_f32(unit(sum))).collect()
  }

  /// The cross product of two edges: the normal scaled by twice the area.
  fn face_vector(&self, triangle: usize) -> [f64; 3] {
    let [a, b, c] = self.corners(triangle);
    cross(sub(b, a), sub(c, a))
  }
}

fn check_indices(indices: &[u32], vertices: usize) -> MeshResult<()> {
  if indices.len() % 3 != 0 {
    return Err(MeshError::BadIndexCount(indices.len()));
  }
  if indices.is_empty() {
    return Err(MeshError::Empty);
  }
  if indices.len() / 3 > MAX_MESH_TRIANGLES {
    return Err(MeshError::TooManyTriangles {
      count: indices.len() / 3,
      limit: MAX_MESH_TRIANGLES,
    });
  }
  match indices.iter().position(|&index| index as usize >= vertices) {
    Some(at) => Err(MeshError::IndexOutOfRange {
      index: indices[at],
      at,
      vertices,
    }),
    None => Ok(()),
  }
}

fn check_positions(positions: &[[f32; 3]]) -> MeshResult<()> {
  for (vertex, position) in positions.iter().enumerate() {
    if position.iter().any(|value| !value.is_finite()) {
      return Err(MeshError::NotFinite(vertex));
    }
    if position.iter().any(|value| value.abs() > MAX_COORDINATE) {
      return Err(MeshError::TooLarge(vertex));
    }
  }
  Ok(())
}

pub(super) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
  [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
  a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
  [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ]
}

pub(super) fn length(a: [f64; 3]) -> f64 {
  dot(a, a).sqrt()
}

fn unit(a: [f64; 3]) -> [f64; 3] {
  let size = length(a);
  if size > 0.0 {
    [a[0] / size, a[1] / size, a[2] / size]
  } else {
    [0.0; 3]
  }
}

fn to_f32(a: [f64; 3]) -> [f32; 3] {
  [a[0] as f32, a[1] as f32, a[2] as f32]
}
