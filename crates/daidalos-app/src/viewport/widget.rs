//! The viewport widget: a `GtkGLArea` with the renderer, the scene, the camera and the model feed. Plain data lives in
//! `Scene`, `Camera` and `ViewportColors`; this file only connects them to GTK.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use daidalos_kernel::MeshQuality;
use daidalos_model::document::{BodyId, EdgeRef, FaceRef, OriginPlane, PathRef, StepId};
use daidalos_model::rebuild::Model;
use glam::Vec2;
use gtk::{gdk, glib};

use super::bounds::Aabb;
use super::camera::{Camera, OrbitMode, Projection};
use super::colors::ViewportColors;
use super::controls::ViewportMode;
use super::cube::CubeRegion;
use super::geometry::BodyGeometry;
use super::gl::pick::PickFrame;
use super::gl::renderer::{Frame, Renderer};
use super::job::{JobShared, run_job};
use super::picking::{Candidates, CpuPick, exposed_within, nearest_face, pick_cpu, resolve};
use super::pose::{Pose, StandardView, orientation_for_direction};
use super::profile_pick::pick_profile;
use super::scene::{DisplayOptions, Scene, SceneUpdate, ShadingMode};
use super::selection::{ClickMode, PickFilter, SelectionItem, SelectionStore};
use super::sketch_pick::{BodyHits, SketchHits, combine, sketch_hits, takes_sketch};
use crate::style::Palette;
use crate::tools::overlay::SketchFrame;

/// CSS class of the "3D View Unavailable" banner; its text takes the ink of the work area (FR-22).
pub const BANNER_CLASS: &str = "daidalos-banner";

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

/// Called when a click chooses an origin plane quad.
type PlaneObserver = Rc<dyn Fn(OriginPlane)>;

/// The camera of a 3D view that a sketch turned away from (FR-28): given back when the sketch ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SketchView {
  /// Where the camera was, or was going, when the sketch started.
  pub held: Pose,
  /// The owner orbited, panned, zoomed or chose a view while sketching: the camera stays as they left it.
  pub moved: bool,
}

pub(super) struct State {
  pub camera: Camera,
  /// Set while a sketch is open.
  pub sketch_view: Option<SketchView>,
  pub scene: Scene,
  pub colors: ViewportColors,
  pub(super) renderer: Option<Renderer>,
  pub status: GlStatus,
  pub cube_hover: Option<CubeRegion>,
  pub show_cube: bool,
  pub pointer: Option<Vec2>,
  pub(super) quality: MeshQuality,
  pub(super) model: Option<Arc<Model>>,
  generation: u64,
  pending: usize,
  fit_pending: bool,
  fitted_first: bool,
  /// The setting "Auto-fit view" (FR-19): the view fits the model by itself when its extent changes.
  auto_fit: bool,
  /// A file was just opened: its model is fitted once, whatever the setting says.
  fit_on_open: bool,
  /// The box of the last automatic fit; a model of the same extent leaves the camera alone.
  fitted_bounds: Aabb,
  pub filter: PickFilter,
  pub mode: ViewportMode,
  shared: JobShared,
  capture: Option<Capture>,
  want_capture: bool,
  ticking: bool,
  last_tick: Option<i64>,
}

/// The pose that looks straight at a sketch plane from its normal side, x to the right and y up. The target moves onto
/// the plane (along its normal), so the plane is at the depth that the pixel size is for; the distance is kept.
fn face_on_pose(current: Pose, frame: &SketchFrame) -> Pose {
  let (normal, origin) = (frame.normal().as_vec3(), frame.origin.as_vec3());
  Pose {
    orientation: frame.view_orientation(),
    target: current.target - normal * (current.target - origin).dot(normal),
    ..current
  }
}

impl State {
  /// The owner changed the camera: the model is not framed automatically any more, and a sketch's held camera stays
  /// where the owner left it.
  fn owner_moved(&mut self) {
    self.fit_pending = false;
    if let Some(view) = self.sketch_view.as_mut() {
      view.moved = true;
    }
  }

  /// Holds the camera that is shown now, or that a running turn ends at, unless a sketch holds one already.
  fn hold_sketch_view(&mut self) {
    if self.sketch_view.is_none() {
      let held = self.camera.goal_pose();
      self.sketch_view = Some(SketchView { held, moved: false });
    }
  }

  /// Ends the sketch's hold. Turns the camera back to the held pose unless the owner moved the camera; returns whether
  /// it did.
  fn release_sketch_view(&mut self, animate: bool) -> bool {
    let Some(view) = self.sketch_view.take().filter(|view| !view.moved) else {
      return false;
    };
    Viewport::go_to(self, view.held, animate);
    true
  }
}

