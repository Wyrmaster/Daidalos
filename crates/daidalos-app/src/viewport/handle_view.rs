//! On-canvas handles (FR-26) in the viewport: the dialog that owns the handles gives the viewport a `HandleHost`; the
//! viewport asks it what the handles are now, finds the one under the pointer before any pick, captures a drag that starts
//! on one (the camera and the selection do not change) and hands every new value back to the host. The drawing is in
//! `handle_paint.rs`, the geometry in `handles.rs`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use glam::{Vec2, Vec3};
use gtk::prelude::*;

use super::camera::{Camera, Projection};
use super::handles::{
  HandleId, HandleModel, HandleUnit, HandleView, ScreenHandle, drag_distance, hit, place, ring_step, snap, snap_step,
};
use super::pose::Pose;
use super::widget::Viewport;

/// What owns the handles: the dialog of an operation.
pub trait HandleHost {
  /// The handles as the dialog's values say now (called again after every change of the dialog).
  fn handles(&self) -> Vec<HandleModel>;
  /// A drag wants the handle to have `value` (world units; already snapped).
  fn set_value(&self, id: HandleId, value: f64);
}

/// What a press on the viewport finds at a handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlePress {
  /// No handle under the pointer: the press is the camera's or a pick's.
  Nothing,
  /// A handle that cannot be dragged: the press is swallowed.
  Locked,
  /// A drag of the handle started.
  Grabbed,
}

/// A drag in progress.
struct Drag {
  id: HandleId,
  unit: HandleUnit,
  /// The value at the press, and the pointer there and at the last step.
  start: f64,
  grab: Vec2,
  last: Vec2,
  /// The handle as it was seen at the press: a drag measures against that, not against the arrow that follows the value.
  screen: ScreenHandle,
  /// The angle turned so far (a ring).
  turned: f64,
}

/// What the viewport knows about the handles of the open dialog.
pub(super) struct HandleState {
  host: RefCell<Option<Rc<dyn HandleHost>>>,
  models: RefCell<Vec<HandleModel>>,
  hover: Cell<Option<HandleId>>,
  drag: RefCell<Option<Drag>>,
  pub(super) canvas: gtk::DrawingArea,
  drawn: Cell<Option<Pose>>,
}

impl HandleState {
  pub(super) fn new() -> Self {
    let canvas = gtk::DrawingArea::new();
    canvas.set_can_target(false);
    canvas.set_visible(false);
    Self {
      host: RefCell::default(),
      models: RefCell::default(),
      hover: Cell::new(None),
      drag: RefCell::default(),
      canvas,
      drawn: Cell::new(None),
    }
  }

  pub(super) fn hover(&self) -> Option<HandleId> {
    self.hover.get()
  }

  /// The id of the handle being dragged.
  pub(super) fn dragging(&self) -> Option<HandleId> {
    self.drag.borrow().as_ref().map(|drag| drag.id)
  }

  pub(super) fn models(&self) -> Vec<HandleModel> {
    self.models.borrow().clone()
  }
}

/// World size of a pixel at `point`.
fn pixel_size_at(camera: &Camera, point: Vec3) -> f32 {
  match camera.projection() {
    Projection::Orthographic => camera.pixel_size(),
    Projection::Perspective => {
      let (_, _, back) = camera.basis();
      let depth = (point - camera.eye()).dot(-back).max(1e-3);
      camera.pixel_size() * depth / camera.distance()
    }
  }
}

/// The direction in which the eye looks at `point`.
fn view_direction_at(camera: &Camera, point: Vec3) -> Vec3 {
  match camera.projection() {
    Projection::Orthographic => -camera.basis().2,
    Projection::Perspective => (point - camera.eye()).normalize_or_zero(),
  }
}

impl Viewport {
  /// Gives the viewport the handles of a dialog; they are drawn and can be dragged until `clear_handle_host`.
  pub fn set_handle_host(&self, host: Rc<dyn HandleHost>) {
    *self.handles.host.borrow_mut() = Some(host);
    self.handles_changed();
  }

  /// Takes the handles of `host` away (not those of a newer dialog).
  pub fn clear_handle_host(&self, host: &Rc<dyn HandleHost>) {
    let same = self
      .handles
      .host
      .borrow()
      .as_ref()
      .is_some_and(|held| Rc::ptr_eq(held, host));
    if same {
      *self.handles.host.borrow_mut() = None;
      self.handle_release();
      self.handles.models.borrow_mut().clear();
      self.set_handle_hover(None);
      self.handles.canvas.set_visible(false);
    }
  }

  /// The dialog's values changed: the handles are asked for again and drawn.
  pub fn handles_changed(&self) {
    let host = self.handles.host.borrow().clone();
    let models = host.map(|host| host.handles()).unwrap_or_default();
    self.handles.canvas.set_visible(!models.is_empty());
    *self.handles.models.borrow_mut() = models;
    self.handles.canvas.queue_draw();
  }

  /// Keeps the handles in step with the camera: drawn again when the pose changed (called every frame by the canvas).
  pub(super) fn follow_camera_with_handles(&self) {
    if !self.handles.canvas.is_visible() {
      return;
    }
    let pose = self.camera().pose();
    if self.handles.drawn.replace(Some(pose)) != Some(pose) {
      self.handles.canvas.queue_draw();
      self.refresh_hover();
    }
  }

