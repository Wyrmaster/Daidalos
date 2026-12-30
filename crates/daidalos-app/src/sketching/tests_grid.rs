//! Tests of T-72 through the tool controller: grid snapping with the precision of the settings at every zoom, the
//! snaps that win over the grid, the button and its state, the live change in an open sketch and the grid lines.

use daidalos_sketch::EntityKind;

use super::draw::testing::Rig;
use super::draw::{Input, Outcome, line};

use super::commit::load;
use super::grid::{self, set_precision};
use super::tests::Mode;
use crate::settings::grid_precision;
use crate::tools::overlay::OverlayItem;

/// The points of the working sketch, from the document.
fn points(mode: &Mode) -> Vec<(f64, f64)> {
  let sketch = load(&mode.session.document(), mode.step()).unwrap().0;
  sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Point { .. }))
    .filter_map(|(id, _)| sketch.point(id).ok())
    .collect()
}

fn on_multiples(value: f64, precision: f64) -> bool {
  let n = value / precision;
  (n - n.round()).abs() < 1e-9
}

/// A fresh mode at `pixel_size` with `precision` in force; the precision goes back to the default at the end of the test
/// thread's work through `restore`.
fn mode_with(precision: f64, pixel_size: f32) -> Mode {
  set_precision(precision);
  let mut mode = Mode::on_xy();
  mode.host.pixel_size = pixel_size;
  mode.tick();
  mode
}

fn restore() {
  set_precision(grid_precision::DEFAULT_MM);
}

fn spacing_drawn(mode: &Mode) -> Option<f64> {
  mode.controller.overlay().iter().find_map(|item| match item {
    OverlayItem::Grid { spacing, .. } => Some(*spacing),
    _ => None,
  })
}

#[test]
fn points_land_on_multiples_of_the_precision_at_every_zoom() {
  for pixel_size in [0.002_f32, 0.05, 1.0, 20.0] {
    let mut mode = mode_with(0.25, pixel_size);
    mode.action("rectangle");
    mode.click((3.37, 4.81));
    mode.click((10.12, 8.9));
    let found = points(&mode);
    assert!(found.len() >= 4, "zoom {pixel_size}: {found:?}");
    for (x, y) in found {
      assert!(
        on_multiples(x, 0.25) && on_multiples(y, 0.25),
        "zoom {pixel_size}: ({x}, {y})"
      );
    }
  }
  restore();
}

#[test]
fn the_same_pointer_snaps_to_the_same_point_whatever_the_zoom() {
  let mut seen = Vec::new();
  for pixel_size in [0.01_f32, 0.3, 7.0] {
    let mut mode = mode_with(2.5, pixel_size);
    mode.action("rectangle");
    mode.click((6.1, 11.3));
    mode.click((21.7, 24.9));
    let mut found = points(&mode);
    found.sort_by(|a, b| a.partial_cmp(b).unwrap());
    seen.push(found);
  }
  restore();
  assert_eq!(seen[0], seen[1]);
  assert_eq!(seen[1], seen[2]);
  assert!(
    seen[0].contains(&(5.0, 12.5)) && seen[0].contains(&(22.5, 25.0)),
    "{:?}",
    seen[0]
  );
}

#[test]
fn the_grid_lines_follow_the_precision_and_thin_out_when_they_would_crowd() {
  let fine = mode_with(0.25, 0.01);
  assert_eq!(
    spacing_drawn(&fine),
    Some(0.25),
    "0.14 mm would fit between lines: every line is drawn"
  );
  let crowded = mode_with(0.25, 0.5);
  let spacing = spacing_drawn(&crowded).unwrap();
  assert!(spacing >= 0.5 * grid::MIN_GRID_PIXELS * 0.999, "{spacing}");
  assert!(on_multiples(spacing, 0.25) && spacing > 0.25, "{spacing}");
  restore();
}

#[test]
fn a_changed_precision_takes_effect_in_the_open_sketch_without_a_restart() {
  let mut mode = mode_with(1.0, 0.05);
  mode.action("line");
  mode.click((3.4, 4.6));
  mode.click((9.2, 4.6));
  set_precision(0.5);
  mode.tick();
  mode.action("line");
  mode.click((12.3, 14.8));
  mode.click((15.3, 14.8));
  let found = points(&mode);
  restore();
  assert!(found.contains(&(3.0, 5.0)) && found.contains(&(9.0, 5.0)), "{found:?}");
  assert!(
    found.contains(&(12.5, 15.0)) && found.contains(&(15.5, 15.0)),
    "{found:?}"
  );
  let crowded = mode_with(0.25, 0.01);
  assert_eq!(spacing_drawn(&crowded), Some(0.25));
  let mut crowded = crowded;
  set_precision(2.0);
  crowded.tick();
  assert_eq!(
    spacing_drawn(&crowded),
    Some(2.0),
    "the drawn grid changes with the next frame"
  );
  restore();
}

#[test]
fn grid_snapping_is_on_at_every_sketch_start_and_the_button_shows_it() {
  restore();
  let mut mode = Mode::on_xy();
  let button = |mode: &Mode| {
    mode
      .controller
      .palette()
      .unwrap()
      .buttons()
      .find(|button| button.action == "grid")
      .cloned()
      .unwrap()
  };
  assert_eq!(button(&mode).kind, crate::tools::tool::ButtonKind::Toggle(true));
  assert_eq!(button(&mode).tip, "Snap to the grid, 1 mm: on");
  mode.action("grid");
  assert_eq!(button(&mode).kind, crate::tools::tool::ButtonKind::Toggle(false));
  assert!(button(&mode).tip.ends_with(": off"));
  mode.action("rectangle");
  mode.click((3.37, 4.81));
  mode.click((10.12, 8.9));
  assert!(
    points(&mode).iter().any(|(x, _)| !on_multiples(*x, 1.0)),
    "with the grid off the points stay where they were clicked"
  );
  mode.action("finish");
  let again = Mode::on_xy();
  assert_eq!(
    button(&again).kind,
    crate::tools::tool::ButtonKind::Toggle(true),
    "on at the next start"
  );
}

#[test]
fn an_endpoint_wins_over_the_grid() {
  let mut mode = mode_with(0.5, 0.05);
  mode.action("line");
  mode.click((3.0, 4.0));
  mode.click((10.5, 4.0));
  mode.key(crate::tools::event::ToolKey::Escape);
  mode.action("line");
  // The grid point nearest to the pointer is (10.5, 4.0) too; make the end point sit off the grid instead.
  set_precision(4.0);
  mode.tick();
  mode.click((10.52, 4.03));
  let shared = points(&mode).iter().filter(|point| **point == (10.5, 4.0)).count();
  restore();
  assert_eq!(
    shared, 1,
    "the click near the end point reuses it and does not go to the grid at (12, 4)"
  );
  assert!(!points(&mode).contains(&(12.0, 4.0)));
}

#[test]
fn a_typed_length_is_never_rounded_to_the_grid() {
  let mut rig = Rig {
    grid: Some(0.5),
    ..Rig::default()
  };
  let mut tool = line::Line::default();
  rig.click(&mut tool, (0.0, 0.0));
  rig.feed(&mut tool, Input::Move((12.0, 0.0))).unwrap();
  "12.37".chars().for_each(|c| {
    rig
      .feed(&mut tool, Input::Key(crate::tools::event::ToolKey::Char(c)))
      .unwrap();
  });
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  let end = rig.sketch.point(rig.entity_ids()[1]).unwrap();
  assert!((end.0 - 12.37).abs() < 1e-9 && end.1.abs() < 1e-9, "{end:?}");
}