pub struct Viewport {
  pub widget: gtk::Widget,
  pub(super) area: gtk::GLArea,
  banner: adw::StatusPage,
  pub(super) state: RefCell<State>,
  selection: Rc<SelectionStore>,
  /// A pointer button is down in the area (no hover picking while it is).
  pub(super) pressed: Cell<bool>,
  /// The pending hover pick (see `controls.rs`).
  hover_timer: Cell<Option<glib::SourceId>>,
  weak_self: RefCell<std::rc::Weak<Viewport>>,
  rendered: Cell<u64>,
  /// Frame costs in milliseconds while the benchmark measures them (`probe.rs`); `None` otherwise.
  pub(super) probe: RefCell<Option<Vec<super::probe::FrameCost>>>,
  /// Called after the scene got new geometry (panels that describe faces and edges read it again).
  scene_observers: RefCell<Vec<Rc<dyn Fn()>>>,
  /// Called when a click chooses an origin plane quad.
  plane_observers: RefCell<Vec<PlaneObserver>>,
  /// The filters that were active before each `push_pick_filter` (the top is the newest).
  filter_stack: RefCell<Vec<PickFilter>>,
  /// The sketches whose profiles the `Profiles` filter can pick.
  pickable_sketches: RefCell<Vec<StepId>>,
  /// A preview model is shown: references made now would resolve against the wrong model (see `reference_for`).
  previewing: Cell<bool>,
  /// A plain click toggles the item instead of replacing the selection (a dialog collects several edges or faces).
  additive: Cell<bool>,
  /// The last click that picked, to be made again (see `repeat_click`).
  last_click: Cell<Option<(Vec2, ClickMode, bool)>>,
  /// What a dialog field that asks for an origin axis or plane gave (FR-27, `origin_pick.rs`).
  pub(super) origin: super::origin_pick::OriginState,
  /// The plane of a new sketch is being chosen (FR-29, `plane_choice.rs`).
  pub(super) plane_choice: super::plane_choice::PlaneChoice,
  /// The handles of the open dialog (FR-26, `handle_view.rs`).
  pub(super) handles: super::handle_view::HandleState,
}

/// The reference a tool stores in a step for a selected face or edge.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemReference {
  Face(FaceRef),
  Edge(EdgeRef),
  /// A corner of a body: its position in mm (there is no reference that follows the corner).
  Point([f64; 3]),
  /// The chain of curves of a sketch that a picked curve belongs to (a sweep's path).
  Path(PathRef),
}

