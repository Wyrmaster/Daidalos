//! GPU buffers of one body: faces (vertices and indices) and edge segments (instances).

use glow::HasContext;

use crate::viewport::geometry::{BodyGeometry, as_bytes};

/// Size of one vertex (position and normal) and of one segment (two points) in bytes.
const VERTEX_BYTES: i32 = 24;
const SEGMENT_BYTES: i32 = 24;

pub struct GpuBody {
  face_array: glow::VertexArray,
  vertices: glow::Buffer,
  indices: glow::Buffer,
  pub index_count: i32,
  edge_array: glow::VertexArray,
  segments: glow::Buffer,
  pub segment_count: i32,
}

/// A buffer with the data, left bound to `target`.
fn make_buffer(gl: &glow::Context, target: u32, data: &[u8]) -> Result<glow::Buffer, String> {
  // SAFETY: plain GL calls on the current context.
  unsafe {
    let buffer = gl.create_buffer()?;
    gl.bind_buffer(target, Some(buffer));
    gl.buffer_data_u8_slice(target, data, glow::STATIC_DRAW);
    Ok(buffer)
  }
}

impl GpuBody {
  /// Uploads a body. A body too large for the index type is refused.
  pub fn upload(gl: &glow::Context, geometry: &BodyGeometry) -> Result<Self, String> {
    if i32::try_from(geometry.indices.len()).is_err() || i32::try_from(geometry.segments.len()).is_err() {
      return Err("the body is too large to draw".to_string());
    }
    // SAFETY: plain GL calls on the current context; the vertex array records the buffers bound while it is bound.
    unsafe {
      let face_array = gl.create_vertex_array()?;
      gl.bind_vertex_array(Some(face_array));
      let vertices = make_buffer(gl, glow::ARRAY_BUFFER, as_bytes(&geometry.vertices))?;
      gl.enable_vertex_attrib_array(0);
      gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, VERTEX_BYTES, 0);
      gl.enable_vertex_attrib_array(1);
      gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, VERTEX_BYTES, 12);
      let indices = make_buffer(gl, glow::ELEMENT_ARRAY_BUFFER, as_bytes(&geometry.indices))?;
      let edge_array = gl.create_vertex_array()?;
      gl.bind_vertex_array(Some(edge_array));
      let segments = make_buffer(gl, glow::ARRAY_BUFFER, as_bytes(&geometry.segments))?;
      set_segment_attributes(gl);
      gl.bind_vertex_array(None);
      Ok(Self {
        face_array,
        vertices,
        indices,
        index_count: geometry.indices.len() as i32,
        edge_array,
        segments,
        segment_count: geometry.segments.len() as i32,
      })
    }
  }

  pub fn draw_faces(&self, gl: &glow::Context) {
    if self.index_count == 0 {
      return;
    }
    // SAFETY: plain GL calls; the buffers belong to this context.
    unsafe {
      gl.bind_vertex_array(Some(self.face_array));
      gl.draw_elements(glow::TRIANGLES, self.index_count, glow::UNSIGNED_INT, 0);
    }
  }

  pub fn draw_edges(&self, gl: &glow::Context) {
    if self.segment_count == 0 {
      return;
    }
    // SAFETY: as above.
    unsafe {
      gl.bind_vertex_array(Some(self.edge_array));
      gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, self.segment_count);
    }
  }

  pub fn delete(&self, gl: &glow::Context) {
    // SAFETY: the objects belong to this context.
    unsafe {
      gl.delete_vertex_array(self.face_array);
      gl.delete_vertex_array(self.edge_array);
      gl.delete_buffer(self.vertices);
      gl.delete_buffer(self.indices);
      gl.delete_buffer(self.segments);
    }
  }
}

/// Attributes 0 and 1 are the two end points of a segment, advancing once per instance.
fn set_segment_attributes(gl: &glow::Context) {
  // SAFETY: plain GL calls on the current context with a bound array buffer.
  unsafe {
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, SEGMENT_BYTES, 0);
    gl.vertex_attrib_divisor(0, 1);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, SEGMENT_BYTES, 12);
    gl.vertex_attrib_divisor(1, 1);
  }
}

/// A small dynamic set of segments (plane outlines, axes), re-uploaded every frame.
pub struct Overlay {
  array: glow::VertexArray,
  buffer: glow::Buffer,
}

impl Overlay {
  pub fn new(gl: &glow::Context) -> Result<Self, String> {
    // SAFETY: plain GL calls on the current context.
    unsafe {
      let array = gl.create_vertex_array()?;
      gl.bind_vertex_array(Some(array));
      let buffer = gl.create_buffer()?;
      gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
      set_segment_attributes(gl);
      gl.bind_vertex_array(None);
      Ok(Self { array, buffer })
    }
  }

  /// Uploads `segments` (each six floats) and draws the range `first..first + count` of them as lines.
  pub fn upload(&self, gl: &glow::Context, segments: &[[f32; 6]]) {
    // SAFETY: plain GL calls on the current context.
    unsafe {
      gl.bind_vertex_array(Some(self.array));
      gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
      gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(segments), glow::DYNAMIC_DRAW);
    }
  }

  pub fn draw(&self, gl: &glow::Context, first: u32, count: i32) {
    // SAFETY: plain GL calls; the base instance is emulated by pointing the attributes at an offset.
    unsafe {
      gl.bind_vertex_array(Some(self.array));
      gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
      let base = first as i32 * SEGMENT_BYTES;
      gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, SEGMENT_BYTES, base);
      gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, SEGMENT_BYTES, base + 12);
      gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, count);
    }
  }

  pub fn delete(&self, gl: &glow::Context) {
    // SAFETY: the objects belong to this context.
    unsafe {
      gl.delete_vertex_array(self.array);
      gl.delete_buffer(self.buffer);
    }
  }
}
