//! On-canvas handles (FR-26) in the viewport: the dialog that owns the handles gives the viewport a `HandleHost`; the
//! viewport asks it what the handles are now, finds the one under the pointer before any pick, captures a drag that starts
//! on one (the camera and the selection do not change) and hands every new value back to the host. The state is in
//! `handle_core.rs`, the drawing in `handle_paint.rs`, the geometry in `handles.rs`.

use std::cell::Cell;
use std::rc::Rc;

use glam::{Vec2, Vec3};
use gtk::prelude::*;

use super::camera::{Camera, Projection};
use super::handle_core::HandleCore;
pub use super::handle_core::HandleHost;
use super::handles::{HandleId, HandleView, ScreenHandle, hit, place};
use super::pose::Pose;
use super::widget::Viewport;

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

/// What the viewport knows about the handles of the open dialog.
pub(super) struct HandleState {
  core: HandleCore,
  pub(super) canvas: gtk::DrawingArea,
  drawn: Cell<Option<Pose>>,
  /// The handle code set the cursor (so that it only resets a cursor that is its own).
  cursor: Cell<bool>,
}

impl HandleState {
  pub(super) fn new() -> Self {
    let canvas = gtk::DrawingArea::new();
    canvas.set_can_target(false);
    canvas.set_visible(false);
    Self {
      core: HandleCore::default(),
      canvas,
      drawn: Cell::new(None),
      cursor: Cell::new(false),
    }
  }
}

