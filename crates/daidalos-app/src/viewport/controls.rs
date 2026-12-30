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
//! | Click | select the item under the pointer (the pick filter decides which); on nothing: clear |
//! | Ctrl+click / Shift+click | toggle / add to the selection |
//! | Double click, Ctrl+Shift+click or Alt+click | select the whole body (a compositor may take Alt+click) |
//! | Pointer at rest | hover highlight (after `HOVER_DELAY_MS`, never on every motion event) |
//! | Escape / Ctrl+A | clear the selection / select all bodies |

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use glam::Vec2;
use gtk::prelude::*;
use gtk::{gdk, glib};

use super::cube;
use super::handle_view::{HandlePress, camera_may_move};
use super::selection::{ClickMode, SelectionEvent};
use super::widget::Viewport;

/// What the left mouse button does in the viewport. Sketch tools take the button from the camera and from picking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ViewportMode {
  /// Left click selects, left drag orbits (the default).
  #[default]
  Select,
  /// Left drag orbits, nothing is picked or hovered.
  OrbitOnly,
  /// A tool owns the left button: no orbit, no picking by the viewport. Middle and right buttons still move the camera.
  Tool,
}

impl ViewportMode {
  /// Clicks and the pointer at rest pick items.
  pub fn picks(self) -> bool {
    self == Self::Select
  }

  /// A drag with the left button moves the camera.
  pub fn left_button_moves_camera(self) -> bool {
    self != Self::Tool
  }
}

/// How long the pointer has to rest before the item under it is picked for the hover highlight.
pub const HOVER_DELAY_MS: u64 = 50;
/// Two clicks within this many pixels count as a double click when they are also fast enough.
pub const DOUBLE_CLICK_DISTANCE: f32 = 6.0;
/// The double click time when GTK does not tell (ms).
pub const DOUBLE_CLICK_MS: u32 = 400;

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

/// `drag_action` with the mode of the viewport: in `Tool` mode the left button belongs to the tool.
pub fn gated_drag_action(mode: ViewportMode, button: u32, shift: bool, ctrl: bool) -> Option<DragAction> {
  if button == 1 && !mode.left_button_moves_camera() {
    return None;
  }
  drag_action(button, shift, ctrl)
}

/// The modifier keys and button of a press, remembered until the release decides whether it was a click.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Press {
  pub button: u32,
  pub ctrl: bool,
  pub shift: bool,
  pub alt: bool,
}

/// What a click does with the selection: the mode, and whether the whole body is picked (a double click, Alt, or
/// Ctrl+Shift; some compositors take Alt+click for moving windows, so the other two are the dependable ones).
pub fn click_plan(press: Press, double: bool) -> (ClickMode, bool) {
  (
    ClickMode::from_modifiers(press.ctrl, press.shift),
    press.alt || double || (press.ctrl && press.shift),
  )
}

/// While a dialog collects several edges or faces a plain click toggles the item, and a double click is just two clicks.
pub fn additive_plan(additive: bool, mode: ClickMode, whole_body: bool) -> (ClickMode, bool) {
  match (additive, mode) {
    (true, ClickMode::Replace) => (ClickMode::Toggle, false),
    _ => (mode, whole_body),
  }
}

/// Whether a click at `at` (time `time` ms) is the second of a double click after the click `previous`.
pub fn is_double_click(previous: Option<(u32, Vec2)>, time: u32, at: Vec2, limit_ms: u32) -> bool {
  previous.is_some_and(|(earlier, place)| {
    time.wrapping_sub(earlier) <= limit_ms && place.distance(at) <= DOUBLE_CLICK_DISTANCE
  })
}

/// What a key does in the viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCommand {
  ClearSelection,
  SelectAllBodies,
}

