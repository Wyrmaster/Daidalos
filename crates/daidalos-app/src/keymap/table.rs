//! The one table of every shortcut the owner can change (FR-23, T-103): its id, group, label, where it works and its
//! default keys. The places that bind keys (application accelerators, the 3D view's key controller, the sketch letters,
//! the browser's keys) and the places that show them (tooltips, menus, the shortcuts window, the manual's tests) all read
//! it. Escape, Enter, the timeline keys and the keys typed into text fields are not in it (`FIXED`).

use crate::manual;
use crate::sketching::constrain::kind::ConstraintTool;
use crate::tools::builtin;
use crate::tools::ui::action_name;

/// Where a key works; decides which other keys it can clash with (`Scope::clashes_with`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
  /// An application accelerator: it works in the whole window, so it clashes with every other key.
  Global,
  /// A key of the 3D view while it has the focus (the view keys and Measure).
  View,
  /// A letter of sketch mode (typed while the 3D view has the focus).
  Sketch,
  /// A key of the browser list while it has the focus.
  Browser,
  /// Shift and a letter of sketch mode (the constraint tools, typed while the 3D view has the focus).
  Constraint,
}

impl Scope {
  /// True when a key of this scope and the same key of `other` would both fire.
  pub fn clashes_with(self, other: Self) -> bool {
    match (self, other) {
      (Self::Global, _) | (_, Self::Global) => true,
      (Self::View | Self::Sketch | Self::Constraint, Self::View | Self::Sketch | Self::Constraint) => true,
      (a, b) => a == b,
    }
  }
}

/// The headings of the settings page and of the shortcuts window, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
  Application,
  View,
  Tools,
  ViewKeys,
  Sketch,
  SketchConstraints,
  Browser,
}

impl Group {
  pub const ALL: [Self; 7] = [
    Self::Application,
    Self::View,
    Self::Tools,
    Self::ViewKeys,
    Self::Sketch,
    Self::SketchConstraints,
    Self::Browser,
  ];

  pub const fn title(self) -> &'static str {
    match self {
      Self::Application => "Application",
      Self::View => "View",
      Self::Tools => "Tools",
      Self::ViewKeys => "Keys in the 3D view",
      Self::Sketch => "Sketch mode",
      Self::SketchConstraints => "Sketch constraints",
      Self::Browser => "Browser",
    }
  }
}

/// One shortcut of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
  /// The action name for `Global` entries (`win.save`), else `view:win.measure`, `sketch:line`, `browser:rename`.
  pub id: String,
  pub group: Group,
  pub label: String,
  pub scope: Scope,
  /// The keys of a fresh installation, in accelerator syntax.
  pub defaults: Vec<String>,
}

impl Entry {
  fn new(id: &str, group: Group, label: &str, scope: Scope, defaults: &[&str]) -> Self {
    Self {
      id: id.to_string(),
      group,
      label: label.to_string(),
      scope,
      defaults: defaults.iter().map(ToString::to_string).collect(),
    }
  }

  /// The action a `Global` or `View` entry runs (`win.view-fit`).
  pub fn action(&self) -> Option<&str> {
    match self.scope {
      Scope::Global => Some(&self.id),
      Scope::View => self.id.strip_prefix(VIEW_PREFIX),
      _ => None,
    }
  }
}

/// The id prefix of the entries of the 3D view's keys.
pub const VIEW_PREFIX: &str = "view:";
/// The id prefix of the sketch letters.
pub const SKETCH_PREFIX: &str = "sketch:";
/// The id prefix of the sketch constraint keys (`constrain:coincident`).
pub const CONSTRAIN_PREFIX: &str = "constrain:";
/// The id prefix of the browser's keys.
pub const BROWSER_PREFIX: &str = "browser:";