/// Whether the camera may be moved by scrolling, pinching or a command: not while a handle is dragged.
pub fn camera_may_move(handle_dragging: bool) -> bool {
  !handle_dragging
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
  /// Gives the viewport the handles of a dialog; they are drawn and can be dragged until `clear_handle_host`. A drag of an
  /// older dialog ends (its field gets its text back) and its hover goes.
  pub fn set_handle_host(&self, host: Rc<dyn HandleHost>) {
    self.handles.core.install(host);
    self.reset_handle_cursor();
    self.handles_changed();
  }

  /// Takes the handles of `host` away (not those of a newer dialog).
  pub fn clear_handle_host(&self, host: &Rc<dyn HandleHost>) {
    if self.handles.core.remove(host) {
      self.reset_handle_cursor();
      self.handles.canvas.set_visible(false);
      self.handles.canvas.queue_draw();
    }
  }

  /// The dialog's values changed: the handles are asked for again and drawn.
  pub fn handles_changed(&self) {
    let any = self.handles.core.refresh();
    self.handles.canvas.set_visible(any);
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
    let models = self.handles.core.models();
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

  /// The pointer moved (or left: `None`) with no button down: the handle under it is highlighted and the cursor shows it.
  pub(super) fn update_handle_hover(&self, at: Option<Vec2>) {
    let found = at.and_then(|at| self.handle_at(at));
    self.set_handle_hover(found);
  }

  /// Hit-tests again at the pointer after the camera or the handles moved under it.
  fn refresh_hover(&self) {
    if self.handles.core.dragging().is_none() && !self.pressed.get() {
      let at = self.pointer();
      self.update_handle_hover(at);
    }
  }

  fn set_handle_cursor(&self, name: &str) {
    self.handles.cursor.set(true);
    self.area.set_cursor_from_name(Some(name));
  }

  /// Gives the cursor back, if the handles set it.
  fn reset_handle_cursor(&self) {
    if self.handles.cursor.replace(false) {
      self.area.set_cursor_from_name(None);
      self.area.set_tooltip_text(None);
    }
  }

  fn set_handle_hover(&self, id: Option<HandleId>) {
    if !self.handles.core.set_hover(id) {
      return;
    }
    let model = id.and_then(|id| self.handles.core.model(id));
    match &model {
      Some(model) => {
        self.area.set_tooltip_text(model.locked.as_deref());
        self.set_handle_cursor(if model.locked.is_some() { "not-allowed" } else { "grab" });
        self.selection().set_hover(None);
        self.set_origin_hover(None);
      }
      None => self.reset_handle_cursor(),
    }
    self.handles.canvas.queue_draw();
  }

  /// Whether the pointer is on a handle (the hover pick of items then stays away).
  pub(super) fn is_over_handle(&self) -> bool {
    self.handles.core.hover().is_some()
  }

  /// Whether a handle is being dragged: the camera stays where it is meanwhile.
  pub fn handle_dragging(&self) -> bool {
    self.handles.core.dragging().is_some()
  }

  /// A left press at `at`: starts a drag when it is on a handle that can be dragged.
  pub(super) fn handle_press(&self, at: Vec2) -> HandlePress {
    let screen = self.screen_handles();
    let Some(id) = hit(&screen, at) else {
      return HandlePress::Nothing;
    };
    let core = &self.handles.core;
    let (Some(model), Some((_, handle))) = (core.model(id), screen.into_iter().find(|(found, _)| *found == id)) else {
      return HandlePress::Nothing;
    };
    if model.locked.is_some() || !handle.is_draggable() {
      return HandlePress::Locked;
    }
    let camera = {
      let mut state = self.state.borrow_mut();
      state
        .camera
        .set_size(self.area.width() as f32, self.area.height() as f32);
      state.camera.clone()
    };
    core.begin((&model, handle), camera, at);
    self.set_handle_cursor("grabbing");
    self.handles.canvas.queue_draw();
    HandlePress::Grabbed
  }

  /// The pointer is at `at` while a handle is dragged (`fine`: Ctrl is down).
  pub(super) fn handle_drag(&self, at: Vec2, fine: bool) {
    self.handles.core.drag_to(at, fine, crate::sketching::grid::precision());
  }

  /// The button went up: the drag is over and the value stays.
  pub(super) fn handle_release(&self) {
    if self.handles.core.release() {
      self.end_handle_drag();
    }
  }

  /// Escape, or the sequence was cancelled (focus lost, the compositor took the pointer): the drag is over and the field has
  /// the text it had when the handle was grabbed.
  pub fn handle_abort(&self) -> bool {
    let aborted = self.handles.core.abort();
    if aborted {
      self.end_handle_drag();
    }
    aborted
  }

  fn end_handle_drag(&self) {
    self.reset_handle_cursor();
    self.handles.core.set_hover(None);
    self.handles.canvas.queue_draw();
    self.refresh_hover();
  }

  /// The handle being dragged, or hovered when none is (for the drawing).
  pub(super) fn handle_emphasis(&self) -> Option<HandleId> {
    self.handles.core.dragging().or(self.handles.core.hover())
  }

  /// The handles as the dialog described them last.
  pub(super) fn handle_models(&self) -> Vec<super::handles::HandleModel> {
    self.handles.core.models()
  }

  /// Where a handle is on the screen now (the smoke run drags it with real pointer events).
  pub fn handle_screen(&self, id: HandleId) -> Option<ScreenHandle> {
    self
      .screen_handles()
      .into_iter()
      .find(|(found, _)| *found == id)
      .map(|(_, handle)| handle)
  }

  /// The line an arrow handle moves along and its value (the smoke run works out what a drag must give).
  pub fn handle_line(&self, id: HandleId) -> Option<(Vec3, Vec3, f64)> {
    match self.handles.core.model(id)? {
      super::handles::HandleModel {
        shape: super::handles::HandleShape::Arrow { origin, direction },
        value,
        ..
      } => Some((origin, direction, value)),
      _ => None,
    }
  }

  /// The handle under the pointer (the smoke run reads it).
  pub fn handle_hover(&self) -> Option<HandleId> {
    self.handles.core.hover()
  }

  /// Why a handle cannot be dragged, if it cannot (the smoke run reads it).
  pub fn handle_lock(&self, id: HandleId) -> Option<String> {
    self.handles.core.model(id).and_then(|model| model.locked)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_camera_stays_put_while_a_handle_is_dragged() {
    assert!(camera_may_move(false));
    assert!(
      !camera_may_move(true),
      "scrolling, pinching and camera commands wait for the end of the drag"
    );
  }
}
