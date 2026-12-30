//! Helpers shared by unit tests.

use crate::style::Rgba;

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

/// WCAG contrast ratio of two colours.
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
  let (x, y) = (luminance(a), luminance(b));
  (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
