//! The passes of a frame, in drawing order: faces, origin planes, grid, edges, overlay lines (plane outlines, axes) and
//! the view cube.

use daidalos_model::document::{OriginAxis, OriginPlane};
use glam::{Mat4, Vec3};
use glow::HasContext;

use super::renderer::{Frame, PassContext, Renderer};
use crate::viewport::colors::mix;
use crate::viewport::cube::{cube_matrix, cube_rect};
use crate::viewport::geometry::BodyKind;
use crate::viewport::origin::{AXIS_REACH, OriginPick};
use crate::viewport::scene::{grid_half_size, grid_levels};

/// Line widths in logical pixels.
const EDGE_WIDTH: f32 = 1.5;
const OUTLINE_WIDTH: f32 = 1.2;
const AXIS_WIDTH: f32 = 2.4;
/// Width of the origin axis under the pointer while a dialog field asks for an axis (FR-27), and how far its colour is
/// lightened.
const AXIS_HOVER_WIDTH: f32 = 6.0;
const AXIS_HOVER_LIGHTEN: f32 = 0.45;
/// The quad under the pointer while a dialog field asks for a plane: its opacity is this much higher.
const PLANE_HOVER_ALPHA: f32 = 0.55;
/// The outline of the quad under the pointer (a sketch plane is being chosen, or a field asks for a plane): bolder and
/// lightened towards white.
const OUTLINE_HOVER_WIDTH: f32 = 3.5;
const OUTLINE_HOVER_LIGHTEN: f32 = 0.35;
/// How much of the plane colour an outline shows against the background.
const OUTLINE_STRENGTH: f32 = 0.6;
/// Depth bias of axes and outlines (clip space): they win against the grid and the planes they lie in.
const OVERLAY_BIAS: f32 = 2e-4;

/// The three origin planes: the two axes that span each, in the order XY, XZ, YZ.
const PLANE_AXES: [(Vec3, Vec3); 3] = [(Vec3::X, Vec3::Y), (Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z)];

/// The planes and axes in the order they are drawn.
const PLANE_ORDER: [OriginPlane; 3] = [OriginPlane::Xy, OriginPlane::Xz, OriginPlane::Yz];
const AXIS_ORDER: [OriginAxis; 3] = [OriginAxis::X, OriginAxis::Y, OriginAxis::Z];

/// Half size of the origin planes and length of the axes for a scene.
pub fn plane_half(extent_radius: f32) -> f32 {
  (extent_radius * 0.8).max(20.0)
}

/// The four sides of an origin plane as segments.
pub fn outline(u: Vec3, v: Vec3, half: f32) -> [[f32; 6]; 4] {
  let corner = |a: f32, b: f32| u * (a * half) + v * (b * half);
  let side = |from: Vec3, to: Vec3| [from.x, from.y, from.z, to.x, to.y, to.z];
  [
    side(corner(-1.0, -1.0), corner(1.0, -1.0)),
    side(corner(1.0, -1.0), corner(1.0, 1.0)),
    side(corner(1.0, 1.0), corner(-1.0, 1.0)),
    side(corner(-1.0, 1.0), corner(-1.0, -1.0)),
  ]
}

impl Renderer {
  pub(super) fn set_blend(&self, on: bool) {
    // SAFETY: plain GL calls on the current context.
    unsafe {
      if on {
        self.gl.enable(glow::BLEND);
      } else {
        self.gl.disable(glow::BLEND);
      }
    }
  }

  pub(super) fn set_depth_write(&self, on: bool) {
    // SAFETY: plain GL call.
    unsafe { self.gl.depth_mask(on) };
  }

  pub(super) fn set_offset(&self, on: bool, factor: f32, units: f32) {
    // SAFETY: plain GL calls.
    unsafe {
      if on {
        self.gl.enable(glow::POLYGON_OFFSET_FILL);
        self.gl.polygon_offset(factor, units);
      } else {
        self.gl.disable(glow::POLYGON_OFFSET_FILL);
      }
    }
  }

  pub(super) fn draw_faces(&self, frame: &Frame, ctx: &PassContext) {
    let mode = frame.scene.options.shading;
    if !mode.draws_faces() {
      return;
    }
    let (gl, program) = (&self.gl, &self.programs.mesh);
    program.bind(gl);
    program.mat4(gl, "u_view_proj", &ctx.view_proj);
    program.mat4(gl, "u_view", &ctx.view);
    program.float(gl, "u_flat", if mode.lits_faces() { 0.0 } else { 1.0 });
    self.set_blend(false);
    self.set_depth_write(true);
    self.set_offset(true, 1.0, 1.0);
    for drawable in frame.scene.drawables() {
      let color = match (mode.lits_faces(), drawable.kind) {
        (false, _) => frame.colors.background,
        (true, BodyKind::Solid) => frame.colors.solid,
        (true, BodyKind::Mesh) => frame.colors.mesh,
      };
      program.vec3(gl, "u_color", Vec3::new(color[0], color[1], color[2]));
      program.mat4(gl, "u_model", &drawable.transform);
      if let Some(body) = self.bodies.get(drawable.id) {
        body.draw_faces(gl);
      }
    }
    self.set_offset(false, 0.0, 0.0);
  }

