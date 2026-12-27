#![no_main]

//! Odd triangle meshes through the edge pairing and the measuring. The first byte is the vertex count (1 to 32), three
//! bytes per vertex follow, the rest are corner numbers taken modulo the count (every index is valid).

use daidalos_model::mesh::MeshData;
use libfuzzer_sys::fuzz_target;

fn mesh_from(bytes: &[u8]) -> Option<MeshData> {
  let (&count, rest) = bytes.split_first()?;
  let count = usize::from(count % 32) + 1;
  let (coordinates, corners) = rest.split_at(rest.len().min(count * 3));
  let positions: Vec<[f32; 3]> = coordinates
    .as_chunks::<3>()
    .0
    .iter()
    .map(|c| c.map(|b| f32::from(b) / 8.0 - 16.0))
    .collect();
  if positions.is_empty() {
    return None;
  }
  let usable = positions.len() as u32;
  let indices: Vec<u32> = corners
    .as_chunks::<3>()
    .0
    .iter()
    .flatten()
    .map(|&b| u32::from(b) % usable)
    .collect();
  MeshData::new(positions, indices).ok()
}

fuzz_target!(|data: &[u8]| {
  if let Some(mesh) = mesh_from(data) {
    mesh.measure();
    mesh.triangle_normals();
    mesh.vertex_normals();
    drop(mesh.scaled(2.0));
    drop(mesh.rotated([0.0; 3], [0.0, 0.0, 1.0], 0.5));
  }
});
