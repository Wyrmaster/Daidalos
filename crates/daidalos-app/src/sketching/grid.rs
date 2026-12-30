//! The grid of a sketch plane (pure): its spacing follows the zoom in 1-2-5 steps so lines stay about the same distance
//! apart on the screen, and points snap to it.

use super::geom::Pt;
use crate::settings::grid_precision;

/// The least distance between two grid lines on the screen, in pixels.
pub const MIN_GRID_PIXELS: f64 = 14.0;
/// Grid lines drawn each way from the origin.
pub const GRID_CELLS: i32 = 60;

thread_local! {
  /// The precision of the settings (FR-12), kept here so every sketch and every event sees the current value at once.
  static PRECISION: std::cell::Cell<f64> = const { std::cell::Cell::new(grid_precision::DEFAULT_MM) };
}

/// The grid snap precision in mm that is in force.
pub fn precision() -> f64 {
  PRECISION.with(std::cell::Cell::get)
}

/// Takes a new precision; a value that is not valid is ignored.
pub fn set_precision(value: f64) {
  if grid_precision::is_valid(value) {
    PRECISION.with(|known| known.set(value));
  }
}

/// The distance in mm between two drawn grid lines for a view where one pixel is `pixel_size` mm: a multiple of the
/// `precision` (1, 2, 5, 10, 20, 50 ... times it), the smallest that keeps the lines at least `MIN_GRID_PIXELS` apart.
/// The snapping uses the precision itself, never this.
pub fn grid_spacing(pixel_size: f64, precision: f64) -> f64 {
  let ratio = (pixel_size * MIN_GRID_PIXELS / precision).max(1.0);
  let decade = 10f64.powf(ratio.log10().floor());
  let factor = [1.0, 2.0, 5.0, 10.0]
    .into_iter()
    .map(|step| step * decade)
    .find(|step| *step >= ratio * (1.0 - 1e-9))
    .unwrap_or(10.0 * decade);
  factor * precision
}

/// The tooltip of the palette button: what it does, the precision and whether it is on.
pub fn button_tip(on: bool, precision: f64) -> String {
  format!(
    "Snap to the grid, {} mm: {}",
    grid_precision::display(precision),
    if on { "on" } else { "off" }
  )
}

/// The nearest multiple of `precision` in both directions, measured from the origin.
pub fn snap_to_grid(p: Pt, precision: f64) -> Pt {
  (
    (p.0 / precision).round() * precision,
    (p.1 / precision).round() * precision,
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_drawn_lines_are_multiples_of_the_precision_that_keep_their_distance() {
    assert_eq!(grid_spacing(0.1, 1.0), 2.0);
    assert_eq!(grid_spacing(0.05, 1.0), 1.0);
    assert_eq!(grid_spacing(0.2, 1.0), 5.0);
    assert_eq!(grid_spacing(0.5, 1.0), 10.0);
    assert_eq!(grid_spacing(1.0, 1.0), 20.0);
    // 14 px at 0.01 mm per pixel is 0.14 mm: a precision of 0.25 draws every line, 0.01 every 20th
    assert_eq!(grid_spacing(0.01, 0.25), 0.25);
    assert!((grid_spacing(0.01, 0.01) - 0.2).abs() < 1e-12);
    for precision in [0.001, 0.25, 1.0, 7.0, 1000.0] {
      for pixel in [0.0001, 0.003, 0.05, 0.4, 3.0, 90.0] {
        let spacing = grid_spacing(pixel, precision);
        let n = spacing / precision;
        assert!(
          (n - n.round()).abs() < 1e-6,
          "{precision} {pixel}: {spacing} is not a multiple"
        );
        assert!(
          spacing >= pixel * MIN_GRID_PIXELS * (1.0 - 1e-9),
          "{precision} {pixel}: {spacing} too close"
        );
        assert!(spacing >= precision * (1.0 - 1e-9), "never finer than the snap");
      }
    }
  }

  #[test]
  fn points_snap_to_multiples_of_the_precision_at_any_zoom() {
    assert_eq!(snap_to_grid((4.2, -5.9), 2.0), (4.0, -6.0));
    assert_eq!(snap_to_grid((0.4, 0.6), 1.0), (0.0, 1.0));
    assert_eq!(snap_to_grid((0.30, -0.19), 0.25), (0.25, -0.25));
    // the snap takes no zoom: the same point gives the same answer whatever the view
    assert_eq!(snap_to_grid((12.34, 5.67), 0.25), (12.25, 5.75));
  }

  #[test]
  fn the_button_tip_names_the_precision_and_the_state() {
    assert_eq!(button_tip(true, 0.25), "Snap to the grid, 0.25 mm: on");
    assert_eq!(button_tip(false, 1.0), "Snap to the grid, 1 mm: off");
  }

  #[test]
  fn the_precision_in_force_follows_the_settings_and_ignores_invalid_values() {
    set_precision(0.25);
    assert_eq!(precision(), 0.25);
    set_precision(0.0);
    set_precision(f64::NAN);
    assert_eq!(precision(), 0.25);
    set_precision(grid_precision::DEFAULT_MM);
  }
}
