//! Panel contents: panel colours, browser and properties placeholders, timeline bar.

use crate::style::{self, Palette};
use adw::prelude::*;

use crate::viewport::widget::VIEWPORT_CLASS;
/// Both side panels use the same libadwaita sidebar tone.
const SIDEBAR_CLASS: &str = "daidalos-sidebar";

/// Colours of the viewport area before its first frame and of the side panels, from the palette.
pub struct PanelStyle {
  provider: gtk::CssProvider,
}

/// CSS that paints the viewport area with the palette background and the panels with the sidebar tone.
pub fn viewport_css(palette: &Palette) -> String {
  let [r, g, b, _] = palette.background.map(|channel| (channel * 255.0).round() as u8);
  format!(
    ".{VIEWPORT_CLASS} {{ background-color: rgb({r}, {g}, {b}); }} .{SIDEBAR_CLASS} {{ background-color: @sidebar_bg_color; }}"
  )
}

impl PanelStyle {
  pub fn new() -> Self {
    let style = Self {
      provider: gtk::CssProvider::new(),
    };
    style.apply(&style::current_palette(&adw::StyleManager::default()));
    style
  }

  /// Registers the colour provider for the display; called once the display exists.
  pub fn install(&self) {
    if let Some(display) = gtk::gdk::Display::default() {
      gtk::style_context_add_provider_for_display(&display, &self.provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
  }

  pub fn apply(&self, palette: &Palette) {
    self.provider.load_from_string(&viewport_css(palette));
  }
}

impl Default for PanelStyle {
  fn default() -> Self {
    Self::new()
  }
}

fn empty_panel(icon: &str, title: &str, description: &str) -> gtk::Widget {
  let page = adw::StatusPage::builder()
    .icon_name(icon)
    .title(title)
    .description(description)
    .build();
  page.add_css_class("compact");
  let scrolled = gtk::ScrolledWindow::builder()
    .hscrollbar_policy(gtk::PolicyType::Never)
    .child(&page)
    .build();
  scrolled.add_css_class(SIDEBAR_CLASS);
  scrolled.upcast()
}

/// Left panel: bodies, sketches, parameters (T-32).
pub fn browser_placeholder() -> gtk::Widget {
  empty_panel(
    "view-list-symbolic",
    "No Bodies Yet",
    "Bodies, sketches and parameters will be listed here.",
  )
}

/// Right panel: properties of the selection (T-32).
pub fn properties_placeholder() -> gtk::Widget {
  empty_panel(
    "document-properties-symbolic",
    "Nothing Selected",
    "Select something to see its properties.",
  )
}

/// Bottom bar for the timeline (T-34 onward).
pub fn timeline_placeholder() -> gtk::Widget {
  let label = gtk::Label::new(Some("Timeline"));
  label.add_css_class("dim-label");
  let bar = gtk::CenterBox::new();
  bar.set_center_widget(Some(&label));
  bar.set_height_request(56);
  bar.add_css_class("toolbar");
  let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
  container.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
  container.append(&bar);
  container.upcast()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn css_uses_the_palette_background() {
    let dark = style::palette(true, [0.2, 0.4, 0.8, 1.0]);
    assert!(viewport_css(&dark).starts_with(".daidalos-viewport { background-color: rgb(36, 36, 36); }"));
  }

  #[test]
  fn css_differs_between_light_and_dark() {
    let accent = [0.2, 0.4, 0.8, 1.0];
    assert_ne!(
      viewport_css(&style::palette(true, accent)),
      viewport_css(&style::palette(false, accent))
    );
  }
}