/// The keys that cannot be assigned: they belong to text fields, to Escape and Enter or to keys that are not offered
/// (AC-23.5), with the name shown in the refusal.
pub const FIXED: [(&str, &str); 14] = [
  ("Escape", "Escape (cancel, step back)"),
  ("Return", "Enter (accept)"),
  ("KP_Enter", "Enter (accept)"),
  ("ISO_Enter", "Enter (accept)"),
  ("Tab", "Tab (next field)"),
  ("ISO_Left_Tab", "Shift+Tab (previous field)"),
  ("BackSpace", "Backspace (edit a typed value)"),
  ("<Alt>Left", "the timeline's \"move the step earlier\""),
  ("<Alt>Right", "the timeline's \"move the step later\""),
  ("<Primary>c", "Copy"),
  ("<Primary>v", "Paste"),
  ("<Primary>x", "Cut"),
  ("<Primary>a", "Select all"),
  ("<Shift>F10", "the context menu key"),
];

const DELETES: &str = "Delete (removes the selected sketch entities, timeline step or browser row)";
const MOVES: &str = "moving the cursor and the selection in text fields, lists and the timeline";
const CONTEXT_MENU: &str = "the Menu key (opens the context menu of the browser and the timeline)";

/// Keys that the application reads itself, without a command modifier: key, what it does, the places where a shortcut
/// on it would take it away (the 3D view's Home is a view key of the table, so only the places that need it are listed).
/// Shift is no command modifier, so Shift+Delete, Shift+Left and the like are refused for window-wide shortcuts too:
/// they edit text.
pub const READ_BY_APPLICATION: [(&str, &str, &[Scope]); 13] = [
  ("Delete", DELETES, &[Scope::Global, Scope::View]),
  ("KP_Delete", DELETES, &[Scope::Global]),
  ("Menu", CONTEXT_MENU, &[Scope::Global, Scope::Browser]),
  ("F2", "renaming the focused timeline step", &[Scope::Global]),
  ("Left", MOVES, &[Scope::Global, Scope::Browser]),
  ("Right", MOVES, &[Scope::Global, Scope::Browser]),
  ("Up", MOVES, &[Scope::Global, Scope::Browser]),
  ("Down", MOVES, &[Scope::Global, Scope::Browser]),
  ("Home", MOVES, &[Scope::Global]),
  ("End", MOVES, &[Scope::Global]),
  ("Page_Up", MOVES, &[Scope::Global]),
  ("Page_Down", MOVES, &[Scope::Global]),
  ("Insert", MOVES, &[Scope::Global]),
];

/// The view actions, in the order of the manual: action, title, accelerators of the whole window, keys of the 3D view.
const VIEW_ACTIONS: [(&str, &str, &[&str], &[&str]); 12] = [
  ("win.view-fit", "Zoom to Fit", &["<Primary>Home"], &["Home"]),
  (
    "win.view-fit-selection",
    "Zoom to Selection",
    &["<Primary><Shift>Home"],
    &["KP_Decimal", "<Shift>Home"],
  ),
  ("win.view-front", "Front", &["<Alt>1"], &["KP_1"]),
  ("win.view-back", "Back", &["<Alt>2"], &["<Primary>KP_1"]),
  ("win.view-right", "Right", &["<Alt>3"], &["KP_3"]),
  ("win.view-left", "Left", &["<Alt>4"], &["<Primary>KP_3"]),
  ("win.view-top", "Top", &["<Alt>5"], &["KP_7"]),
  ("win.view-bottom", "Bottom", &["<Alt>6"], &["<Primary>KP_7"]),
  ("win.view-isometric", "Isometric", &["<Alt>7"], &["KP_0"]),
  ("win.view-ortho", "Perspective / Orthographic", &["<Alt>8"], &["KP_5"]),
  ("win.view-trackball", "Trackball Orbit", &["<Alt>9"], &[]),
  ("win.show-grid", "Grid", &["<Alt>g"], &[]),
];

