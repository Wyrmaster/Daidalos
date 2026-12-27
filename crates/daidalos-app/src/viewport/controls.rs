//! Mouse, touchpad and touch input of the viewport.
//!
//! | Input | Action |
//! |---|---|
//! | Left or middle drag | orbit |
//! | Shift + left/middle drag, right drag | pan |
//! | Ctrl + left/middle drag | zoom |
//! | Mouse wheel | zoom towards the pointer |
//! | Touchpad two-finger scroll | orbit; with Shift pan, with Ctrl zoom |
//! | Pinch | zoom towards the fingers |
//! | Click on the view cube | look from that side (animated) |

use std::cell::Cell;
use std::rc::Rc;

use glam::Vec2;
use gtk::prelude::*;
use gtk::{gdk, glib};

use super::cube;
use super::widget::Viewport;

/// What a pointer drag does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragAction {
  Orbit,
  Pan,
  Zoom,
}

/// What a scroll event does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollAction {
  Zoom,
  Orbit,
  Pan,
}

/// Pixels a drag may move and still count as a click.
pub const CLICK_SLOP: f64 = 4.0;
/// Zoom factor per mouse wheel notch, per touchpad scroll pixel, and the pixel drag of one zoom doubling.
pub const WHEEL_ZOOM: f32 = 1.15;
pub const SMOOTH_ZOOM_PER_PIXEL: f32 = 0.01;
pub const DRAG_ZOOM_PER_PIXEL: f32 = 0.006;

/// The action of a drag with `button` (1 left, 2 middle, 3 right) and the modifier keys.
pub fn drag_action(button: u32, shift: bool, ctrl: bool) -> Option<DragAction> {
  match (button, shift, ctrl) {
    (3, ..) => Some(DragAction::Pan),
    (1 | 2, _, true) => Some(DragAction::Zoom),
    (1 | 2, true, false) => Some(DragAction::Pan),
    (1 | 2, false, false) => Some(DragAction::Orbit),
    _ => None,
  }
}

/// The action of a scroll: a wheel always zooms, a touchpad orbits (Shift pans, Ctrl zooms).
pub fn scroll_action(wheel: bool, shift: bool, ctrl: bool) -> ScrollAction {
  match (wheel, shift, ctrl) {
    (true, ..) | (false, _, true) => ScrollAction::Zoom,
    (false, true, false) => ScrollAction::Pan,
    (false, false, false) => ScrollAction::Orbit,
  }
}

/// Distance factor for a zoom scroll of `delta` (positive scrolls away: zooms out).
pub fn scroll_zoom_factor(wheel: bool, delta: f32) -> f32 {
  if wheel {
    WHEEL_ZOOM.powf(delta)
  } else {
    (delta * SMOOTH_ZOOM_PER_PIXEL).exp()
  }
}

/// Distance factor for a pinch whose scale went from `previous` to `current` (spreading zooms in).
pub fn pinch_factor(previous: f64, current: f64) -> f32 {
  if previous <= 0.0 || current <= 0.0 {
    1.0
  } else {
    (previous / current) as f32
  }
}

fn viewport_size(viewport: &Viewport) -> Vec2 {
  Vec2::new(viewport.area.width() as f32, viewport.area.height() as f32)
}

fn point_of(x: f64, y: f64) -> Vec2 {
  Vec2::new(x as f32, y as f32)
}

pub fn attach(viewport: &Rc<Viewport>) {
  attach_drag(viewport);
  attach_scroll(viewport);
  attach_pinch(viewport);
  attach_motion(viewport);
  super::actions::attach_keys(&viewport.area);
}

/// What a drag that started on the cube or in the scene does.
#[derive(Clone, Copy)]
enum DragTarget {
  None,
  Cube,
  Camera(DragAction),
}

