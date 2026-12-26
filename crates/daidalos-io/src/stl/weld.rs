//! Welding of the corners of an STL file into an indexed mesh.
//!
//! STL repeats every vertex once per triangle. Corners are welded when their `f32` bits are equal (`-0` counts as
//! `0`), which is what the model's own edge check does, so no tolerance changes the geometry. The map holds one
//! entry per distinct vertex, so memory is bounded by the vertex limit of the model, not by the file.

use std::collections::HashMap;
use std::hash::RandomState;

use daidalos_model::mesh::{MAX_COORDINATE, MAX_MESH_VERTICES, MeshData, MeshError};

use super::error::StlError;

/// The table uses the standard randomly seeded SipHash: a file cannot be built to make many corners collide (a hang).
type Table = HashMap<[u32; 3], u32, RandomState>;

/// Collects corners and builds the indexed mesh.
pub(super) struct Welder {
  positions: Vec<[f32; 3]>,
  indices: Vec<u32>,
  table: Table,
}

impl Welder {
  /// A welder for about `triangles` triangles (the index list is reserved exactly, the table for half the corners).
  pub(super) fn new(triangles: usize) -> Result<Self, StlError> {
    let mut indices = Vec::new();
    indices
      .try_reserve_exact(triangles * 3)
      .map_err(|_| StlError::OutOfMemory)?;
    let mut table = Table::default();
    table
      .try_reserve(triangles / 2 + 16)
      .map_err(|_| StlError::OutOfMemory)?;
    Ok(Self {
      positions: Vec::new(),
      indices,
      table,
    })
  }

  /// Adds one corner of a triangle.
  pub(super) fn add(&mut self, corner: [f32; 3]) -> Result<(), StlError> {
    let corner = corner.map(|value| value + 0.0);
    let next = self.positions.len();
    let index = *self.table.entry(corner.map(f32::to_bits)).or_insert(next as u32);
    if index as usize == next {
      if next >= MAX_MESH_VERTICES {
        return Err(StlError::Mesh(MeshError::TooManyVertices {
          count: next + 1,
          limit: MAX_MESH_VERTICES,
        }));
      }
      self.positions.push(corner);
    }
    self.indices.push(index);
    Ok(())
  }

  /// The number of corners added.
  pub(super) fn corners(&self) -> usize {
    self.indices.len()
  }

  /// The validated mesh.
  pub(super) fn finish(self) -> Result<MeshData, StlError> {
    MeshData::new(self.positions, self.indices).map_err(StlError::from)
  }
}

/// Why a corner cannot be part of a mesh, if it cannot.
pub(super) fn coordinate_problem(corner: [f32; 3]) -> Option<&'static str> {
  if corner.iter().any(|value| !value.is_finite()) {
    Some("a coordinate is not a finite number")
  } else if corner.iter().any(|value| value.abs() > MAX_COORDINATE) {
    Some("a coordinate is farther than 1e9 mm from the origin")
  } else {
    None
  }
}
