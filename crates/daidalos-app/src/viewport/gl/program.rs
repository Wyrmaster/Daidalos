//! Shader programs: compile, link, uniform locations and setters.

use std::collections::HashMap;

use glam::{Mat4, Vec2, Vec3};
use glow::HasContext;

/// A linked program with the locations of the uniforms it was asked for.
pub struct Program {
  pub raw: glow::Program,
  uniforms: HashMap<&'static str, glow::UniformLocation>,
}

fn compile(gl: &glow::Context, kind: u32, source: &str) -> Result<glow::Shader, String> {
  // SAFETY: plain GL calls on the current context.
  unsafe {
    let shader = gl.create_shader(kind)?;
    gl.shader_source(shader, source);
    gl.compile_shader(shader);
    if gl.get_shader_compile_status(shader) {
      Ok(shader)
    } else {
      let log = gl.get_shader_info_log(shader);
      gl.delete_shader(shader);
      Err(log)
    }
  }
}

impl Program {
  /// Compiles and links; a compile or link error comes back as text naming the program.
  pub fn new(
    gl: &glow::Context,
    name: &str,
    header: &str,
    vertex: &str,
    fragment: &str,
    uniforms: &[&'static str],
  ) -> Result<Self, String> {
    let vs = compile(gl, glow::VERTEX_SHADER, &format!("{header}{vertex}"))
      .map_err(|log| format!("{name} vertex shader: {log}"))?;
    let fs = compile(gl, glow::FRAGMENT_SHADER, &format!("{header}{fragment}"))
      .map_err(|log| format!("{name} fragment shader: {log}"))?;
    // SAFETY: plain GL calls on the current context; the shaders are deleted once linked.
    unsafe {
      let raw = gl.create_program()?;
      gl.attach_shader(raw, vs);
      gl.attach_shader(raw, fs);
      gl.link_program(raw);
      gl.delete_shader(vs);
      gl.delete_shader(fs);
      if !gl.get_program_link_status(raw) {
        let log = gl.get_program_info_log(raw);
        gl.delete_program(raw);
        return Err(format!("{name} program: {log}"));
      }
      let uniforms = uniforms
        .iter()
        .filter_map(|&uniform| {
          gl.get_uniform_location(raw, uniform)
            .map(|location| (uniform, location))
        })
        .collect();
      Ok(Self { raw, uniforms })
    }
  }

  pub fn delete(&self, gl: &glow::Context) {
    // SAFETY: the program belongs to this context.
    unsafe { gl.delete_program(self.raw) };
  }

  pub fn bind(&self, gl: &glow::Context) {
    // SAFETY: plain GL call.
    unsafe { gl.use_program(Some(self.raw)) };
  }

  pub fn mat4(&self, gl: &glow::Context, name: &str, value: &Mat4) {
    if let Some(location) = self.uniforms.get(name) {
      // SAFETY: the program is bound by the caller.
      unsafe { gl.uniform_matrix_4_f32_slice(Some(location), false, &value.to_cols_array()) };
    }
  }

  pub fn vec4(&self, gl: &glow::Context, name: &str, value: [f32; 4]) {
    if let Some(location) = self.uniforms.get(name) {
      // SAFETY: as above.
      unsafe { gl.uniform_4_f32(Some(location), value[0], value[1], value[2], value[3]) };
    }
  }

  pub fn vec3(&self, gl: &glow::Context, name: &str, value: Vec3) {
    if let Some(location) = self.uniforms.get(name) {
      // SAFETY: as above.
      unsafe { gl.uniform_3_f32(Some(location), value.x, value.y, value.z) };
    }
  }

  pub fn vec2(&self, gl: &glow::Context, name: &str, value: Vec2) {
    if let Some(location) = self.uniforms.get(name) {
      // SAFETY: as above.
      unsafe { gl.uniform_2_f32(Some(location), value.x, value.y) };
    }
  }

  pub fn float(&self, gl: &glow::Context, name: &str, value: f32) {
    if let Some(location) = self.uniforms.get(name) {
      // SAFETY: as above.
      unsafe { gl.uniform_1_f32(Some(location), value) };
    }
  }

  pub fn uint(&self, gl: &glow::Context, name: &str, value: u32) {
    if let Some(location) = self.uniforms.get(name) {
      // SAFETY: as above.
      unsafe { gl.uniform_1_u32(Some(location), value) };
    }
  }

  pub fn int(&self, gl: &glow::Context, name: &str, value: i32) {
    if let Some(location) = self.uniforms.get(name) {
      // SAFETY: as above.
      unsafe { gl.uniform_1_i32(Some(location), value) };
    }
  }
}
