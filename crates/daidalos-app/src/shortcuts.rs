//! Keyboard shortcuts dialog; the accelerators come from the registered actions.

fn section(title: &str, items: &[(&str, &str)]) -> adw::ShortcutsSection {
  let section = adw::ShortcutsSection::new(Some(title));
  for (item_title, action) in items {
    section.add(adw::ShortcutsItem::from_action(item_title, action));
  }
  section
}

pub fn build() -> adw::ShortcutsDialog {
  let dialog = adw::ShortcutsDialog::new();
  dialog.add(section(
    "General",
    &[
      ("New", "win.new"),
      ("Open", "win.open"),
      ("Save", "win.save"),
      ("Undo", "win.undo"),
      ("Redo", "win.redo"),
      ("Preferences", "app.preferences"),
      ("Keyboard Shortcuts", "app.shortcuts"),
      ("Quit", "app.quit"),
    ],
  ));
  dialog.add(section(
    "Panels",
    &[
      ("Browser", "win.toggle-browser"),
      ("Properties", "win.toggle-properties"),
    ],
  ));
  dialog
}
