//! Viewport colour palette derived from the light/dark setting and the accent colour.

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

/// Palette for the current state of the style manager.
pub fn current_palette(manager: &adw::StyleManager) -> Palette {
  let accent = manager.accent_color_rgba();
  palette(
    manager.is_dark(),
    [accent.red(), accent.green(), accent.blue(), accent.alpha()],
  )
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
