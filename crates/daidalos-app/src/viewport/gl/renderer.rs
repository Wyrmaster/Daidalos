//! The forward renderer: owns the GL objects of one context and draws a `Frame` (scene, camera, colours).

use std::num::NonZeroU32;

use daidalos_model::document::BodyId;
use glam::{Mat4, Vec2, Vec3};
use glow::HasContext;

use super::body::{GpuBody, Overlay};
use super::cube_mesh::CubeMesh;
use super::labels::{ATLAS_HEIGHT, ATLAS_WIDTH, render_atlas};
use super::loader::Epoxy;
use super::program::Program;
use super::shaders::{self as sources, header};
use super::target::Target;
use crate::viewport::bounds::Aabb;
use crate::viewport::cache::BufferCache;
use crate::viewport::camera::Camera;
use crate::viewport::colors::ViewportColors;
use crate::viewport::cube::CubeRegion;
use crate::viewport::scene::Scene;
use crate::viewport::selection::SelectionItem;

/// Everything one frame needs; sizes are in device pixels.
pub struct Frame<'a> {
  pub scene: &'a Scene,
  pub camera: &'a Camera,
  pub colors: &'a ViewportColors,
  pub size: (i32, i32),
  pub scale: f32,
  pub cube_hover: Option<CubeRegion>,
  pub show_cube: bool,
  /// The selected items and the hovered one, drawn as highlights.
  pub selection: &'a [SelectionItem],
  pub hover: Option<SelectionItem>,
  /// Edges drawn in the hover colour: the outline of the face that lights up while a sketch plane is chosen.
  pub outline: &'a [SelectionItem],
}

/// Numbers for the smoke test and the log.
#[derive(Clone, Debug, Default)]
pub struct RenderStats {
  pub frames: u64,
  pub uploads: usize,
  pub gl_errors: Vec<u32>,
  pub samples: i32,
  pub direct: bool,
}

pub(super) struct Programs {
  pub mesh: Program,
  pub line: Program,
  pub flat: Program,
  pub grid: Program,
  pub cube: Program,
  /// Faces, edges and vertices into the id image (picking).
  pub pick_face: Program,
  pub pick_edge: Program,
  pub pick_point: Program,
  /// Translucent colour over faces (selection and hover).
  pub tint: Program,
  /// Round vertex markers (selection and hover).
  pub point: Program,
}

impl Programs {
  fn new(gl: &glow::Context, es: bool) -> Result<Self, String> {
    let h = header(es);
    let mesh_uniforms = ["u_view_proj", "u_model", "u_view", "u_color", "u_flat"];
    let quad_uniforms = ["u_view_proj", "u_center", "u_u", "u_v", "u_half", "u_color"];
    let grid_uniforms = [
      "u_view_proj",
      "u_center",
      "u_u",
      "u_v",
      "u_half",
      "u_fine",
      "u_coarse",
      "u_fine_alpha",
      "u_eye",
      "u_minor",
      "u_major",
      "u_axis_x",
      "u_axis_y",
    ];
    let line_uniforms = [
      "u_view_proj",
      "u_model",
      "u_viewport",
      "u_half_width",
      "u_bias",
      "u_color",
    ];
    let cube_uniforms = [
      "u_matrix", "u_hover", "u_face", "u_edge", "u_text", "u_accent", "u_labels",
    ];
    let pick_header = format!("{h}#define PICK\n");
    let pick_uniforms = ["u_view_proj", "u_model", "u_base"];
    let pick_edge_uniforms = [
      "u_view_proj",
      "u_model",
      "u_viewport",
      "u_half_width",
      "u_bias",
      "u_base",
    ];
    let pick_point_uniforms = ["u_view_proj", "u_model", "u_base", "u_size", "u_bias"];
    let point_uniforms = ["u_view_proj", "u_model", "u_size", "u_bias", "u_color"];
    Ok(Self {
      pick_face: Program::new(
        gl,
        "pick faces",
        &pick_header,
        sources::PICK_FACE_VERTEX,
        sources::PICK_FRAGMENT,
        &pick_uniforms,
      )?,
      pick_edge: Program::new(
        gl,
        "pick edges",
        &pick_header,
        sources::LINE_VERTEX,
        sources::PICK_FRAGMENT,
        &pick_edge_uniforms,
      )?,
      pick_point: Program::new(
        gl,
        "pick points",
        &pick_header,
        sources::POINT_VERTEX,
        sources::PICK_FRAGMENT,
        &pick_point_uniforms,
      )?,
      tint: Program::new(
        gl,
        "tint",
        h,
        sources::MESH_VERTEX,
        sources::LINE_FRAGMENT,
        &["u_view_proj", "u_model", "u_view", "u_color"],
      )?,
      point: Program::new(
        gl,
        "point",
        h,
        sources::POINT_VERTEX,
        sources::POINT_FRAGMENT,
        &point_uniforms,
      )?,
      mesh: Program::new(
        gl,
        "mesh",
        h,
        sources::MESH_VERTEX,
        sources::MESH_FRAGMENT,
        &mesh_uniforms,
      )?,
      line: Program::new(
        gl,
        "line",
        h,
        sources::LINE_VERTEX,
        sources::LINE_FRAGMENT,
        &line_uniforms,
      )?,
      flat: Program::new(
        gl,
        "plane",
        h,
        sources::QUAD_VERTEX,
        sources::FLAT_FRAGMENT,
        &quad_uniforms,
      )?,
      grid: Program::new(
        gl,
        "grid",
        h,
        sources::QUAD_VERTEX,
        sources::GRID_FRAGMENT,
        &grid_uniforms,
      )?,
      cube: Program::new(
        gl,
        "cube",
        h,
        sources::CUBE_VERTEX,
        sources::CUBE_FRAGMENT,
        &cube_uniforms,
      )?,
    })
  }