/// What a scene update changed, as far as the selection cares.
enum SceneChange {
  /// A new layout: the bodies that are left.
  Layout(Vec<BodyId>),
  /// A body got new geometry (the old one when there was any).
  Body {
    id: BodyId,
    old: Option<Arc<BodyGeometry>>,
    new: Arc<BodyGeometry>,
  },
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
    banner.add_css_class(BANNER_CLASS);
    banner.set_can_target(false);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&area));
    overlay.add_overlay(&banner);
    let handles = super::handle_view::HandleState::new();
    overlay.add_overlay(&handles.canvas);
    let viewport = Rc::new(Self {
      widget: overlay.upcast(),
      area,
      banner,
      state: RefCell::new(State::new(palette, quality)),
      selection: SelectionStore::new(),
      pressed: Cell::new(false),
      hover_timer: Cell::new(None),
      weak_self: RefCell::default(),
      rendered: Cell::new(0),
      probe: RefCell::new(None),
      scene_observers: RefCell::default(),
      plane_observers: RefCell::default(),
      filter_stack: RefCell::default(),
      pickable_sketches: RefCell::default(),
      previewing: Cell::new(false),
      additive: Cell::new(false),
      last_click: Cell::new(None),
      origin: Default::default(),
      plane_choice: Default::default(),
      handles,
    });
    *viewport.weak_self.borrow_mut() = Rc::downgrade(&viewport);
    viewport.connect_signals();
    viewport.redraw_on_selection_changes();
    super::controls::attach(&viewport);
    viewport.attach_handles();
    viewport
  }

  /// A change of the selection or of the hovered item redraws the highlights.
  fn redraw_on_selection_changes(&self) {
    let area = self.area.downgrade();
    self.selection.connect(move |_, _| {
      if let Some(area) = area.upgrade() {
        area.queue_render();
      }
    });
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

  /// Forgets the scheduled hover pick (a source that fires after the context is gone would pick without GL).
  pub(super) fn cancel_hover_timer(&self) {
    if let Some(id) = self.hover_timer.take() {
      id.remove();
    }
  }

  /// Schedules `pick` once, replacing a pending one.
  pub(super) fn schedule_hover(&self, delay: std::time::Duration, pick: impl FnOnce() + 'static) {
    self.cancel_hover_timer();
    let weak = self.weak_self.borrow().clone();
    let id = glib::timeout_add_local_once(delay, move || {
      if let Some(viewport) = weak.upgrade() {
        viewport.hover_timer.take();
      }
      pick();
    });
    self.hover_timer.set(Some(id));
  }

  fn on_unrealize(&self) {
    self.cancel_hover_timer();
    self.selection.set_hover(None);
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
    let (selected, hover) = (self.selection.items(), self.selection.hover());
    let outline = self.plane_choice_outline();
    let started = self.probe.borrow().is_some().then(std::time::Instant::now);
    let redraw = renderer.render(&Frame {
      scene: &state.scene,
      camera: &state.camera,
      colors: &state.colors,
      size,
      scale: scale as f32,
      cube_hover: state.cube_hover,
      show_cube: state.show_cube,
      selection: &selected,
      hover,
      outline: &outline,
    });
    self.record_cost(renderer, started);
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

  /// The geometry of a body of the scene.
  pub fn geometry(&self, id: BodyId) -> Option<Arc<BodyGeometry>> {
    self.state.borrow().scene.geometry(id).cloned()
  }

  /// The pixel (logical, origin top left) a world point is at in the current view.
  pub fn project(&self, point: glam::Vec3) -> Option<Vec2> {
    let state = self.state.borrow();
    let extent = state.scene.extent();
    state.camera.project(point, Some(&extent))
  }

  /// Whether the corner `index` of `body` is visible at its own pixel or within `radius` pixels of it, by the CPU rules (a
  /// face in front hides it). For the smoke test: the id pass sees a corner that pokes out beside an occluder.
  pub fn corner_exposed(&self, body: BodyId, index: u32, radius: f32) -> bool {
    let mut guard = self.state.borrow_mut();
    let state = &mut *guard;
    state
      .camera
      .set_size(self.area.width() as f32, self.area.height() as f32);
    let Some(scene_body) = state.scene.body(body) else {
      return false;
    };
    let Some(point) = scene_body.geometry.points.get(index as usize) else {
      return false;
    };
    let world = scene_body.transform.transform_point3(glam::Vec3::from_array(*point));
    exposed_within(&state.scene, &state.camera, world, radius)
  }

  /// The bodies of the scene (visible or not) in id order.
  pub fn body_ids(&self) -> Vec<BodyId> {
    self.state.borrow().scene.bodies().map(|body| body.id).collect()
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

  /// Decides whether the model that is about to arrive moves the camera (FR-19): a file that was just opened is fitted
  /// once, and with "Auto-fit view" on every model whose extent changed is. Otherwise the camera stays where it is.
  fn arm_fit(state: &mut State) {
    let first = state.scene.body_count() == 0;
    let open = std::mem::take(&mut state.fit_on_open);
    if open {
      // Another file: a sketch of the old document ends later and must not turn the camera back to its old view.
      state.sketch_view = None;
    }
    if open || state.auto_fit {
      state.fit_pending = true;
      state.fitted_first = !(open || first);
    }
  }

  /// The next model that is shown comes from a file that was just opened: it is fitted into the view once, even with
  /// "Auto-fit view" off.
  pub fn fit_next_model(&self) {
    self.state.borrow_mut().fit_on_open = true;
  }

  /// Whether the setting "Auto-fit view" is on.
  pub fn auto_fit_on(&self) -> bool {
    self.state.borrow().auto_fit
  }

  /// Shows or hides the three origin plane quads; a sketch that waits for its plane shows them (FR-18).
  pub fn set_origin_planes(&self, shown: bool) {
    if self.options().planes != shown {
      self.set_option(|options| options.planes = shown);
    }
    if !shown {
      self.set_origin_hover(None);
    }
  }

  /// Calls `observer` when a click on an origin plane quad chooses that plane (only while the quads are shown).
  pub fn connect_plane_click(&self, observer: impl Fn(OriginPlane) + 'static) {
    self.plane_observers.borrow_mut().push(Rc::new(observer));
  }

  /// The quad under a pixel while the quads are shown.
  pub(crate) fn origin_plane_at(&self, at: Vec2) -> Option<OriginPlane> {
    Self::plane_under(&self.state.borrow(), at)
  }

  /// The quad under a pixel; none while the quads are not shown.
  fn plane_under(state: &State, at: Vec2) -> Option<OriginPlane> {
    if !state.scene.options.planes {
      return None;
    }
    let half = super::gl::passes::plane_half(state.scene.extent().radius());
    super::picking::origin_plane_at(&state.camera.ray(at), half)
  }

  /// Switches the automatic fit on or off (the setting "Auto-fit view").
  pub fn set_auto_fit(&self, on: bool) {
    self.state.borrow_mut().auto_fit = on;
  }

  /// Shows a model: tessellates its bodies off the UI thread and fills the scene as they arrive. A newer call makes
  /// the older job stop. The camera only moves as `arm_fit` says.
  pub fn show_model(&self, model: Arc<Model>) {
    let Some(this) = self.this() else {
      return;
    };
    let (generation, quality, shared) = {
      let mut state = self.state.borrow_mut();
      state.generation += 1;
      Self::arm_fit(&mut state);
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

  /// Puts a widget over the viewport (the measure card and its line).
  pub fn add_overlay(&self, child: &impl IsA<gtk::Widget>) {
    if let Some(overlay) = self.widget.downcast_ref::<gtk::Overlay>() {
      overlay.add_overlay(child);
    }
  }

  /// Adds an event controller to the 3D area (key shortcuts of tools).
  pub fn add_controller(&self, controller: impl IsA<gtk::EventController>) {
    self.area.add_controller(controller);
  }

  /// Hides exactly these bodies; the others are shown. A hidden body leaves the selection.
  pub fn set_hidden_bodies(&self, hidden: Vec<BodyId>) {
    let changed = self.state.borrow_mut().scene.set_hidden(hidden.iter().copied());
    if changed {
      self.selection.retain_bodies(|id| !hidden.contains(&id));
      self.queue_render();
    }
  }

  /// The bodies of the scene that are visible, with their ids in drawing order.
  pub fn visible_bodies(&self) -> Vec<BodyId> {
    self
      .state
      .borrow()
      .scene
      .bodies()
      .filter(|body| body.visible)
      .map(|body| body.id)
      .collect()
  }

  pub(super) fn apply_update(&self, update: SceneUpdate) {
    let Some(change) = self.update_scene(update) else {
      return;
    };
    self.ensure_tick();
    self.queue_render();
    self.follow_scene(change);
    self.notify_scene_changed();
  }

  /// Calls `observer` with the new width whenever the 3D area is resized.
  pub fn connect_resized(&self, observer: impl Fn(i32) + 'static) {
    self.area.connect_resize(move |_, width, _| observer(width));
  }

  /// Calls `observer` after every update of the scene's geometry (a body arrived, the layout changed).
  pub fn connect_scene_changed(&self, observer: impl Fn() + 'static) {
    self.scene_observers.borrow_mut().push(Rc::new(observer));
  }

  fn notify_scene_changed(&self) {
    let observers: Vec<Rc<dyn Fn()>> = self.scene_observers.borrow().clone();
    for observer in observers {
      observer();
    }
  }

  /// Applies the update to the scene; `None` when it was stale. No observer runs in here (the state is borrowed).
  fn update_scene(&self, update: SceneUpdate) -> Option<SceneChange> {
    let mut state = self.state.borrow_mut();
    let before = state.scene.generation();
    let layout_size = match &update {
      SceneUpdate::Layout { bodies, .. } => Some(bodies.len()),
      _ => None,
    };
    let body = Self::arriving_body(&state, &update);
    if !state.scene.apply(update) {
      return None;
    }
    Self::count_pending(&mut state, layout_size, before);
    Self::auto_fit(&mut state, layout_size);
    Some(match body {
      Some((id, old, new)) => SceneChange::Body { id, old, new },
      None => SceneChange::Layout(state.scene.bodies().map(|body| body.id).collect()),
    })
  }

  /// The body an update brings, with the geometry it replaces.
  fn arriving_body(
    state: &State,
    update: &SceneUpdate,
  ) -> Option<(BodyId, Option<Arc<BodyGeometry>>, Arc<BodyGeometry>)> {
    match update {
      SceneUpdate::Body { id, geometry, .. } => Some((*id, state.scene.geometry(*id).cloned(), Arc::clone(geometry))),
      _ => None,
    }
  }

  /// A new layout starts waiting for its bodies; every other update ends the wait for one of them.
  fn count_pending(state: &mut State, layout_size: Option<usize>, generation_before: u64) {
    match layout_size {
      Some(count) if state.scene.generation() != generation_before => state.pending = count,
      Some(_) => {}
      None => state.pending = state.pending.saturating_sub(1),
    }
  }

  /// Keeps the selection valid: bodies that vanished take their items along, a body that was tessellated again keeps
  /// the faces, edges and vertices that can be found in its new geometry.
  fn follow_scene(&self, change: SceneChange) {
    match change {
      SceneChange::Layout(ids) => {
        self.selection.retain_bodies(|id| ids.contains(&id));
      }
      SceneChange::Body {
        id,
        old: Some(old),
        new,
      } => {
        self.selection.retarget(id, &old, &new);
      }
      SceneChange::Body { .. } => {}
    }
    self.selection.set_hover(None);
  }

  /// Frames the model automatically when `arm_fit` asked for it and the user has not touched the camera since: when the
  /// first body arrives (a file that was opened) and once more when the last one has, if the extent changed.
  fn auto_fit(state: &mut State, layout_size: Option<usize>) {
    if !state.fit_pending {
      return;
    }
    if let Some(size) = layout_size {
      state.fit_pending &= size > 0;
      return;
    }
    let bounds = state.scene.bounds();
    if bounds.is_empty() {
      return;
    }
    let last = state.pending == 0;
    if !state.fitted_first || (last && bounds != state.fitted_bounds) {
      Self::fit_state(state, false);
      state.fitted_first = true;
      state.fitted_bounds = bounds;
    }
    state.fit_pending &= !last;
  }

  /// The user changed the camera: the model is not framed automatically any more.
  pub fn user_moved(&self) {
    self.state.borrow_mut().owner_moved();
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

  // ----- picking and selection -----

  /// The selection and the hovered item; panels and tools connect to it.
  pub fn selection(&self) -> Rc<SelectionStore> {
    Rc::clone(&self.selection)
  }

  pub fn pick_filter(&self) -> PickFilter {
    self.state.borrow().filter
  }

  pub fn set_pick_filter(&self, filter: PickFilter) {
    self.state.borrow_mut().filter = filter;
    self.selection.set_hover(None);
  }

  /// Makes `filter` the pick filter and remembers the one that was active; `pop_pick_filter` gives it back. Tools and
  /// dialogs nest (a dialog's select mode inside a tool's filter), so they push and pop instead of saving it themselves.
  pub fn push_pick_filter(&self, filter: PickFilter) {
    let previous = self.pick_filter();
    self.filter_stack.borrow_mut().push(previous);
    self.set_pick_filter(filter);
  }

  /// Restores the filter that was active before the last push.
  pub fn pop_pick_filter(&self) {
    let previous = self.filter_stack.borrow_mut().pop();
    if let Some(previous) = previous {
      self.set_pick_filter(previous);
    }
  }

  /// Tells the viewport that a preview model is shown (set by the tool host).
  pub fn set_previewing(&self, on: bool) {
    self.previewing.set(on);
  }

  /// Whether a preview model is shown instead of the real one.
  pub fn is_previewing(&self) -> bool {
    self.previewing.get()
  }

  pub fn mode(&self) -> ViewportMode {
    self.state.borrow().mode
  }

  /// What the left button does (see `ViewportMode`). Leaving `Select` drops the hover highlight.
  pub fn set_mode(&self, mode: ViewportMode) {
    self.state.borrow_mut().mode = mode;
    if !mode.picks() {
      self.selection.set_hover(None);
    }
  }

  /// What the pointer at `at` (logical pixels) is on: the id pass when there is a GL context, else the CPU picker.
  pub fn candidates_at(&self, at: Vec2) -> Candidates {
    self.candidates_gl(at).unwrap_or_else(|| self.candidates_cpu(at))
  }

  /// The CPU reference picker (ray casting and screen space distances) on the scene.
  pub fn candidates_cpu(&self, at: Vec2) -> Candidates {
    let mut guard = self.state.borrow_mut();
    let state = &mut *guard;
    state
      .camera
      .set_size(self.area.width() as f32, self.area.height() as f32);
    let wireframe = state.scene.options.shading == ShadingMode::Wireframe;
    pick_cpu(&state.scene, &state.camera, CpuPick { at, wireframe })
  }

  /// The id pass at `at`; `None` without a renderer or when the pass failed.
  pub fn candidates_gl(&self, at: Vec2) -> Option<Candidates> {
    if self.state.borrow().status != GlStatus::Ready {
      return None;
    }
    self.area.make_current();
    let scale = self.area.scale_factor();
    let (width, height) = (self.area.width(), self.area.height());
    let mut guard = self.state.borrow_mut();
    let state = &mut *guard;
    state.camera.set_size(width as f32, height as f32);
    let renderer = state.renderer.as_mut()?;
    let frame = PickFrame {
      scene: &state.scene,
      camera: &state.camera,
      size: (width * scale, height * scale),
      scale: scale as f32,
      at,
    };
    renderer
      .pick(&frame)
      .inspect_err(|error| eprintln!("daidalos: picking failed: {error}"))
      .ok()
  }

  /// The item a click or hover at `at` selects with the current filter; `whole_body` (Alt, double click) takes the body.
  /// Edges, vertices and profiles of the visible, finished sketches are picked besides the geometry of the bodies
  /// (`sketch_pick::combine` ranks them).
  pub fn item_at(&self, at: Vec2, whole_body: bool) -> Option<SelectionItem> {
    let filter = self.state.borrow().filter;
    if filter == PickFilter::Profiles {
      return self.sketch_item_at(at);
    }
    let candidates = self.candidates_at(at);
    if whole_body || matches!(filter, PickFilter::Bodies | PickFilter::Faces) {
      let state = self.state.borrow();
      return resolve(filter, whole_body, &candidates, &state.scene);
    }
    // Sketch geometry is for the user's own Smart filter: a filter that a tool field pushed, and the toolbar's Edges and
    // Vertices, take body geometry only.
    let own_smart = takes_sketch(filter, !self.filter_stack.borrow().is_empty());
    let sketch = if own_smart {
      self.sketch_hits_at(at)
    } else {
      SketchHits::default()
    };
    let state = self.state.borrow();
    let kind = |of| resolve(of, false, &candidates, &state.scene);
    let (vertex, edge, face) = (
      kind(PickFilter::Vertices),
      kind(PickFilter::Edges),
      kind(PickFilter::Faces),
    );
    // The depth of the face matters only when a profile is to be compared with it.
    let compare = sketch.profile.is_some() && vertex.is_none() && edge.is_none();
    let body = BodyHits {
      vertex,
      edge,
      face,
      face_depth: face
        .filter(|_| compare)
        .and_then(|_| nearest_face(&state.scene, &state.camera.ray(at)))
        .map(|(_, _, depth)| depth),
    };
    combine(filter, &body, &sketch)
  }

  /// The sketch under the pointer: a curve or a corner within a few pixels, else the closed region under it.
  fn sketch_item_at(&self, at: Vec2) -> Option<SelectionItem> {
    let hits = self.sketch_hits_at(at);
    hits.edge.or(hits.vertex).or_else(|| self.profile_at(at))
  }

  /// What the pointer is on among the visible, finished sketches.
  fn sketch_hits_at(&self, at: Vec2) -> SketchHits {
    let pickable = self.pickable_sketches.borrow().clone();
    let mut guard = self.state.borrow_mut();
    let state = &mut *guard;
    state
      .camera
      .set_size(self.area.width() as f32, self.area.height() as f32);
    let Some(model) = state.model.clone() else {
      return SketchHits::default();
    };
    let extent = state.scene.extent();
    let project = state.camera.projector(Some(&extent));
    let ray = state.camera.ray(at);
    sketch_hits(&model, &pickable, (&project, &ray), at)
  }

  /// The sketches whose profiles can be picked (the visible, finished ones; set by the tool layer).
  pub fn set_pickable_sketches(&self, sketches: Vec<StepId>) {
    *self.pickable_sketches.borrow_mut() = sketches;
  }

  /// The profile of a finished sketch under the pixel (the `Profiles` filter).
  pub fn profile_at(&self, at: Vec2) -> Option<SelectionItem> {
    let mut guard = self.state.borrow_mut();
    let state = &mut *guard;
    state
      .camera
      .set_size(self.area.width() as f32, self.area.height() as f32);
    let ray = state.camera.ray(at);
    let model = state.model.clone()?;
    drop(guard);
    let pickable = self.pickable_sketches.borrow().clone();
    pick_profile(&model, &pickable, ray.origin, ray.direction)
  }

  /// What is at `at` with the given filter instead of the user's (a tool that picks body geometry in `Tool` mode).
  pub fn item_with_filter(&self, at: Vec2, filter: PickFilter) -> Option<SelectionItem> {
    let candidates = self.candidates_at(at);
    let state = self.state.borrow();
    resolve(filter, false, &candidates, &state.scene)
  }

  /// A click at `at`: picks and changes the selection (`ClickMode`); returns whether the selection changed.
  /// Nothing happens unless the viewport mode picks (`Select`).
  pub fn click_at(&self, at: Vec2, mode: ClickMode, whole_body: bool) -> bool {
    if !self.mode().picks() {
      return false;
    }
    self.last_click.set(Some((at, mode, whole_body)));
    let item = self.item_at(at, whole_body);
    if self.take_origin_click(at, item.as_ref()) {
      return false;
    }
    let plane = super::origin_pick::observers_get_plane(self.has_origin_handler(), item.as_ref())
      .then(|| self.origin_plane_at(at))
      .flatten();
    let changed = self.selection.click(mode, item);
    if let Some(plane) = plane {
      let observers: Vec<PlaneObserver> = self.plane_observers.borrow().clone();
      observers.iter().for_each(|observer| observer(plane));
    }
    changed
  }

  /// Makes the last click again (a dialog showed the preview when the click came: the items it resolved belong to the
  /// preview, so the dialog switched the preview off and the click is made once the real model is on screen).
  pub fn repeat_click(&self) -> bool {
    match self.last_click.get() {
      Some((at, mode, whole_body)) => self.click_at(at, mode, whole_body),
      None => false,
    }
  }

  /// Hover: the item under the pointer, or none when the pointer left (`None`).
  pub fn hover_at(&self, at: Option<Vec2>) {
    if self.is_over_handle() {
      // A handle takes the pointer: no item is highlighted under it.
      return;
    }
    if self.choosing_plane() {
      self.hover_plane_choice(at.filter(|_| self.mode().picks()));
      return;
    }
    let item = at
      .filter(|_| self.mode().picks())
      .and_then(|at| self.item_at(at, false));
    let origin = at
      .filter(|_| self.mode().picks())
      .and_then(|at| self.origin_target(at, item.as_ref()));
    self.set_origin_hover(origin);
    self.selection.set_hover(item.filter(|_| origin.is_none()));
  }

  /// The model reference (`FaceRef` / `EdgeRef`) of a selected face or edge, for a tool that makes a step from the
  /// selection. Fails with a readable message when the item is stale: the body on screen is not the shape of the current
  /// model (a rebuild is under way or finished since it was tessellated) or the index does not exist. A body is
  /// referenced by its id, and there is no vertex reference yet: a tool derives a vertex from the edges that end in it
  /// or uses `BodyGeometry::points[index]`.
  pub fn reference_for(&self, item: &SelectionItem) -> Result<ItemReference, String> {
    if self.previewing.get() {
      return Err("a preview is shown: a reference now would point into the preview, not the real model".to_string());
    }
    let (body, index, face) = match *item {
      SelectionItem::Face { body, index } => (body, index as usize, true),
      SelectionItem::Edge { body, index } => (body, index as usize, false),
      SelectionItem::Vertex { body, index } => return self.corner_of(body, index as usize),
      _ => return Err("only a face, an edge or a corner has a reference".to_string()),
    };
    let (model, _) = self.current_body(body)?;
    let reference = if face {
      model.face_ref_for(body, index).map(ItemReference::Face)
    } else {
      model.edge_ref_for(body, index).map(ItemReference::Edge)
    };
    reference.map_err(|error| error.to_string())
  }

  fn corner_of(&self, body: BodyId, index: usize) -> Result<ItemReference, String> {
    let (_, geometry) = self.current_body(body)?;
    let point = geometry.points.get(index).ok_or("the corner does not exist")?;
    Ok(ItemReference::Point(point.map(f64::from)))
  }

  /// The model and the geometry of a body on screen, when the geometry was made from the model's shape of that body
  /// (a rebuild under way or done since then makes it stale).
  pub(super) fn current_body(&self, body: BodyId) -> Result<(Arc<Model>, Arc<BodyGeometry>), String> {
    let (model, geometry) = {
      let state = self.state.borrow();
      (state.model.clone(), state.scene.geometry(body).cloned())
    };
    let (model, geometry) = model.zip(geometry).ok_or("the body is not in the model")?;
    let shape = model.body(body).ok_or("the body is not a solid of the model")?;
    if geometry.shape != Arc::as_ptr(shape) as usize as u64 {
      return Err("the selection is stale: the model changed since the body was shown".to_string());
    }
    Ok((model, geometry))
  }

  /// Whether a plain click toggles the item under the pointer (a dialog that collects several edges or faces).
  pub fn set_additive_clicks(&self, on: bool) {
    self.additive.set(on);
  }

  pub fn additive_clicks(&self) -> bool {
    self.additive.get()
  }

  pub fn select_all_bodies(&self) {
    let ids: Vec<SelectionItem> = self
      .state
      .borrow()
      .scene
      .bodies()
      .filter(|body| body.visible)
      .map(|body| SelectionItem::Body(body.id))
      .collect();
    self.selection.set(ids);
  }

  /// Empties the selection; returns whether there was one.
  pub fn clear_selection(&self) -> bool {
    self.selection.clear()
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

  /// Multiplies the camera distance by `factor` about the centre of the view (below 1 zooms in); the smoke run frames its
  /// sketches with it, so that the pick radius does not depend on what an earlier part left behind.
  pub fn zoom_by(&self, factor: f32) {
    self.user_moved();
    self.state.borrow_mut().camera.zoom(factor, None);
    self.ensure_tick();
    self.queue_render();
  }

  pub fn fit_all(&self, animate: bool) {
    self.user_moved();
    Self::fit_state(&mut self.state.borrow_mut(), animate);
    self.ensure_tick();
    self.queue_render();
  }

  /// Zoom to the selection; without a selection everything is fitted.
  pub fn fit_selection(&self, animate: bool) {
    self.user_moved();
    let items = self.selection.items();
    {
      let mut state = self.state.borrow_mut();
      let bounds = state.scene.selection_bounds(&items);
      if bounds.is_empty() {
        Self::fit_state(&mut state, animate);
      } else {
        let pose = state.camera.fit_pose(&bounds);
        Self::go_to(&mut state, pose, animate);
      }
    }
    self.ensure_tick();
    self.queue_render();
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

  /// Turns the camera to look straight at a sketch plane, from its normal side with the plane's x to the right and y
  /// up, moving the target onto the plane and keeping the distance (a sketch tool does this when it starts).
  pub fn look_at_frame(&self, frame: &SketchFrame, animate: bool) {
    // The owner chose this view (the Look At button): finishing the sketch does not undo it.
    self.user_moved();
    self.turn_to_plane(frame, animate);
  }

  fn turn_to_plane(&self, frame: &SketchFrame, animate: bool) {
    self.state.borrow_mut().fit_pending = false;
    {
      let mut state = self.state.borrow_mut();
      let pose = face_on_pose(state.camera.pose(), frame);
      Self::go_to(&mut state, pose, animate);
    }
    self.ensure_tick();
    self.queue_render();
  }

  /// A sketch starts (FR-28): the camera that is shown now (or that a running turn ends at) is held, and the camera turns
  /// to look straight at the sketch plane, keeping the zoom and the centre. The only automatic camera change besides the
  /// fit that the setting asks for. Another sketch that starts while one is open keeps the first held camera.
  pub fn enter_sketch_view(&self, frame: &SketchFrame, animate: bool) {
    self.state.borrow_mut().hold_sketch_view();
    self.turn_to_plane(frame, animate);
  }

  /// The sketch ended (finished, cancelled, undone): the camera turns back to the one held when it started, unless the
  /// owner moved the camera meanwhile.
  pub fn leave_sketch_view(&self, animate: bool) {
    if !self.state.borrow_mut().release_sketch_view(animate) {
      return;
    }
    self.ensure_tick();
    self.queue_render();
  }

  /// Whether a sketch holds a camera now (for the smoke run).
  pub fn sketch_view_held(&self) -> Option<Pose> {
    self.state.borrow().sketch_view.map(|view| view.held)
  }

  /// Puts the camera at `pose` at once (the smoke run gives a view back).
  pub fn jump_to_pose(&self, pose: Pose) {
    self.state.borrow_mut().camera.jump_to(pose);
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

  /// Finishes a running camera transition at once, as if the frame clock had delivered all its frames. The smoke run
  /// uses it so that it does not depend on the compositor sending frame callbacks to its window (a covered or
  /// unfocused window gets none).
  pub fn settle_camera(&self) {
    {
      let mut state = self.state.borrow_mut();
      // The size normally comes with a frame; without one the camera would still have an old size.
      state
        .camera
        .set_size(self.area.width() as f32, self.area.height() as f32);
      state.camera.tick(1.0e3);
      state.ticking = false;
    }
    self.queue_render();
  }

  /// For the smoke run only: draws a frame now and reads it back. It makes the context current, binds the area's buffers
  /// (GtkGLArea allocates them as large as the area times the scale factor, which is the size read back) and runs the render
  /// function itself, so no frame callback is needed. `None` without a ready context or a size.
  fn capture_now(&self) -> Option<Capture> {
    if self.state.borrow().status != GlStatus::Ready || self.area.width() <= 0 || self.area.height() <= 0 {
      return None;
    }
    self.area.make_current();
    if self.area.error().is_some() {
      return None;
    }
    self.area.attach_buffers();
    {
      let mut state = self.state.borrow_mut();
      state.capture = None;
      state.want_capture = true;
    }
    self.on_render();
    self.state.borrow_mut().capture.take()
  }

  /// Reads back a frame (up to `timeout_ms` of waiting when it cannot be drawn on the spot).
  pub async fn capture(&self, timeout_ms: u32) -> Option<Capture> {
    if let Some(capture) = self.capture_now() {
      return Some(capture);
    }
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
      sketch_view: None,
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
      fit_pending: false,
      fitted_first: false,
      auto_fit: false,
      fit_on_open: false,
      fitted_bounds: Aabb::EMPTY,
      filter: PickFilter::default(),
      mode: ViewportMode::default(),
      shared: JobShared::default(),
      capture: None,
      want_capture: false,
      ticking: false,
      last_tick: None,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::geometry::{BodyKind, Vertex};

  fn state() -> State {
    State::new(&crate::style::palette(true, [0.2, 0.5, 0.9, 1.0]), MeshQuality::Normal)
  }

  fn body_update(id: u64, max: f32) -> SceneUpdate {
    SceneUpdate::Body {
      generation: 1,
      id: BodyId(id),
      geometry: Arc::new(BodyGeometry {
        vertices: vec![Vertex::default()],
        bounds: Aabb::from_points([[0.0; 3], [max; 3]]),
        ..BodyGeometry::blank(1, BodyKind::Solid)
      }),
    }
  }

  /// What `update_scene` does for a model with one body of the given size, without a GL area.
  fn show(state: &mut State, max: f32) {
    Viewport::arm_fit(state);
    let layout = SceneUpdate::Layout {
      generation: 1,
      bodies: vec![(BodyId(1), true)],
    };
    state.scene.apply(layout);
    Viewport::auto_fit(state, Some(1));
    state.pending = 1;
    state.scene.apply(body_update(1, max));
    state.pending = 0;
    Viewport::auto_fit(state, None);
  }

  #[test]
  fn a_quad_is_hit_only_while_the_quads_are_shown() {
    let mut state = state();
    state.camera.set_size(800.0, 600.0);
    let centre = Vec2::new(400.0, 300.0);
    assert_eq!(Viewport::plane_under(&state, centre), None, "quads are off by default");
    state.scene.options.planes = true;
    assert!(
      Viewport::plane_under(&state, centre).is_some(),
      "the origin is in the middle of the view"
    );
    state.scene.options.planes = false;
    assert_eq!(Viewport::plane_under(&state, centre), None);
  }

  #[test]
  fn with_auto_fit_off_a_model_never_moves_the_camera() {
    let mut state = state();
    let before = state.camera.pose();
    show(&mut state, 50.0);
    show(&mut state, 500.0);
    assert_eq!(state.camera.pose(), before);
  }

  #[test]
  fn a_file_that_was_just_opened_is_fitted_once_even_with_auto_fit_off() {
    let mut state = state();
    let before = state.camera.pose();
    state.fit_on_open = true;
    show(&mut state, 50.0);
    let fitted = state.camera.pose();
    assert_ne!(fitted, before);
    show(&mut state, 500.0);
    assert_eq!(state.camera.pose(), fitted, "the next model is not an opened file");
  }

  #[test]
  fn with_auto_fit_on_a_changed_extent_is_fitted_and_an_unchanged_one_is_not() {
    let mut state = state();
    state.auto_fit = true;
    show(&mut state, 50.0);
    let first = state.camera.pose();
    state.camera.jump_to(Pose {
      distance: first.distance * 2.0,
      ..first
    });
    let moved = state.camera.pose();
    show(&mut state, 50.0);
    assert_eq!(state.camera.pose(), moved, "same extent: the owner's view stays");
    show(&mut state, 500.0);
    assert_ne!(state.camera.pose(), moved, "a bigger model is fitted");
  }

  #[test]
  fn an_empty_model_that_was_opened_does_not_leave_a_fit_waiting_for_the_next_body() {
    let mut state = state();
    state.fit_on_open = true;
    Viewport::arm_fit(&mut state);
    Viewport::auto_fit(&mut state, Some(0));
    assert!(!state.fit_pending);
    let before = state.camera.pose();
    show(&mut state, 50.0);
    assert_eq!(state.camera.pose(), before);
  }

  fn plane_xz() -> SketchFrame {
    SketchFrame::from_plane(&daidalos_kernel::Plane::XZ)
  }

  #[test]
  fn the_face_on_pose_looks_along_the_plane_normal_and_keeps_the_distance_and_the_centre_on_the_plane() {
    let current = Pose {
      target: glam::Vec3::new(5.0, 7.0, 3.0),
      distance: 120.0,
      orientation: orientation_for_direction(StandardView::Isometric.eye_direction()),
    };
    let frame = plane_xz();
    let pose = face_on_pose(current, &frame);
    let normal = frame.normal().as_vec3();
    assert!(
      (pose.orientation * glam::Vec3::Z - normal).length() < 1e-5,
      "the eye is on the normal side"
    );
    assert!(
      (pose.orientation * glam::Vec3::X - frame.x.as_vec3()).length() < 1e-5,
      "plane x to the right"
    );
    assert!(
      (pose.orientation * glam::Vec3::Y - frame.y.as_vec3()).length() < 1e-5,
      "plane y up"
    );
    assert_eq!(pose.distance, 120.0);
    assert!((pose.target.x - 5.0).abs() < 1e-5 && (pose.target.z - 3.0).abs() < 1e-5);
    assert!(pose.target.y.abs() < 1e-5, "the centre lies on the plane");
  }

  fn turn_to_plane(state: &mut State) -> Pose {
    state.hold_sketch_view();
    let pose = face_on_pose(state.camera.pose(), &plane_xz());
    Viewport::go_to(state, pose, true);
    pose
  }

  #[test]
  fn the_camera_held_at_sketch_start_comes_back_when_the_sketch_ends() {
    let mut state = state();
    let before = state.camera.pose();
    let face_on = turn_to_plane(&mut state);
    state.camera.tick(10.0);
    assert!(state.camera.pose().orientation.dot(face_on.orientation) > 1.0 - 1e-6);
    assert!(state.release_sketch_view(true));
    state.camera.tick(10.0);
    let back = state.camera.pose();
    assert_eq!((back.target, back.distance), (before.target, before.distance));
    assert!(back.orientation.dot(before.orientation) > 1.0 - 1e-6);
    assert!(state.sketch_view.is_none());
  }

  #[test]
  fn the_owner_moving_the_camera_while_sketching_keeps_it_where_they_left_it() {
    let mut state = state();
    turn_to_plane(&mut state);
    state.camera.tick(10.0);
    state.camera.zoom(0.5, None);
    state.owner_moved();
    let left = state.camera.pose();
    assert!(!state.release_sketch_view(true));
    state.camera.tick(10.0);
    assert_eq!(state.camera.pose(), left);
    assert!(state.sketch_view.is_none());
  }

  #[test]
  fn a_second_sketch_keeps_the_first_held_camera_and_a_turn_under_way_is_held_at_its_end() {
    let mut state = state();
    let before = state.camera.pose();
    turn_to_plane(&mut state);
    state.hold_sketch_view();
    assert_eq!(state.sketch_view.map(|view| view.held), Some(before));
    assert!(state.release_sketch_view(true));
    let goal = state.camera.goal_pose();
    assert_eq!(goal, before, "the way back is under way");
    state.hold_sketch_view();
    assert_eq!(
      state.sketch_view.map(|view| view.held),
      Some(before),
      "held where the turn ends"
    );
  }

  #[test]
  fn opening_another_file_drops_the_held_camera_so_nothing_is_restored() {
    let mut state = state();
    turn_to_plane(&mut state);
    state.fit_on_open = true;
    Viewport::arm_fit(&mut state);
    assert!(state.sketch_view.is_none());
    assert!(!state.release_sketch_view(true));
  }

  #[test]
  fn the_look_at_button_counts_as_the_owner_choosing_a_view() {
    let mut state = state();
    turn_to_plane(&mut state);
    state.owner_moved();
    assert!(
      !state.release_sketch_view(true),
      "finishing does not undo the owner's view"
    );
  }

  #[test]
  fn ending_without_a_held_camera_changes_nothing() {
    let mut state = state();
    let before = state.camera.pose();
    assert!(!state.release_sketch_view(true));
    assert_eq!(state.camera.pose(), before);
    assert!(!state.camera.is_animating());
  }
}
