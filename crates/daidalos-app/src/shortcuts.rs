//! Keyboard shortcuts window; the accelerators come from the registered actions. `GtkShortcutsWindow` is deprecated
//! since GTK 4.18, but `AdwShortcutsDialog` (its replacement) is libadwaita 1.8 and the baseline is GTK 4.14 /
//! libadwaita 1.5.

use gtk::prelude::*;

use crate::keymap::table::{Entry, Group};

const SECTION_NAME: &str = "shortcuts";

/// A group of rows; the second value of an item is the id of a shortcut of the table (`keymap`), so the window shows the
/// keys in force, or else a fixed key (`Escape`, `<Alt>Left`) as accelerator text. A shortcut without a key has no row.
fn group(title: &str, items: &[(&str, &str)]) -> gtk::ShortcutsGroup {
  let group = gtk::ShortcutsGroup::builder().title(title).build();
  for (item_title, shortcut) in items {
    group.add_shortcut(&item(item_title, shortcut));
  }
  group
}

fn is_table_id(id: &str) -> bool {
  crate::keymap::live::with(|keymap| keymap.entry(id).is_some())
}

fn item(title: &str, shortcut: &str) -> gtk::ShortcutsShortcut {
  let item = gtk::ShortcutsShortcut::builder().title(title).build();
  if !is_table_id(shortcut) {
    item.set_accelerator(Some(shortcut));
    return item;
  }
  let keys = crate::keymap::live::accelerators(shortcut);
  if shortcut.contains(':') {
    // A key of the 3D view, the sketch or the browser is no action of the window: its keys are shown as typed.
    item.set_accelerator(Some(&keys.join(" ")));
  } else {
    item.set_action_name(Some(shortcut));
  }
  item.set_visible(!keys.is_empty());
  item
}

/// The rows of the window, generated from the table: per group its title and its shortcuts as (label, id), so a shortcut
/// that is added to the table, or whose keys the owner changes, shows up without a second list (AC-23.4).
pub fn table_rows(entries: &[Entry]) -> Vec<(Group, Vec<(String, String)>)> {
  Group::ALL
    .iter()
    .map(|group| {
      let rows = entries
        .iter()
        .filter(|entry| entry.group == *group)
        .map(|entry| (entry.label.clone(), entry.id.clone()))
        .collect();
      (*group, rows)
    })
    .collect()
}

/// The keys that are fixed and no part of the table, as accelerator texts.
fn fixed_keys() -> [gtk::ShortcutsGroup; 2] {
  let timeline = group(
    "Timeline",
    &[
      ("Edit the focused step", "Return"),
      ("Move the focused step earlier", "<Alt>Left"),
      ("Move the focused step later", "<Alt>Right"),
    ],
  );
  let sketching = group(
    "Sketch Mode (fixed keys)",
    &[
      ("Step back, leave the tool, finish (twice)", "Escape"),
      ("Finish the sketch", "Return"),
      ("Delete the selected entities", "Delete"),
    ],
  );
  [timeline, sketching]
}

pub fn build() -> gtk::ShortcutsWindow {
  let section = gtk::ShortcutsSection::builder()
    .section_name(SECTION_NAME)
    .title("Shortcuts")
    .build();
  let rows = crate::keymap::live::with(|keymap| table_rows(keymap.entries()));
  for (heading, shortcuts) in &rows {
    let items: Vec<(&str, &str)> = shortcuts
      .iter()
      .map(|(label, id)| (label.as_str(), id.as_str()))
      .collect();
    section.add_group(&group(heading.title(), &items));
  }
  for fixed in fixed_keys() {
    section.add_group(&fixed);
  }
  let window = gtk::ShortcutsWindow::builder()
    .modal(true)
    .section_name(SECTION_NAME)
    .build();
  window.add_section(&section);
  window
}