  fn delete(&self, gl: &glow::Context) {
    let programs = [&self.mesh, &self.line, &self.flat, &self.grid, &self.cube];
    let picking = [
      &self.pick_face,
      &self.pick_edge,
      &self.pick_point,
      &self.tint,
      &self.point,
    ];
    for program in programs.into_iter().chain(picking) {
      program.delete(gl);
    }
  }
}

/// What the passes of one frame share.
pub(super) struct PassContext {
  pub view_proj: Mat4,
  pub view: Mat4,
  pub size: Vec2,
  pub scale: f32,
  pub extent: Aabb,
  pub eye: Vec3,
}

pub struct Renderer {
  pub(super) gl: glow::Context,
  pub(super) programs: Programs,
  pub(super) empty_array: glow::VertexArray,
  pub(super) overlay: Overlay,
  pub(super) cube: CubeMesh,
  pub(super) labels: glow::Texture,
  pub(super) bodies: BufferCache<BodyId, GpuBody>,
  target: Option<Target>,
  /// The id image of the picking pass, made on the first pick and when the size changes.
  pub(super) pick_target: Option<Target>,
  /// Set when the multisampled path failed once; frames then go straight into GTK's framebuffer.
  direct_only: bool,
  pub stats: RenderStats,
  _epoxy: Epoxy,
}

