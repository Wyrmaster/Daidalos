//! The grid of a sketch plane (pure): its spacing follows the zoom in 1-2-5 steps so lines stay about the same distance
//! apart on the screen, and points snap to it.

use super::geom::Pt;

/// The least distance between two grid lines on the screen, in pixels.
pub const MIN_GRID_PIXELS: f64 = 14.0;
/// Grid lines drawn each way from the origin.
pub const GRID_CELLS: i32 = 60;

/// The spacing in mm for a view where one pixel is `pixel_size` mm: the smallest 1-2-5 step that keeps the lines at
/// least `MIN_GRID_PIXELS` apart.
pub fn grid_spacing(pixel_size: f64) -> f64 {
  let wanted = (pixel_size * MIN_GRID_PIXELS).max(1e-6);
  let decade = 10f64.powf(wanted.log10().floor());
  [1.0, 2.0, 5.0, 10.0]
    .into_iter()
    .map(|step| step * decade)
    .find(|step| *step >= wanted * (1.0 - 1e-9))
    .unwrap_or(10.0 * decade)
}

/// The nearest grid point.
pub fn snap_to_grid(p: Pt, spacing: f64) -> Pt {
  ((p.0 / spacing).round() * spacing, (p.1 / spacing).round() * spacing)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_spacing_follows_the_zoom_in_one_two_five_steps() {
    assert_eq!(grid_spacing(0.1), 2.0);
    assert_eq!(grid_spacing(0.05), 1.0);
    assert_eq!(grid_spacing(0.2), 5.0);
    assert_eq!(grid_spacing(0.5), 10.0);
    assert_eq!(grid_spacing(1.0), 20.0);
    assert!((grid_spacing(0.001) - 0.02).abs() < 1e-12);
  }

  #[test]
  fn points_snap_to_the_nearest_crossing() {
    assert_eq!(snap_to_grid((4.2, -5.9), 2.0), (4.0, -6.0));
    assert_eq!(snap_to_grid((0.4, 0.6), 1.0), (0.0, 1.0));
  }
}
