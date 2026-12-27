//! Keyboard shortcuts dialog; the accelerators come from the registered actions.

fn section(title: &str, items: &[(&str, &str)]) -> adw::ShortcutsSection {
  let section = adw::ShortcutsSection::new(Some(title));
  for (item_title, action) in items {
    section.add(adw::ShortcutsItem::from_action(item_title, action));
  }
  section
}

/// The measure tool, and the keys of the browser list (not actions, so they are given as accelerators).
fn browser_and_measuring() -> adw::ShortcutsSection {
  let section = adw::ShortcutsSection::new(Some("Browser and Measuring"));
  section.add(adw::ShortcutsItem::from_action("Measure", "win.measure"));
  section.add(adw::ShortcutsItem::new("Measure (3D view focused)", "m"));
  section.add(adw::ShortcutsItem::new("Rename the selected row", "F2"));
  section.add(adw::ShortcutsItem::new("Delete the selected row", "Delete"));
  section
}

/// The creating tools, and the keys that work while a sketch is edited (they are no actions).
fn tools_and_sketching() -> [adw::ShortcutsSection; 2] {
  let tools = section(
    "Tools",
    &[("New Sketch", "win.tool-sketch"), ("Extrude", "win.tool-extrude")],
  );
  let sketching = adw::ShortcutsSection::new(Some("Sketch Mode"));
  for (title, keys) in [
    ("Line", "l"),
    ("Rectangle", "r"),
    ("Circle", "c"),
    ("Arc", "a"),
    ("Ellipse", "e"),
    ("Polygon", "g"),
    ("Point", "p"),
    ("Spline", "s"),
    ("Construction geometry", "x"),
    ("Step back, leave the tool, finish (twice)", "Escape"),
    ("Finish the sketch", "Return"),
    ("Delete the selected entities", "Delete"),
  ] {
    sketching.add(adw::ShortcutsItem::new(title, keys));
  }
  [tools, sketching]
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
  dialog.add(browser_and_measuring());
  for section in tools_and_sketching() {
    dialog.add(section);
  }
  dialog.add(section(
    "Panels",
    &[
      ("Browser", "win.toggle-browser"),
      ("Properties", "win.toggle-properties"),
    ],
  ));
  dialog.add(section(
    "View",
    &[
      ("Zoom to Fit", "win.view-fit"),
      ("Zoom to Selection", "win.view-fit-selection"),
      ("Front", "win.view-front"),
      ("Back", "win.view-back"),
      ("Left", "win.view-left"),
      ("Right", "win.view-right"),
      ("Top", "win.view-top"),
      ("Bottom", "win.view-bottom"),
      ("Isometric", "win.view-isometric"),
      ("Perspective / Orthographic", "win.view-ortho"),
      ("Trackball Orbit", "win.view-trackball"),
      ("Grid", "win.show-grid"),
      ("Origin Axes", "win.show-axes"),
    ],
  ));
  dialog
}