fn attach_drag(viewport: &Rc<Viewport>) {
  let gesture = gtk::GestureDrag::new();
  gesture.set_button(0);
  let (target, last) = (Rc::new(Cell::new(DragTarget::None)), Rc::new(Cell::new((0.0, 0.0))));
  gesture.connect_drag_begin({
    let (weak, target, last) = (Rc::downgrade(viewport), Rc::clone(&target), Rc::clone(&last));
    move |gesture, x, y| {
      let Some(viewport) = weak.upgrade() else {
        return;
      };
      viewport.area.grab_focus();
      last.set((0.0, 0.0));
      let state = gesture.current_event_state();
      let action = drag_action(
        gesture.current_button(),
        state.contains(gdk::ModifierType::SHIFT_MASK),
        state.contains(gdk::ModifierType::CONTROL_MASK),
      );
      let orientation = viewport.state.borrow().camera.orientation();
      let on_cube = cube::hit(point_of(x, y), viewport_size(&viewport), orientation).is_some();
      target.set(match (on_cube && gesture.current_button() == 1, action) {
        (true, _) => DragTarget::Cube,
        (false, Some(action)) => DragTarget::Camera(action),
        (false, None) => DragTarget::None,
      });
    }
  });
  gesture.connect_drag_update({
    let (weak, target, last) = (Rc::downgrade(viewport), Rc::clone(&target), Rc::clone(&last));
    move |gesture, dx, dy| {
      let Some(viewport) = weak.upgrade() else {
        return;
      };
      let (px, py) = last.replace((dx, dy));
      let (step_x, step_y) = ((dx - px) as f32, (dy - py) as f32);
      if let (DragTarget::Camera(action), Some((x, y))) = (target.get(), gesture.start_point()) {
        drag_camera(&viewport, action, (step_x, step_y), point_of(x + dx, y + dy));
      }
    }
  });
  gesture.connect_drag_end({
    let (weak, target) = (Rc::downgrade(viewport), Rc::clone(&target));
    move |gesture, dx, dy| {
      let (Some(viewport), Some((x, y))) = (weak.upgrade(), gesture.start_point()) else {
        return;
      };
      let is_click = dx.hypot(dy) <= CLICK_SLOP;
      if let (DragTarget::Cube, true) = (target.get(), is_click) {
        viewport.click_cube(point_of(x, y));
      }
      target.set(DragTarget::None);
    }
  });
  viewport.area.add_controller(gesture);
}

fn drag_camera(viewport: &Viewport, action: DragAction, step: (f32, f32), at: Vec2) {
  viewport.user_moved();
  {
    let mut state = viewport.state.borrow_mut();
    match action {
      DragAction::Orbit => state.camera.orbit(step.0, step.1),
      DragAction::Pan => state.camera.pan(step.0, step.1),
      DragAction::Zoom => state.camera.zoom((step.1 * DRAG_ZOOM_PER_PIXEL).exp(), Some(at)),
    }
  }
  viewport.queue_render();
}

fn attach_scroll(viewport: &Rc<Viewport>) {
  let controller = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
  controller.connect_scroll({
    let weak = Rc::downgrade(viewport);
    move |controller, dx, dy| {
      let Some(viewport) = weak.upgrade() else {
        return glib::Propagation::Proceed;
      };
      let wheel = controller.unit() == gdk::ScrollUnit::Wheel;
      let modifiers = controller.current_event_state();
      let action = scroll_action(
        wheel,
        modifiers.contains(gdk::ModifierType::SHIFT_MASK),
        modifiers.contains(gdk::ModifierType::CONTROL_MASK),
      );
      scroll_camera(&viewport, action, wheel, (dx as f32, dy as f32));
      glib::Propagation::Stop
    }
  });
  viewport.area.add_controller(controller);
}

fn scroll_camera(viewport: &Viewport, action: ScrollAction, wheel: bool, delta: (f32, f32)) {
  viewport.user_moved();
  {
    let mut state = viewport.state.borrow_mut();
    let pointer = state.pointer;
    match action {
      ScrollAction::Zoom => state.camera.zoom(scroll_zoom_factor(wheel, delta.1), pointer),
      ScrollAction::Orbit => state.camera.orbit(-delta.0, -delta.1),
      ScrollAction::Pan => state.camera.pan(-delta.0, -delta.1),
    }
  }
  viewport.queue_render();
}

