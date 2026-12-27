//! The viewport widget: a `GtkGLArea` with the renderer, the scene, the camera and the model feed. Plain data lives in
//! `Scene`, `Camera` and `ViewportColors`; this file only connects them to GTK.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use daidalos_kernel::MeshQuality;
use daidalos_model::rebuild::Model;
use glam::Vec2;
use gtk::{gdk, gio, glib};

use super::bounds::Aabb;
use super::camera::{Camera, OrbitMode, Projection};
use super::colors::ViewportColors;
use super::cube::CubeRegion;
use super::demo;
use super::gl::renderer::{Frame, Renderer};
use super::job::{JobShared, run_job};
use super::pose::{Pose, StandardView, orientation_for_direction};
use super::scene::{DisplayOptions, Scene, SceneUpdate, ShadingMode};
use crate::style::Palette;

/// CSS class that paints the area with the palette background before the first frame.
pub const VIEWPORT_CLASS: &str = "daidalos-viewport";

/// Whether the GL renderer is usable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlStatus {
  /// The area is not realized yet.
  Pending,
  Ready,
  /// No context or no shaders; the text says why.
  Failed(String),
}

/// A frame read back from the GPU, first row on top.
#[derive(Clone, Debug)]
pub struct Capture {
  pub width: i32,
  pub height: i32,
  pub rgba: Vec<u8>,
  /// GL error codes seen since the viewport was created.
  pub gl_errors: Vec<u32>,
}

pub(super) struct State {
  pub camera: Camera,
  pub scene: Scene,
  pub colors: ViewportColors,
  renderer: Option<Renderer>,
  pub status: GlStatus,
  pub cube_hover: Option<CubeRegion>,
  pub show_cube: bool,
  pub pointer: Option<Vec2>,
  quality: MeshQuality,
  model: Option<Arc<Model>>,
  generation: u64,
  pending: usize,
  fit_pending: bool,
  fitted_first: bool,
  selection: Option<Aabb>,
  shared: JobShared,
  capture: Option<Capture>,
  want_capture: bool,
  ticking: bool,
  last_tick: Option<i64>,
}

pub struct Viewport {
  pub widget: gtk::Widget,
  pub(super) area: gtk::GLArea,
  banner: adw::StatusPage,
  pub(super) state: RefCell<State>,
  weak_self: RefCell<std::rc::Weak<Viewport>>,
  rendered: Cell<u64>,
}

