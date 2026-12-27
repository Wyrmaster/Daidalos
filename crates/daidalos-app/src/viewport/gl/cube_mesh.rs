//! Geometry of the view cube: six faces of the cube -1..1 with a label cell each.

use glow::HasContext;

use crate::viewport::geometry::as_bytes;

/// One face of the cube: label, outward normal, and the screen right and up axes seen from outside.
pub struct Face {
  pub name: &'static str,
  pub normal: [f32; 3],
  pub right: [f32; 3],
  pub up: [f32; 3],
}

/// Faces in the order of the label atlas: outward normal, screen right and screen up as seen from outside in the
/// standard view of that face (Z up; the top face has +Y up, the bottom face -Y).
pub const FACES: [Face; 6] = [
  Face {
    name: "FRONT",
    normal: [0.0, -1.0, 0.0],
    right: [1.0, 0.0, 0.0],
    up: [0.0, 0.0, 1.0],
  },
  Face {
    name: "BACK",
    normal: [0.0, 1.0, 0.0],
    right: [-1.0, 0.0, 0.0],
    up: [0.0, 0.0, 1.0],
  },
  Face {
    name: "RIGHT",
    normal: [1.0, 0.0, 0.0],
    right: [0.0, 1.0, 0.0],
    up: [0.0, 0.0, 1.0],
  },
  Face {
    name: "LEFT",
    normal: [-1.0, 0.0, 0.0],
    right: [0.0, -1.0, 0.0],
    up: [0.0, 0.0, 1.0],
  },
  Face {
    name: "TOP",
    normal: [0.0, 0.0, 1.0],
    right: [1.0, 0.0, 0.0],
    up: [0.0, 1.0, 0.0],
  },
  Face {
    name: "BOTTOM",
    normal: [0.0, 0.0, -1.0],
    right: [1.0, 0.0, 0.0],
    up: [0.0, -1.0, 0.0],
  },
];

/// 24 vertices of position (3), face texture coordinate (2) and label cell (1), and 36 indices, counter clockwise
/// seen from outside.
pub fn cube_vertices() -> (Vec<[f32; 6]>, Vec<u16>) {
  let mut vertices = Vec::new();
  let mut indices = Vec::new();
  for (cell, Face { normal, right, up, .. }) in FACES.iter().enumerate() {
    let first = vertices.len() as u16;
    for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
      let position: [f32; 3] = std::array::from_fn(|i| normal[i] + right[i] * sx + up[i] * sy);
      vertices.push([
        position[0],
        position[1],
        position[2],
        (sx + 1.0) * 0.5,
        1.0 - (sy + 1.0) * 0.5,
        cell as f32,
      ]);
    }
    indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
  }
  (vertices, indices)
}

pub struct CubeMesh {
  array: glow::VertexArray,
  vertices: glow::Buffer,
  indices: glow::Buffer,
  count: i32,
}

impl CubeMesh {
  pub fn new(gl: &glow::Context) -> Result<Self, String> {
    let (vertices, indices) = cube_vertices();
    // SAFETY: plain GL calls on the current context; the vertex array records the buffers bound while it is bound.
    unsafe {
      let array = gl.create_vertex_array()?;
      gl.bind_vertex_array(Some(array));
      let vertex_buffer = gl.create_buffer()?;
      gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertex_buffer));
      gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&vertices), glow::STATIC_DRAW);
      for (location, size, offset) in [(0, 3, 0), (1, 2, 12), (2, 1, 20)] {
        gl.enable_vertex_attrib_array(location);
        gl.vertex_attrib_pointer_f32(location, size, glow::FLOAT, false, 24, offset);
      }
      let index_buffer = gl.create_buffer()?;
      gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(index_buffer));
      gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, as_bytes(&indices), glow::STATIC_DRAW);
      gl.bind_vertex_array(None);
      Ok(Self {
        array,
        vertices: vertex_buffer,
        indices: index_buffer,
        count: indices.len() as i32,
      })
    }
  }

  pub fn draw(&self, gl: &glow::Context) {
    // SAFETY: plain GL calls; the buffers belong to this context.
    unsafe {
      gl.bind_vertex_array(Some(self.array));
      gl.draw_elements(glow::TRIANGLES, self.count, glow::UNSIGNED_SHORT, 0);
    }
  }

  pub fn delete(&self, gl: &glow::Context) {
    // SAFETY: the objects belong to this context.
    unsafe {
      gl.delete_vertex_array(self.array);
      gl.delete_buffer(self.vertices);
      gl.delete_buffer(self.indices);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use glam::Vec3;

  #[test]
  fn the_cube_has_24_vertices_and_12_triangles_all_facing_outwards() {
    let (vertices, indices) = cube_vertices();
    assert_eq!((vertices.len(), indices.len()), (24, 36));
    for triangle in indices.chunks(3) {
      let p = |i: u16| {
        Vec3::new(
          vertices[i as usize][0],
          vertices[i as usize][1],
          vertices[i as usize][2],
        )
      };
      let (a, b, c) = (p(triangle[0]), p(triangle[1]), p(triangle[2]));
      let normal = (b - a).cross(c - a);
      let centre = (a + b + c) / 3.0;
      assert!(normal.dot(centre) > 0.0, "{triangle:?} faces inwards");
    }
  }

  #[test]
  fn every_face_has_right_up_and_normal_forming_a_right_handed_frame() {
    for Face {
      name,
      normal,
      right,
      up,
    } in FACES
    {
      let (n, r, u) = (Vec3::from_array(normal), Vec3::from_array(right), Vec3::from_array(up));
      assert!((r.cross(u) - n).length() < 1e-6, "{name}");
    }
  }
}
