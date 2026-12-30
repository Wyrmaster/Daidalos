//! Panel colours and the rebuild status (the browser, properties panels and timeline have their own modules).

use crate::session::Session;
use crate::style::{self, Palette};
use adw::prelude::*;
use daidalos_model::rebuild::Progress;
use gtk::glib;
use std::rc::Rc;

use crate::viewport::widget::{BANNER_CLASS, VIEWPORT_CLASS};
/// Both side panels use the same libadwaita sidebar tone.
const SIDEBAR_CLASS: &str = "daidalos-sidebar";

/// Colours of the viewport area before its first frame and of the side panels, from the palette.
pub struct PanelStyle {
  provider: gtk::CssProvider,
}

/// The chips of the timeline and the rollback marker.
const TIMELINE_CSS: &str = ".daidalos-step { padding: 4px 10px; border-radius: 8px; border: 1px solid transparent; \
   background-color: alpha(@window_fg_color, 0.07); } \
   .daidalos-step:hover { background-color: alpha(@window_fg_color, 0.13); } \
   .daidalos-step:focus-visible { outline: 2px solid @accent_color; outline-offset: -2px; } \
   .daidalos-step.selected { background-color: alpha(@accent_bg_color, 0.30); } \
   .daidalos-step.rolled-back { opacity: 0.45; } \
   .daidalos-step.suppressed label.name { text-decoration: line-through; opacity: 0.7; } \
   .daidalos-step.failed { border-color: @error_color; background-color: alpha(@error_bg_color, 0.18); } \
   .daidalos-step.drop-ok { border-color: @accent_color; } \
   .daidalos-step.drop-blocked { border-color: @error_color; opacity: 0.6; } \
   .daidalos-marker { min-width: 8px; padding: 0 5px; margin: 0 1px; border-radius: 6px; background-clip: content-box; \
   background-color: @accent_bg_color; }";

/// CSS that paints the viewport area with the palette background and the panels with the sidebar tone.
pub fn viewport_css(palette: &Palette) -> String {
  let [r, g, b, _] = palette.background.map(|channel| (channel * 255.0).round() as u8);
  let [ink_r, ink_g, ink_b, _] = palette.edge.map(|channel| (channel * 255.0).round() as u8);
  format!(
    ".{VIEWPORT_CLASS} {{ background-color: rgb({r}, {g}, {b}); }} \
     .{BANNER_CLASS}, .{BANNER_CLASS} * {{ color: rgb({ink_r}, {ink_g}, {ink_b}); }} .{SIDEBAR_CLASS} {{ background-color: @sidebar_bg_color; }} \
     .daidalos-measure {{ background-color: @popover_bg_color; box-shadow: 0 1px 6px rgba(0, 0, 0, 0.35); }} \
     .osd.daidalos-hint {{ opacity: 1; background-color: rgb(28, 28, 32); color: #ffffff; padding: 6px 16px; border-radius: 14px; box-shadow: 0 1px 6px rgba(0, 0, 0, 0.45); }} \
     .osd.daidalos-palette, .osd.daidalos-edit-bar {{ background-color: rgba(28, 28, 32, 0.88); color: #ffffff; border-radius: 12px; padding: 4px; }} \
     .osd.daidalos-status {{ opacity: 1; background-color: rgba(28, 28, 32, 0.92); color: #ffffff; padding: 4px 16px; border-radius: 14px; box-shadow: 0 1px 6px rgba(0, 0, 0, 0.45); }} \
     .osd.daidalos-status.success {{ background-color: rgb(22, 104, 48); }} \
     .osd.daidalos-status.warning {{ background-color: rgb(150, 88, 0); }} \
     .osd.daidalos-status.error {{ background-color: rgb(170, 32, 32); }} \
     .daidalos-drop {{ background-color: alpha(@accent_bg_color, 0.3); }} \
     {TIMELINE_CSS}"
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

/// The text of the rebuild status: which step the rebuild is at.
pub fn rebuild_text(progress: Option<Progress>) -> String {
  match progress {
    Some(progress) => format!("Rebuilding step {} of {}", progress.current, progress.total),
    None => "Rebuilding".to_string(),
  }
}

/// The status line of a rebuild: running (spinner, step, Cancel), or cancelled (message and Retry); hidden otherwise.
pub fn rebuild_status(session: &Rc<Session>) -> gtk::Box {
  let status = gtk::Box::new(gtk::Orientation::Horizontal, 8);
  status.set_margin_end(12);
  status.set_visible(false);
  let spinner = gtk::Spinner::new();
  spinner.start();
  let label = gtk::Label::new(None);
  label.add_css_class("dim-label");
  let cancel = gtk::Button::with_label("Cancel");
  let retry = gtk::Button::with_label("Retry");
  for button in [&cancel, &retry] {
    button.add_css_class("flat");
  }
  cancel.connect_clicked(glib::clone!(
    #[weak]
    session,
    move |_| session.cancel_rebuild()
  ));
  retry.connect_clicked(glib::clone!(
    #[weak]
    session,
    move |_| session.retry()
  ));
  for child in [
    spinner.upcast_ref::<gtk::Widget>(),
    label.upcast_ref(),
    cancel.upcast_ref(),
    retry.upcast_ref(),
  ] {
    status.append(child);
  }
  let update = glib::clone!(
    #[weak]
    status,
    #[weak]
    label,
    move |session: &Session| {
      let (running, cancelled) = (session.is_rebuilding(), session.is_cancelled());
      status.set_visible(running || cancelled);
      spinner.set_visible(running);
      cancel.set_visible(running);
      retry.set_visible(cancelled);
      label.set_text(&if cancelled {
        "Rebuild cancelled: the model is out of date".to_string()
      } else {
        rebuild_text(session.progress())
      });
    }
  );
  session.connect(move |session, _| update(session));
  status
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_rebuild_status_names_the_step() {
    use daidalos_model::document::StepId;
    let progress = Progress {
      current: 3,
      total: 9,
      step: StepId(7),
    };
    assert_eq!(rebuild_text(Some(progress)), "Rebuilding step 3 of 9");
    assert_eq!(rebuild_text(None), "Rebuilding");
  }

  #[test]
  fn css_uses_the_palette_background() {
    let dark = style::palette(true, [0.2, 0.4, 0.8, 1.0]);
    let light = style::palette(false, [0.2, 0.4, 0.8, 1.0]);
    for (palette, ink) in [(&dark, "rgb(235, 235, 235)"), (&light, "rgb(26, 26, 26)")] {
      assert!(
        viewport_css(palette).contains(&format!("color: {ink};")),
        "the banner takes the work-area ink"
      );
    }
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
