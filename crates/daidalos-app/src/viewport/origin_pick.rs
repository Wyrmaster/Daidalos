//! The origin axes and planes as a pick of the dialog fields (FR-27): the viewport side. A dialog that asks for an axis
//! or a plane gives the viewport a handler; the axis lines then react to the pointer (the quads are shown by the tool,
//! `Tool::origin_planes`), the one under the pointer is highlighted, and a click is handed to the handler instead of
//! changing the selection or the camera.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use glam::Vec2;

use super::camera::Camera;
use super::gl::passes::plane_half;
use super::origin::{OriginPick, OriginView, OriginWanted, origin_pick_at};
use super::picking::{CpuPick, nearest_body_depth};
use super::scene::Scene;
use super::scene::ShadingMode;
use super::selection::{ItemKind, SelectionItem};
use super::widget::Viewport;
use gtk::prelude::*;

/// What takes a click on an origin axis or plane.
pub type OriginHandler = Rc<dyn Fn(OriginPick)>;

/// What the viewport knows about the field that asks.
#[derive(Default)]
pub(super) struct OriginState {
  axes: Cell<bool>,
  handler: RefCell<Option<OriginHandler>>,
}

impl OriginState {
  /// Takes `handler` as the one that gets the clicks.
  fn set(&self, handler: OriginHandler) {
    *self.handler.borrow_mut() = Some(handler);
  }

  /// Takes the handler back only when it is `handler`: a dialog that closes after the next one opened must not clear
  /// the new one's.
  fn clear_if(&self, handler: &OriginHandler) -> bool {
    let mut slot = self.handler.borrow_mut();
    let same = slot.as_ref().is_some_and(|held| Rc::ptr_eq(held, handler));
    if same {
      *slot = None;
    }
    same
  }
}

/// The origin axis or plane under `at` that is nearer to the camera than every body there (AC-27.7). A body counts where
/// the id pass finds it: its face under the pointer, or an edge or corner within the pick tolerance that no face hides.
/// Nothing hides in wireframe. At the same depth (a face lying in the plane) the origin item wins.
pub(super) fn origin_pick_in(scene: &Scene, camera: &Camera, wanted: OriginWanted, at: Vec2) -> Option<OriginPick> {
  let extent = scene.extent();
  let project = camera.projector(Some(&extent));
  let ray = camera.ray(at);
  let wireframe = scene.options.shading == ShadingMode::Wireframe;
  let body_depth = nearest_body_depth(scene, camera, CpuPick { at, wireframe });
  let view = OriginView {
    project: &project,
    ray: &ray,
    at,
    half: plane_half(extent.radius()),
  };
  origin_pick_at(wanted, &view, body_depth)
}

/// Whether the old plane observers (the sketch plane choice, FR-18) get a click that picked nothing: not while a dialog
/// field asks for an origin pick, even if a body face hides the hit (the click then is the body's).
pub(super) fn observers_get_plane(handled: bool, item: Option<&SelectionItem>) -> bool {
  !handled && item.is_none()
}

impl Viewport {
  /// A field asks for an axis (`true`): the three axis lines of the origin are pickable. They are always drawn, but
  /// react to the pointer only now.
  pub fn set_origin_axes(&self, on: bool) {
    if self.origin.axes.replace(on) != on && !on {
      self.set_origin_hover(None);
    }
  }

  /// Gives the click on an origin axis or plane to `handler` (a dialog's picker); `None` takes it back.
  pub fn set_origin_handler(&self, handler: OriginHandler) {
    self.origin.set(handler);
  }

  /// Takes `handler` back (not a newer one); the highlight goes with it.
  pub fn clear_origin_handler(&self, handler: &OriginHandler) {
    if self.origin.clear_if(handler) {
      self.origin.axes.set(false);
      self.set_origin_hover(None);
    }
  }

  /// Whether a dialog field has a handler for origin picks.
  pub(super) fn has_origin_handler(&self) -> bool {
    self.origin.handler.borrow().is_some()
  }

  /// What a field asks for now: the axes while it asked for them, the quads while they are shown.
  pub fn origin_wanted(&self) -> OriginWanted {
    let handled = self.origin.handler.borrow().is_some();
    OriginWanted {
      axes: handled && self.origin.axes.get(),
      planes: handled && self.options().planes,
    }
  }

  /// The origin axis or plane a click or hover at `at` is for, if a field asks for one and nothing of a body is in the
  /// way: a straight edge `item` picks as before, and a face of a body in front of the hit wins.
  pub fn origin_target(&self, at: Vec2, item: Option<&SelectionItem>) -> Option<OriginPick> {
    let mut wanted = self.origin_wanted();
    wanted.axes &= item.is_none_or(|item| item.kind() != ItemKind::Edge);
    if !wanted.any() {
      return None;
    }
    let mut guard = self.state.borrow_mut();
    let state = &mut *guard;
    state
      .camera
      .set_size(self.area.width() as f32, self.area.height() as f32);
    origin_pick_in(&state.scene, &state.camera, wanted, at)
  }

  /// Highlights the origin axis or plane under the pointer and says what the field wants; `None` takes both away.
  pub(super) fn set_origin_hover(&self, pick: Option<OriginPick>) {
    let before = self.options().origin_hover;
    if before != pick {
      self.set_option(|options| options.origin_hover = pick);
    }
    self.area.set_tooltip_text(pick.map(OriginPick::hover_text));
    if pick.is_some() {
      self.area.set_cursor_from_name(Some("pointer"));
    } else if before.is_some() {
      self.area.set_cursor_from_name(None);
    }
  }

  /// The text the pointer shows while (read by the smoke run) it is on an origin axis or plane (none otherwise).
  pub fn origin_hover_text(&self) -> Option<String> {
    self.area.tooltip_text().map(|text| text.to_string())
  }

  /// Where the pointer last was in the viewport (logical pixels).
  pub fn pointer(&self) -> Option<Vec2> {
    self.state.borrow().pointer
  }

  /// A click on an origin axis or plane: the handler takes it. Returns whether it was taken.
  pub(super) fn take_origin_click(&self, at: Vec2, item: Option<&SelectionItem>) -> bool {
    let Some(pick) = self.origin_target(at, item) else {
      return false;
    };
    let handler = self.origin.handler.borrow().clone();
    handler.is_some_and(|handler| {
      handler(pick);
      true
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::origin::OriginPick;
  use daidalos_model::document::{BodyId, OriginAxis};

  fn handler() -> OriginHandler {
    Rc::new(|_: OriginPick| {})
  }

  #[test]
  fn an_old_dialog_closing_after_the_next_opened_leaves_the_new_handler() {
    let state = OriginState::default();
    let (first, second) = (handler(), handler());
    state.set(Rc::clone(&first));
    state.set(Rc::clone(&second));
    assert!(!state.clear_if(&first), "the first dialog is gone already");
    assert!(state.handler.borrow().is_some());
    assert!(state.clear_if(&second));
    assert!(state.handler.borrow().is_none());
    assert!(!state.clear_if(&second), "nothing left to clear");
  }

  #[test]
  fn a_body_face_in_front_of_a_quad_gives_the_click_to_nobody() {
    let face = SelectionItem::Face {
      body: BodyId(1),
      index: 0,
    };
    assert!(
      !observers_get_plane(true, None),
      "a dialog asks: no sketch plane action"
    );
    assert!(!observers_get_plane(false, Some(&face)));
    assert!(observers_get_plane(false, None), "a new sketch asks for its plane");
    let _ = OriginAxis::X;
  }
}
