//! Sketches made with real pointer clicks for the later parts of the flow (T-79, T-83): on a clicked face or on an origin
//! plane, with rectangles or one line, finished with a real click on Finish Sketch.

use daidalos_model::document::StepId;
use glam::Vec3;
use gtk::gio::prelude::ActionGroupExt;

use crate::smoke::{Report, sleep};
use crate::smoke_flow::{press_button, selected, settle_view, sketch_pixel, sketch_steps, world_pixel};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, wait_idle};
use crate::window::Shell;

/// What is drawn: a rectangle by two corners in the sketch's (u, v) millimetres, or a line between two points of the
/// world (which lie in the sketch's plane).
pub(crate) enum Shape {
  Rectangle((f64, f64), (f64, f64)),
  Line(Vec3, Vec3),
}

/// Where the sketch lies: on the planar face under the window position of a world point.
pub(crate) enum Place {
  Face(Vec3),
  /// An origin plane, by the name of the sketch tool's action (`plane-xy`, `plane-yz`).
  Plane(&'static str),
}

/// The (u, v) of a world point in the frame of the open sketch.
fn uv_of(shell: &Shell, point: Vec3) -> Option<(f64, f64)> {
  let frame = shell.tools.sketch_frame()?;
  let offset = point.as_dvec3() - frame.origin;
  Some((offset.dot(frame.x), offset.dot(frame.y)))
}

async fn draw(shell: &Shell, input: &RealInput, shape: &Shape) -> bool {
  let (tool, ends) = match shape {
    Shape::Rectangle(from, to) => ("rectangle", Some((*from, *to))),
    Shape::Line(from, to) => ("line", uv_of(shell, *from).zip(uv_of(shell, *to))),
  };
  action(shell, tool);
  let Some((from, to)) = ends else {
    return false;
  };
  let (Some(first), Some(second)) = (sketch_pixel(shell, from), sketch_pixel(shell, to)) else {
    return false;
  };
  input.move_to(first).await;
  sleep(200).await;
  let done = input.click(first).await && input.click(second).await;
  wait_idle(shell).await;
  done
}

/// Clicks the face at `at`; whether a face is what was selected.
async fn select_face(shell: &Shell, input: &RealInput, at: Vec3) -> bool {
  shell.viewport.settle_camera();
  sleep(500).await;
  let Some(pixel) = world_pixel(shell, at) else {
    return false;
  };
  input.click(pixel).await;
  selected(shell)
    .iter()
    .any(|item| matches!(item, crate::viewport::selection::SelectionItem::Face { .. }))
}

/// The first real click after a tool change can reach the window before the viewport has settled (a property of the private
/// compositor): a rectangle that left no degrees of freedom in the status is drawn again.
async fn draw_checked(shell: &Shell, input: &RealInput, shape: &Shape) -> bool {
  if matches!(shape, Shape::Line(..)) {
    return draw(shell, input, shape).await;
  }
  for _ in 0..3 {
    if draw(shell, input, shape).await && crate::smoke_flow::status(shell).contains("freedom") {
      return true;
    }
  }
  false
}

async fn start(shell: &Shell, input: &RealInput, place: &Place) -> bool {
  shell.viewport.selection().clear();
  if let Place::Face(at) = place
    && !select_face(shell, input, *at).await
  {
    return false;
  }
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  if let Place::Plane(name) = place {
    action(shell, name);
  }
  wait_for(|| shell.tools.sketch_frame().is_some()).await
}

/// A real click on Finish Sketch; when the step does not arrive the button is pressed again (the tool may have been waiting
/// for the next point of a chain).
async fn finish(shell: &Shell, input: &RealInput, (drawn, before): (bool, usize)) -> (bool, bool) {
  let mut pressed = false;
  for _ in 0..3 {
    if !drawn || shell.tools.active_tool().is_none() {
      break;
    }
    pressed = press_button(shell, input, "Finish Sketch").await || pressed;
    for _ in 0..30 {
      if sketch_steps(shell) == before + 1 {
        break;
      }
      sleep(100).await;
    }
  }
  (pressed, wait_for(|| sketch_steps(shell) == before + 1).await)
}

/// Makes a sketch with real clicks; the check says what happened. The new step, when the sketch was finished.
pub(crate) async fn make(
  shell: &Shell,
  input: &RealInput,
  report: &Report,
  (what, place, shapes): (&str, Place, &[Shape]),
) -> Option<StepId> {
  let before = sketch_steps(shell);
  let framed = start(shell, input, &place).await;
  let frame = shell.tools.sketch_frame();
  let frame_seen = frame.map(|frame| (frame.origin, frame.x, frame.y));
  let settled = framed && settle_view(shell).await;
  let mut drawn = framed;
  for shape in shapes {
    drawn = drawn && draw_checked(shell, input, shape).await;
  }
  let said = crate::smoke_flow::status(shell);
  let (finished, ended) = finish(shell, input, (drawn, before)).await;
  wait_idle(shell).await;
  // The sketch has given the camera back. The steps after it click by world point and were written for a view that looks
  // straight at the sketch plane, so the owner turns the view there (the Look At of the sketch, without animation).
  if let Some(frame) = frame {
    shell.viewport.look_at_frame(&frame, false);
    shell.viewport.settle_camera();
  }
  report.borrow_mut().check(
    &format!(
      "flow: {what} is made with real clicks (framed {framed}, settled {settled}, drawn {drawn}, finished \
      {finished}, sketch steps {before} -> {}; status '{}'; frame {:?})",
      sketch_steps(shell),
      said,
      frame_seen
    ),
    ended,
  );
  let step = shell.session.document().timeline().last()?.id;
  ended.then_some(step)
}
