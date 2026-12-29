//! Input for the sketch tools: palette buttons pressed as widgets, keys through the viewport's key controllers and
//! pointer events at pixels projected from sketch coordinates (the tool's own event entry; the real gesture needs a
//! `GdkEvent` for the button number, which cannot be made here).

use adw::prelude::*;
use gtk::gdk::Key;

use super::audit::Audit;
use super::widgets::{button_labelled, button_with_icon, press, press_named, type_char, visible_with_class};
use crate::smoke::sleep;
use crate::tools::event::{Modifiers, PointerPhase, ToolEvent};

pub type Uv = (f64, f64);

/// The icon name of a sketch palette button.
pub fn icon_of(id: &str) -> String {
  format!("daidalos-sketch-{id}-symbolic")
}

/// Presses the palette button `id` (found by its icon, in the bar or in one of its popovers).
pub fn palette(audit: &Audit, id: &str) -> bool {
  button_with_icon(&audit.window, &icon_of(id)).is_some_and(|button| press(&button))
}

/// Whether the palette toggle `id` is on (`None` when there is no such button).
pub fn toggled(audit: &Audit, id: &str) -> Option<bool> {
  button_with_icon(&audit.window, &icon_of(id)).map(|button| {
    button
      .downcast_ref::<gtk::ToggleButton>()
      .is_some_and(gtk::ToggleButton::is_active)
  })
}

/// Presses a button by its visible label (the plane buttons, Finish Sketch, OK).
pub fn labelled(audit: &Audit, label: &str) -> bool {
  button_labelled(&audit.window, label).is_some_and(|button| press(&button))
}

pub fn escape(audit: &Audit) -> bool {
  press_named(&audit.window, Key::Escape)
}

pub fn enter(audit: &Audit) -> bool {
  press_named(&audit.window, Key::Return)
}

pub fn typed(audit: &Audit, text: &str) {
  text.chars().for_each(|ch| {
    type_char(&audit.window, ch);
  });
}

pub fn pointer(audit: &Audit, phase: PointerPhase, button: u32, uv: Uv) {
  let (tools, viewport) = (audit.probe.tools(), audit.probe.viewport());
  let Some(frame) = tools.sketch_frame() else {
    return;
  };
  let at = viewport
    .project(frame.to_world(uv.0, uv.1).as_vec3())
    .unwrap_or_default();
  let ray = viewport.camera().ray(at);
  tools.dispatch(&ToolEvent::Pointer {
    phase,
    button,
    clicks: 1,
    at,
    sketch: frame.intersect(ray.origin, ray.direction),
    dragged: false,
    modifiers: Modifiers::default(),
  });
}

pub fn click(audit: &Audit, uv: Uv) {
  pointer(audit, PointerPhase::Move, 0, uv);
  pointer(audit, PointerPhase::Press, 1, uv);
  pointer(audit, PointerPhase::Release, 1, uv);
}

/// The text of the visible hint line.
pub fn hint(audit: &Audit) -> Option<String> {
  visible_with_class(&audit.window, "daidalos-hint")
    .and_then(|hint| hint.downcast::<gtk::Label>().ok())
    .map(|label| label.text().to_string())
}

/// The text of the sketch status line (degrees of freedom).
pub fn status(audit: &Audit) -> String {
  audit
    .probe
    .tools()
    .status()
    .map(|status| status.text)
    .unwrap_or_default()
}

/// Waits for the rebuild that an edit starts to finish.
pub async fn idle(audit: &Audit) {
  let session = audit.probe.session();
  crate::smoke_panels::wait_for(|| !session.is_rebuilding()).await;
  sleep(50).await;
}
