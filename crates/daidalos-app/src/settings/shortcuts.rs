//! The changed shortcuts (FR-23, T-104): action id to accelerator text, only the ones that differ from the default, in the
//! `a{ss}` key `shortcuts`. An empty text is a shortcut the owner cleared. The meaning (which ids exist, which keys fit)
//! is checked by `keymap::Keymap::from_stored`; the store only keeps the pairs.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gtk::gio;
use gtk::gio::prelude::*;

use super::LayoutStore;

/// The settings key.
const KEY: &str = "shortcuts";

/// Id to accelerator text.
pub type Changes = BTreeMap<String, String>;

/// The observers of the changed shortcuts.
type Watchers = RefCell<Vec<Box<dyn Fn(&Changes)>>>;

/// The changes and their observers inside a `LayoutStore` (the changes themselves only when there are no settings).
#[derive(Default)]
pub struct State {
  memory: RefCell<Changes>,
  watchers: Rc<Watchers>,
}

fn read(settings: &gio::Settings) -> Changes {
  settings.value(KEY).get::<Changes>().unwrap_or_default()
}

impl LayoutStore {
  /// The stored changes (action id to accelerator text); nothing stored gives an empty map.
  pub fn shortcut_changes(&self) -> Changes {
    match &self.settings {
      Some(settings) => read(settings),
      None => self.shortcuts.memory.borrow().clone(),
    }
  }

  /// Stores the changes and tells the watchers (once: with settings the changed signal does it).
  pub fn set_shortcut_changes(&self, changes: &Changes) {
    match &self.settings {
      Some(settings) => {
        // `follow_outside_shortcut_changes` tells the watchers when the value changed, so they hear it once.
        let _ = settings.set_value(KEY, &changes.to_variant());
        gio::Settings::sync();
      }
      None => {
        *self.shortcuts.memory.borrow_mut() = changes.clone();
        self
          .shortcuts
          .watchers
          .borrow()
          .iter()
          .for_each(|watcher| watcher(changes));
      }
    }
  }

  /// Calls `on_change` with the new changes whenever they are set, here or from outside (`gsettings set`).
  pub fn watch_shortcuts(&self, on_change: impl Fn(&Changes) + 'static) {
    self.shortcuts.watchers.borrow_mut().push(Box::new(on_change));
  }

  /// Makes changes made from outside the application reach the watchers.
  pub fn follow_outside_shortcut_changes(&self) {
    let Some(settings) = &self.settings else {
      return;
    };
    let watchers = Rc::clone(&self.shortcuts.watchers);
    settings.connect_changed(Some(KEY), move |settings, _| {
      let changes = read(settings);
      watchers.borrow().iter().for_each(|watcher| watcher(&changes));
    });
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn nothing_is_changed_in_a_fresh_store() {
    assert!(LayoutStore::in_memory().shortcut_changes().is_empty());
  }

  #[test]
  fn changes_are_kept_and_the_watchers_hear_them() {
    let store = LayoutStore::in_memory();
    let heard = Rc::new(RefCell::new(Changes::new()));
    let sink = Rc::clone(&heard);
    store.watch_shortcuts(move |changes| *sink.borrow_mut() = changes.clone());
    let changes: Changes = [("win.save".to_string(), "<Primary>d".to_string())].into();
    store.set_shortcut_changes(&changes);
    assert_eq!(store.shortcut_changes(), changes);
    assert_eq!(*heard.borrow(), changes);
  }
}