/// The command of a key press (with or without Ctrl), if any.
pub fn key_command(key: gdk::Key, ctrl: bool) -> Option<KeyCommand> {
  match (key, ctrl) {
    (gdk::Key::Escape, false) => Some(KeyCommand::ClearSelection),
    (gdk::Key::a | gdk::Key::A, true) => Some(KeyCommand::SelectAllBodies),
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
  attach_keys(viewport);
  show_pointer_over_hover(viewport);
  super::actions::attach_keys(&viewport.area);
}

/// A hand cursor while an item is hovered.
fn show_pointer_over_hover(viewport: &Rc<Viewport>) {
  let area = viewport.area.downgrade();
  viewport.selection().connect(move |store, event| {
    if let (SelectionEvent::Hover, Some(area)) = (event, area.upgrade()) {
      area.set_cursor_from_name(store.hover().map(|_| "pointer"));
    }
  });
}

fn attach_keys(viewport: &Rc<Viewport>) {
  let controller = gtk::EventControllerKey::new();
  controller.connect_key_pressed({
    let weak = Rc::downgrade(viewport);
    move |_, key, _, state| {
      let (Some(viewport), Some(command)) = (
        weak.upgrade(),
        key_command(key, state.contains(gdk::ModifierType::CONTROL_MASK)),
      ) else {
        return glib::Propagation::Proceed;
      };
      // Escape during a handle drag cancels the drag only: the selection stays.
      if command == KeyCommand::ClearSelection && viewport.handle_abort() {
        return glib::Propagation::Stop;
      }
      let handled = match command {
        KeyCommand::ClearSelection => viewport.clear_selection(),
        KeyCommand::SelectAllBodies => {
          viewport.select_all_bodies();
          true
        }
      };
      // Escape that cleared nothing belongs to a tool or a dialog.
      if handled {
        glib::Propagation::Stop
      } else {
        glib::Propagation::Proceed
      }
    }
  });
  viewport.area.add_controller(controller);
}

/// What a drag that started on the cube or in the scene does.
#[derive(Clone, Copy)]
enum DragTarget {
  None,
  Cube,
  Camera(DragAction),
  /// A handle of the dialog is dragged (FR-26): neither the camera nor the selection change.
  Handle,
}

/// What a press at `at` starts. A handle under the pointer takes it before the view cube, the camera and every pick; a
/// handle that cannot be dragged swallows it.
fn target_of(viewport: &Viewport, pressed: Press, at: Vec2) -> DragTarget {
  let orientation = viewport.state.borrow().camera.orientation();
  let on_cube = cube::hit(at, viewport_size(viewport), orientation).is_some();
  // The view cube is in front of the handles (the hover leaves them alone there too).
  if pressed.button == 1 && !on_cube {
    match viewport.handle_press(at) {
      HandlePress::Grabbed => return DragTarget::Handle,
      HandlePress::Locked => return DragTarget::None,
      HandlePress::Nothing => {}
    }
  }
  let action = gated_drag_action(viewport.mode(), pressed.button, pressed.shift, pressed.ctrl);
  match (on_cube && pressed.button == 1, action) {
    (true, _) => DragTarget::Cube,
    (false, Some(action)) => DragTarget::Camera(action),
    (false, None) => DragTarget::None,
  }
}

fn attach_drag(viewport: &Rc<Viewport>) {
  let gesture = gtk::GestureDrag::new();
  gesture.set_button(0);
  let (target, last) = (Rc::new(Cell::new(DragTarget::None)), Rc::new(Cell::new((0.0, 0.0))));
  let (press, previous) = (Rc::new(Cell::new(Press::default())), Rc::new(Cell::new(None)));
  let target_for_cancel = Rc::clone(&target);
  gesture.connect_drag_begin({
    let (weak, target, last) = (Rc::downgrade(viewport), Rc::clone(&target), Rc::clone(&last));
    let press = Rc::clone(&press);
    move |gesture, x, y| {
      let Some(viewport) = weak.upgrade() else {
        return;
      };
      viewport.area.grab_focus();
      viewport.pressed.set(true);
      viewport.cancel_hover_timer();
      viewport.selection().set_hover(None);
      last.set((0.0, 0.0));
      let state = gesture.current_event_state();
      let pressed = Press {
        button: gesture.current_button(),
        ctrl: state.contains(gdk::ModifierType::CONTROL_MASK),
        shift: state.contains(gdk::ModifierType::SHIFT_MASK),
        alt: state.contains(gdk::ModifierType::ALT_MASK),
      };
      press.set(pressed);
      target.set(target_of(&viewport, pressed, point_of(x, y)));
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
      let Some((x, y)) = gesture.start_point() else {
        return;
      };
      let at = point_of(x + dx, y + dy);
      match target.get() {
        DragTarget::Camera(action) => drag_camera(&viewport, action, (step_x, step_y), at),
        DragTarget::Handle => {
          let ctrl = gesture.current_event_state().contains(gdk::ModifierType::CONTROL_MASK);
          viewport.handle_drag(at, ctrl);
        }
        _ => {}
      }
    }
  });
  gesture.connect_drag_end({
    let (weak, target) = (Rc::downgrade(viewport), Rc::clone(&target));
    move |gesture, dx, dy| {
      let (Some(viewport), Some((x, y))) = (weak.upgrade(), gesture.start_point()) else {
        return;
      };
      viewport.pressed.set(false);
      viewport.handle_release();
      if dx.hypot(dy) <= CLICK_SLOP {
        let click = Click {
          at: point_of(x, y),
          time: gesture.current_event_time(),
          press: press.get(),
        };
        finish_click(&viewport, target.get(), click, &previous);
      }
      target.set(DragTarget::None);
    }
  });
  connect_cancel(&gesture, viewport, &target_for_cancel);
  viewport.area.add_controller(gesture);
}

/// The compositor or GTK took the sequence away: no button is down any more and the drag is over.
fn connect_cancel(gesture: &gtk::GestureDrag, viewport: &Rc<Viewport>, target: &Rc<Cell<DragTarget>>) {
  let (weak, target) = (Rc::downgrade(viewport), Rc::clone(target));
  gesture.connect_cancel(move |_, _| {
    if let Some(viewport) = weak.upgrade() {
      viewport.pressed.set(false);
      viewport.handle_abort();
    }
    target.set(DragTarget::None);
  });
}

/// A press and release without a drag.
struct Click {
  at: Vec2,
  time: u32,
  press: Press,
}

/// A click on the view cube turns the view; a left click elsewhere in `Select` mode picks.
fn finish_click(viewport: &Viewport, target: DragTarget, click: Click, previous: &Cell<Option<(u32, Vec2)>>) {
  match target {
    DragTarget::Cube => {
      viewport.click_cube(click.at);
    }
    DragTarget::Camera(_) if click.press.button == 1 && viewport.mode().picks() => {
      let limit = gtk::Settings::default().map_or(DOUBLE_CLICK_MS, |s| s.gtk_double_click_time() as u32);
      let double = is_double_click(previous.get(), click.time, click.at, limit);
      previous.set(if double { None } else { Some((click.time, click.at)) });
      let (mode, whole_body) = click_plan(click.press, double);
      let (mode, whole_body) = additive_plan(viewport.additive_clicks(), mode, whole_body);
      viewport.click_at(click.at, mode, whole_body);
    }
    _ => {}
  }
}

fn drag_camera(viewport: &Viewport, action: DragAction, step: (f32, f32), at: Vec2) {
  viewport.user_moved();
  viewport.selection().set_hover(None);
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
      if !camera_may_move(viewport.handle_dragging()) {
        return glib::Propagation::Stop;
      }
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
  viewport.cancel_hover_timer();
  viewport.selection().set_hover(None);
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
      if !camera_may_move(viewport.handle_dragging()) {
        return;
      }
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
    move |controller, x, y| {
      let Some(viewport) = weak.upgrade() else {
        return;
      };
      if !any_button(controller.current_event_state()) {
        // A release that never reached the drag gesture (cancelled by the compositor, focus lost).
        viewport.pressed.set(false);
      }
      let at = point_of(x, y);
      let region = {
        let mut state = viewport.state.borrow_mut();
        state.pointer = Some(at);
        cube::hit(at, viewport_size(&viewport), state.camera.orientation())
      };
      viewport.set_cube_hover(region);
      if !viewport.pressed.get() {
        viewport.update_handle_hover(region.is_none().then_some(at));
      }
      restart_hover_timer(&viewport, region.is_none());
    }
  });
  controller.connect_leave({
    let weak = Rc::downgrade(viewport);
    move |_| {
      if let Some(viewport) = weak.upgrade() {
        viewport.state.borrow_mut().pointer = None;
        viewport.set_cube_hover(None);
        viewport.cancel_hover_timer();
        viewport.hover_at(None);
      }
    }
  });
  viewport.area.add_controller(controller);
}