/// The actions of the application, the file and the panels: action, title, default.
const APPLICATION: [(&str, &str, &str); 16] = [
  ("app.quit", "Quit", "<Primary>q"),
  ("win.new", "New", "<Primary>n"),
  ("win.open", "Open", "<Primary>o"),
  ("win.save", "Save", "<Primary>s"),
  ("win.save-as", "Save As", "<Primary><Shift>s"),
  ("win.import", "Import", "<Primary>i"),
  ("win.export", "Export", "<Primary>e"),
  ("win.toggle-browser", "Browser", "F9"),
  ("win.toggle-properties", "Properties", "<Shift>F9"),
  ("win.undo", "Undo", "<Primary>z"),
  ("win.redo", "Redo", "<Primary><Shift>z"),
  ("win.parameters", "Parameters", "<Primary><Alt>r"),
  ("win.measure", "Measure", "<Primary>m"),
  ("win.settings", "Settings", "<Primary>comma"),
  ("app.shortcuts", "Keyboard Shortcuts", "<Primary>question"),
  ("app.help", "Help", manual::ACCELERATOR),
];

/// The letters of sketch mode: tool, label, default.
const SKETCH_LETTERS: [(&str, &str, &str); 16] = [
  ("line", "Line", "l"),
  ("rectangle", "Rectangle", "r"),
  ("circle", "Circle", "c"),
  ("arc-3p", "3-Point Arc", "a"),
  ("ellipse", "Ellipse", "e"),
  ("polygon", "Polygon", "g"),
  ("point", "Point", "p"),
  ("spline", "Spline", "s"),
  ("construction", "Construction geometry", "x"),
  ("dimension", "Dimension", "d"),
  ("trim", "Trim", "t"),
  ("extend", "Extend", "w"),
  ("offset", "Offset", "o"),
  ("mirror", "Mirror", "i"),
  ("fillet", "Fillet (sketch corner)", "f"),
  ("project", "Project", "j"),
];

/// Every entry in the order of the settings page.
pub fn entries() -> Vec<Entry> {
  let mut entries = Vec::new();
  for (action, label, key) in APPLICATION {
    entries.push(Entry::new(action, Group::Application, label, Scope::Global, &[key]));
  }
  for (action, label, keys, _) in VIEW_ACTIONS {
    entries.push(Entry::new(action, Group::View, label, Scope::Global, keys));
  }
  entries.push(Entry::new(
    "win.sketch-constraints",
    Group::Tools,
    "Show or hide the constraint symbols",
    Scope::Global,
    &["<Primary><Alt>k"],
  ));
  for def in builtin::registry().defs() {
    let id = format!("win.{}", action_name(def.id));
    let keys: Vec<&str> = def.accel.into_iter().collect();
    entries.push(Entry::new(&id, Group::Tools, def.label, Scope::Global, &keys));
  }
  for (action, label, _, keys) in VIEW_ACTIONS {
    if !keys.is_empty() {
      let id = format!("{VIEW_PREFIX}{action}");
      entries.push(Entry::new(&id, Group::ViewKeys, label, Scope::View, keys));
    }
  }
  entries.push(Entry::new(
    &format!("{VIEW_PREFIX}win.measure"),
    Group::ViewKeys,
    "Measure",
    Scope::View,
    &["m"],
  ));
  for (tool, label, key) in SKETCH_LETTERS {
    entries.push(Entry::new(
      &format!("{SKETCH_PREFIX}{tool}"),
      Group::Sketch,
      label,
      Scope::Sketch,
      &[key],
    ));
  }
  for tool in ConstraintTool::ALL {
    let key = format!("<Shift>{}", tool.key().to_ascii_lowercase());
    let id = format!("{CONSTRAIN_PREFIX}{}", tool.id());
    entries.push(Entry::new(
      &id,
      Group::SketchConstraints,
      tool.label(),
      Scope::Constraint,
      &[&key],
    ));
  }
  for (id, label, key) in [
    ("rename", "Rename the selected row", "F2"),
    ("delete", "Delete the selected row", "Delete"),
    ("group", "Group the selected rows", "<Primary>g"),
  ] {
    let id = format!("{BROWSER_PREFIX}{id}");
    entries.push(Entry::new(&id, Group::Browser, label, Scope::Browser, &[key]));
  }
  entries
}