  /// Sets the quad program uniforms for a plane through the origin spanned by `u` and `v`.
  fn quad_uniforms(&self, program: &super::program::Program, ctx: &PassContext, axes: (Vec3, Vec3), half: f32) {
    let gl = &self.gl;
    program.bind(gl);
    program.mat4(gl, "u_view_proj", &ctx.view_proj);
    program.vec3(gl, "u_center", Vec3::ZERO);
    program.vec3(gl, "u_u", axes.0);
    program.vec3(gl, "u_v", axes.1);
    program.float(gl, "u_half", half);
  }

  fn draw_quad(&self) {
    // SAFETY: plain GL calls; the empty vertex array is needed by core profiles only.
    unsafe {
      self.gl.bind_vertex_array(Some(self.empty_array));
      self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
    }
  }

  pub(super) fn draw_planes(&self, frame: &Frame, ctx: &PassContext) {
    if !frame.scene.options.planes {
      return;
    }
    let half = plane_half(ctx.extent.radius());
    self.set_blend(true);
    self.set_depth_write(false);
    self.set_offset(true, 2.0, 2.0);
    for (index, (axes, color)) in PLANE_AXES.iter().zip(frame.colors.planes).enumerate() {
      self.quad_uniforms(&self.programs.flat, ctx, *axes, half);
      self.programs.flat.vec4(&self.gl, "u_color", color);
      self.draw_quad();
      if frame.scene.options.origin_hover == Some(OriginPick::Plane(PLANE_ORDER[index])) {
        let lit = [color[0], color[1], color[2], PLANE_HOVER_ALPHA.max(color[3])];
        self.programs.flat.vec4(&self.gl, "u_color", lit);
        self.draw_quad();
      }
    }
    self.set_offset(false, 0.0, 0.0);
  }

  pub(super) fn draw_grid(&self, frame: &Frame, ctx: &PassContext) {
    if !frame.scene.options.grid {
      return;
    }
    let (gl, program) = (&self.gl, &self.programs.grid);
    let half = grid_half_size(&ctx.extent);
    let levels = grid_levels(frame.camera.pixel_size());
    self.quad_uniforms(program, ctx, (Vec3::X, Vec3::Y), half);
    program.float(gl, "u_fine", levels.fine);
    program.float(gl, "u_coarse", levels.coarse);
    program.float(gl, "u_fine_alpha", levels.fine_alpha);
    program.vec3(gl, "u_eye", ctx.eye);
    program.vec4(gl, "u_minor", frame.colors.grid);
    program.vec4(gl, "u_major", frame.colors.grid_axis);
    let axis = |color: [f32; 4]| Vec3::new(color[0], color[1], color[2]);
    program.vec3(gl, "u_axis_x", axis(frame.colors.axes[0]));
    program.vec3(gl, "u_axis_y", axis(frame.colors.axes[1]));
    self.set_blend(true);
    self.set_depth_write(false);
    self.set_offset(true, 3.0, 3.0);
    self.draw_quad();
    self.set_offset(false, 0.0, 0.0);
  }

  pub(super) fn line_uniforms(&self, ctx: &PassContext, width: f32, bias: f32, color: [f32; 4]) {
    let (gl, program) = (&self.gl, &self.programs.line);
    program.bind(gl);
    program.mat4(gl, "u_view_proj", &ctx.view_proj);
    program.vec2(gl, "u_viewport", ctx.size);
    program.float(gl, "u_half_width", (width * ctx.scale * 0.5).max(0.5));
    program.float(gl, "u_bias", bias);
    program.vec4(gl, "u_color", color);
  }

  pub(super) fn draw_edges(&self, frame: &Frame, ctx: &PassContext) {
    if !frame.scene.options.shading.draws_edges() {
      return;
    }
    self.line_uniforms(ctx, EDGE_WIDTH, 0.0, frame.colors.edge);
    self.set_blend(true);
    self.set_depth_write(false);
    for drawable in frame.scene.drawables() {
      self.programs.line.mat4(&self.gl, "u_model", &drawable.transform);
      if let Some(body) = self.bodies.get(drawable.id) {
        body.draw_edges(&self.gl);
      }
    }
  }

