//! The GTK side of the editable shortcuts (FR-23, T-104): puts the keys in force on the application, keeps controllers in
//! step with them and ties them to the settings. Everything that follows a change registers with `live::on_change`.

use std::rc::Rc;

use adw::prelude::*;

use super::live;
use super::map::Keymap;
use super::table::{Scope, entries};
use crate::settings::LayoutStore;

/// Reads the stored changes, puts them in force and follows every later change, also from outside (`gsettings set`).
pub fn install(app: &adw::Application, store: &Rc<LayoutStore>) {
  live::set(Keymap::from_stored(entries(), &store.shortcut_changes()));
  set_accelerators(app);
  let weak = app.downgrade();
  live::on_change(move || {
    let Some(app) = weak.upgrade() else {
      return false;
    };
    set_accelerators(&app);
    true
  });
  store.watch_shortcuts(|changes| live::set(Keymap::from_stored(entries(), changes)));
  store.follow_outside_shortcut_changes();
}

/// Sets the accelerators of every window-wide shortcut; a cleared one gets none.
fn set_accelerators(app: &impl IsA<gtk::Application>) {
  live::with(|keymap| {
    for entry in keymap.entries().iter().filter(|entry| entry.scope == Scope::Global) {
      let keys = keymap.accelerators(&entry.id);
      let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
      app.set_accels_for_action(&entry.id, &keys);
    }
  });
}

/// Fills `controller` with the shortcuts `build` gives now and again after every change of the keys in force.
pub fn follow(controller: &gtk::ShortcutController, build: impl Fn() -> Vec<gtk::Shortcut> + 'static) {
  refill(controller, &build);
  let weak = controller.downgrade();
  live::on_change(move || {
    let Some(controller) = weak.upgrade() else {
      return false;
    };
    refill(&controller, &build);
    true
  });
}

fn refill(controller: &gtk::ShortcutController, build: &dyn Fn() -> Vec<gtk::Shortcut>) {
  while let Some(shortcut) = controller
    .item(0)
    .and_then(|item| item.downcast::<gtk::Shortcut>().ok())
  {
    controller.remove_shortcut(&shortcut);
  }
  for shortcut in build() {
    controller.add_shortcut(shortcut);
  }
}

/// The triggers of the keys of the entry `id` in force.
pub fn triggers(id: &str) -> Vec<gtk::ShortcutTrigger> {
  live::accelerators(id)
    .iter()
    .filter_map(|accelerator| gtk::ShortcutTrigger::parse_string(accelerator))
    .collect()
}

/// Takes the keys of every window-wide shortcut off the application until the guard is dropped, so a press while the
/// settings page waits for a combination is read by the page and does not run the action that has the key.
pub struct Held(gtk::Application);

pub fn hold(app: &impl IsA<gtk::Application>) -> Held {
  let app: gtk::Application = app.clone().upcast();
  live::with(|keymap| {
    for entry in keymap.entries().iter().filter(|entry| entry.scope == Scope::Global) {
      app.set_accels_for_action(&entry.id, &[]);
    }
  });
  Held(app)
}

impl Drop for Held {
  fn drop(&mut self) {
    set_accelerators(&self.0);
  }
}

/// Puts the changes `edit` makes to the keys in force into the settings; a refusal changes nothing. The settings tell the
/// watchers, which put the new keys in force everywhere.
pub fn change(
  store: &LayoutStore,
  edit: impl FnOnce(&mut Keymap) -> Result<(), super::map::Refusal>,
) -> Result<(), super::map::Refusal> {
  let mut next = live::with(Clone::clone);
  edit(&mut next)?;
  store.set_shortcut_changes(&next.stored());
  Ok(())
}
