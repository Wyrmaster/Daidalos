//! The origin axes and planes as a pick of the dialog fields (FR-27): the viewport side. A dialog that asks for an axis
//! or a plane gives the viewport a handler; the axis lines then react to the pointer (the quads are shown by the tool,
//! `Tool::origin_planes`), the one under the pointer is highlighted, and a click is handed to the handler instead of
//! changing the selection or the camera.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use glam::Vec2;

use super::gl::passes::plane_half;
use super::origin::{OriginPick, OriginView, OriginWanted, origin_pick_at};
use super::picking::nearest_face;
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

impl Viewport {
  /// A field asks for an axis (`true`): the three axis lines of the origin are pickable. They are always drawn, but
  /// react to the pointer only now.
  pub fn set_origin_axes(&self, on: bool) {
    if self.origin.axes.replace(on) != on && !on {
      self.set_origin_hover(None);
    }
  }

  /// Gives the click on an origin axis or plane to `handler` (a dialog's picker); `None` takes it back.
  pub fn set_origin_handler(&self, handler: Option<OriginHandler>) {
    let taken = handler.is_none();
    *self.origin.handler.borrow_mut() = handler;
    if taken {
      self.set_origin_hover(None);
    }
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
    let extent = state.scene.extent();
    let project = state.camera.projector(Some(&extent));
    let ray = state.camera.ray(at);
    let body_depth = nearest_face(&state.scene, &ray).map(|(_, _, depth)| depth);
    let view = OriginView {
      project: &project,
      ray: &ray,
      at,
      half: plane_half(extent.radius()),
    };
    origin_pick_at(wanted, &view, body_depth)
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

  /// The text the pointer shows while it is on an origin axis or plane (none otherwise).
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