fn upload_labels(gl: &glow::Context) -> Result<glow::Texture, String> {
  let atlas = render_atlas()?;
  // SAFETY: plain GL calls on the current context.
  unsafe {
    let texture = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
    gl.tex_image_2d(
      glow::TEXTURE_2D,
      0,
      glow::R8 as i32,
      ATLAS_WIDTH,
      ATLAS_HEIGHT,
      0,
      glow::RED,
      glow::UNSIGNED_BYTE,
      glow::PixelUnpackData::Slice(Some(&atlas)),
    );
    for (name, value) in [
      (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
      (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
      (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
      (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
    ] {
      gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
    }
    Ok(texture)
  }
}

impl Renderer {
  /// Builds the renderer for the context that is current. Fails with a readable message (shader compile log, missing
  /// libepoxy) and has made no lasting objects then.
  pub fn new(es: bool) -> Result<Self, String> {
    let epoxy = Epoxy::open()?;
    // SAFETY: the loader returns addresses of functions of the current context (or null).
    let gl = unsafe { glow::Context::from_loader_function(|name| epoxy.address(name)) };
    let programs = Programs::new(&gl, es)?;
    // SAFETY: plain GL calls on the current context.
    let empty_array = unsafe { gl.create_vertex_array()? };
    Ok(Self {
      overlay: Overlay::new(&gl)?,
      cube: CubeMesh::new(&gl)?,
      labels: upload_labels(&gl)?,
      programs,
      empty_array,
      bodies: BufferCache::default(),
      target: None,
      pick_target: None,
      direct_only: false,
      stats: RenderStats::default(),
      gl,
      _epoxy: epoxy,
    })
  }

  /// Frees every GL object; the context must be current.
  pub fn destroy(mut self) {
    let gl = &self.gl;
    self.bodies.clear(|body| body.delete(gl));
    self.programs.delete(gl);
    self.overlay.delete(gl);
    self.cube.delete(gl);
    for target in [&self.target, &self.pick_target].into_iter().flatten() {
      target.delete(gl);
    }
    // SAFETY: the objects belong to this context.
    unsafe {
      gl.delete_vertex_array(self.empty_array);
      gl.delete_texture(self.labels);
    }
  }

  /// Waits until the GPU has finished everything issued so far (frame cost measurements of the benchmark).
  pub fn finish(&self) {
    // SAFETY: plain GL call.
    unsafe { self.gl.finish() };
  }

  /// How many function pointers were lazy libepoxy stubs and how many of them were replaced by the real functions.
  pub fn load_stats(&self) -> super::loader::LoadStats {
    self._epoxy.stats()
  }

  /// The GPU as the driver names it.
  pub fn gpu_name(&self) -> String {
    // SAFETY: plain GL query.
    unsafe { self.gl.get_parameter_string(glow::RENDERER) }
  }

  /// Uploads the geometry into throw-away buffers, waits for the GPU and returns the time in milliseconds.
  pub fn time_upload(&self, geometry: &crate::viewport::geometry::BodyGeometry) -> Result<f64, String> {
    let started = std::time::Instant::now();
    let body = GpuBody::upload(&self.gl, geometry)?;
    self.finish();
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    body.delete(&self.gl);
    Ok(elapsed)
  }

  pub fn body_buffers(&self) -> usize {
    self.bodies.len()
  }

  /// The framebuffer GTK made current for this frame (`None` is the window system framebuffer 0).
  pub(super) fn host_framebuffer(&self) -> Option<glow::Framebuffer> {
    // SAFETY: plain GL query.
    let id = unsafe { self.gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING) };
    NonZeroU32::new(id as u32).map(glow::NativeFramebuffer)
  }

  pub(super) fn sync_buffers(&mut self, scene: &Scene) {
    let gl = &self.gl;
    let wanted = scene.revisions();
    let stats = self.bodies.sync(
      &wanted,
      |id| {
        let geometry = scene.geometry(id)?;
        match GpuBody::upload(gl, geometry) {
          Ok(body) => Some(body),
          Err(error) => {
            eprintln!("daidalos: cannot upload body {id}: {error}");
            None
          }
        }
      },
      |body| body.delete(gl),
    );
    self.stats.uploads += stats.uploaded;
  }

  fn ensure_target(&mut self, size: (i32, i32)) {
    let fits = self.target.as_ref().is_some_and(|t| (t.width, t.height) == size);
    if fits || self.direct_only {
      return;
    }
    if let Some(old) = self.target.take() {
      old.delete(&self.gl);
    }
    match Target::new(&self.gl, size.0, size.1) {
      Ok(target) => {
        self.stats.samples = target.samples;
        self.target = Some(target);
      }
      Err(error) => {
        eprintln!("daidalos: no off-screen target ({error}); drawing without multisampling");
        self.stats.samples = 0;
      }
    }
    self.stats.direct = self.target.is_none();
  }

  pub(super) fn context_for(scene: &Scene, camera: &Camera, size: (i32, i32), scale: f32) -> PassContext {
    let extent = scene.extent();
    PassContext {
      view_proj: camera.view_projection(Some(&extent)),
      view: camera.view_matrix(),
      size: Vec2::new(size.0 as f32, size.1 as f32),
      scale,
      extent,
      eye: camera.eye(),
    }
  }

  fn begin(&self, frame: &Frame, host: Option<glow::Framebuffer>) {
    let background = frame.colors.background;
    // SAFETY: plain GL calls on the current context.
    unsafe {
      let gl = &self.gl;
      gl.bind_framebuffer(glow::FRAMEBUFFER, self.target.as_ref().map(|t| t.framebuffer).or(host));
      gl.viewport(0, 0, frame.size.0, frame.size.1);
      gl.disable(glow::SCISSOR_TEST);
      gl.color_mask(true, true, true, true);
      gl.depth_mask(true);
      gl.clear_color(background[0], background[1], background[2], 1.0);
      gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
      gl.enable(glow::DEPTH_TEST);
      gl.depth_func(glow::LEQUAL);
      gl.disable(glow::CULL_FACE);
      gl.blend_func_separate(
        glow::SRC_ALPHA,
        glow::ONE_MINUS_SRC_ALPHA,
        glow::ONE,
        glow::ONE_MINUS_SRC_ALPHA,
      );
    }
  }

  /// Copies the multisampled target into the framebuffer GTK shows. Returns false when the blit failed (the frame is
  /// then lost and the renderer draws directly from now on).
  fn resolve(&mut self, size: (i32, i32), host: Option<glow::Framebuffer>) -> bool {
    let Some(target) = &self.target else {
      return true;
    };
    // SAFETY: plain GL query.
    unsafe { while self.gl.get_error() != glow::NO_ERROR {} }
    // SAFETY: plain GL calls on the current context.
    unsafe {
      let gl = &self.gl;
      gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(target.framebuffer));
      gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, host);
      gl.disable(glow::SCISSOR_TEST);
      gl.blit_framebuffer(
        0,
        0,
        size.0,
        size.1,
        0,
        0,
        size.0,
        size.1,
        glow::COLOR_BUFFER_BIT,
        glow::NEAREST,
      );
      gl.bind_framebuffer(glow::FRAMEBUFFER, host);
      if gl.get_error() == glow::NO_ERROR {
        return true;
      }
    }
    eprintln!("daidalos: the multisample resolve failed; drawing without multisampling");
    if let Some(old) = self.target.take() {
      old.delete(&self.gl);
    }
    self.direct_only = true;
    self.stats.samples = 0;
    self.stats.direct = true;
    false
  }

  /// Puts back the state GTK expects after a render callback.
  pub(super) fn restore_host_state(&self, size: (i32, i32)) {
    // SAFETY: plain GL calls on the current context.
    unsafe {
      let gl = &self.gl;
      gl.disable(glow::DEPTH_TEST);
      gl.disable(glow::BLEND);
      gl.disable(glow::POLYGON_OFFSET_FILL);
      gl.disable(glow::SCISSOR_TEST);
      gl.depth_mask(true);
      gl.color_mask(true, true, true, true);
      gl.bind_vertex_array(None);
      gl.use_program(None);
      gl.bind_buffer(glow::ARRAY_BUFFER, None);
      gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
      gl.active_texture(glow::TEXTURE0);
      gl.bind_texture(glow::TEXTURE_2D, None);
      gl.viewport(0, 0, size.0, size.1);
    }
  }

  pub(super) fn collect_errors(&mut self) {
    // SAFETY: plain GL query.
    unsafe {
      for _ in 0..8 {
        let error = self.gl.get_error();
        if error == glow::NO_ERROR {
          break;
        }
        self.stats.gl_errors.push(error);
      }
    }
  }

  /// Draws one frame into the framebuffer GTK made current. Returns true when the frame has to be drawn again (the
  /// multisample resolve failed and the renderer switched to direct drawing).
  pub fn render(&mut self, frame: &Frame) -> bool {
    if frame.size.0 <= 0 || frame.size.1 <= 0 {
      return false;
    }
    let host = self.host_framebuffer();
    self.sync_buffers(frame.scene);
    self.ensure_target(frame.size);
    let context = Self::context_for(frame.scene, frame.camera, frame.size, frame.scale);
    self.begin(frame, host);
    self.draw_faces(frame, &context);
    self.draw_grid(frame, &context);
    self.draw_edges(frame, &context);
    self.draw_highlights(frame, &context);
    self.draw_planes(frame, &context);
    self.draw_overlay(frame, &context);
    self.draw_cube(frame, &context);
    let resolved = self.resolve(frame.size, host);
    self.restore_host_state(frame.size);
    self.stats.frames += 1;
    self.collect_errors();
    !resolved
  }

  /// Reads the framebuffer GTK shows back as RGBA bytes, first row on top. Call right after `render`.
  pub fn read_pixels(&self, size: (i32, i32)) -> Vec<u8> {
    let (width, height) = (size.0.max(1) as usize, size.1.max(1) as usize);
    let mut bytes = vec![0_u8; width * height * 4];
    // SAFETY: plain GL calls; the buffer has exactly the size of the read.
    unsafe {
      self.gl.read_pixels(
        0,
        0,
        size.0.max(1),
        size.1.max(1),
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelPackData::Slice(Some(&mut bytes)),
      );
    }
    let stride = width * 4;
    bytes.chunks(stride).rev().flat_map(|row| row.iter().copied()).collect()
  }
}
