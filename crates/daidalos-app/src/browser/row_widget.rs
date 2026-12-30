//! The widget of one row: expander arrow or icon, name (a label that becomes an entry while the row is renamed),
//! detail text, state badge and eye. One per visible row (the list view recycles them), so it stays light.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::glib;

use super::rows::{Badge, BadgeKind, Row};
use super::{Browser, Entry};
use crate::session::RowKey;

/// Indentation of an item below its group header, in pixels.
const INDENT: i32 = 18;

/// Deeper levels are listed at the indentation of this one, so a deep tree does not run out of the panel.
const MAX_INDENT_LEVELS: u8 = 12;

pub struct RowWidget {
  pub root: gtk::Box,
  arrow: gtk::Image,
  icon: gtk::Image,
  stack: gtk::Stack,
  label: gtk::Label,
  entry: gtk::Entry,
  detail: gtk::Label,
  badge: gtk::Image,
  eye: gtk::Button,
  error: gtk::Label,
  top: gtk::Box,
  current: Rc<RefCell<Option<Entry>>>,
}

fn small_image() -> gtk::Image {
  let image = gtk::Image::new();
  image.set_pixel_size(16);
  image
}

fn dim_label() -> gtk::Label {
  let label = gtk::Label::new(None);
  label.add_css_class("dim-label");
  label.add_css_class("caption");
  label.set_ellipsize(gtk::pango::EllipsizeMode::End);
  label.set_max_width_chars(18);
  label
}

fn name_stack(label: &gtk::Label, entry: &gtk::Entry) -> gtk::Stack {
  label.set_xalign(0.0);
  label.set_hexpand(true);
  label.set_ellipsize(gtk::pango::EllipsizeMode::End);
  entry.set_hexpand(true);
  let stack = gtk::Stack::new();
  stack.set_hexpand(true);
  stack.add_named(label, Some("label"));
  stack.add_named(entry, Some("entry"));
  stack
}

fn eye_button() -> gtk::Button {
  let eye = gtk::Button::from_icon_name("view-reveal-symbolic");
  eye.add_css_class("flat");
  eye.add_css_class("circular");
  eye.set_valign(gtk::Align::Center);
  eye
}

fn error_label() -> gtk::Label {
  let error = gtk::Label::new(None);
  error.add_css_class("error");
  error.add_css_class("caption");
  error.set_xalign(0.0);
  error.set_wrap(true);
  error.set_visible(false);
  error
}

impl RowWidget {
  pub fn new(browser: &Weak<Browser>) -> Rc<Self> {
    let (label, entry) = (gtk::Label::new(None), gtk::Entry::new());
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let widget = Rc::new(Self {
      stack: name_stack(&label, &entry),
      label,
      entry,
      arrow: small_image(),
      icon: small_image(),
      detail: dim_label(),
      badge: small_image(),
      eye: eye_button(),
      error: error_label(),
      top,
      root,
      current: Rc::default(),
    });
    widget.assemble();
    widget.connect(browser);
    widget
  }

  fn assemble(&self) {
    for child in [
      self.arrow.upcast_ref::<gtk::Widget>(),
      self.icon.upcast_ref(),
      self.stack.upcast_ref(),
      self.detail.upcast_ref(),
      self.badge.upcast_ref(),
      self.eye.upcast_ref(),
    ] {
      self.top.append(child);
    }
    self.top.set_margin_start(6);
    self.top.set_margin_end(4);
    self.top.set_margin_top(2);
    self.top.set_margin_bottom(2);
    self.error.set_margin_start(30);
    self.root.append(&self.top);
    self.root.append(&self.error);
  }

  fn connect(self: &Rc<Self>, browser: &Weak<Browser>) {
    self.connect_eye(browser);
    self.connect_clicks(browser);
    self.connect_entry(browser);
    self.connect_arrow(browser);
    self.connect_drag(browser);
    self.connect_drop(browser);
  }

