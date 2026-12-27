//! Draws the constraint glyphs (T-36) with cairo: a small round plate with a symbol on it, about 16 px across. The symbols
//! are plain strokes, so they look the same in the light and the dark theme; the colour comes from the stroke.

use std::f64::consts::{PI, TAU};

use gtk::cairo::Context;

use super::overlay::GlyphKind;

/// The radius of the plate in pixels.
pub const PLATE: f64 = 8.5;

/// Radius of the symbol inside the plate.
const R: f64 = 5.0;

type Draw = fn(&Context, f64, f64);

fn line(cr: &Context, from: (f64, f64), to: (f64, f64)) {
  cr.move_to(from.0, from.1);
  cr.line_to(to.0, to.1);
  let _ = cr.stroke();
}

fn circle(cr: &Context, (x, y): (f64, f64), radius: f64, filled: bool) {
  cr.new_sub_path();
  cr.arc(x, y, radius, 0.0, TAU);
  let _ = if filled { cr.fill() } else { cr.stroke() };
}

fn coincident(cr: &Context, x: f64, y: f64) {
  circle(cr, (x, y), 2.4, true);
  circle(cr, (x, y), R, false);
}

fn letter(cr: &Context, (x, y): (f64, f64), text: &str) {
  cr.set_font_size(11.0);
  if let Ok(extents) = cr.text_extents(text) {
    cr.move_to(
      x - extents.width() / 2.0 - extents.x_bearing(),
      y - extents.height() / 2.0 - extents.y_bearing(),
    );
    let _ = cr.show_text(text);
  }
}

fn horizontal(cr: &Context, x: f64, y: f64) {
  letter(cr, (x, y), "H");
}

fn vertical(cr: &Context, x: f64, y: f64) {
  letter(cr, (x, y), "V");
}

fn parallel(cr: &Context, x: f64, y: f64) {
  line(cr, (x - 4.0, y + R), (x, y - R));
  line(cr, (x, y + R), (x + 4.0, y - R));
}

fn perpendicular(cr: &Context, x: f64, y: f64) {
  line(cr, (x, y - R), (x, y + R - 1.0));
  line(cr, (x - R, y + R - 1.0), (x + R, y + R - 1.0));
}

fn tangent(cr: &Context, x: f64, y: f64) {
  circle(cr, (x, y - 1.0), 3.2, false);
  line(cr, (x - R, y + 2.2), (x + R, y + 2.2));
}

fn equal(cr: &Context, x: f64, y: f64) {
  line(cr, (x - R, y - 2.0), (x + R, y - 2.0));
  line(cr, (x - R, y + 2.0), (x + R, y + 2.0));
}

fn concentric(cr: &Context, x: f64, y: f64) {
  circle(cr, (x, y), 2.0, false);
  circle(cr, (x, y), R, false);
}

fn midpoint(cr: &Context, x: f64, y: f64) {
  line(cr, (x - R, y + 3.0), (x + R, y + 3.0));
  cr.move_to(x, y - 4.0);
  cr.line_to(x - 3.0, y + 1.0);
  cr.line_to(x + 3.0, y + 1.0);
  cr.close_path();
  let _ = cr.fill();
}

fn symmetric(cr: &Context, x: f64, y: f64) {
  cr.set_dash(&[2.0, 1.5], 0.0);
  line(cr, (x, y - R), (x, y + R));
  cr.set_dash(&[], 0.0);
  circle(cr, (x - 3.4, y), 1.6, true);
  circle(cr, (x + 3.4, y), 1.6, true);
}

fn fix(cr: &Context, x: f64, y: f64) {
  cr.rectangle(x - 3.6, y - 0.5, 7.2, 5.2);
  let _ = cr.fill();
  cr.new_sub_path();
  cr.arc(x, y - 0.8, 2.6, PI, TAU);
  let _ = cr.stroke();
}

/// The symbols in the order of the variants of `GlyphKind`.
const SYMBOLS: [Draw; 11] = [
  coincident,
  horizontal,
  vertical,
  parallel,
  perpendicular,
  tangent,
  equal,
  concentric,
  midpoint,
  symmetric,
  fix,
];

/// Draws one glyph centred at (`x`, `y`): a plate in the `plate` colour with a ring and the symbol in `colour`.
pub fn draw(cr: &Context, kind: GlyphKind, (x, y): (f64, f64), (colour, plate): ([f64; 4], [f64; 4])) {
  let [pr, pg, pb, pa] = plate;
  cr.set_source_rgba(pr, pg, pb, pa);
  circle(cr, (x, y), PLATE, true);
  let [r, g, b, a] = colour;
  cr.set_source_rgba(r, g, b, a);
  cr.set_dash(&[], 0.0);
  cr.set_line_width(1.4);
  circle(cr, (x, y), PLATE, false);
  cr.set_line_width(1.3);
  SYMBOLS[kind as usize](cr, x, y);
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn there_is_one_symbol_per_glyph_in_the_order_of_the_variants() {
    assert_eq!(GlyphKind::Coincident as usize, 0);
    assert_eq!(GlyphKind::Fix as usize + 1, SYMBOLS.len());
  }
}