  /// The handles on the screen now, in the order the dialog lists them.
  pub fn screen_handles(&self) -> Vec<(HandleId, ScreenHandle)> {
    let models = self.handles.models.borrow().clone();
    if models.is_empty() {
      return Vec::new();
    }
    let mut guard = self.state.borrow_mut();
    let state = &mut *guard;
    state
      .camera
      .set_size(self.area.width() as f32, self.area.height() as f32);
    let extent = state.scene.extent();
    let project = state.camera.projector(Some(&extent));
    let camera = &state.camera;
    let pixel_size = |point| pixel_size_at(camera, point);
    let view_direction = |point| view_direction_at(camera, point);
    let view = HandleView {
      project: &project,
      pixel_size: &pixel_size,
      view_direction: &view_direction,
    };
    models
      .iter()
      .filter_map(|model| place(model, &view).map(|screen| (model.id, screen)))
      .collect()
  }

  /// The handle under the pointer, if any (the hit test that runs before every pick).
  pub fn handle_at(&self, at: Vec2) -> Option<HandleId> {
    hit(&self.screen_handles(), at)
  }

  fn model_of(&self, id: HandleId) -> Option<HandleModel> {
    self
      .handles
      .models
      .borrow()
      .iter()
      .find(|model| model.id == id)
      .cloned()
  }

  /// The pointer moved (or left: `None`) with no button down: the handle under it is highlighted and the cursor shows it.
  pub(super) fn update_handle_hover(&self, at: Option<Vec2>) {
    let found = at.and_then(|at| self.handle_at(at));
    self.set_handle_hover(found);
  }

  /// Hit-tests again at the pointer after the camera or the handles moved under it.
  fn refresh_hover(&self) {
    if self.handles.drag.borrow().is_none() && !self.pressed.get() {
      let at = self.pointer();
      self.update_handle_hover(at);
    }
  }

  fn set_handle_hover(&self, id: Option<HandleId>) {
    if self.handles.hover.replace(id) == id {
      return;
    }
    let model = id.and_then(|id| self.model_of(id));
    self
      .area
      .set_tooltip_text(model.as_ref().and_then(|model| model.locked.as_deref()));
    match &model {
      Some(model) if model.locked.is_some() => self.area.set_cursor_from_name(Some("not-allowed")),
      Some(_) => self.area.set_cursor_from_name(Some("grab")),
      None => self.area.set_cursor_from_name(None),
    }
    if id.is_some() {
      self.selection().set_hover(None);
      self.set_origin_hover(None);
    }
    self.handles.canvas.queue_draw();
  }

  /// Whether the pointer is on a handle (the hover pick of items then stays away).
  pub(super) fn is_over_handle(&self) -> bool {
    self.handles.hover.get().is_some()
  }

  /// A left press at `at`: starts a drag when it is on a handle that can be dragged.
  pub(super) fn handle_press(&self, at: Vec2) -> HandlePress {
    let screen = self.screen_handles();
    let Some(id) = hit(&screen, at) else {
      return HandlePress::Nothing;
    };
    let (Some(model), Some((_, handle))) = (self.model_of(id), screen.into_iter().find(|(found, _)| *found == id))
    else {
      return HandlePress::Nothing;
    };
    if model.locked.is_some() || !handle.is_draggable() {
      return HandlePress::Locked;
    }
    *self.handles.drag.borrow_mut() = Some(Drag {
      id,
      unit: model.unit,
      start: model.value,
      grab: at,
      last: at,
      screen: handle,
      turned: 0.0,
    });
    self.area.set_cursor_from_name(Some("grabbing"));
    self.handles.canvas.queue_draw();
    HandlePress::Grabbed
  }

  /// The pointer is at `at` while a handle is dragged (`fine`: Ctrl is down).
  pub(super) fn handle_drag(&self, at: Vec2, fine: bool) {
    let Some((id, unit, raw)) = self.drag_value(at) else {
      return;
    };
    let host = self.handles.host.borrow().clone();
    let value = snap(raw, snap_step(unit, crate::sketching::grid::precision(), fine));
    if let Some(host) = host {
      host.set_value(id, value);
    }
  }

  /// The id, unit and unsnapped value of the dragged handle for a pointer at `at`.
  fn drag_value(&self, at: Vec2) -> Option<(HandleId, HandleUnit, f64)> {
    let mut slot = self.handles.drag.borrow_mut();
    let drag = slot.as_mut()?;
    let value = match &drag.screen {
      ScreenHandle::Arrow(arrow) => drag_distance(arrow, drag.start, (drag.grab, at))?,
      ScreenHandle::Ring(ring) => {
        drag.turned += ring_step(ring.center, (drag.last, at), ring.counter_clockwise);
        drag.start + drag.turned
      }
    };
    drag.last = at;
    Some((drag.id, drag.unit, value))
  }

  /// The button went up (or the sequence was cancelled): the drag is over.
  pub(super) fn handle_release(&self) {
    if self.handles.drag.borrow_mut().take().is_some() {
      self.area.set_cursor_from_name(None);
      self.handles.hover.set(None);
      self.handles.canvas.queue_draw();
      self.refresh_hover();
    }
  }

  /// The handle being dragged, or hovered when none is (for the drawing).
  pub(super) fn handle_emphasis(&self) -> Option<HandleId> {
    self.handles.dragging().or(self.handles.hover())
  }

  /// The handles as the dialog described them last.
  pub(super) fn handle_models(&self) -> Vec<HandleModel> {
    self.handles.models()
  }

  /// Where a handle is on the screen now (the smoke run drags it with real pointer events).
  pub fn handle_screen(&self, id: HandleId) -> Option<ScreenHandle> {
    self
      .screen_handles()
      .into_iter()
      .find(|(found, _)| *found == id)
      .map(|(_, handle)| handle)
  }

  /// The handle under the pointer (the smoke run reads it).
  pub fn handle_hover(&self) -> Option<HandleId> {
    self.handles.hover()
  }

  /// Why a handle cannot be dragged, if it cannot (the smoke run reads it).
  pub fn handle_lock(&self, id: HandleId) -> Option<String> {
    self.model_of(id).and_then(|model| model.locked)
  }
}
