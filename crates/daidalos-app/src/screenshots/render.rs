//! Renders the application's own window to PNG bytes (never the screen, see the module text of `mod.rs`).

use super::{Area, Shot, WINDOW_SIZE};
use crate::smoke::sleep;
use crate::smoke_panels::wait_for;
use crate::window::Shell;
use adw::prelude::*;
use gtk::graphene::Rect;

/// Lets the frame clock draw what the last step changed (the 3D view is a GL area that draws on its own schedule).
pub async fn settle() {
  crate::toasts::dismiss_all();
  sleep(1500).await;
}

/// Fixes the window size and the colour scheme (light) so the images do not depend on the user's desktop.
pub async fn prepare(shell: &Shell) -> Result<(), String> {
  adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
  let sized = wait_for(|| content_size(shell) == WINDOW_SIZE).await;
  if !sized {
    let (width, height) = content_size(shell);
    return Err(format!(
      "the window content is {width}x{height}, not {}x{} (the window was made to ask for it)",
      WINDOW_SIZE.0, WINDOW_SIZE.1
    ));
  }
  let light = wait_for(|| !adw::StyleManager::default().is_dark()).await;
  light
    .then_some(())
    .ok_or_else(|| "the light colour scheme could not be set".to_string())
}

/// The size of the content of the window (what the images show; a shadow around the window is not in it).
fn content_size(shell: &Shell) -> (i32, i32) {
  shell
    .window
    .content()
    .map_or((0, 0), |content| (content.width(), content.height()))
}

/// The size of the whole window: the content with the same margin (a shadow, if there is one) on every side; the window's
/// own size is not read because it is not reliable before a window manager has configured the window.
fn window_extent(shell: &Shell) -> (i32, i32) {
  let (width, height) = content_size(shell);
  let margin = shell
    .window
    .content()
    .and_then(|content| content.compute_bounds(&shell.window))
    .map_or((0.0, 0.0), |bounds| (bounds.x(), bounds.y()));
  (
    width + (margin.0 * 2.0).round() as i32,
    height + (margin.1 * 2.0).round() as i32,
  )
}

/// The part of the window to render, in window coordinates.
fn bounds(shell: &Shell, area: Area) -> Result<Rect, String> {
  let widget: Option<gtk::Widget> = match area {
    Area::Window => shell.window.content(),
    Area::Workspace => Some(shell.properties.clone().upcast()),
    Area::Browser => Some(shell.browser_panel.widget.clone().upcast()),
    Area::Timeline => Some(shell.timeline.widget.clone().upcast()),
    Area::Menu => None,
  };
  widget
    .and_then(|widget| widget.compute_bounds(&shell.window))
    .ok_or_else(|| format!("the area {area:?} has no place in the window"))
}

/// Renders `area` of the window through its renderer, at `scale`.
fn render(shell: &Shell, area: Area, scale: f64) -> Result<Vec<u8>, String> {
  if area == Area::Menu {
    return render_menu(shell, scale);
  }
  let bounds = bounds(shell, area)?;
  let extent = window_extent(shell);
  let snapshot = gtk::Snapshot::new();
  snapshot.scale(scale as f32, scale as f32);
  gtk::WidgetPaintable::new(Some(&shell.window)).snapshot(&snapshot, f64::from(extent.0), f64::from(extent.1));
  let node = snapshot.to_node().ok_or_else(|| {
    format!(
      "nothing to render (the window is {}x{}, mapped: {})",
      extent.0,
      extent.1,
      shell.window.is_mapped()
    )
  })?;
  let renderer = shell
    .window
    .native()
    .and_then(|native| native.renderer())
    .ok_or("the window has no renderer")?;
  let scaled = Rect::new(
    bounds.x() * scale as f32,
    bounds.y() * scale as f32,
    bounds.width() * scale as f32,
    bounds.height() * scale as f32,
  );
  super::png::from_texture(&renderer.render_texture(node, Some(&scaled)))
}

/// The popover of the Create/Edit menu button, if it is open.
fn create_popover(shell: &Shell) -> Option<gtk::Popover> {
  create_button(shell).and_then(|button| button.popover())
}

/// The Create button of the header bar (the first menu button with that tooltip below the window).
pub fn create_button(shell: &Shell) -> Option<gtk::MenuButton> {
  let mut found = None;
  let mut stack = vec![shell.window.clone().upcast::<gtk::Widget>()];
  while let Some(widget) = stack.pop() {
    if let Some(button) = widget.downcast_ref::<gtk::MenuButton>()
      && button.tooltip_text().as_deref() == Some("Create/Edit")
    {
      found = Some(button.clone());
      break;
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
      child = next.next_sibling();
      stack.push(next);
    }
  }
  found
}

/// Renders the open popover of the Create/Edit menu from its own widget tree (a popover is a surface of its own, the window's
/// paintable does not hold it).
fn render_menu(shell: &Shell, scale: f64) -> Result<Vec<u8>, String> {
  let popover = create_popover(shell).ok_or("the Create/Edit menu has no popover")?;
  let (width, height) = (popover.width(), popover.height());
  let snapshot = gtk::Snapshot::new();
  snapshot.scale(scale as f32, scale as f32);
  gtk::WidgetPaintable::new(Some(&popover)).snapshot(&snapshot, f64::from(width), f64::from(height));
  let node = snapshot
    .to_node()
    .ok_or_else(|| format!("nothing to render (the menu is {width}x{height})"))?;
  let renderer = shell
    .window
    .native()
    .and_then(|native| native.renderer())
    .ok_or("the window has no renderer")?;
  let size = Rect::new(0.0, 0.0, width as f32 * scale as f32, height as f32 * scale as f32);
  super::png::from_texture(&renderer.render_texture(node, Some(&size)))
}

/// Renders the area of `shot`; the window may not have a frame to show just after a dialog closed, so it tries again a few
/// times before it gives up.
async fn capture_once(shell: &Shell, shot: &Shot, scale: f64) -> Result<Vec<u8>, String> {
  let mut result = render(shell, shot.area, scale);
  for _ in 0..12 {
    if result.is_ok() {
      break;
    }
    shell.window.queue_draw();
    sleep(500).await;
    result = render(shell, shot.area, scale);
  }
  result
}

/// Renders `shot` at its scale; where another renderer or font makes the file larger than the budget, it takes smaller
/// steps down from that scale until the file fits (the image set committed from the CI image never needs this).
pub async fn capture(shell: &Shell, shot: &Shot) -> Result<Vec<u8>, String> {
  let mut scale = shot.scale;
  let mut result = capture_once(shell, shot, scale).await;
  for _ in 0..4 {
    match &result {
      Ok(png) if png.len() > super::MAX_IMAGE_BYTES => {
        scale *= 0.85;
        result = capture_once(shell, shot, scale).await;
      }
      _ => break,
    }
  }
  result
}
