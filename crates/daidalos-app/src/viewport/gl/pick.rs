//! The id pass: draws faces, edges (wider than they are shown) and vertices into an offscreen RGBA8 image, one id per
//! item (encoding in `viewport/picking.rs`), and reads back a small window around the pointer. The image has one sample,
//! no blending and no dithering, so every pixel holds exactly one id; depth testing makes the nearest item win, and the
//! faces are drawn with the same polygon offset as in the visible frame, so edges and vertices on a face win against it
//! as they do on screen. Only the pixels of the window are cleared and drawn (scissor).

use glam::Vec2;
use glow::HasContext;

use super::renderer::{PassContext, Renderer};
use super::target::Target;
use crate::viewport::camera::Camera;
use crate::viewport::geometry::BodyKind;
use crate::viewport::picking::{
  Candidates, HitKind, MAX_BODIES, PICK_EDGE_WIDTH, PICK_RADIUS, PICK_VERTEX_SIZE, Window, decode_window, encode,
  face_hit, window_around,
};
use crate::viewport::scene::{Drawable, Scene};

/// Depth bias of vertex markers (clip space, tiny: perspective depth is compressed far away, a larger bias would show corners
/// that lie millimetres behind a face): they win against the face they sit on.
const POINT_BIAS: f32 = 3e-6;

/// What a pick needs; `size` is the id image in device pixels, `at` the pointer in logical pixels (origin top left).
pub struct PickFrame<'a> {
  pub scene: &'a Scene,
  pub camera: &'a Camera,
  pub size: (i32, i32),
  pub scale: f32,
  pub at: Vec2,
}

impl Renderer {
  /// Finds the vertex, edge and face at `frame.at`. The context must be current. Fails when the id image cannot be made.
  pub fn pick(&mut self, frame: &PickFrame) -> Result<Candidates, String> {
    let at = Vec2::new(frame.at.x * frame.scale, frame.size.1 as f32 - frame.at.y * frame.scale);
    let radius = (PICK_RADIUS * frame.scale).ceil() as i32;
    let Some(window) = window_around(at, radius, frame.size) else {
      return Ok(Candidates::default());
    };
    self.sync_buffers(frame.scene);
    self.ensure_pick_target(frame.size)?;
    let host = self.host_framebuffer();
    let context = Self::context_for(frame.scene, frame.camera, frame.size, frame.scale);
    let bodies: Vec<Drawable> = frame.scene.drawables().into_iter().take(MAX_BODIES).collect();
    self.begin_pick(&window, frame.size);
    self.pick_faces(frame, &context, &bodies);
    let own = Window {
      x: at.x.floor() as i32,
      y: at.y.floor() as i32,
      width: 1,
      height: 1,
    };
    let face_pixel = self.read_window(&own);
    self.pick_edges(frame, &context, &bodies);
    let edge_pixels = self.read_window(&window);
    self.pick_points(frame, &context, &bodies);
    let vertex_pixels = self.read_window(&window);
    self.end_pick(host, frame.size);
    self.collect_errors();
    let ids: Vec<_> = bodies.iter().map(|body| body.id).collect();
    let nearest = |pixels: &[u8], kind| decode_window(pixels, &window, at, &ids, (kind, frame.scale));
    Ok(Candidates {
      vertex: nearest(&vertex_pixels, HitKind::Vertex),
      edge: nearest(&edge_pixels, HitKind::Edge),
      face: face_pixel.first_chunk::<4>().and_then(|pixel| face_hit(*pixel, &ids)),
    })
  }

  fn ensure_pick_target(&mut self, size: (i32, i32)) -> Result<(), String> {
    if self.pick_target.as_ref().is_some_and(|t| (t.width, t.height) == size) {
      return Ok(());
    }
    if let Some(old) = self.pick_target.take() {
      old.delete(&self.gl);
    }
    self.pick_target = Some(Target::plain(&self.gl, size.0, size.1)?);
    Ok(())
  }

