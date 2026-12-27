//! The face labels of the view cube as a texture atlas (3 x 2 cells), drawn with cairo so the text uses the system font.

use gtk::cairo;

use super::cube_mesh::{FACES, Face};

/// Size of one label cell and of the atlas in pixels.
pub const CELL: i32 = 128;
pub const ATLAS_WIDTH: i32 = CELL * 3;
pub const ATLAS_HEIGHT: i32 = CELL * 2;

/// The atlas as one byte per pixel (coverage), `ATLAS_WIDTH * ATLAS_HEIGHT` bytes, rows from the top.
pub fn render_atlas() -> Result<Vec<u8>, String> {
  let mut surface =
    cairo::ImageSurface::create(cairo::Format::A8, ATLAS_WIDTH, ATLAS_HEIGHT).map_err(|e| e.to_string())?;
  draw_labels(&surface).map_err(|e| e.to_string())?;
  let stride = surface.stride() as usize;
  let data = surface.data().map_err(|e| e.to_string())?;
  let width = ATLAS_WIDTH as usize;
  Ok(
    (0..ATLAS_HEIGHT as usize)
      .flat_map(|row| data[row * stride..row * stride + width].to_vec())
      .collect(),
  )
}

fn draw_labels(surface: &cairo::ImageSurface) -> Result<(), cairo::Error> {
  let context = cairo::Context::new(surface)?;
  context.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
  context.set_font_size(24.0);
  context.set_source_rgba(1.0, 1.0, 1.0, 1.0);
  for (cell, Face { name, .. }) in FACES.iter().enumerate() {
    let extents = context.text_extents(name)?;
    let (column, row) = ((cell % 3) as f64, (cell / 3) as f64);
    let x = column * f64::from(CELL) + (f64::from(CELL) - extents.width()) / 2.0 - extents.x_bearing();
    let y = row * f64::from(CELL) + (f64::from(CELL) - extents.height()) / 2.0 - extents.y_bearing();
    context.move_to(x, y);
    context.show_text(name)?;
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_cell_holds_some_text_and_the_corners_stay_empty() {
    let atlas = render_atlas().unwrap();
    assert_eq!(atlas.len(), (ATLAS_WIDTH * ATLAS_HEIGHT) as usize);
    for cell in 0..6 {
      let (column, row) = ((cell % 3) * CELL, (cell / 3) * CELL);
      let mut inked = 0;
      for y in row..row + CELL {
        for x in column..column + CELL {
          inked += usize::from(atlas[(y * ATLAS_WIDTH + x) as usize] > 128);
        }
      }
      assert!(inked > 100, "cell {cell} has {inked} inked pixels");
      assert_eq!(atlas[(row * ATLAS_WIDTH + column) as usize], 0);
    }
  }
}
