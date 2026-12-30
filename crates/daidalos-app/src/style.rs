//! Viewport colour palette derived from the light/dark setting and the accent colour.

use std::cell::Cell;

use adw::prelude::*;

use crate::settings::work_area::WorkAreaScheme;

/// A colour as red, green, blue, alpha in 0..=1.
pub type Rgba = [f32; 4];

/// Colours the viewport renderer needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
  pub background: Rgba,
  pub grid: Rgba,
  pub grid_axis: Rgba,
  pub edge: Rgba,
  pub selection: Rgba,
}

const fn grey(value: f32) -> Rgba {
  [value, value, value, 1.0]
}

/// Pure mapping from the style (dark or light, accent colour) to the viewport palette. The accent is only used for
/// the selection colour; its alpha is forced to 1 and its channels are clamped.
pub fn palette(dark: bool, accent: Rgba) -> Palette {
  let selection = [
    accent[0].clamp(0.0, 1.0),
    accent[1].clamp(0.0, 1.0),
    accent[2].clamp(0.0, 1.0),
    1.0,
  ];
  if dark {
    Palette {
      background: grey(0.14),
      grid: grey(0.24),
      grid_axis: grey(0.38),
      edge: grey(0.92),
      selection,
    }
  } else {
    Palette {
      background: grey(0.985),
      grid: grey(0.88),
      grid_axis: grey(0.70),
      edge: grey(0.10),
      selection,
    }
  }
}

/// The palette of the work area for a scheme setting on an application that is dark or light (FR-22).
pub fn work_area_palette(scheme: WorkAreaScheme, app_dark: bool, accent: Rgba) -> Palette {
  palette(scheme.is_dark(app_dark), accent)
}

thread_local! {
  /// The work-area setting in force; `current_palette` reads it. Set at start-up and when the setting changes.
  static WORK_AREA: Cell<WorkAreaScheme> = const { Cell::new(WorkAreaScheme::Follow) };
}

/// Makes `scheme` the work-area setting that `current_palette` uses; the caller re-applies the palette.
pub fn set_work_area(scheme: WorkAreaScheme) {
  WORK_AREA.set(scheme);
}

/// The work-area setting in force.
pub fn work_area() -> WorkAreaScheme {
  WORK_AREA.get()
}

/// The GObject property with the system accent colour (libadwaita 1.6). The typed accessors are not compiled at the
/// 1.5 baseline, so the property is read by name, and only when the running library has it.
pub const ACCENT_PROPERTY: &str = "accent-color-rgba";

/// libadwaita's default blue (`#3584e4`), the accent before libadwaita 1.6 knew system accent colours.
const DEFAULT_ACCENT: Rgba = [0.208, 0.518, 0.894, 1.0];

/// Whether the running libadwaita reports an accent colour (1.6 and newer).
pub fn has_accent_colour() -> bool {
  adw::minor_version() >= 6
}

fn accent_colour(manager: &adw::StyleManager) -> Rgba {
  if !has_accent_colour() {
    return DEFAULT_ACCENT;
  }
  let accent = manager.property::<gtk::gdk::RGBA>(ACCENT_PROPERTY);
  [accent.red(), accent.green(), accent.blue(), accent.alpha()]
}

/// Palette for the current state of the style manager.
pub fn current_palette(manager: &adw::StyleManager) -> Palette {
  work_area_palette(work_area(), manager.is_dark(), accent_colour(manager))
}

#[cfg(test)]
mod tests {
  use super::*;

  const BLUE: Rgba = [0.2, 0.5, 0.9, 1.0];

  #[test]
  fn dark_palette_has_dark_background_and_light_edges() {
    let p = palette(true, BLUE);
    assert!(p.background[0] < 0.3);
    assert!(p.edge[0] > 0.7);
  }

  #[test]
  fn light_palette_has_light_background_and_dark_edges() {
    let p = palette(false, BLUE);
    assert!(p.background[0] > 0.8);
    assert!(p.edge[0] < 0.3);
  }

  /// WCAG contrast ratio of two colours.
  fn contrast(a: Rgba, b: Rgba) -> f32 {
    let luminance = |c: Rgba| {
      let lin = |v: f32| {
        if v <= 0.03928 {
          v / 12.92
        } else {
          ((v + 0.055) / 1.055).powf(2.4)
        }
      };
      0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    };
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
  }

  #[test]
  fn the_palette_in_all_six_combinations() {
    for app_dark in [true, false] {
      for (scheme, work_dark) in [
        (WorkAreaScheme::Follow, app_dark),
        (WorkAreaScheme::Light, false),
        (WorkAreaScheme::Dark, true),
      ] {
        let got = work_area_palette(scheme, app_dark, BLUE);
        assert_eq!(got, palette(work_dark, BLUE), "{scheme:?} on app dark={app_dark}");
        assert_eq!(got.background[0] < 0.5, work_dark, "{scheme:?} on app dark={app_dark}");
        assert!(
          contrast(got.edge, got.background) > 7.0,
          "{scheme:?} on app dark={app_dark}"
        );
      }
    }
  }

  #[test]
  fn current_palette_reads_the_setting() {
    set_work_area(WorkAreaScheme::Dark);
    assert_eq!(work_area(), WorkAreaScheme::Dark);
    set_work_area(WorkAreaScheme::Follow);
    assert_eq!(work_area(), WorkAreaScheme::Follow);
  }

  #[test]
  fn selection_follows_accent_and_is_sanitised() {
    assert_eq!(palette(true, BLUE).selection, BLUE);
    let odd = palette(false, [2.0, -1.0, 0.5, 0.1]);
    assert_eq!(odd.selection, [1.0, 0.0, 0.5, 1.0]);
  }

  #[test]
  fn grid_stays_distinguishable_from_background() {
    for dark in [true, false] {
      let p = palette(dark, BLUE);
      assert!((p.grid[0] - p.background[0]).abs() > 0.05);
      assert!((p.grid_axis[0] - p.background[0]).abs() > (p.grid[0] - p.background[0]).abs());
    }
  }
}
