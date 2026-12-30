//! Colours of the viewport, derived from the application palette (light or dark, accent).

use crate::style::{Palette, Rgba};

/// Every colour the renderer uses, as red, green, blue, alpha in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportColors {
  pub dark: bool,
  pub background: Rgba,
  pub grid: Rgba,
  pub grid_axis: Rgba,
  pub edge: Rgba,
  pub selection: Rgba,
  /// Hover highlight: the accent colour made lighter.
  pub hover: Rgba,
  pub solid: Rgba,
  pub mesh: Rgba,
  pub axes: [Rgba; 3],
  pub planes: [Rgba; 3],
  pub cube_face: Rgba,
  pub cube_edge: Rgba,
  pub cube_text: Rgba,
}

/// How far the hover colour goes from the accent colour towards white.
const HOVER_LIGHTEN: f32 = 0.55;

const AXIS_RED: [f32; 3] = [0.86, 0.26, 0.26];
const AXIS_GREEN: [f32; 3] = [0.35, 0.72, 0.30];
const AXIS_BLUE: [f32; 3] = [0.28, 0.46, 0.90];

fn with_alpha(rgb: [f32; 3], alpha: f32) -> Rgba {
  [rgb[0], rgb[1], rgb[2], alpha]
}

/// Mixes `a` towards `b` by `t`.
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
  let t = t.clamp(0.0, 1.0);
  [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Whether the palette is a dark one (judged by its background).
pub fn is_dark(palette: &Palette) -> bool {
  let [r, g, b, _] = palette.background;
  0.2126 * r + 0.7152 * g + 0.0722 * b < 0.5
}

impl ViewportColors {
  pub fn from_palette(palette: &Palette) -> Self {
    let dark = is_dark(palette);
    let (solid, mesh, plane_alpha) = if dark {
      ([0.52, 0.60, 0.72, 1.0], [0.72, 0.62, 0.50, 1.0], 0.10)
    } else {
      ([0.56, 0.64, 0.77, 1.0], [0.80, 0.68, 0.52, 1.0], 0.14)
    };
    let (cube_face, cube_text) = if dark {
      ([0.30, 0.31, 0.34, 1.0], [0.92, 0.92, 0.94, 1.0])
    } else {
      ([0.90, 0.91, 0.93, 1.0], [0.12, 0.12, 0.14, 1.0])
    };
    Self {
      dark,
      background: palette.background,
      grid: palette.grid,
      grid_axis: palette.grid_axis,
      edge: palette.edge,
      selection: palette.selection,
      hover: mix(palette.selection, [1.0, 1.0, 1.0, 1.0], HOVER_LIGHTEN),
      solid,
      mesh,
      axes: [
        with_alpha(AXIS_RED, 1.0),
        with_alpha(AXIS_GREEN, 1.0),
        with_alpha(AXIS_BLUE, 1.0),
      ],
      planes: [
        with_alpha(AXIS_BLUE, plane_alpha),
        with_alpha(AXIS_GREEN, plane_alpha),
        with_alpha(AXIS_RED, plane_alpha),
      ],
      cube_face,
      cube_edge: mix(cube_face, cube_text, 0.35),
      cube_text,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::style::palette;

  const ACCENT: Rgba = [0.2, 0.5, 0.9, 1.0];

  #[test]
  fn colours_follow_light_and_dark() {
    let dark = ViewportColors::from_palette(&palette(true, ACCENT));
    let light = ViewportColors::from_palette(&palette(false, ACCENT));
    assert!(dark.dark && !light.dark);
    assert!(dark.background[0] < light.background[0]);
    assert!(dark.cube_text[0] > light.cube_text[0]);
    assert_eq!(dark.selection, ACCENT);
  }

  #[test]
  fn the_body_stands_out_from_the_background_and_the_edges_from_the_body() {
    for dark in [true, false] {
      let c = ViewportColors::from_palette(&palette(dark, ACCENT));
      assert!((c.solid[2] - c.background[2]).abs() > 0.2, "dark={dark}");
      assert!((c.edge[0] - c.solid[0]).abs() > 0.3, "dark={dark}");
    }
  }

  /// Relative luminance (sRGB) of a colour.
  fn luminance(c: Rgba) -> f32 {
    let lin = |v: f32| {
      if v <= 0.03928 {
        v / 12.92
      } else {
        ((v + 0.055) / 1.055).powf(2.4)
      }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
  }

  fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
  }

  /// FR-22: in every app and work-area combination the colours drawn over the work area keep their contrast.
  #[test]
  fn overlays_stay_readable_in_all_six_combinations() {
    use crate::settings::work_area::WorkAreaScheme;
    for app_dark in [true, false] {
      for scheme in WorkAreaScheme::ALL {
        let c = ViewportColors::from_palette(&crate::style::work_area_palette(scheme, app_dark, ACCENT));
        let name = format!("{scheme:?} on app dark={app_dark}");
        assert_eq!(c.dark, scheme.is_dark(app_dark), "{name}");
        assert!(contrast(c.cube_text, c.cube_face) > 4.5, "cube text, {name}");
        assert!(contrast(c.cube_face, c.background) > 1.1, "cube face, {name}");
        assert!(contrast(c.edge, c.background) > 7.0, "edges, {name}");
        assert!(contrast(c.selection, c.background) > 2.0, "selection, {name}");
        assert!(contrast(c.grid_axis, c.background) > 1.2, "grid axes, {name}");
      }
    }
  }

  #[test]
  fn origin_planes_are_translucent_and_axes_opaque() {
    let c = ViewportColors::from_palette(&palette(true, ACCENT));
    assert!(c.planes.iter().all(|p| p[3] > 0.0 && p[3] < 0.3));
    assert!(c.axes.iter().all(|a| a[3] == 1.0));
  }

  #[test]
  fn the_hover_colour_is_a_lighter_accent() {
    for dark in [true, false] {
      let c = ViewportColors::from_palette(&palette(dark, ACCENT));
      assert!(c.hover[0] > c.selection[0] && c.hover[1] > c.selection[1] && c.hover[2] >= c.selection[2]);
      assert_eq!(c.hover[3], 1.0);
    }
  }

  #[test]
  fn mixing_is_clamped_and_linear() {
    assert_eq!(mix([0.0; 4], [1.0; 4], 0.5), [0.5; 4]);
    assert_eq!(mix([0.0; 4], [1.0; 4], 7.0), [1.0; 4]);
  }
}
