//! The measure and properties checks of the flow part (T-75, AC-14.3 to AC-14.5, AC-15.1): the measure tool is turned on
//! with its real key (Ctrl+M) and the finished sketch is clicked with the real pointer; the card must show the sketch's own
//! dimensions (a 40 x 20 rectangle: an edge of 40 mm, an area of 800 mm2, a perimeter of 120 mm, two corners 40 mm
//! apart). The properties panel is read for the same selection.

use glam::Vec3;
use gtk::prelude::*;

use crate::smoke::{Report, sleep};
use crate::smoke_flow::{CTRL, selected, world_pixel};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::window::Shell;

const KEY_M: u32 = 0x6d;
const WIDTH: f32 = 40.0;
const HEIGHT: f32 = 20.0;

fn measured(shell: &Shell, label: &str) -> Option<String> {
  shell
    .measure
    .result()
    .lines
    .into_iter()
    .find(|line| line.label == label)
    .map(|line| line.value)
}

/// The text of the properties panel's lines, as `label: value`.
fn properties(shell: &Shell) -> Vec<String> {
  shell
    .properties_panel
    .shown()
    .map(|shown| {
      shown
        .sections
        .iter()
        .flat_map(|section| &section.lines)
        .map(|line| format!("{}: {}", line.label, line.value))
        .collect()
    })
    .unwrap_or_default()
}

/// Waits for the card to show `label` as `want`; the checks say what was on it.
async fn card_shows(shell: &Shell, label: &str, want: &str) -> bool {
  wait_for(|| measured(shell, label).as_deref() == Some(want)).await
}

async fn check_edge(shell: &Shell, input: &RealInput, report: &Report) {
  let Some(edge) = world_pixel(shell, Vec3::new(WIDTH / 2.0, 0.0, 0.0)) else {
    report
      .borrow_mut()
      .check("flow: the sketch edge is on the screen", false);
    return;
  };
  input.click(edge).await;
  let length = card_shows(shell, "Length", "40 mm").await;
  wait_for(|| properties(shell).iter().any(|line| line == "Type: Line")).await;
  let panel = properties(shell);
  report.borrow_mut().check(
    &format!(
      "flow: measuring a real-clicked sketch edge shows its length, 40 mm (selection {:?}; card: {:?}; \
      properties panel: {panel:?})",
      selected(shell),
      shell.measure.result().text()
    ),
    length && panel.iter().any(|line| line == "Type: Line") && panel.iter().any(|line| line == "Length: 40 mm"),
  );
}

async fn check_profile(shell: &Shell, input: &RealInput, report: &Report) {
  let Some(inside) = world_pixel(shell, Vec3::new(WIDTH / 2.0, HEIGHT / 2.0, 0.0)) else {
    report.borrow_mut().check("flow: the sketch is on the screen", false);
    return;
  };
  input.click(inside).await;
  let area = card_shows(shell, "Area", "800 mm\u{b2}").await;
  wait_for(|| properties(shell).iter().any(|line| line == "Type: Profile")).await;
  let panel = properties(shell);
  report.borrow_mut().check(
    &format!(
      "flow: measuring a real-clicked profile shows its area, 800 mm2, and its perimeter, 120 mm (selection {:?}; \
      card: {:?}; properties panel: {panel:?})",
      selected(shell),
      shell.measure.result().text()
    ),
    area
      && measured(shell, "Perimeter").as_deref() == Some("120 mm")
      && panel.iter().any(|line| line == "Type: Profile"),
  );
}

async fn check_vertices(shell: &Shell, input: &RealInput, report: &Report) {
  let corner = |x: f32| world_pixel(shell, Vec3::new(x, 0.0, 0.0));
  let (Some(first), Some(second)) = (corner(0.0), corner(WIDTH)) else {
    report
      .borrow_mut()
      .check("flow: the sketch corners are on the screen", false);
    return;
  };
  input.click(first).await;
  input.click_with(second, CTRL).await;
  let distance = card_shows(shell, "Distance", "40 mm").await;
  report.borrow_mut().check(
    &format!(
      "flow: two real-clicked corners of the sketch are 40 mm apart on the card (selection {:?}; card: {:?})",
      selected(shell),
      shell.measure.result().text()
    ),
    distance,
  );
}

