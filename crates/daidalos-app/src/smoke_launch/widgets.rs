//! Finding and operating widgets of the launched window from its widget tree only (the audit holds no widget).

use adw::prelude::*;
use gtk::glib::translate::IntoGlib;

/// Every widget below `root` (and `root` itself), parents before children. Popovers of menu buttons are children too.
pub fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
  let mut found = vec![root.clone()];
  let mut child = root.first_child();
  while let Some(widget) = child {
    found.extend(descendants(&widget));
    child = widget.next_sibling();
  }
  found
}

/// The widgets below `root` of type `T`.
pub fn all_of<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>) -> Vec<T> {
  descendants(root.upcast_ref())
    .into_iter()
    .filter_map(|widget| widget.downcast::<T>().ok())
    .collect()
}

/// The first visible widget with the CSS class `class` below `root`.
pub fn visible_with_class(root: &impl IsA<gtk::Widget>, class: &str) -> Option<gtk::Widget> {
  descendants(root.upcast_ref())
    .into_iter()
    .find(|widget| widget.is_visible() && widget.has_css_class(class))
}

/// A label text without the mnemonic underscores.
fn plain(label: &str) -> String {
  label.replace('_', "")
}

/// The button below `root` whose label (without mnemonics) is `label`.
pub fn button_labelled(root: &impl IsA<gtk::Widget>, label: &str) -> Option<gtk::Button> {
  all_of::<gtk::Button>(root)
    .into_iter()
    .find(|button| button.label().is_some_and(|text| plain(&text) == label))
}

/// The button below `root` that shows the icon `icon`.
pub fn button_with_icon(root: &impl IsA<gtk::Widget>, icon: &str) -> Option<gtk::Button> {
  all_of::<gtk::Button>(root)
    .into_iter()
    .find(|button| button.icon_name().is_some_and(|name| name == icon))
}

/// A header button or menu button by its tooltip.
pub fn header_widget(root: &impl IsA<gtk::Widget>, tip: &str) -> Option<gtk::Widget> {
  descendants(root.upcast_ref()).into_iter().find(|widget| {
    (widget.is::<gtk::Button>() || widget.is::<gtk::MenuButton>() || widget.is::<gtk::ToggleButton>())
      && widget
        .tooltip_text()
        .is_some_and(|text| text == tip || text.starts_with(&format!("{tip} (")))
  })
}

/// Opens the popover that holds `widget` (a person opens the menu button first), so the widget becomes visible.
pub fn reveal(widget: &impl IsA<gtk::Widget>) {
  let Some(popover) = widget
    .ancestor(gtk::Popover::static_type())
    .and_downcast::<gtk::Popover>()
  else {
    return;
  };
  if !popover.is_visible() {
    popover.popup();
  }
}

/// Clicks a button the way the pointer does: it must be visible and enabled, else nothing happens (`false`).
pub fn press(button: &impl IsA<gtk::Widget>) -> bool {
  let widget = button.upcast_ref::<gtk::Widget>();
  reveal(widget);
  if !(widget.is_visible() && widget.is_sensitive()) {
    return false;
  }
  // A toggle button is a button: its click toggles it and runs its action, as a pointer click does.
  match widget.downcast_ref::<gtk::Button>() {
    Some(button) => {
      button.emit_clicked();
      true
    }
    None => false,
  }
}

/// Presses `key` on the capture-phase key controllers below `root` (the viewport's tool keys); true when one used it.
pub fn press_key(root: &impl IsA<gtk::Widget>, keyval: u32, state: gtk::gdk::ModifierType) -> bool {
  let mut used = false;
  for widget in descendants(root.upcast_ref()) {
    let controllers = widget.observe_controllers();
    for index in 0..controllers.n_items() {
      let Some(controller) = controllers
        .item(index)
        .and_then(|object| object.downcast::<gtk::EventControllerKey>().ok())
      else {
        continue;
      };
      if controller.propagation_phase() == gtk::PropagationPhase::Capture {
        used |= controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &state]);
      }
    }
  }
  used
}

/// Presses `keyval` on every key controller of `widget` itself, whatever its phase (the viewport's own keys).
pub fn press_key_on(widget: &impl IsA<gtk::Widget>, keyval: u32, state: gtk::gdk::ModifierType) -> bool {
  let controllers = widget.observe_controllers();
  let mut used = false;
  for index in 0..controllers.n_items() {
    if let Some(controller) = controllers
      .item(index)
      .and_then(|object| object.downcast::<gtk::EventControllerKey>().ok())
    {
      used |= controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &state]);
    }
  }
  used
}

/// Scrolls on every scroll controller below `root`; true when one used it.
pub fn scroll(root: &impl IsA<gtk::Widget>, dx: f64, dy: f64) -> bool {
  let mut used = false;
  for widget in descendants(root.upcast_ref()) {
    let controllers = widget.observe_controllers();
    for index in 0..controllers.n_items() {
      if let Some(controller) = controllers
        .item(index)
        .and_then(|object| object.downcast::<gtk::EventControllerScroll>().ok())
      {
        used |= controller.emit_by_name::<bool>("scroll", &[&dx, &dy]);
      }
    }
  }
  used
}

/// Types a character through the key controllers (a tool shortcut such as `L` for the line).
pub fn type_char(root: &impl IsA<gtk::Widget>, ch: char) -> bool {
  press_key(
    root,
    gtk::gdk::unicode_to_keyval(ch as u32),
    gtk::gdk::ModifierType::empty(),
  )
}

/// Presses a named key (Escape, Return).
pub fn press_named(root: &impl IsA<gtk::Widget>, key: gtk::gdk::Key) -> bool {
  press_key(root, key.into_glib(), gtk::gdk::ModifierType::empty())
}