impl Viewport {
  pub fn new(palette: &Palette, quality: MeshQuality) -> Rc<Self> {
    let area = gtk::GLArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_has_depth_buffer(true);
    // OpenGL ES 3.0: every GTK4 backend can make one (GTK's own renderer uses it) and the shaders are written for it.
    // NVIDIA's EGL on Wayland refuses a desktop GL 3.3 context, so asking for GL would find no context there.
    area.set_required_version(3, 0);
    area.set_allowed_apis(gdk::GLAPI::GLES);
    area.set_focusable(true);
    area.set_size_request(240, 160);
    area.add_css_class(VIEWPORT_CLASS);
    let banner = adw::StatusPage::builder()
      .icon_name("dialog-warning-symbolic")
      .title("3D View Unavailable")
      .visible(false)
      .build();
    banner.add_css_class("compact");
    banner.set_can_target(false);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&area));
    overlay.add_overlay(&banner);
    let viewport = Rc::new(Self {
      widget: overlay.upcast(),
      area,
      banner,
      state: RefCell::new(State::new(palette, quality)),
      weak_self: RefCell::default(),
      rendered: Cell::new(0),
    });
    *viewport.weak_self.borrow_mut() = Rc::downgrade(&viewport);
    viewport.connect_signals();
    super::controls::attach(&viewport);
    viewport
  }

  fn connect_signals(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.area.connect_realize({
      let weak = weak.clone();
      move |_| {
        if let Some(viewport) = weak.upgrade() {
          viewport.on_realize();
        }
      }
    });
    self.area.connect_unrealize({
      let weak = weak.clone();
      move |_| {
        if let Some(viewport) = weak.upgrade() {
          viewport.on_unrealize();
        }
      }
    });
    self.area.connect_render(move |_, _| {
      if let Some(viewport) = weak.upgrade() {
        viewport.on_render();
      }
      glib::Propagation::Stop
    });
  }

  fn this(&self) -> Option<Rc<Viewport>> {
    self.weak_self.borrow().upgrade()
  }

  fn on_realize(&self) {
    self.area.make_current();
    if let Some(error) = self.area.error() {
      return self.fail(format!("The OpenGL context could not be created: {error}"));
    }
    let es = self
      .area
      .context()
      .is_some_and(|context| context.api().contains(gdk::GLAPI::GLES));
    match Renderer::new(es) {
      Ok(renderer) => {
        let mut state = self.state.borrow_mut();
        state.renderer = Some(renderer);
        state.status = GlStatus::Ready;
        drop(state);
        self.banner.set_visible(false);
      }
      Err(error) => self.fail(error),
    }
  }

  fn fail(&self, message: String) {
    eprintln!("daidalos: 3D view unavailable: {message}");
    self.banner.set_description(Some(&message));
    self.banner.set_visible(true);
    self.state.borrow_mut().status = GlStatus::Failed(message);
  }

  fn on_unrealize(&self) {
    self.area.make_current();
    let renderer = self.state.borrow_mut().renderer.take();
    if let Some(renderer) = renderer {
      renderer.destroy();
    }
    let mut state = self.state.borrow_mut();
    if state.status == GlStatus::Ready {
      state.status = GlStatus::Pending;
    }
  }

  fn on_render(&self) {
    let scale = self.area.scale_factor();
    let (width, height) = (self.area.width(), self.area.height());
    let mut guard = self.state.borrow_mut();
    let state = &mut *guard;
    state.camera.set_size(width as f32, height as f32);
    let Some(renderer) = state.renderer.as_mut() else {
      return;
    };
    let size = (width * scale, height * scale);
    let redraw = renderer.render(&Frame {
      scene: &state.scene,
      camera: &state.camera,
      colors: &state.colors,
      size,
      scale: scale as f32,
      cube_hover: state.cube_hover,
      show_cube: state.show_cube,
    });
    if redraw {
      self.area.queue_render();
    }
    if state.want_capture {
      state.want_capture = false;
      state.capture = Some(Capture {
        width: size.0,
        height: size.1,
        rgba: renderer.read_pixels(size),
        gl_errors: renderer.stats.gl_errors.clone(),
      });
    }
    self.rendered.set(self.rendered.get() + 1);
  }

  /// Size of the area in logical pixels.
  pub fn area_size(&self) -> (i32, i32) {
    (self.area.width(), self.area.height())
  }

  pub fn queue_render(&self) {
    self.area.queue_render();
  }

  pub fn status(&self) -> GlStatus {
    self.state.borrow().status.clone()
  }

  /// Number of frames drawn so far.
  pub fn frames(&self) -> u64 {
    self.rendered.get()
  }

  pub fn camera(&self) -> Camera {
    self.state.borrow().camera.clone()
  }

  pub fn options(&self) -> DisplayOptions {
    self.state.borrow().scene.options
  }

  pub fn colors(&self) -> ViewportColors {
    self.state.borrow().colors
  }

  /// True when every body of the last model has arrived (or failed) and the scene has something to show.
  pub fn is_complete(&self) -> bool {
    let state = self.state.borrow();
    state.pending == 0 && state.scene.generation() == state.generation && state.generation > 0
  }

  /// Names of the bodies the last tessellation could not make (with the reason).
  pub fn failed_bodies(&self) -> Vec<String> {
    let state = self.state.borrow();
    state
      .scene
      .failures()
      .iter()
      .map(|(id, message)| format!("body {id}: {message}"))
      .collect()
  }

  pub fn body_count(&self) -> usize {
    self.state.borrow().scene.body_count()
  }

  pub fn triangle_count(&self) -> usize {
    self
      .state
      .borrow()
      .scene
      .bodies()
      .map(|body| body.geometry.triangle_count())
      .sum()
  }

  /// GL buffers alive and GL errors so far (for the smoke test).
  pub fn gpu_report(&self) -> (usize, usize) {
    let state = self.state.borrow();
    state.renderer.as_ref().map_or((0, 0), |renderer| {
      (renderer.body_buffers(), renderer.stats.gl_errors.len())
    })
  }

  pub fn set_palette(&self, palette: &Palette) {
    self.state.borrow_mut().colors = ViewportColors::from_palette(palette);
    self.queue_render();
  }

  // ----- model feed -----

  /// Shows a model: tessellates its bodies off the UI thread and fills the scene as they arrive. A newer call makes
  /// the older job stop. The first model of an empty scene is fitted into the view.
  pub fn show_model(&self, model: Arc<Model>) {
    let Some(this) = self.this() else {
      return;
    };
    let (generation, quality, shared) = {
      let mut state = self.state.borrow_mut();
      state.generation += 1;
      if state.scene.body_count() == 0 {
        state.fit_pending = true;
        state.fitted_first = false;
      }
      state.model = Some(Arc::clone(&model));
      (state.generation, state.quality, state.shared.clone())
    };
    let current = {
      let weak = Rc::downgrade(&this);
      move || {
        weak
          .upgrade()
          .is_some_and(|viewport| viewport.state.borrow().generation == generation)
      }
    };
    let sink = {
      let weak = Rc::downgrade(&this);
      move |update: SceneUpdate| {
        if let Some(viewport) = weak.upgrade() {
          viewport.apply_update(update);
        }
      }
    };
    glib::spawn_future_local(run_job(model, quality, generation, shared, current, sink));
  }

  /// Builds a demo document off the UI thread and shows it.
  pub fn load_demo(&self, name: &str) {
    let Some(this) = self.this() else {
      return;
    };
    let name = name.to_string();
    glib::spawn_future_local(async move {
      match gio::spawn_blocking(move || demo::build_demo(&name)).await {
        Ok(Ok(model)) => this.show_model(model),
        Ok(Err(error)) => eprintln!("daidalos: {error}"),
        Err(_) => eprintln!("daidalos: the demo could not be built"),
      }
    });
  }

  pub(super) fn apply_update(&self, update: SceneUpdate) {
    let mut state = self.state.borrow_mut();
    let before = state.scene.generation();
    let is_layout = matches!(update, SceneUpdate::Layout { .. });
    let count = if let SceneUpdate::Layout { bodies, .. } = &update {
      bodies.len()
    } else {
      0
    };
    if !state.scene.apply(update) {
      return;
    }
    if is_layout && state.scene.generation() != before {
      state.pending = count;
    } else if !is_layout {
      state.pending = state.pending.saturating_sub(1);
    }
    Self::auto_fit(&mut state, is_layout);
    drop(state);
    self.ensure_tick();
    self.queue_render();
  }

  /// Frames the model automatically as long as the user has not touched the camera: when the first body arrives and
  /// once more when the last one has.
  fn auto_fit(state: &mut State, is_layout: bool) {
    if !state.fit_pending || is_layout || state.scene.bounds().is_empty() {
      return;
    }
    let last = state.pending == 0;
    if !state.fitted_first || last {
      Self::fit_state(state, false);
      state.fitted_first = true;
    }
    if last {
      state.fit_pending = false;
    }
  }

  /// The user changed the camera: the model is not framed automatically any more.
  pub fn user_moved(&self) {
    self.state.borrow_mut().fit_pending = false;
  }

  /// Another tessellation quality (from the settings); the model is tessellated again.
  pub fn set_quality(&self, quality: MeshQuality) {
    let model = {
      let mut state = self.state.borrow_mut();
      if state.quality == quality {
        return;
      }
      state.quality = quality;
      state.model.clone()
    };
    if let Some(model) = model {
      self.show_model(model);
    }
  }

  // ----- display options -----

  pub fn set_shading(&self, shading: ShadingMode) {
    self.state.borrow_mut().scene.options.shading = shading;
    self.queue_render();
  }

  pub fn set_option(&self, change: impl FnOnce(&mut DisplayOptions)) {
    change(&mut self.state.borrow_mut().scene.options);
    self.queue_render();
  }

  // ----- camera -----

  fn view_bounds(state: &State) -> Aabb {
    let bounds = state.scene.bounds();
    if bounds.is_empty() {
      state.scene.extent()
    } else {
      bounds
    }
  }

  fn fit_state(state: &mut State, animate: bool) {
    let bounds = Self::view_bounds(state);
    let pose = state.camera.fit_pose(&bounds);
    Self::go_to(state, pose, animate);
  }

  fn go_to(state: &mut State, pose: Pose, animate: bool) {
    if animate {
      state.camera.animate_to(pose);
    } else {
      state.camera.jump_to(pose);
    }
  }

  pub fn fit_all(&self, animate: bool) {
    self.user_moved();
    Self::fit_state(&mut self.state.borrow_mut(), animate);
    self.ensure_tick();
    self.queue_render();
  }

  /// Zoom to the selection; without a selection (T-31 sets it) everything is fitted.
  pub fn fit_selection(&self, animate: bool) {
    self.user_moved();
    {
      let mut state = self.state.borrow_mut();
      match state.selection.filter(|bounds| !bounds.is_empty()) {
        Some(bounds) => {
          let pose = state.camera.fit_pose(&bounds);
          Self::go_to(&mut state, pose, animate);
        }
        None => Self::fit_state(&mut state, animate),
      }
    }
    self.ensure_tick();
    self.queue_render();
  }

  /// The bounds of the selected things in world space, or `None` when nothing is selected.
  pub fn set_selection_bounds(&self, bounds: Option<Aabb>) {
    self.state.borrow_mut().selection = bounds;
  }

  /// Turns the camera to look from a direction (target to eye), keeping target and distance.
  pub fn look_from(&self, direction: glam::Vec3, animate: bool) {
    self.user_moved();
    {
      let mut state = self.state.borrow_mut();
      let pose = Pose {
        orientation: orientation_for_direction(direction),
        ..state.camera.pose()
      };
      Self::go_to(&mut state, pose, animate);
    }
    self.ensure_tick();
    self.queue_render();
  }

  pub fn show_view(&self, view: StandardView, animate: bool) {
    self.look_from(view.eye_direction(), animate);
  }

  /// A standard view that also fits everything into the window.
  pub fn show_view_fitted(&self, view: StandardView, animate: bool) {
    self.user_moved();
    {
      let mut state = self.state.borrow_mut();
      let bounds = Self::view_bounds(&state);
      let pose = state.camera.view_pose(view, &bounds);
      Self::go_to(&mut state, pose, animate);
    }
    self.ensure_tick();
    self.queue_render();
  }

  pub fn set_projection(&self, projection: Projection) {
    self.state.borrow_mut().camera.set_projection(projection);
    self.queue_render();
  }

  pub fn set_orbit_mode(&self, mode: OrbitMode) {
    self.state.borrow_mut().camera.set_orbit_mode(mode);
    self.queue_render();
  }

  /// A click at `at` (logical pixels in the viewport): when it is on the view cube the camera turns to that side.
  /// Returns whether the cube was hit.
  pub fn click_cube(&self, at: Vec2) -> bool {
    let region = {
      let state = self.state.borrow();
      let size = Vec2::new(self.area.width() as f32, self.area.height() as f32);
      super::cube::hit(at, size, state.camera.orientation())
    };
    if let Some(region) = region {
      self.look_from(region.direction(), true);
    }
    region.is_some()
  }

  pub fn set_show_cube(&self, show: bool) {
    self.state.borrow_mut().show_cube = show;
    self.queue_render();
  }

  pub fn set_cube_hover(&self, region: Option<CubeRegion>) {
    let changed = {
      let mut state = self.state.borrow_mut();
      let changed = state.cube_hover != region;
      state.cube_hover = region;
      changed
    };
    if changed {
      self.queue_render();
    }
  }

  /// Starts the frame clock callback that drives a running camera transition.
  pub(super) fn ensure_tick(&self) {
    {
      let mut state = self.state.borrow_mut();
      if state.ticking || !state.camera.is_animating() {
        return;
      }
      state.ticking = true;
      state.last_tick = None;
    }
    let weak = Rc::downgrade(&self.this().expect("the viewport is alive"));
    self.area.add_tick_callback(move |_, clock| {
      let Some(viewport) = weak.upgrade() else {
        return glib::ControlFlow::Break;
      };
      viewport.on_tick(clock.frame_time())
    });
  }

  fn on_tick(&self, time: i64) -> glib::ControlFlow {
    let running = {
      let mut state = self.state.borrow_mut();
      let dt = state.last_tick.map_or(1.0 / 60.0, |last| (time - last) as f32 / 1.0e6);
      state.last_tick = Some(time);
      let running = state.camera.tick(dt);
      state.ticking = running;
      running
    };
    self.queue_render();
    if running {
      glib::ControlFlow::Continue
    } else {
      glib::ControlFlow::Break
    }
  }

  // ----- capture (smoke test) -----

  /// Asks for the next frame to be read back and waits for it (up to `timeout_ms`).
  pub async fn capture(&self, timeout_ms: u32) -> Option<Capture> {
    {
      let mut state = self.state.borrow_mut();
      state.capture = None;
      state.want_capture = true;
    }
    self.queue_render();
    for _ in 0..(timeout_ms / 20).max(1) {
      glib::timeout_future(std::time::Duration::from_millis(20)).await;
      if let Some(capture) = self.state.borrow_mut().capture.take() {
        return Some(capture);
      }
    }
    None
  }
}

impl State {
  fn new(palette: &Palette, quality: MeshQuality) -> Self {
    Self {
      camera: Camera::default(),
      scene: Scene::new(),
      colors: ViewportColors::from_palette(palette),
      renderer: None,
      status: GlStatus::Pending,
      cube_hover: None,
      show_cube: true,
      pointer: None,
      quality,
      model: None,
      generation: 0,
      pending: 0,
      fit_pending: true,
      fitted_first: false,
      selection: None,
      shared: JobShared::default(),
      capture: None,
      want_capture: false,
      ticking: false,
      last_tick: None,
    }
  }
}
