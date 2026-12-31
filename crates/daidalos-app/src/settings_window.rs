//! The settings window (FR-12, T-71): `win.settings`, Ctrl+, and the main menu entry. It holds the grid snap precision,
//! the switch "Auto-fit view" (FR-19), the work-area scheme and the way to the page of the keyboard shortcuts (FR-23). A valid value is stored and takes effect at once; an invalid one shows the
//! message of `settings::grid_precision::parse` and the previous value stays in use.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::gio;

use crate::settings::work_area::WorkAreaScheme;
use crate::settings::{LayoutStore, grid_precision};
use crate::settings_shortcuts::{PAGE_TITLE, ShortcutsPage};

/// The title of the precision field; the smoke parts find the row by it.
pub const PRECISION_TITLE: &str = "Grid snap precision (mm)";

/// The title of the auto-fit switch.
pub const AUTO_FIT_TITLE: &str = "Auto-fit view";

/// The title of the work-area row (FR-22); the smoke parts find the row by it.
pub const WORK_AREA_TITLE: &str = "Work area";

/// The row that picks the colour scheme of the 3D work area; a choice is stored and applies at once.
fn work_area_row(store: &Rc<LayoutStore>) -> adw::ComboRow {
  let labels: Vec<&str> = WorkAreaScheme::ALL.iter().map(|scheme| scheme.label()).collect();
  let row = adw::ComboRow::new();
  row.set_title(WORK_AREA_TITLE);
  row.set_subtitle("Colours of the 3D view only; menus and panels follow the app");
  row.set_model(Some(&gtk::StringList::new(&labels)));
  let current = store.work_area();
  row.set_selected(
    WorkAreaScheme::ALL
      .iter()
      .position(|scheme| *scheme == current)
      .unwrap_or(0) as u32,
  );
  let store = Rc::clone(store);
  row.connect_selected_notify(move |row| {
    if let Some(scheme) = WorkAreaScheme::ALL.get(row.selected() as usize) {
      store.set_work_area(*scheme);
    }
  });
  row
}

pub struct SettingsDialog {
  pub dialog: adw::Dialog,
  store: Rc<LayoutStore>,
  field: adw::EntryRow,
  auto_fit: adw::SwitchRow,
  message: gtk::Label,
  nav: adw::NavigationView,
  shortcuts: Rc<ShortcutsPage>,
  me: Weak<SettingsDialog>,
}

thread_local! {
  /// The open dialog; it is kept alive here until it closes.
  static OPEN: RefCell<Option<Rc<SettingsDialog>>> = const { RefCell::new(None) };
}

/// `win.settings` on `window`.
pub fn install(window: &adw::ApplicationWindow, store: &Rc<LayoutStore>) {
  let action = gio::SimpleAction::new("settings", None);
  let (weak_window, store) = (window.downgrade(), Rc::clone(store));
  action.connect_activate(move |_, _| {
    if let Some(window) = weak_window.upgrade() {
      SettingsDialog::present(&store, &window);
    }
  });
  window.add_action(&action);
}

impl SettingsDialog {
  /// Opens the dialog over `parent`; a second call while it is open brings the open one back.
  pub fn present(store: &Rc<LayoutStore>, parent: &impl IsA<gtk::Widget>) -> Rc<Self> {
    if let Some(open) = Self::open() {
      open.dialog.present(Some(parent));
      return open;
    }
    let dialog = Rc::new_cyclic(|me| Self {
      dialog: adw::Dialog::new(),
      store: Rc::clone(store),
      field: adw::EntryRow::new(),
      auto_fit: adw::SwitchRow::new(),
      message: gtk::Label::new(None),
      nav: adw::NavigationView::new(),
      shortcuts: ShortcutsPage::new(store),
      me: me.clone(),
    });
    dialog.build();
    OPEN.with_borrow_mut(|open| *open = Some(Rc::clone(&dialog)));
    dialog.dialog.connect_closed({
      let closing = dialog.me.clone();
      move |_| OPEN.with_borrow_mut(|open| crate::dialog_slot::forget(open, &closing))
    });
    dialog.dialog.present(Some(parent));
    dialog
  }

  /// Closes the dialog and forgets it at once (libadwaita 1.5 may report `closed` late, see the Parameters dialog).
  pub fn dismiss(&self) {
    self.dialog.close();
    OPEN.with_borrow_mut(|open| crate::dialog_slot::forget(open, &self.me));
  }

  /// The dialog that is open, if any.
  pub fn open() -> Option<Rc<Self>> {
    OPEN.with_borrow(Clone::clone)
  }

