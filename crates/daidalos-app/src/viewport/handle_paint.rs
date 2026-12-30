//! Draws the on-canvas handles (FR-26) with cairo on a drawing area over the viewport: thick solid arrows and a thick ring at
//! a constant size on the screen, highlighted under the pointer and while dragged, grey when locked. They are drawn over
//! the model without a depth test, so a handle inside a body can still be seen and taken.

use std::rc::Rc;

use glam::Vec2;
use gtk::cairo::Context;
use gtk::glib;
use gtk::prelude::*;

use super::colors::ViewportColors;
use super::handles::{ScreenArrow, ScreenHandle, ScreenRing};
use super::widget::Viewport;

/// The width of an arrow's shaft, its head and the head's length, in pixels.
const SHAFT_WIDTH: f64 = 7.0;
const HEAD_WIDTH: f64 = 20.0;
const HEAD_LENGTH: f64 = 18.0;
/// The width of the ring's line, and the radius of its grip.
const RING_WIDTH: f64 = 6.0;
const GRIP_RADIUS: f64 = 7.5;

/// How a handle is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
  Normal,
  /// Under the pointer or dragged.
  Lit,
  /// Cannot be dragged.
  Locked,
}

/// The look of a handle from its state.
pub fn look_of(locked: bool, emphasised: bool) -> Look {
  match (locked, emphasised) {
    (true, _) => Look::Locked,
    (false, true) => Look::Lit,
    (false, false) => Look::Normal,
  }
}

fn colour_of(colors: &ViewportColors, look: Look) -> [f64; 4] {
  let [r, g, b, _] = match look {
    Look::Normal => colors.selection,
    Look::Lit => colors.hover,
    Look::Locked => [0.55, 0.55, 0.58, 1.0],
  };
  let alpha = if look == Look::Locked { 0.85 } else { 1.0 };
  [r, g, b, alpha].map(f64::from)
}

fn point(cr: &Context, at: Vec2, first: bool) {
  let (x, y) = (f64::from(at.x), f64::from(at.y));
  if first { cr.move_to(x, y) } else { cr.line_to(x, y) }
}

/// Fills the path with the colour and outlines it in the background colour, so it reads on every surface.
fn solid(cr: &Context, colors: &ViewportColors, look: Look) {
  let [r, g, b, a] = colour_of(colors, look);
  cr.set_source_rgba(r, g, b, a);
  let _ = cr.fill_preserve();
  let [br, bg, bb, _] = colors.background.map(f64::from);
  cr.set_source_rgba(br, bg, bb, 0.9);
  cr.set_line_width(1.6);
  let _ = cr.stroke();
}

/// The outline of an arrow: a shaft and a head, from the grip to the tip.
fn arrow_outline(cr: &Context, arrow: &ScreenArrow) {
  let normal = Vec2::new(-arrow.unit.y, arrow.unit.x);
  let neck = arrow.tip - arrow.unit * HEAD_LENGTH as f32;
  let (shaft, head) = ((SHAFT_WIDTH / 2.0) as f32, (HEAD_WIDTH / 2.0) as f32);
  let outline = [
    arrow.grip + normal * shaft,
    neck + normal * shaft,
    neck + normal * head,
    arrow.tip,
    neck - normal * head,
    neck - normal * shaft,
    arrow.grip - normal * shaft,
  ];
  for (index, corner) in outline.into_iter().enumerate() {
    point(cr, corner, index == 0);
  }
  cr.close_path();
}

fn draw_arrow(cr: &Context, colors: &ViewportColors, arrow: &ScreenArrow, look: Look) {
  // The line from the model's origin to the grip, thin and dashed.
  let [r, g, b, a] = colour_of(colors, look);
  cr.set_source_rgba(r, g, b, a * 0.7);
  cr.set_line_width(1.6);
  cr.set_dash(&[5.0, 4.0], 0.0);
  point(cr, arrow.from, true);
  point(cr, arrow.grip, false);
  let _ = cr.stroke();
  cr.set_dash(&[], 0.0);
  cr.arc(
    f64::from(arrow.from.x),
    f64::from(arrow.from.y),
    3.0,
    0.0,
    std::f64::consts::TAU,
  );
  let _ = cr.fill();
  arrow_outline(cr, arrow);
  solid(cr, colors, look);
}

fn draw_ring(cr: &Context, colors: &ViewportColors, ring: &ScreenRing, look: Look) {
  let mut pen_down = false;
  for at in &ring.points {
    match at {
      Some(at) => {
        point(cr, *at, !pen_down);
        pen_down = true;
      }
      None => pen_down = false,
    }
  }
  let [br, bg, bb, _] = colors.background.map(f64::from);
  cr.set_source_rgba(br, bg, bb, 0.9);
  cr.set_line_width(RING_WIDTH + 3.0);
  let _ = cr.stroke_preserve();
  let [r, g, b, a] = colour_of(colors, look);
  cr.set_source_rgba(r, g, b, a);
  cr.set_line_width(RING_WIDTH);
  let _ = cr.stroke();
  if let Some(grip) = ring.grip {
    cr.arc(
      f64::from(grip.x),
      f64::from(grip.y),
      GRIP_RADIUS,
      0.0,
      std::f64::consts::TAU,
    );
    solid(cr, colors, look);
  }
}

/// Draws every handle the dialog has.
fn paint(cr: &Context, viewport: &Viewport) {
  let colors = viewport.colors();
  let emphasised = viewport.handle_emphasis();
  let models = viewport.handle_models();
  for (id, handle) in viewport.screen_handles() {
    let locked = models.iter().any(|model| model.id == id && model.locked.is_some());
    let look = look_of(locked, emphasised == Some(id));
    match handle {
      ScreenHandle::Arrow(arrow) => draw_arrow(cr, &colors, &arrow, look),
      ScreenHandle::Ring(ring) => draw_ring(cr, &colors, &ring, look),
    }
  }
}

impl Viewport {
  /// The handles' drawing area follows the camera and draws them (called once when the viewport is made).
  pub(super) fn attach_handles(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.handles.canvas.set_draw_func(move |_, cr, _, _| {
      if let Some(viewport) = weak.upgrade() {
        cr.set_line_join(gtk::cairo::LineJoin::Round);
        paint(cr, &viewport);
      }
    });
    let weak = Rc::downgrade(self);
    self.handles.canvas.add_tick_callback(move |_, _| {
      if let Some(viewport) = weak.upgrade() {
        viewport.follow_camera_with_handles();
      }
      glib::ControlFlow::Continue
    });
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_locked_handle_is_grey_even_under_the_pointer() {
    assert_eq!(look_of(true, true), Look::Locked);
    assert_eq!(look_of(true, false), Look::Locked);
    assert_eq!(look_of(false, true), Look::Lit);
    assert_eq!(look_of(false, false), Look::Normal);
  }
}
