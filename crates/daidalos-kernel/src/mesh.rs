//! Tessellation of shapes for display and picking.

use std::ops::Range;

use crate::bridge::ffi;
use crate::error::KernelResult;
use crate::lock::Kernel;
use crate::shape::Shape;

/// Deviation (mm) and angle (radians) of the coarse preset.
pub const COARSE_DEVIATION: f64 = 0.2;
pub const COARSE_ANGLE: f64 = 0.6;
/// Deviation (mm) and angle (radians) of the normal preset.
pub const NORMAL_DEVIATION: f64 = 0.05;
pub const NORMAL_ANGLE: f64 = 0.35;
/// Deviation (mm) and angle (radians) of the fine preset.
pub const FINE_DEVIATION: f64 = 0.01;
pub const FINE_ANGLE: f64 = 0.2;

/// Tessellation quality preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshQuality {
  Coarse,
  Normal,
  Fine,
}

impl MeshQuality {
  /// Largest distance in mm between the mesh and the true surface.
  pub fn deviation(self) -> f64 {
    match self {
      Self::Coarse => COARSE_DEVIATION,
      Self::Normal => NORMAL_DEVIATION,
      Self::Fine => FINE_DEVIATION,
    }
  }

  /// Largest angle in radians between neighbouring segments of a curve or neighbouring triangle normals.
  pub fn angle(self) -> f64 {
    match self {
      Self::Coarse => COARSE_ANGLE,
      Self::Normal => NORMAL_ANGLE,
      Self::Fine => FINE_ANGLE,
    }
  }
}

/// A triangle mesh of a shape, with the ranges needed for picking and edge drawing.
///
/// Every face has its own vertices (so faces keep sharp edges). Indices of face `i` are `indices[face_ranges[i]]`;
/// the triangles of a reversed face are already flipped so that all triangles face outwards.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh {
  pub positions: Vec<[f32; 3]>,
  /// One unit normal per position.
  pub normals: Vec<[f32; 3]>,
  /// Three indices per triangle.
  pub indices: Vec<u32>,
  /// Per face (in the order of [`Kernel::face_info`]): the range in `indices`. Empty for a face that has no triangles.
  pub face_ranges: Vec<Range<u32>>,
  /// Per edge (in the order of [`Kernel::edge_info`]): the points of its polyline. Empty for degenerate edges.
  pub edge_polylines: Vec<Vec<[f32; 3]>>,
}

impl Mesh {
  /// Number of triangles.
  pub fn triangle_count(&self) -> usize {
    self.indices.len() / 3
  }
}

fn triples(values: &[f32]) -> Vec<[f32; 3]> {
  values.as_chunks::<3>().0.to_vec()
}

fn ranges(starts: &[u32]) -> Vec<Range<u32>> {
  starts.windows(2).map(|pair| pair[0]..pair[1]).collect()
}

impl From<ffi::MeshData> for Mesh {
  fn from(data: ffi::MeshData) -> Self {
    let points = triples(&data.edge_points);
    Self {
      positions: triples(&data.positions),
      normals: triples(&data.normals),
      indices: data.indices,
      face_ranges: ranges(&data.face_starts),
      edge_polylines: ranges(&data.edge_starts)
        .into_iter()
        .map(|range| points[range.start as usize..range.end as usize].to_vec())
        .collect(),
    }
  }
}

impl Kernel {
  /// Meshes the shape with a quality preset. The shape itself is not modified.
  pub fn mesh(&self, shape: &Shape, quality: MeshQuality) -> KernelResult<Mesh> {
    self.mesh_with(shape, quality.deviation(), quality.angle())
  }

  /// Meshes the shape with an explicit deviation (mm, 1e-6 to 1e9) and angle (radians, 0.01 to pi/2). Fails when the
  /// result would have more than 5 million triangles.
  pub fn mesh_with(&self, shape: &Shape, deviation: f64, angle: f64) -> KernelResult<Mesh> {
    Ok(ffi::tessellate(shape.as_ffi(), deviation, angle)?.into())
  }
}
