//! The shortcut page of the settings window (FR-23, T-105): every shortcut of the table by group, with its action and its
//! keys. A click on a row (or Enter on it) waits for a key combination and sets it; Escape stops waiting, a modifier alone
//! is ignored, a combination another action has is refused with that action's name, and nothing changes. Each row can be
//! cleared or reset, and all of them at once.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use adw::prelude::*;

use crate::keymap::apply::{self, Held};
use crate::keymap::capture::{Capture, capture};
use crate::keymap::live;
use crate::keymap::table::Group;
use crate::settings::LayoutStore;

/// The title of the page.
pub const PAGE_TITLE: &str = "Keyboard shortcuts";

/// What a key button says while it waits for a combination.
pub const WAITING_TEXT: &str = "Press keys…";

/// What a key button says for a shortcut without keys.
pub const NONE_TEXT: &str = "None";

/// One row: the buttons of a shortcut.
struct Row {
  id: String,
  label: String,
  key: gtk::Button,
  clear: gtk::Button,
  reset: gtk::Button,
}

/// The shortcut that waits for a combination, and the guard that keeps the actions from taking the press.
struct Waiting {
  id: String,
  _held: Option<Held>,
}

pub struct ShortcutsPage {
  pub page: adw::NavigationPage,
  store: Rc<LayoutStore>,
  rows: RefCell<Vec<Row>>,
  message: gtk::Label,
  waiting: RefCell<Option<Waiting>>,
  me: Weak<ShortcutsPage>,
}

fn flat_icon_button(icon: &str, tip: &str) -> gtk::Button {
  let button = gtk::Button::from_icon_name(icon);
  button.add_css_class("flat");
  button.set_valign(gtk::Align::Center);
  button.set_tooltip_text(Some(tip));
  button.update_property(&[gtk::accessible::Property::Label(tip)]);
  button
}

impl ShortcutsPage {
  /// Builds the page; it stays in step with the keys in force.
  pub fn new(store: &Rc<LayoutStore>) -> Rc<Self> {
    let page = Rc::new_cyclic(|me| Self {
      page: adw::NavigationPage::builder().title(PAGE_TITLE).build(),
      store: Rc::clone(store),
      rows: RefCell::default(),
      message: gtk::Label::new(None),
      waiting: RefCell::default(),
      me: me.clone(),
    });
    page.build();
    let weak = Rc::downgrade(&page);
    live::on_change(move || {
      let Some(page) = weak.upgrade() else {
        return false;
      };
      page.refresh();
      true
    });
    page
  }

