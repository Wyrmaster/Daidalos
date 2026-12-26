//! Queries about the edges and faces of a shape. Edges and faces are addressed by index in OpenCascade's
//! deterministic enumeration (`TopExp::MapShapes`): the same shape always gives the same order, and a copy of a shape
//! (move, mesh) keeps it. A STEP round trip is not guaranteed to keep the order. A modified shape may renumber
//! everything, so
//! persistent references have to match geometrically (centroid, size, normal) with the descriptions given here.

use crate::bridge::ffi;
use crate::error::{KernelError, KernelResult};
use crate::lock::Kernel;
use crate::profile::Plane;
use crate::shape::Shape;

/// The type of surface a face lies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceKind {
  Plane,
  Cylinder,
  Cone,
  Sphere,
  Torus,
  Other,
}

/// Geometric signature of a face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceInfo {
  pub surface: SurfaceKind,
  /// Area in mm2.
  pub area: f64,
  /// Centre of mass of the face.
  pub centroid: [f64; 3],
  /// Outward unit normal in the middle of the face (for a plane the normal of the plane).
  pub normal: [f64; 3],
}

/// Geometric signature of an edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeInfo {
  /// Length in mm.
  pub length: f64,
  /// True for an edge of (nearly) zero length, such as the pole of a sphere; it has no curve and all its points
  /// coincide.
  pub degenerate: bool,
  /// Centre of mass of the curve.
  pub centroid: [f64; 3],
  /// Point at the middle of the parameter range.
  pub midpoint: [f64; 3],
  pub start: [f64; 3],
  pub end: [f64; 3],
}

/// Numbers per face in the flat result of `ffi::face_infos`: kind, area, centroid, normal, x direction.
const FACE_INFO_STRIDE: usize = 11;
/// Numbers per edge in the flat result of `ffi::edge_infos`: length, degenerate, centroid, midpoint, start, end.
const EDGE_INFO_STRIDE: usize = 14;

fn point_at(record: &[f64], offset: usize) -> [f64; 3] {
  [record[offset], record[offset + 1], record[offset + 2]]
}

impl FaceInfo {
  fn from_record(record: &[f64; FACE_INFO_STRIDE]) -> Self {
    // The kind is the order of the variants of `ffi::SurfaceKind`.
    let surface = match record[0] as u8 {
      0 => SurfaceKind::Plane,
      1 => SurfaceKind::Cylinder,
      2 => SurfaceKind::Cone,
      3 => SurfaceKind::Sphere,
      4 => SurfaceKind::Torus,
      _ => SurfaceKind::Other,
    };
    Self {
      surface,
      area: record[1],
      centroid: point_at(record, 2),
      normal: point_at(record, 5),
    }
  }
}

impl EdgeInfo {
  fn from_record(record: &[f64; EDGE_INFO_STRIDE]) -> Self {
    Self {
      length: record[0],
      degenerate: record[1] != 0.0,
      centroid: point_at(record, 2),
      midpoint: point_at(record, 5),
      start: point_at(record, 8),
      end: point_at(record, 11),
    }
  }
}

impl From<ffi::FaceInfo> for FaceInfo {
  fn from(info: ffi::FaceInfo) -> Self {
    Self {
      surface: info.kind.into(),
      area: info.area,
      centroid: info.centroid,
      normal: info.normal,
    }
  }
}

impl From<ffi::EdgeInfo> for EdgeInfo {
  fn from(info: ffi::EdgeInfo) -> Self {
    Self {
      length: info.length,
      degenerate: info.degenerate,
      centroid: info.centroid,
      midpoint: info.midpoint,
      start: info.start,
      end: info.end,
    }
  }
}

impl From<ffi::SurfaceKind> for SurfaceKind {
  fn from(kind: ffi::SurfaceKind) -> Self {
    match kind {
      ffi::SurfaceKind::Plane => Self::Plane,
      ffi::SurfaceKind::Cylinder => Self::Cylinder,
      ffi::SurfaceKind::Cone => Self::Cone,
      ffi::SurfaceKind::Sphere => Self::Sphere,
      ffi::SurfaceKind::Torus => Self::Torus,
      _ => Self::Other,
    }
  }
}