  fn begin_pick(&self, window: &Window, size: (i32, i32)) {
    let Some(target) = &self.pick_target else {
      return;
    };
    // SAFETY: plain GL calls on the current context.
    unsafe {
      let gl = &self.gl;
      gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.framebuffer));
      gl.viewport(0, 0, size.0, size.1);
      gl.enable(glow::SCISSOR_TEST);
      gl.scissor(window.x, window.y, window.width, window.height);
      gl.color_mask(true, true, true, true);
      gl.depth_mask(true);
      gl.clear_color(0.0, 0.0, 0.0, 0.0);
      gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
      gl.enable(glow::DEPTH_TEST);
      gl.depth_func(glow::LEQUAL);
      gl.disable(glow::BLEND);
      gl.disable(glow::CULL_FACE);
      gl.disable(glow::DITHER);
    }
  }

  fn pick_faces(&self, frame: &PickFrame, ctx: &PassContext, bodies: &[Drawable]) {
    if !frame.scene.options.shading.draws_faces() {
      return;
    }
    let (gl, program) = (&self.gl, &self.programs.pick_face);
    program.bind(gl);
    program.mat4(gl, "u_view_proj", &ctx.view_proj);
    self.set_offset(true, 1.0, 1.0);
    for (slot, drawable) in bodies.iter().enumerate() {
      program.uint(gl, "u_base", encode(HitKind::Face, slot, 0));
      program.mat4(gl, "u_model", &drawable.transform);
      if let Some(body) = self.bodies.get(drawable.id) {
        body.draw_pick_faces(gl);
      }
    }
    self.set_offset(false, 0.0, 0.0);
  }

  fn pick_edges(&self, frame: &PickFrame, ctx: &PassContext, bodies: &[Drawable]) {
    let (gl, program) = (&self.gl, &self.programs.pick_edge);
    program.bind(gl);
    program.mat4(gl, "u_view_proj", &ctx.view_proj);
    program.vec2(gl, "u_viewport", ctx.size);
    program.float(gl, "u_half_width", (PICK_EDGE_WIDTH * frame.scale * 0.5).max(0.5));
    program.float(gl, "u_bias", 0.0);
    for (slot, drawable) in bodies.iter().enumerate().filter(|(_, d)| d.kind == BodyKind::Solid) {
      program.uint(gl, "u_base", encode(HitKind::Edge, slot, 0));
      program.mat4(gl, "u_model", &drawable.transform);
      if let Some(body) = self.bodies.get(drawable.id) {
        body.draw_pick_edges(gl);
      }
    }
  }

  fn pick_points(&self, frame: &PickFrame, ctx: &PassContext, bodies: &[Drawable]) {
    let (gl, program) = (&self.gl, &self.programs.pick_point);
    program.bind(gl);
    program.mat4(gl, "u_view_proj", &ctx.view_proj);
    program.float(gl, "u_size", PICK_VERTEX_SIZE * frame.scale);
    program.float(gl, "u_bias", POINT_BIAS);
    for (slot, drawable) in bodies.iter().enumerate().filter(|(_, d)| d.kind == BodyKind::Solid) {
      program.uint(gl, "u_base", encode(HitKind::Vertex, slot, 0));
      program.mat4(gl, "u_model", &drawable.transform);
      if let Some(body) = self.bodies.get(drawable.id) {
        body.draw_points(gl, 0, body.point_count);
      }
    }
  }

  fn read_window(&self, window: &Window) -> Vec<u8> {
    let mut pixels = vec![0_u8; (window.width * window.height * 4) as usize];
    // SAFETY: plain GL call; the buffer has exactly the size of the window.
    unsafe {
      self.gl.read_pixels(
        window.x,
        window.y,
        window.width,
        window.height,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelPackData::Slice(Some(&mut pixels)),
      );
    }
    pixels
  }

  fn end_pick(&self, host: Option<glow::Framebuffer>, size: (i32, i32)) {
    // SAFETY: plain GL calls on the current context.
    unsafe {
      self.gl.enable(glow::DITHER);
      self.gl.bind_framebuffer(glow::FRAMEBUFFER, host);
    }
    self.restore_host_state(size);
  }
}