  fn build(self: &Rc<Self>) {
    self.message.add_css_class("error");
    self.message.set_xalign(0.0);
    self.message.set_wrap(true);
    self.message.set_visible(false);
    let top = adw::PreferencesGroup::new();
    top.set_description(Some(
      "Click a shortcut, then press the new keys. Escape stops, a key that another shortcut has is refused. \
       Escape, Enter, Tab and the keys of the timeline are fixed.",
    ));
    let reset_all = gtk::Button::with_label("Reset all");
    reset_all.set_valign(gtk::Align::Center);
    reset_all.set_tooltip_text(Some("Give every shortcut its default keys"));
    let weak = self.me.clone();
    reset_all.connect_clicked(move |_| {
      if let Some(page) = weak.upgrade() {
        page.edit(|keymap| {
          keymap.reset_all();
          Ok(())
        });
      }
    });
    top.set_header_suffix(Some(&reset_all));
    top.add(&self.message);
    let content = adw::PreferencesPage::new();
    content.add(&top);
    for group in Group::ALL {
      content.add(&self.group(group));
    }
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&content));
    self.page.set_child(Some(&view));
    self.refresh();
  }

  fn group(self: &Rc<Self>, group: Group) -> adw::PreferencesGroup {
    let widget = adw::PreferencesGroup::new();
    widget.set_title(group.title());
    let entries: Vec<(String, String)> = live::with(|keymap| {
      keymap
        .entries()
        .iter()
        .filter(|entry| entry.group == group)
        .map(|entry| (entry.id.clone(), entry.label.clone()))
        .collect()
    });
    for (id, label) in entries {
      let row = adw::ActionRow::new();
      row.set_title(&label);
      let made = self.row_buttons(&id, &label);
      for button in [&made.clear, &made.reset, &made.key] {
        row.add_suffix(button);
      }
      row.set_activatable_widget(Some(&made.key));
      widget.add(&row);
      self.rows.borrow_mut().push(made);
    }
    widget
  }

  fn row_buttons(self: &Rc<Self>, id: &str, label: &str) -> Row {
    let key = gtk::Button::with_label(NONE_TEXT);
    key.set_valign(gtk::Align::Center);
    key.set_tooltip_text(Some("Click, then press the new keys"));
    let weak = self.me.clone();
    let target = id.to_string();
    key.connect_clicked(move |_| {
      if let Some(page) = weak.upgrade() {
        page.start_waiting(&target);
      }
    });
    self.watch_keys(&key);
    let clear = flat_icon_button("edit-clear-symbolic", &format!("Clear the shortcut of {label}"));
    let weak = self.me.clone();
    let target = id.to_string();
    clear.connect_clicked(move |_| {
      if let Some(page) = weak.upgrade() {
        page.edit(|keymap| {
          keymap.clear(&target);
          Ok(())
        });
      }
    });
    let reset = flat_icon_button(
      "edit-undo-symbolic",
      &format!("Reset the shortcut of {label} to its default"),
    );
    let weak = self.me.clone();
    let target = id.to_string();
    reset.connect_clicked(move |_| {
      if let Some(page) = weak.upgrade() {
        page.edit(|keymap| keymap.reset(&target));
      }
    });
    Row {
      id: id.to_string(),
      label: label.to_string(),
      key,
      clear,
      reset,
    }
  }

  /// Reads the key presses of a key button while its shortcut waits, and stops waiting when the focus leaves.
  fn watch_keys(self: &Rc<Self>, key: &gtk::Button) {
    let controller = gtk::EventControllerKey::new();
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = self.me.clone();
    controller.connect_key_pressed(move |_, keyval, _, state| match weak.upgrade() {
      Some(page) if page.waiting_id().is_some() => {
        page.pressed(keyval, state);
        gtk::glib::Propagation::Stop
      }
      _ => gtk::glib::Propagation::Proceed,
    });
    key.add_controller(controller);
    let focus = gtk::EventControllerFocus::new();
    let weak = self.me.clone();
    focus.connect_leave(move |_| {
      if let Some(page) = weak.upgrade() {
        page.stop_waiting();
      }
    });
    key.add_controller(focus);
  }

  /// Runs a change of the keys; a refusal is shown with the name of the owner of the key and nothing changes.
  fn edit(&self, edit: impl FnOnce(&mut crate::keymap::map::Keymap) -> Result<(), crate::keymap::map::Refusal>) {
    match apply::change(&self.store, edit) {
      Ok(()) => self.show_message(None),
      Err(refusal) => self.show_message(Some(refusal.reset_message())),
    }
  }

  fn show_message(&self, text: Option<String>) {
    self.message.set_text(text.as_deref().unwrap_or(""));
    self.message.set_visible(text.is_some());
  }

  /// Waits for a combination for the shortcut `id`.
  fn start_waiting(&self, id: &str) {
    self.stop_waiting();
    self.show_message(None);
    let app = gtk::gio::Application::default().and_then(|app| app.downcast::<gtk::Application>().ok());
    *self.waiting.borrow_mut() = Some(Waiting {
      id: id.to_string(),
      _held: app.as_ref().map(apply::hold),
    });
    self.refresh();
  }

  fn stop_waiting(&self) {
    if self.waiting.borrow_mut().take().is_some() {
      self.refresh();
    }
  }

  /// The shortcut that waits for a combination now.
  pub fn waiting_id(&self) -> Option<String> {
    self.waiting.borrow().as_ref().map(|waiting| waiting.id.clone())
  }

  /// One key press while a shortcut waits.
  fn pressed(&self, keyval: gtk::gdk::Key, state: gtk::gdk::ModifierType) {
    let Some(id) = self.waiting_id() else {
      return;
    };
    match capture(keyval, state) {
      Capture::Waiting => {}
      Capture::Cancel => self.stop_waiting(),
      Capture::Chord(chord) => {
        self.stop_waiting();
        match apply::change(&self.store, |keymap| keymap.rebind(&id, chord.clone())) {
          Ok(()) => self.show_message(None),
          Err(refusal) => self.show_message(Some(refusal.message(&chord))),
        }
      }
    }
  }

  /// Writes the keys in force into the rows.
  fn refresh(&self) {
    let waiting = self.waiting_id();
    for row in self.rows.borrow().iter() {
      let labels = live::labels(&row.id);
      let text = if waiting.as_deref() == Some(row.id.as_str()) {
        WAITING_TEXT.to_string()
      } else if labels.is_empty() {
        NONE_TEXT.to_string()
      } else {
        labels.join(", ")
      };
      row.key.set_label(&text);
      row
        .key
        .update_property(&[gtk::accessible::Property::Label(&format!("{}: {text}", row.label))]);
      let (default, none) = live::with(|keymap| (keymap.is_default(&row.id), keymap.keys(&row.id).is_empty()));
      row.reset.set_sensitive(!default);
      row.clear.set_sensitive(!none);
    }
  }

  // ----- for the smoke parts -----

  /// The key button of a shortcut.
  pub fn key_button(&self, id: &str) -> Option<gtk::Button> {
    self
      .rows
      .borrow()
      .iter()
      .find(|row| row.id == id)
      .map(|row| row.key.clone())
  }

  /// The reset button of a shortcut.
  pub fn reset_button(&self, id: &str) -> Option<gtk::Button> {
    self
      .rows
      .borrow()
      .iter()
      .find(|row| row.id == id)
      .map(|row| row.reset.clone())
  }

  /// What the key button of a shortcut says.
  pub fn key_text(&self, id: &str) -> Option<String> {
    self
      .key_button(id)
      .and_then(|button| button.label())
      .map(|text| text.to_string())
  }

  /// How many shortcuts the page lists.
  pub fn row_count(&self) -> usize {
    self.rows.borrow().len()
  }

  /// The refusal that is shown, if any.
  pub fn shown_message(&self) -> Option<String> {
    self.message.is_visible().then(|| self.message.text().to_string())
  }
}