  /// Plane outlines and the positive halves of the axes, in one small dynamic buffer.
  pub(super) fn draw_overlay(&self, frame: &Frame, ctx: &PassContext) {
    let options = frame.scene.options;
    let half = plane_half(ctx.extent.radius());
    let mut segments: Vec<[f32; 6]> = Vec::new();
    if options.planes {
      PLANE_AXES
        .iter()
        .for_each(|(u, v)| segments.extend(outline(*u, *v, half)));
    }
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
      let end = axis * half * AXIS_REACH;
      segments.push([0.0, 0.0, 0.0, end.x, end.y, end.z]);
    }
    self.overlay.upload(&self.gl, &segments);
    self.set_blend(true);
    self.set_depth_write(false);
    let mut first = 0;
    if options.planes {
      for (index, color) in frame.colors.planes.into_iter().enumerate() {
        let opaque = mix(
          frame.colors.background,
          [color[0], color[1], color[2], 1.0],
          OUTLINE_STRENGTH,
        );
        let hovered = options.origin_hover == Some(OriginPick::Plane(PLANE_ORDER[index]));
        let (width, opaque) = if hovered {
          (
            OUTLINE_HOVER_WIDTH,
            mix(opaque, [1.0, 1.0, 1.0, 1.0], OUTLINE_HOVER_LIGHTEN),
          )
        } else {
          (OUTLINE_WIDTH, opaque)
        };
        self.line_uniforms(ctx, width, OVERLAY_BIAS, opaque);
        self.programs.line.mat4(&self.gl, "u_model", &Mat4::IDENTITY);
        self.overlay.draw(&self.gl, first, 4);
        first += 4;
      }
    }
    for (index, color) in frame.colors.axes.into_iter().enumerate() {
      let hovered = options.origin_hover == Some(OriginPick::Axis(AXIS_ORDER[index]));
      let (width, color) = if hovered {
        (AXIS_HOVER_WIDTH, mix(color, [1.0, 1.0, 1.0, 1.0], AXIS_HOVER_LIGHTEN))
      } else {
        (AXIS_WIDTH, color)
      };
      self.line_uniforms(ctx, width, OVERLAY_BIAS, color);
      self.programs.line.mat4(&self.gl, "u_model", &Mat4::IDENTITY);
      self.overlay.draw(&self.gl, first, 1);
      first += 1;
    }
  }

  pub(super) fn draw_cube(&self, frame: &Frame, ctx: &PassContext) {
    if !frame.show_cube {
      return;
    }
    let (origin, side) = cube_rect(ctx.size / frame.scale);
    let (side_px, x, top) = (
      (side * frame.scale) as i32,
      (origin.x * frame.scale) as i32,
      (origin.y * frame.scale) as i32,
    );
    if side_px < 8 {
      return;
    }
    let y = frame.size.1 - top - side_px;
    let (gl, program, colors) = (&self.gl, &self.programs.cube, frame.colors);
    // SAFETY: plain GL calls on the current context.
    unsafe {
      gl.enable(glow::SCISSOR_TEST);
      gl.scissor(x, y, side_px, side_px);
      gl.viewport(x, y, side_px, side_px);
      gl.clear(glow::DEPTH_BUFFER_BIT);
      gl.disable(glow::SCISSOR_TEST);
      gl.active_texture(glow::TEXTURE0);
      gl.bind_texture(glow::TEXTURE_2D, Some(self.labels));
    }
    program.bind(gl);
    program.mat4(gl, "u_matrix", &cube_matrix(frame.camera.orientation()));
    program.vec3(
      gl,
      "u_hover",
      frame.cube_hover.map_or(Vec3::splat(9.0), |r| {
        Vec3::new(f32::from(r.x), f32::from(r.y), f32::from(r.z))
      }),
    );
    program.vec4(gl, "u_face", colors.cube_face);
    program.vec4(gl, "u_edge", colors.cube_edge);
    program.vec4(gl, "u_text", colors.cube_text);
    program.vec4(gl, "u_accent", colors.selection);
    program.int(gl, "u_labels", 0);
    self.set_blend(false);
    self.set_depth_write(true);
    self.cube.draw(gl);
    // SAFETY: plain GL call.
    unsafe { gl.viewport(0, 0, frame.size.0, frame.size.1) };
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn plane_size_follows_the_scene_with_a_floor() {
    assert_eq!(plane_half(1.0), 20.0);
    assert!((plane_half(100.0) - 80.0).abs() < 1e-4);
  }

  #[test]
  fn an_outline_is_a_closed_loop_of_four_sides() {
    let sides = outline(Vec3::X, Vec3::Z, 10.0);
    for (i, side) in sides.iter().enumerate() {
      let next = sides[(i + 1) % 4];
      assert_eq!(side[3..], next[..3], "side {i} ends where the next starts");
      assert_eq!(side[1], 0.0, "the XZ outline stays in the plane y = 0");
    }
  }
}