/// AC-14.1, AC-14.2: the pointer resting on an edge, a vertex and the inside of the finished sketch highlights it.
async fn check_hover(shell: &Shell, input: &RealInput, report: &Report) {
  let spots = [
    ("an edge", Vec3::new(WIDTH / 2.0, 0.0, 0.0)),
    ("a vertex", Vec3::new(WIDTH, HEIGHT, 0.0)),
    ("the inside", Vec3::new(WIDTH / 2.0, HEIGHT / 2.0, 0.0)),
  ];
  for (what, spot) in spots {
    let Some(at) = world_pixel(shell, spot) else {
      report.borrow_mut().check("flow: the sketch is on the screen", false);
      continue;
    };
    input.move_to(at).await;
    let hovered = wait_for(|| shell.viewport.selection().hover().is_some()).await;
    let item = shell.viewport.selection().hover();
    report.borrow_mut().check(
      &format!("flow: the pointer resting on {what} of the finished sketch highlights it (hover: {item:?})"),
      hovered,
    );
    input.move_to((5.0, 5.0)).await;
    wait_for(|| shell.viewport.selection().hover().is_none()).await;
  }
}

/// Ctrl+M: the measure tool is on or off.
async fn toggle_measure(shell: &Shell, input: &RealInput, report: &Report, on: bool) {
  input.chord(&[CTRL], KEY_M).await;
  let reached = wait_for(|| shell.measure.is_active() == on).await;
  report.borrow_mut().check(
    &format!(
      "flow: Ctrl+M turns the measure tool {} (reached: {reached})",
      if on { "on" } else { "off" }
    ),
    reached,
  );
}

/// The Measure card is not covered by the Create/Edit bar and does not reach the view cube (the bar and the card are
/// overlays of the same corner of the viewport).
fn card_free(shell: &Shell, report: &Report) {
  let Some(card) = crate::smoke_input::with_class(shell, "daidalos-measure") else {
    report.borrow_mut().check("flow: the Measure card is shown", false);
    return;
  };
  let area = |widget: &gtk::Widget| widget.compute_bounds(&shell.window);
  let bar = crate::smoke_input::with_class(shell, "daidalos-edit-bar")
    .and_then(|bar| bar.ancestor(gtk::ScrolledWindow::static_type()))
    .and_then(|scroll| area(&scroll));
  let cube = {
    let view = area(&shell.viewport.widget);
    view.map(|view| {
      let side = crate::viewport::cube::CUBE_SIZE.min(view.width().min(view.height()) * 0.4);
      let margin = crate::viewport::cube::CUBE_MARGIN;
      gtk::graphene::Rect::new(view.x() + view.width() - side - margin, view.y() + margin, side, side)
    })
  };
  let card = area(&card);
  let apart = |other: &Option<gtk::graphene::Rect>| match (&card, other) {
    (Some(card), Some(other)) => card.intersection(other).is_none(),
    _ => false,
  };
  report.borrow_mut().check(
    &format!("flow: the Measure card ({card:?}) is not covered by the Create/Edit bar ({bar:?})"),
    bar.is_some() && apart(&bar),
  );
  report.borrow_mut().check(
    &format!("flow: the Measure card does not reach the view cube ({cube:?})"),
    apart(&cube),
  );
}

/// Turns the measure tool on with Ctrl+M, measures an edge, a profile and two vertices of the finished sketch, and turns
/// it off again.
pub(crate) async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  shell.viewport.settle_camera();
  sleep(300).await;
  check_hover(shell, input, report).await;
  toggle_measure(shell, input, report, true).await;
  check_edge(shell, input, report).await;
  card_free(shell, report);
  check_profile(shell, input, report).await;
  check_vertices(shell, input, report).await;
  toggle_measure(shell, input, report, false).await;
  shell.viewport.selection().clear();
}