  /// A click on the arrow of a group of the owner opens or closes it.
  fn connect_arrow(&self, browser: &Weak<Browser>) {
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_PRIMARY);
    let (current, weak) = (Rc::clone(&self.current), browser.clone());
    click.connect_pressed(move |_, _, _, _| {
      if let (Some(key), Some(browser)) = (Self::key_of(&current), weak.upgrade()) {
        browser.arrow_pressed(&key);
      }
    });
    self.arrow.add_controller(click);
  }

  /// Dragging a row carries the picked rows (FR-24).
  fn connect_drag(&self, browser: &Weak<Browser>) {
    let source = gtk::DragSource::new();
    source.set_actions(super::groups::DRAG_ACTIONS);
    let (current, weak) = (Rc::clone(&self.current), browser.clone());
    source.connect_prepare(move |_, _, _| {
      let (key, browser) = (Self::key_of(&current)?, weak.upgrade()?);
      let text = browser.drag_payload(&key)?;
      Some(gtk::gdk::ContentProvider::for_value(&text.to_value()))
    });
    self.root.add_controller(source);
  }

  fn hint(current: &RefCell<Option<Entry>>, browser: &Weak<Browser>, on: bool) {
    if let (Some(key), Some(browser)) = (Self::key_of(current), browser.upgrade())
      && (!on || browser.takes_drops(&key))
    {
      browser.hint_drop(&key, on);
    }
  }

  /// A row takes what a drag of rows carries; the row shows a hint while one is over it.
  fn connect_drop(&self, browser: &Weak<Browser>) {
    let target = gtk::DropTarget::new(glib::types::Type::STRING, super::groups::DRAG_ACTIONS);
    let (current, weak) = (Rc::clone(&self.current), browser.clone());
    target.connect_drop(move |_, value, _, _| {
      let (Some(key), Some(browser)) = (Self::key_of(&current), weak.upgrade()) else {
        return false;
      };
      super::groups::drop_value(value).is_some_and(|text| browser.dropped(&key, &text))
    });
    let (current, weak) = (Rc::clone(&self.current), browser.clone());
    target.connect_enter(move |_, _, _| {
      Self::hint(&current, &weak, true);
      super::groups::DRAG_ACTIONS
    });
    let (current, weak) = (Rc::clone(&self.current), browser.clone());
    target.connect_leave(move |_| Self::hint(&current, &weak, false));
    self.root.add_controller(target);
  }

  fn key_of(current: &RefCell<Option<Entry>>) -> Option<RowKey> {
    current.borrow().as_ref().map(|entry| entry.row.key.clone())
  }

  fn connect_eye(&self, browser: &Weak<Browser>) {
    let (current, browser) = (Rc::clone(&self.current), browser.clone());
    self.eye.connect_clicked(move |_| {
      if let (Some(key), Some(browser)) = (Self::key_of(&current), browser.upgrade()) {
        browser.toggle_eye(&key);
      }
    });
  }

  fn connect_clicks(&self, browser: &Weak<Browser>) {
    let primary = gtk::GestureClick::new();
    primary.set_button(gtk::gdk::BUTTON_PRIMARY);
    let (current, weak) = (Rc::clone(&self.current), browser.clone());
    primary.connect_pressed(move |_, presses, _, _| {
      if let (Some(key), Some(browser)) = (Self::key_of(&current), weak.upgrade()) {
        browser.row_pressed(&key, presses);
      }
    });
    self.root.add_controller(primary);
    let secondary = gtk::GestureClick::new();
    secondary.set_button(gtk::gdk::BUTTON_SECONDARY);
    let (current, weak, root) = (Rc::clone(&self.current), browser.clone(), self.root.clone());
    secondary.connect_pressed(move |_, _, x, y| {
      if let (Some(key), Some(browser)) = (Self::key_of(&current), weak.upgrade()) {
        browser.show_menu(&key, &root, x, y);
      }
    });
    self.root.add_controller(secondary);
  }

  fn on_changed(&self, browser: &Browser, text: &str) {
    if let Some(error) = Self::key_of(&self.current).and_then(|key| browser.edit_changed(&key, text)) {
      self.show_error(error.as_deref());
    }
  }

  fn connect_entry(self: &Rc<Self>, browser: &Weak<Browser>) {
    let (this, weak) = (Rc::downgrade(self), browser.clone());
    self.entry.connect_changed(move |entry| {
      if let (Some(this), Some(browser)) = (this.upgrade(), weak.upgrade()) {
        this.on_changed(&browser, entry.text().as_str());
      }
    });
    let weak = browser.clone();
    self.entry.connect_activate(move |_| {
      if let Some(browser) = weak.upgrade() {
        browser.commit_rename();
      }
    });
    let keys = gtk::EventControllerKey::new();
    let weak = browser.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
      let cancel = key == gtk::gdk::Key::Escape;
      if let (true, Some(browser)) = (cancel, weak.upgrade()) {
        browser.cancel_rename();
      }
      if cancel {
        glib::Propagation::Stop
      } else {
        glib::Propagation::Proceed
      }
    });
    self.entry.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    let weak = browser.clone();
    focus.connect_leave(move |_| {
      if let Some(browser) = weak.upgrade() {
        browser.focus_left_rename();
      }
    });
    self.entry.add_controller(focus);
  }

  /// Shows an entry.
  pub fn bind(&self, entry: &Entry) {
    *self.current.borrow_mut() = Some(entry.clone());
    let row = &entry.row;
    self
      .top
      .set_margin_start(6 + i32::from(row.depth.min(MAX_INDENT_LEVELS)) * INDENT);
    self.root.remove_css_class("daidalos-drop");
    self.show_head(row);
    self.show_state(row);
    self.show_edit(entry);
  }

  fn show_head(&self, row: &Row) {
    let header = matches!(row.key, RowKey::Group(_));
    self.arrow.set_visible(row.expanded.is_some());
    if let Some(expanded) = row.expanded {
      self.arrow.set_icon_name(Some(if expanded {
        "pan-down-symbolic"
      } else {
        "pan-end-symbolic"
      }));
    }
    self.icon.set_icon_name(Some(row.icon));
    self.label.set_text(&row.title);
    if header {
      self.label.add_css_class("heading");
    } else {
      self.label.remove_css_class("heading");
    }
    self.detail.set_text(row.detail.as_deref().unwrap_or(""));
    self.detail.set_visible(row.detail.is_some());
  }

  fn show_state(&self, row: &Row) {
    match &row.badge {
      Some(badge) => self.show_badge(badge),
      None => self.badge.set_visible(false),
    }
    self.eye.set_visible(row.eye.is_some());
    let visible = row.eye.unwrap_or(true);
    self.eye.set_icon_name(if visible {
      "view-reveal-symbolic"
    } else {
      "view-conceal-symbolic"
    });
    let action = format!("{} {}", if visible { "Hide" } else { "Show" }, row.title);
    self.eye.set_tooltip_text(Some(&action));
    self.eye.update_property(&[gtk::accessible::Property::Label(&action)]);
    if visible {
      self.label.remove_css_class("dim-label");
    } else {
      self.label.add_css_class("dim-label");
    }
  }

  fn show_badge(&self, badge: &Badge) {
    self.badge.set_visible(true);
    self.badge.set_icon_name(Some(badge.kind.icon()));
    self.badge.set_tooltip_text(Some(&badge.message));
    for kind in [BadgeKind::Error, BadgeKind::Stale, BadgeKind::Suppressed] {
      self.badge.remove_css_class(kind.css_class());
    }
    self.badge.add_css_class(badge.kind.css_class());
  }

  fn show_edit(&self, entry: &Entry) {
    let Some(edit) = &entry.edit else {
      self.stack.set_visible_child_name("label");
      self.error.set_visible(false);
      self.entry.remove_css_class("error");
      return;
    };
    let fresh = self.stack.visible_child_name().as_deref() != Some("entry");
    self.stack.set_visible_child_name("entry");
    if self.entry.text().as_str() != edit.text {
      self.entry.set_text(&edit.text);
    }
    self.show_error(edit.error.as_deref());
    if fresh {
      let field = self.entry.clone();
      glib::idle_add_local_once(move || {
        field.grab_focus();
        field.select_region(0, -1);
      });
    }
  }

  /// Shows or clears the message under the name field.
  pub fn show_error(&self, message: Option<&str>) {
    self.error.set_visible(message.is_some());
    self.error.set_text(message.unwrap_or(""));
    if message.is_some() {
      self.entry.add_css_class("error");
    } else {
      self.entry.remove_css_class("error");
    }
  }

  /// The row this widget shows now.
  pub fn key(&self) -> Option<RowKey> {
    Self::key_of(&self.current)
  }

  /// What the widget shows now: the name and the icon of the eye (none when the row has no eye).
  pub fn shown(&self) -> (String, Option<String>) {
    let eye = self
      .eye
      .is_visible()
      .then(|| self.eye.icon_name().map(|name| name.to_string()))
      .flatten();
    (self.label.text().to_string(), eye)
  }

  /// Forgets the row (the list item is recycled or gone).
  pub fn unbind(&self) {
    self.root.remove_css_class("daidalos-drop");
    *self.current.borrow_mut() = None;
  }
}
