//! The thumbnail of the project file (T-53, AC-6.2): the viewport as a small PNG.

use gtk::prelude::*;

/// The longest side of the thumbnail in pixels.
pub const MAX_SIDE: u32 = 256;

/// The size of a thumbnail for an area of `width` x `height`: the longer side is [`MAX_SIDE`] (never enlarged), the
/// aspect ratio is kept, no side is below 1. `None` for an empty area.
pub fn fit(width: u32, height: u32) -> Option<(u32, u32)> {
  if width == 0 || height == 0 {
    return None;
  }
  let longest = width.max(height);
  if longest <= MAX_SIDE {
    return Some((width, height));
  }
  let scale = |side: u32| ((u64::from(side) * u64::from(MAX_SIDE)) / u64::from(longest)).max(1) as u32;
  Some((scale(width), scale(height)))
}

/// Renders `widget` (the 3D viewport) as a PNG of at most [`MAX_SIDE`] pixels per side, on the calling (main) thread.
/// `None` when the widget has no size yet or no renderer.
pub fn render(widget: &impl IsA<gtk::Widget>) -> Option<Vec<u8>> {
  let widget = widget.upcast_ref::<gtk::Widget>();
  let (width, height) = fit(
    u32::try_from(widget.width()).ok()?,
    u32::try_from(widget.height()).ok()?,
  )?;
  let snapshot = gtk::Snapshot::new();
  gtk::WidgetPaintable::new(Some(widget)).snapshot(&snapshot, f64::from(width), f64::from(height));
  let node = snapshot.to_node()?;
  let renderer = widget.native()?.renderer()?;
  let bounds = gtk::graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
  let png = renderer.render_texture(node, Some(&bounds)).save_to_png_bytes();
  Some(png.to_vec())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_longer_side_is_at_most_256_and_the_aspect_is_kept() {
    assert_eq!(fit(1024, 512), Some((256, 128)));
    assert_eq!(fit(512, 1024), Some((128, 256)));
    assert_eq!(fit(200, 100), Some((200, 100)), "a small area is not enlarged");
    assert_eq!(fit(4000, 3), Some((256, 1)), "no side becomes zero");
  }

  #[test]
  fn an_empty_area_has_no_thumbnail() {
    assert_eq!(fit(0, 100), None);
    assert_eq!(fit(100, 0), None);
  }
}