fn attach_pinch(viewport: &Rc<Viewport>) {
  let gesture = gtk::GestureZoom::new();
  let previous = Rc::new(Cell::new(1.0_f64));
  gesture.connect_begin({
    let previous = Rc::clone(&previous);
    move |_, _| previous.set(1.0)
  });
  gesture.connect_scale_changed({
    let (weak, previous) = (Rc::downgrade(viewport), previous);
    move |gesture, scale| {
      let Some(viewport) = weak.upgrade() else {
        return;
      };
      let center = gesture.bounding_box_center().map(|(x, y)| point_of(x, y));
      viewport.user_moved();
      let factor = pinch_factor(previous.replace(scale), scale);
      viewport.state.borrow_mut().camera.zoom(factor, center);
      viewport.queue_render();
    }
  });
  viewport.area.add_controller(gesture);
}

fn attach_motion(viewport: &Rc<Viewport>) {
  let controller = gtk::EventControllerMotion::new();
  controller.connect_motion({
    let weak = Rc::downgrade(viewport);
    move |_, x, y| {
      let Some(viewport) = weak.upgrade() else {
        return;
      };
      let at = point_of(x, y);
      let region = {
        let mut state = viewport.state.borrow_mut();
        state.pointer = Some(at);
        cube::hit(at, viewport_size(&viewport), state.camera.orientation())
      };
      viewport.set_cube_hover(region);
    }
  });
  controller.connect_leave({
    let weak = Rc::downgrade(viewport);
    move |_| {
      if let Some(viewport) = weak.upgrade() {
        viewport.state.borrow_mut().pointer = None;
        viewport.set_cube_hover(None);
      }
    }
  });
  viewport.area.add_controller(controller);
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn buttons_and_modifiers_choose_the_drag_action() {
    assert_eq!(drag_action(1, false, false), Some(DragAction::Orbit));
    assert_eq!(drag_action(2, false, false), Some(DragAction::Orbit));
    assert_eq!(drag_action(1, true, false), Some(DragAction::Pan));
    assert_eq!(drag_action(2, true, false), Some(DragAction::Pan));
    assert_eq!(drag_action(3, false, false), Some(DragAction::Pan));
    assert_eq!(drag_action(1, false, true), Some(DragAction::Zoom));
    assert_eq!(drag_action(8, false, false), None);
  }

  #[test]
  fn a_wheel_zooms_and_a_touchpad_orbits_pans_or_zooms() {
    assert_eq!(scroll_action(true, false, false), ScrollAction::Zoom);
    assert_eq!(scroll_action(true, true, false), ScrollAction::Zoom);
    assert_eq!(scroll_action(false, false, false), ScrollAction::Orbit);
    assert_eq!(scroll_action(false, true, false), ScrollAction::Pan);
    assert_eq!(scroll_action(false, false, true), ScrollAction::Zoom);
  }

  #[test]
  fn scrolling_down_zooms_out_and_up_zooms_in() {
    assert!(scroll_zoom_factor(true, 1.0) > 1.0 && scroll_zoom_factor(true, -1.0) < 1.0);
    assert!(scroll_zoom_factor(false, 10.0) > 1.0 && scroll_zoom_factor(false, -10.0) < 1.0);
    assert!((scroll_zoom_factor(true, 1.0) * scroll_zoom_factor(true, -1.0) - 1.0).abs() < 1e-6);
  }

  #[test]
  fn spreading_the_fingers_zooms_in() {
    assert!(pinch_factor(1.0, 1.5) < 1.0);
    assert!(pinch_factor(1.5, 1.0) > 1.0);
    assert_eq!(pinch_factor(0.0, 1.0), 1.0);
  }
}
