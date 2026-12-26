//! Writing STL. The writers stream: triangles are formatted into a small buffer that is handed to the destination
//! when full, so no second copy of the mesh exists. Output is deterministic (no time stamp), the normals come from
//! the winding of each triangle.

use std::io::Write;

use daidalos_model::mesh::MeshData;

use super::error::StlError;
use super::limits::{BINARY_HEADER, BINARY_TRIANGLE, StlLimits};

/// The start of the binary header. It must not start with `solid`, which readers take as the start of an ASCII file.
const HEADER_TEXT: &[u8] = b"Daidalos binary STL";
/// Triangles per write of the binary writer.
const CHUNK_TRIANGLES: usize = 1024;

/// The unit normal of a triangle in `f32`; `[0, 0, 0]` for a triangle without area.
fn normal(corners: [[f32; 3]; 3]) -> [f32; 3] {
  let [a, b, c] = corners.map(|corner| corner.map(f64::from));
  let (u, v) = (
    [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
    [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
  );
  let cross = [
    u[1] * v[2] - u[2] * v[1],
    u[2] * v[0] - u[0] * v[2],
    u[0] * v[1] - u[1] * v[0],
  ];
  let size = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
  if size > 0.0 && size.is_finite() {
    cross.map(|value| (value / size) as f32)
  } else {
    [0.0; 3]
  }
}

/// The corners of every triangle of the parts, in order.
fn triangles<'a>(parts: &'a [&'a MeshData]) -> impl Iterator<Item = [[f32; 3]; 3]> + 'a {
  parts.iter().flat_map(|mesh| {
    mesh.indices().as_chunks::<3>().0.iter().map(|triangle| {
      let corner = |at: usize| mesh.positions()[triangle[at] as usize];
      [corner(0), corner(1), corner(2)]
    })
  })
}

/// Refuses nothing to write and more triangles than the limit; returns the count.
fn check_parts(parts: &[&MeshData], limits: &StlLimits) -> Result<usize, StlError> {
  let count: usize = parts.iter().map(|mesh| mesh.triangle_count()).sum();
  if count == 0 {
    return Err(StlError::NothingToWrite);
  }
  if count > limits.max_triangles || count > u32::MAX as usize {
    return Err(StlError::TooManyTriangles {
      count: count as u64,
      limit: limits.max_triangles,
    });
  }
  Ok(count)
}

fn push_floats(buffer: &mut Vec<u8>, values: [f32; 3]) {
  for value in values {
    buffer.extend_from_slice(&value.to_le_bytes());
  }
}

/// Writes the meshes as one binary STL file (the parts are appended, nothing is joined).
pub fn write_stl_binary_parts<W: Write>(parts: &[&MeshData], out: &mut W, limits: &StlLimits) -> Result<(), StlError> {
  let count = check_parts(parts, limits)?;
  let mut header = [0_u8; BINARY_HEADER];
  header[..HEADER_TEXT.len()].copy_from_slice(HEADER_TEXT);
  header[80..].copy_from_slice(&(count as u32).to_le_bytes());
  out.write_all(&header)?;
  let mut buffer = Vec::with_capacity(CHUNK_TRIANGLES * BINARY_TRIANGLE);
  for corners in triangles(parts) {
    push_floats(&mut buffer, normal(corners));
    corners.into_iter().for_each(|corner| push_floats(&mut buffer, corner));
    buffer.extend_from_slice(&[0, 0]);
    if buffer.len() >= CHUNK_TRIANGLES * BINARY_TRIANGLE {
      out.write_all(&buffer)?;
      buffer.clear();
    }
  }
  out.write_all(&buffer)?;
  Ok(())
}

/// Writes one mesh as a binary STL file with the default limits.
pub fn write_stl_binary<W: Write>(mesh: &MeshData, out: &mut W) -> Result<(), StlError> {
  write_stl_binary_parts(&[mesh], out, &StlLimits::default())
}

/// A binary STL of one mesh in memory (exactly `84 + 50 n` bytes).
pub fn stl_binary_bytes(mesh: &MeshData) -> Result<Vec<u8>, StlError> {
  let mut bytes = Vec::new();
  bytes
    .try_reserve_exact(BINARY_HEADER + BINARY_TRIANGLE * mesh.triangle_count())
    .map_err(|_| StlError::OutOfMemory)?;
  write_stl_binary(mesh, &mut bytes)?;
  Ok(bytes)
}

fn write_facet<W: Write>(out: &mut W, corners: [[f32; 3]; 3]) -> std::io::Result<()> {
  let [nx, ny, nz] = normal(corners);
  writeln!(out, "  facet normal {nx:e} {ny:e} {nz:e}")?;
  writeln!(out, "    outer loop")?;
  for [x, y, z] in corners {
    writeln!(out, "      vertex {x:e} {y:e} {z:e}")?;
  }
  writeln!(out, "    endloop")?;
  writeln!(out, "  endfacet")
}

/// Writes the meshes as one ASCII STL file. Numbers are the shortest text that reads back to the same `f32`.
pub fn write_stl_ascii_parts<W: Write>(parts: &[&MeshData], out: &mut W, limits: &StlLimits) -> Result<(), StlError> {
  check_parts(parts, limits)?;
  let mut out = std::io::BufWriter::new(out);
  writeln!(out, "solid Daidalos")?;
  for corners in triangles(parts) {
    write_facet(&mut out, corners)?;
  }
  writeln!(out, "endsolid Daidalos")?;
  out.flush()?;
  Ok(())
}

/// Writes one mesh as an ASCII STL file with the default limits.
pub fn write_stl_ascii<W: Write>(mesh: &MeshData, out: &mut W) -> Result<(), StlError> {
  write_stl_ascii_parts(&[mesh], out, &StlLimits::default())
}