/// Converts an index to the width of the bridge.
pub(crate) fn to_index(index: usize) -> KernelResult<u32> {
  u32::try_from(index).map_err(|_| KernelError::new(format!("index {index} is out of range")))
}

/// Converts a selection of indices to the width of the bridge.
pub(crate) fn to_indices(indices: &[usize]) -> KernelResult<Vec<u32>> {
  indices.iter().map(|&index| to_index(index)).collect()
}

impl Kernel {
  /// Number of faces of the shape.
  pub fn face_count(&self, shape: &Shape) -> KernelResult<usize> {
    Ok(ffi::face_count(shape.as_ffi())? as usize)
  }

  /// Number of edges of the shape (an edge shared by two faces counts once).
  pub fn edge_count(&self, shape: &Shape) -> KernelResult<usize> {
    Ok(ffi::edge_count(shape.as_ffi())? as usize)
  }

  /// Surface type, area, centroid and normal of the face with the given index.
  pub fn face_info(&self, shape: &Shape, index: usize) -> KernelResult<FaceInfo> {
    Ok(ffi::face_info(shape.as_ffi(), to_index(index)?)?.into())
  }

  /// [`Kernel::face_info`] of every face, in index order, in one pass (use this instead of a loop over indices).
  pub fn face_infos(&self, shape: &Shape) -> KernelResult<Vec<FaceInfo>> {
    Ok(
      ffi::face_infos(shape.as_ffi())?
        .as_chunks::<FACE_INFO_STRIDE>()
        .0
        .iter()
        .map(FaceInfo::from_record)
        .collect(),
    )
  }

  /// The plane of a planar face: origin at the centroid of the face, normal pointing out of the body. A face that is
  /// not planar is an error.
  pub fn face_plane(&self, shape: &Shape, index: usize) -> KernelResult<Plane> {
    let info = ffi::face_info(shape.as_ffi(), to_index(index)?)?;
    if info.kind != ffi::SurfaceKind::Plane {
      return Err(KernelError::new(format!("face {index} is not planar")));
    }
    Ok(Plane {
      origin: info.centroid,
      x_dir: info.x_dir,
      normal: info.normal,
    })
  }

  /// Length, centroid, midpoint and end points of the edge with the given index.
  pub fn edge_info(&self, shape: &Shape, index: usize) -> KernelResult<EdgeInfo> {
    Ok(ffi::edge_info(shape.as_ffi(), to_index(index)?)?.into())
  }

  /// [`Kernel::edge_info`] of every edge, in index order, in one pass (use this instead of a loop over indices).
  pub fn edge_infos(&self, shape: &Shape) -> KernelResult<Vec<EdgeInfo>> {
    Ok(
      ffi::edge_infos(shape.as_ffi())?
        .as_chunks::<EDGE_INFO_STRIDE>()
        .0
        .iter()
        .map(EdgeInfo::from_record)
        .collect(),
    )
  }

  /// Indices of the faces that share the edge (two for a regular solid edge, one for a boundary edge or a seam edge,
  /// which lies twice on the same face).
  pub fn edge_faces(&self, shape: &Shape, index: usize) -> KernelResult<Vec<usize>> {
    let faces = ffi::edge_faces(shape.as_ffi(), to_index(index)?)?;
    Ok(faces.into_iter().map(|face| face as usize).collect())
  }

  /// [`Kernel::edge_faces`] of every edge, in edge index order, in one pass.
  pub fn edge_face_map(&self, shape: &Shape) -> KernelResult<Vec<Vec<usize>>> {
    let map = ffi::edge_face_map(shape.as_ffi())?;
    Ok(
      map
        .starts
        .windows(2)
        .map(|pair| {
          map.faces[pair[0] as usize..pair[1] as usize]
            .iter()
            .map(|&face| face as usize)
            .collect()
        })
        .collect(),
    )
  }
}