/// Whether a mouse button is held in `state`.
fn any_button(state: gdk::ModifierType) -> bool {
  state.intersects(gdk::ModifierType::BUTTON1_MASK | gdk::ModifierType::BUTTON2_MASK | gdk::ModifierType::BUTTON3_MASK)
}

/// The pointer moved: the item under it is picked once when the pointer rests (the old highlight stays until then).
/// Never picks while a button is down or over the view cube.
fn restart_hover_timer(viewport: &Rc<Viewport>, over_scene: bool) {
  viewport.cancel_hover_timer();
  if !over_scene {
    viewport.hover_at(None);
    return;
  }
  if viewport.pressed.get() {
    return;
  }
  let weak = Rc::downgrade(viewport);
  viewport.schedule_hover(Duration::from_millis(HOVER_DELAY_MS), move || {
    let Some(viewport) = weak.upgrade() else {
      return;
    };
    if viewport.pressed.get() {
      return;
    }
    let at = viewport.state.borrow().pointer;
    viewport.hover_at(at);
  });
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn additive_clicks_toggle_and_keep_the_other_modes() {
    assert_eq!(
      additive_plan(true, ClickMode::Replace, true),
      (ClickMode::Toggle, false)
    );
    assert_eq!(
      additive_plan(false, ClickMode::Replace, true),
      (ClickMode::Replace, true)
    );
    assert_eq!(additive_plan(true, ClickMode::Add, false), (ClickMode::Add, false));
  }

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
  fn a_tool_owns_the_left_button_but_not_the_others() {
    assert_eq!(
      gated_drag_action(ViewportMode::Select, 1, false, false),
      Some(DragAction::Orbit)
    );
    assert_eq!(
      gated_drag_action(ViewportMode::OrbitOnly, 1, false, false),
      Some(DragAction::Orbit)
    );
    assert_eq!(gated_drag_action(ViewportMode::Tool, 1, false, false), None);
    assert_eq!(gated_drag_action(ViewportMode::Tool, 1, true, true), None);
    assert_eq!(
      gated_drag_action(ViewportMode::Tool, 2, false, false),
      Some(DragAction::Orbit)
    );
    assert_eq!(
      gated_drag_action(ViewportMode::Tool, 3, false, false),
      Some(DragAction::Pan)
    );
    assert!(ViewportMode::Select.picks() && !ViewportMode::OrbitOnly.picks() && !ViewportMode::Tool.picks());
    assert_eq!(ViewportMode::default(), ViewportMode::Select);
  }

  #[test]
  fn modifiers_choose_how_a_click_changes_the_selection() {
    let press = |ctrl, shift, alt| Press {
      button: 1,
      ctrl,
      shift,
      alt,
    };
    assert_eq!(
      click_plan(press(false, false, false), false),
      (ClickMode::Replace, false)
    );
    assert_eq!(click_plan(press(true, false, false), false), (ClickMode::Toggle, false));
    assert_eq!(click_plan(press(false, true, false), false), (ClickMode::Add, false));
    assert_eq!(
      click_plan(press(false, false, true), false),
      (ClickMode::Replace, true),
      "Alt: whole body"
    );
    assert_eq!(
      click_plan(press(false, false, false), true),
      (ClickMode::Replace, true),
      "double click"
    );
  }

  #[test]
  fn a_second_click_close_in_time_and_place_is_a_double_click() {
    let here = Vec2::new(100.0, 100.0);
    assert!(is_double_click(
      Some((1000, here)),
      1300,
      here + Vec2::new(2.0, 1.0),
      400
    ));
    assert!(!is_double_click(Some((1000, here)), 1500, here, 400), "too slow");
    assert!(
      !is_double_click(Some((1000, here)), 1100, here + Vec2::new(30.0, 0.0), 400),
      "too far"
    );
    assert!(!is_double_click(None, 1100, here, 400));
    assert!(
      is_double_click(Some((u32::MAX - 50, here)), 100, here, 400),
      "the clock may wrap"
    );
  }

  #[test]
  fn escape_clears_and_ctrl_a_selects_all() {
    assert_eq!(key_command(gdk::Key::Escape, false), Some(KeyCommand::ClearSelection));
    assert_eq!(key_command(gdk::Key::a, true), Some(KeyCommand::SelectAllBodies));
    assert_eq!(key_command(gdk::Key::A, true), Some(KeyCommand::SelectAllBodies));
    assert_eq!(key_command(gdk::Key::a, false), None, "a plain letter is not ours");
    assert_eq!(key_command(gdk::Key::Escape, true), None);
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
