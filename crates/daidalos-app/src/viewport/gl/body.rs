//! GPU buffers of one body: faces (vertices and indices) and edge segments (instances).

use glow::HasContext;

use crate::viewport::geometry::{BodyGeometry, as_bytes};

/// Size of one vertex (position and normal) and of one segment (two points) in bytes.
const VERTEX_BYTES: i32 = 24;
const SEGMENT_BYTES: i32 = 24;

/// Bytes of one id (a face index per vertex, an edge index per segment).
const ID_BYTES: i32 = 4;

/// Faces and edges plus what the picking pass needs: a face index per vertex, an edge index per segment and the
/// corner points.
pub struct GpuBody {
  face_array: glow::VertexArray,
  vertices: glow::Buffer,
  indices: glow::Buffer,
  pub index_count: i32,
  edge_array: glow::VertexArray,
  segments: glow::Buffer,
  pub segment_count: i32,
  pick_face_array: glow::VertexArray,
  face_ids: glow::Buffer,
  pick_edge_array: glow::VertexArray,
  edge_ids: glow::Buffer,
  point_array: glow::VertexArray,
  points: glow::Buffer,
  pub point_count: i32,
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
    let counts = [geometry.indices.len(), geometry.segments.len(), geometry.points.len()];
    if counts.iter().any(|&count| i32::try_from(count).is_err()) {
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
      set_segment_attributes(gl, 0);
      let (pick_face_array, face_ids) = pick_faces(gl, geometry, vertices, indices)?;
      let (pick_edge_array, edge_ids) = pick_edges(gl, geometry, segments)?;
      let (point_array, points) = point_sprites(gl, geometry)?;
      gl.bind_vertex_array(None);
      Ok(Self {
        face_array,
        vertices,
        indices,
        index_count: geometry.indices.len() as i32,
        edge_array,
        segments,
        segment_count: geometry.segments.len() as i32,
        pick_face_array,
        face_ids,
        pick_edge_array,
        edge_ids,
        point_array,
        points,
        point_count: geometry.points.len() as i32,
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
    self.draw_edge_range(gl, 0, self.segment_count);
  }

  /// The triangles `first..first + count` (indices into the index buffer, a multiple of three).
  pub fn draw_face_range(&self, gl: &glow::Context, first: u32, count: u32) {
    if count == 0 {
      return;
    }
    // SAFETY: plain GL calls; the buffers belong to this context and the range lies inside the index buffer.
    unsafe {
      gl.bind_vertex_array(Some(self.face_array));
      gl.draw_elements(glow::TRIANGLES, count as i32, glow::UNSIGNED_INT, first as i32 * 4);
    }
  }

  /// The segments `first..first + count`. The attributes are pointed at the first one (no base instance in ES 3.0).
  pub fn draw_edge_range(&self, gl: &glow::Context, first: i32, count: i32) {
    if count <= 0 {
      return;
    }
    // SAFETY: as above.
    unsafe {
      gl.bind_vertex_array(Some(self.edge_array));
      gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.segments));
      set_segment_attributes(gl, first * SEGMENT_BYTES);
      gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, count);
    }
  }

  /// Face ids per vertex for the picking pass.
  pub fn draw_pick_faces(&self, gl: &glow::Context) {
    if self.index_count == 0 {
      return;
    }
    // SAFETY: as above.
    unsafe {
      gl.bind_vertex_array(Some(self.pick_face_array));
      gl.draw_elements(glow::TRIANGLES, self.index_count, glow::UNSIGNED_INT, 0);
    }
  }

  /// Edge ids per segment for the picking pass.
  pub fn draw_pick_edges(&self, gl: &glow::Context) {
    if self.segment_count == 0 {
      return;
    }
    // SAFETY: as above.
    unsafe {
      gl.bind_vertex_array(Some(self.pick_edge_array));
      gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, self.segment_count);
    }
  }

  /// The corner points `first..first + count` as point sprites.
  pub fn draw_points(&self, gl: &glow::Context, first: i32, count: i32) {
    if count <= 0 {
      return;
    }
    // SAFETY: as above.
    unsafe {
      gl.bind_vertex_array(Some(self.point_array));
      gl.draw_arrays(glow::POINTS, first, count);
    }
  }

  pub fn delete(&self, gl: &glow::Context) {
    // SAFETY: the objects belong to this context.
    unsafe {
      for array in [
        self.face_array,
        self.edge_array,
        self.pick_face_array,
        self.pick_edge_array,
        self.point_array,
      ] {
        gl.delete_vertex_array(array);
      }
      for buffer in [
        self.vertices,
        self.indices,
        self.segments,
        self.face_ids,
        self.edge_ids,
        self.points,
      ] {
        gl.delete_buffer(buffer);
      }
    }
  }
}

/// The vertex array of the picking faces: positions, a face id per vertex and the shared index buffer.
fn pick_faces(
  gl: &glow::Context,
  geometry: &BodyGeometry,
  vertices: glow::Buffer,
  indices: glow::Buffer,
) -> Result<(glow::VertexArray, glow::Buffer), String> {
  // SAFETY: plain GL calls on the current context; the vertex array records the buffers bound while it is bound.
  unsafe {
    let array = gl.create_vertex_array()?;
    gl.bind_vertex_array(Some(array));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertices));
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, VERTEX_BYTES, 0);
    let ids = make_buffer(gl, glow::ARRAY_BUFFER, as_bytes(&geometry.vertex_faces()))?;
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_i32(1, 1, glow::UNSIGNED_INT, ID_BYTES, 0);
    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(indices));
    Ok((array, ids))
  }
}

/// The vertex array of the picking edges: the segment instances and an edge id per instance (attribute 2).
fn pick_edges(
  gl: &glow::Context,
  geometry: &BodyGeometry,
  segments: glow::Buffer,
) -> Result<(glow::VertexArray, glow::Buffer), String> {
  // SAFETY: as above.
  unsafe {
    let array = gl.create_vertex_array()?;
    gl.bind_vertex_array(Some(array));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(segments));
    set_segment_attributes(gl, 0);
    let ids = make_buffer(gl, glow::ARRAY_BUFFER, as_bytes(&geometry.segment_edges()))?;
    gl.enable_vertex_attrib_array(2);
    gl.vertex_attrib_pointer_i32(2, 1, glow::UNSIGNED_INT, ID_BYTES, 0);
    gl.vertex_attrib_divisor(2, 1);
    Ok((array, ids))
  }
}

/// The vertex array of the corner points (attribute 0, three floats each).
fn point_sprites(gl: &glow::Context, geometry: &BodyGeometry) -> Result<(glow::VertexArray, glow::Buffer), String> {
  // SAFETY: as above.
  unsafe {
    let array = gl.create_vertex_array()?;
    gl.bind_vertex_array(Some(array));
    let points = make_buffer(gl, glow::ARRAY_BUFFER, as_bytes(&geometry.points))?;
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
    Ok((array, points))
  }
}

/// Attributes 0 and 1 are the two end points of a segment, advancing once per instance; `base` is the byte offset of the
/// first segment.
fn set_segment_attributes(gl: &glow::Context, base: i32) {
  // SAFETY: plain GL calls on the current context with a bound array buffer.
  unsafe {
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, SEGMENT_BYTES, base);
    gl.vertex_attrib_divisor(0, 1);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, SEGMENT_BYTES, base + 12);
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
      set_segment_attributes(gl, 0);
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