  fn build(self: &Rc<Self>) {
    self.dialog.set_title("Settings");
    self.dialog.set_content_width(560);
    self.field.set_title(PRECISION_TITLE);
    self
      .field
      .set_text(&grid_precision::display(self.store.grid_precision()));
    self.field.set_tooltip_text(Some(
      "Points in a sketch snap to a multiple of this distance, from 0.001 to 1000 mm",
    ));
    self.message.add_css_class("error");
    self.message.add_css_class("caption");
    self.message.set_xalign(0.0);
    self.message.set_wrap(true);
    self.message.set_visible(false);
    let group = adw::PreferencesGroup::new();
    group.set_title("Sketch");
    group.set_description(Some("Snapping to the grid uses this distance at every zoom level."));
    group.add(&self.field);
    group.add(&self.message);
    self.auto_fit.set_title(AUTO_FIT_TITLE);
    self.auto_fit.set_subtitle(
      "Fit the model into the view when its extent changes. A file that is opened is always fitted once.",
    );
    self.auto_fit.set_active(self.store.auto_fit());
    let view_group = adw::PreferencesGroup::new();
    view_group.set_title("View");
    view_group.add(&self.auto_fit);
    view_group.add(&work_area_row(&self.store));
    let page = adw::PreferencesPage::new();
    page.add(&group);
    page.add(&view_group);
    page.add(&self.keyboard_group());
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));
    self.nav.add(&adw::NavigationPage::new(&view, "Settings"));
    self.dialog.set_child(Some(&self.nav));
    self.dialog.set_focus(Some(&self.field));
    let weak = Rc::downgrade(self);
    let store = Rc::clone(&self.store);
    self.auto_fit.connect_active_notify(move |row| {
      if store.set_auto_fit(row.is_active()).is_err() {
        // The setting could not be stored: the switch shows what is in force.
        row.set_active(store.auto_fit());
      }
    });
    self.field.connect_changed(move |_| {
      if let Some(dialog) = weak.upgrade() {
        dialog.take_text();
      }
    });
  }

  /// The group with the row that opens the page of the keyboard shortcuts.
  fn keyboard_group(self: &Rc<Self>) -> adw::PreferencesGroup {
    let row = adw::ActionRow::new();
    row.set_title(PAGE_TITLE);
    row.set_subtitle("Change the keys of the tools, the views, the sketch constraints and the browser");
    row.set_activatable(true);
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    let weak = self.me.clone();
    row.connect_activated(move |_| {
      if let Some(dialog) = weak.upgrade() {
        dialog.open_shortcuts();
      }
    });
    let group = adw::PreferencesGroup::new();
    group.set_title("Keyboard");
    group.add(&row);
    group
  }

  /// True while the page of the keyboard shortcuts is the one shown.
  pub fn shortcuts_shown(&self) -> bool {
    self.nav.visible_page().as_ref() == Some(&self.shortcuts.page)
  }

  /// Shows the page of the keyboard shortcuts.
  pub fn open_shortcuts(&self) -> Rc<ShortcutsPage> {
    if !self.shortcuts_shown() {
      self.nav.push(&self.shortcuts.page);
    }
    Rc::clone(&self.shortcuts)
  }

  /// Checks the field: a good value is stored (and applied by the watchers), a bad one shows its message.
  fn take_text(&self) {
    let text = self.field.text();
    let outcome = grid_precision::parse(&text).and_then(|value| self.store.set_grid_precision(value));
    match outcome {
      Ok(()) => {
        self.field.remove_css_class("error");
        self.message.set_visible(false);
      }
      Err(message) => {
        self.field.add_css_class("error");
        self.message.set_text(&message);
        self.message.set_visible(true);
      }
    }
  }

  /// Flips the "Auto-fit view" switch as the owner does (for the smoke parts).
  pub fn set_auto_fit_active(&self, active: bool) {
    self.auto_fit.set_active(active);
  }

  /// What the field holds.
  pub fn text(&self) -> String {
    self.field.text().to_string()
  }

  /// The refusal that is shown, if any.
  pub fn shown_message(&self) -> Option<String> {
    self.message.is_visible().then(|| self.message.text().to_string())
  }

  /// Types into the field as the owner does (for the smoke parts).
  pub fn type_text(&self, text: &str) {
    self.field.set_text(text);
  }
}

/// Keeps the grid in step with the settings: the value now, every later change, and changes from outside.
pub fn follow_grid_precision(store: &Rc<LayoutStore>) {
  crate::sketching::grid::set_precision(store.grid_precision());
  store.watch_grid_precision(crate::sketching::grid::set_precision);
  store.follow_outside_grid_changes();
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn following_the_settings_sets_the_precision_in_force() {
    let store = Rc::new(LayoutStore::in_memory());
    store.set_grid_precision(0.5).unwrap();
    follow_grid_precision(&store);
    assert_eq!(crate::sketching::grid::precision(), 0.5);
    store.set_grid_precision(0.125).unwrap();
    assert_eq!(crate::sketching::grid::precision(), 0.125);
    let _ = store.set_grid_precision(-1.0);
    assert_eq!(
      crate::sketching::grid::precision(),
      0.125,
      "a refused value changes nothing"
    );
    crate::sketching::grid::set_precision(grid_precision::DEFAULT_MM);
  }
}
