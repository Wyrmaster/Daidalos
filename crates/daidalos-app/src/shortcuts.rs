//! Keyboard shortcuts window; the accelerators come from the registered actions. `GtkShortcutsWindow` is deprecated
//! since GTK 4.18, but `AdwShortcutsDialog` (its replacement) is libadwaita 1.8 and the baseline is GTK 4.14 /
//! libadwaita 1.5.

use gtk::prelude::*;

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

/// The measure tool, and the keys of the browser list (not actions, so they are given as accelerators).
fn browser_and_measuring() -> gtk::ShortcutsGroup {
  group(
    "Browser and Measuring",
    &[
      ("Measure", "win.measure"),
      ("Measure (3D view focused)", "view:win.measure"),
      ("Rename the selected row", "browser:rename"),
      ("Delete the selected row", "browser:delete"),
      ("Group the selected rows", "browser:group"),
      ("Timeline: edit the focused step", "Return"),
      ("Timeline: move the focused step earlier", "<Alt>Left"),
      ("Timeline: move the focused step later", "<Alt>Right"),
    ],
  )
}

/// The creating tools, and the keys that work while a sketch is edited (they are no actions).
fn tools_and_sketching() -> [gtk::ShortcutsGroup; 3] {
  let tools = group(
    "Tools",
    &[
      ("New Sketch", "win.tool-sketch"),
      ("Extrude", "win.tool-extrude"),
      ("Revolve", "win.tool-revolve"),
      ("Sweep", "win.tool-sweep"),
      ("Loft", "win.tool-loft"),
      ("Combine", "win.tool-combine"),
    ],
  );
  let modify = group(
    "Modify, Transform and Construct",
    &[
      ("Fillet", "win.tool-fillet"),
      ("Chamfer", "win.tool-chamfer"),
      ("Shell", "win.tool-shell"),
      ("Hole", "win.tool-hole"),
      ("Draft", "win.tool-draft"),
      ("Mirror", "win.tool-mirror"),
      ("Pattern", "win.tool-pattern"),
      ("Move / Copy", "win.tool-move"),
      ("Scale", "win.tool-scale"),
      ("Construction Plane", "win.tool-plane"),
      ("Construction Axis", "win.tool-axis"),
    ],
  );
  let sketching = group(
    "Sketch Mode",
    &[
      ("Line", "sketch:line"),
      ("Rectangle", "sketch:rectangle"),
      ("Circle", "sketch:circle"),
      ("Arc", "sketch:arc-3p"),
      ("Ellipse", "sketch:ellipse"),
      ("Polygon", "sketch:polygon"),
      ("Point", "sketch:point"),
      ("Spline", "sketch:spline"),
      ("Construction geometry", "sketch:construction"),
      ("Dimension", "sketch:dimension"),
      ("Trim", "sketch:trim"),
      ("Extend", "sketch:extend"),
      ("Offset", "sketch:offset"),
      ("Mirror", "sketch:mirror"),
      ("Fillet (sketch corner)", "sketch:fillet"),
      ("Project", "sketch:project"),
      ("Step back, leave the tool, finish (twice)", "Escape"),
      ("Finish the sketch", "Return"),
      ("Delete the selected entities", "Delete"),
    ],
  );
  [tools, modify, sketching]
}

fn view() -> gtk::ShortcutsGroup {
  group(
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
    ],
  )
}

fn general() -> gtk::ShortcutsGroup {
  group(
    "General",
    &[
      ("New", "win.new"),
      ("Open", "win.open"),
      ("Save", "win.save"),
      ("Save As", "win.save-as"),
      ("Import", "win.import"),
      ("Export", "win.export"),
      ("Undo", "win.undo"),
      ("Redo", "win.redo"),
      ("Parameters", "win.parameters"),
      ("Settings", "win.settings"),
      ("Keyboard Shortcuts", "app.shortcuts"),
      ("Quit", "app.quit"),
    ],
  )
}

pub fn build() -> gtk::ShortcutsWindow {
  let section = gtk::ShortcutsSection::builder()
    .section_name(SECTION_NAME)
    .title("Shortcuts")
    .build();
  let panels = group(
    "Panels",
    &[
      ("Browser", "win.toggle-browser"),
      ("Properties", "win.toggle-properties"),
    ],
  );
  section.add_group(&general());
  section.add_group(&browser_and_measuring());
  for tools in tools_and_sketching() {
    section.add_group(&tools);
  }
  section.add_group(&panels);
  section.add_group(&view());
  let window = gtk::ShortcutsWindow::builder()
    .modal(true)
    .section_name(SECTION_NAME)
    .build();
  window.add_section(&section);
  window
}
