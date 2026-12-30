//! Layout memory: the pure `WindowLayout` with validation, and the `LayoutStore` that keeps it in GSettings.
//!
//! GSettings needs an installed (or compiled) schema. When none is found the store falls back to memory only, so the
//! application never panics because of missing settings.

pub mod grid_precision;
pub mod shortcuts;
pub mod work_area;

#[cfg(test)]
mod attack;

use gtk::gio;
use gtk::gio::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// GSettings schema id, also the application id.
pub const SCHEMA_ID: &str = "io.github.Wyrmaster.Daidalos";

/// The manual page shown first (the schema default of `manual-page`).
pub const DEFAULT_MANUAL_PAGE: &str = "index.md";

/// The window floor: the header bar needs 720 px and the window's size request, set in window.rs. The schema ranges repeat these two
/// numbers (a schema cannot reference a constant); a test compares them.
pub const MIN_WINDOW_WIDTH: i32 = 720;
pub const MAX_WINDOW_WIDTH: i32 = 16384;
pub const MIN_WINDOW_HEIGHT: i32 = 240;
pub const MAX_WINDOW_HEIGHT: i32 = 16384;
pub const MIN_PANEL_WIDTH: i32 = 180;
pub const MAX_PANEL_WIDTH: i32 = 640;

/// Tessellation quality chosen by the user; mapped to the kernel presets by `quality`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshPreset {
  Coarse,
  Normal,
  Fine,
}

impl MeshPreset {
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Coarse => "coarse",
      Self::Normal => "normal",
      Self::Fine => "fine",
    }
  }

  /// The kernel tessellation preset this setting stands for.
  pub const fn quality(self) -> daidalos_kernel::MeshQuality {
    match self {
      Self::Coarse => daidalos_kernel::MeshQuality::Coarse,
      Self::Normal => daidalos_kernel::MeshQuality::Normal,
      Self::Fine => daidalos_kernel::MeshQuality::Fine,
    }
  }

  /// Parses a stored value; anything unknown gives `None`.
  pub fn parse(text: &str) -> Option<Self> {
    match text {
      "coarse" => Some(Self::Coarse),
      "normal" => Some(Self::Normal),
      "fine" => Some(Self::Fine),
      _ => None,
    }
  }
}

/// Window and panel state that survives restarts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowLayout {
  pub width: i32,
  pub height: i32,
  pub maximized: bool,
  pub browser_visible: bool,
  pub properties_visible: bool,
  pub browser_width: i32,
  pub properties_width: i32,
  pub mesh_preset: MeshPreset,
}

impl Default for WindowLayout {
  fn default() -> Self {
    Self {
      width: 1400,
      height: 900,
      maximized: false,
      browser_visible: true,
      properties_visible: true,
      browser_width: 280,
      properties_width: 320,
      mesh_preset: MeshPreset::Normal,
    }
  }
}

impl WindowLayout {
  /// Returns the layout with every size forced into its valid range (stored values are not trusted).
  pub fn clamped(mut self) -> Self {
    self.width = self.width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
    self.height = self.height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT);
    self.browser_width = self.browser_width.clamp(MIN_PANEL_WIDTH, MAX_PANEL_WIDTH);
    self.properties_width = self.properties_width.clamp(MIN_PANEL_WIDTH, MAX_PANEL_WIDTH);
    self
  }
}

/// The observers of the grid precision.
type GridWatchers = RefCell<Vec<Box<dyn Fn(f64)>>>;

/// The observers of the "Auto-fit view" switch.
type FitWatchers = RefCell<Vec<Box<dyn Fn(bool)>>>;

/// Persistent store for the layout: GSettings when the schema is available, otherwise memory only.
pub struct LayoutStore {
  settings: Option<gio::Settings>,
  memory: RefCell<WindowLayout>,
  /// The last manual page when there are no settings.
  manual_page: RefCell<String>,
  /// The grid precision when there are no settings.
  grid_precision: Cell<f64>,
  /// Who wants to know when the grid precision changes (the settings window, an open sketch).
  grid_watchers: Rc<GridWatchers>,
  /// "Auto-fit view" when there are no settings (FR-19).
  auto_fit: Cell<bool>,
  /// Who wants to know when "Auto-fit view" changes (the viewport).
  fit_watchers: Rc<FitWatchers>,
  /// The colour scheme of the work area (FR-22).
  work_area: work_area::State,
  /// The changed shortcuts (FR-23).
  shortcuts: shortcuts::State,
}

/// Directories with compiled schemas to try before the system installation: the entries of `GSETTINGS_SCHEMA_DIR`
/// and, in debug builds only, the directory `build.rs` compiled into the target folder.
fn schema_dirs() -> Vec<PathBuf> {
  let mut dirs: Vec<PathBuf> = std::env::var_os("GSETTINGS_SCHEMA_DIR")
    .map(|value| std::env::split_paths(&value).collect())
    .unwrap_or_default();
  let build_dir = option_env!("DAIDALOS_SCHEMA_DIR").filter(|dir| !dir.is_empty());
  if cfg!(debug_assertions) {
    dirs.extend(build_dir.map(PathBuf::from));
  }
  dirs
}

/// Looks for the schema in `schema_dirs()` and then in the system installation. Returns `None` when it is not found
/// anywhere.
fn find_schema() -> Option<gio::SettingsSchema> {
  let default = gio::SettingsSchemaSource::default();
  for dir in schema_dirs() {
    let source = gio::SettingsSchemaSource::from_directory(&dir, default.as_ref(), false).ok();
    if let Some(schema) = source.and_then(|source| source.lookup(SCHEMA_ID, false)) {
      return Some(schema);
    }
  }
  default?.lookup(SCHEMA_ID, true)
}

impl LayoutStore {
  /// Calls `on_change` with the new mesh preset whenever it changes in the settings (for example from the preferences
  /// or `gsettings set`). A memory-only store never changes it.
  pub fn connect_mesh_preset(&self, on_change: impl Fn(MeshPreset) + 'static) {
    let Some(settings) = &self.settings else {
      return;
    };
    settings.connect_changed(Some("mesh-preset"), move |settings, key| {
      if let Some(preset) = MeshPreset::parse(settings.string(key).as_str()) {
        on_change(preset);
      }
    });
  }

  /// A store that never touches disk.
  pub fn in_memory() -> Self {
    Self {
      settings: None,
      memory: RefCell::new(WindowLayout::default()),
      manual_page: RefCell::new(DEFAULT_MANUAL_PAGE.to_string()),
      grid_precision: Cell::new(grid_precision::DEFAULT_MM),
      grid_watchers: Rc::default(),
      auto_fit: Cell::new(false),
      fit_watchers: Rc::default(),
      work_area: work_area::State::default(),
      shortcuts: shortcuts::State::default(),
    }
  }

  /// Opens the persistent store. With `ephemeral` the settings live in a throw-away memory backend (smoke runs must
  /// not change the owner's real settings). Falls back to memory only when the schema is missing.
  pub fn open(ephemeral: bool) -> Self {
    let Some(schema) = find_schema() else {
      return Self::in_memory();
    };
    let backend = ephemeral.then(gio::memory_settings_backend_new);
    Self::on_backend(&schema, backend.as_ref())
  }

  fn on_backend(schema: &gio::SettingsSchema, backend: Option<&gio::SettingsBackend>) -> Self {
    Self {
      settings: Some(gio::Settings::new_full(schema, backend, None)),
      memory: RefCell::new(WindowLayout::default()),
      manual_page: RefCell::new(DEFAULT_MANUAL_PAGE.to_string()),
      grid_precision: Cell::new(grid_precision::DEFAULT_MM),
      grid_watchers: Rc::default(),
      auto_fit: Cell::new(false),
      fit_watchers: Rc::default(),
      work_area: work_area::State::default(),
      shortcuts: shortcuts::State::default(),
    }
  }

  /// The grid snap precision in mm (FR-12); a stored value outside the range gives the default.
  pub fn grid_precision(&self) -> f64 {
    let value = match &self.settings {
      Some(settings) => settings.double("grid-precision"),
      None => self.grid_precision.get(),
    };
    grid_precision::or_default(value)
  }

  /// Stores a new grid precision and tells the watchers. A value outside the range is refused and nothing changes.
  pub fn set_grid_precision(&self, value: f64) -> Result<(), String> {
    if !grid_precision::is_valid(value) {
      return Err(grid_precision::parse(&value.to_string()).err().unwrap_or_default());
    }
    match &self.settings {
      Some(settings) => {
        settings
          .set_double("grid-precision", value)
          .map_err(|error| error.to_string())?;
        gio::Settings::sync();
      }
      None => self.grid_precision.set(value),
    }
    self.notify_grid_watchers(value);
    Ok(())
  }

  fn notify_grid_watchers(&self, value: f64) {
    self.grid_watchers.borrow().iter().for_each(|watcher| watcher(value));
  }

  /// Calls `on_change` with the new precision whenever it is set, here or from outside (`gsettings set`).
  pub fn watch_grid_precision(&self, on_change: impl Fn(f64) + 'static) {
    self.grid_watchers.borrow_mut().push(Box::new(on_change));
  }

  /// Makes changes made from outside the application reach the watchers.
  pub fn follow_outside_grid_changes(&self) {
    let Some(settings) = &self.settings else {
      return;
    };
    let watchers = Rc::clone(&self.grid_watchers);
    settings.connect_changed(Some("grid-precision"), move |settings, key| {
      let value = grid_precision::or_default(settings.double(key));
      watchers.borrow().iter().for_each(|watcher| watcher(value));
    });
  }

  /// "Auto-fit view" (FR-19): the view fits the model by itself when its extent changes. Off by default.
  pub fn auto_fit(&self) -> bool {
    match &self.settings {
      Some(settings) => settings.boolean("auto-fit"),
      None => self.auto_fit.get(),
    }
  }

  /// Stores "Auto-fit view" and tells the watchers.
  pub fn set_auto_fit(&self, value: bool) -> Result<(), String> {
    match &self.settings {
      Some(settings) => {
        settings
          .set_boolean("auto-fit", value)
          .map_err(|error| error.to_string())?;
        gio::Settings::sync();
      }
      None => self.auto_fit.set(value),
    }
    self.fit_watchers.borrow().iter().for_each(|watcher| watcher(value));
    Ok(())
  }

  /// Calls `on_change` with the new value whenever "Auto-fit view" is set, here or from outside (`gsettings set`).
  pub fn watch_auto_fit(&self, on_change: impl Fn(bool) + 'static) {
    self.fit_watchers.borrow_mut().push(Box::new(on_change));
  }

  /// Makes changes of "Auto-fit view" made from outside the application reach the watchers.
  pub fn follow_outside_fit_changes(&self) {
    let Some(settings) = &self.settings else {
      return;
    };
    let watchers = Rc::clone(&self.fit_watchers);
    settings.connect_changed(Some("auto-fit"), move |settings, key| {
      let value = settings.boolean(key);
      watchers.borrow().iter().for_each(|watcher| watcher(value));
    });
  }

  /// The manual page the reader was on last (a file name; the manual checks that it exists).
  pub fn manual_page(&self) -> String {
    match &self.settings {
      Some(settings) => settings.string("manual-page").to_string(),
      None => self.manual_page.borrow().clone(),
    }
  }

  /// Remembers the manual page; a write error is ignored like for the layout.
  pub fn set_manual_page(&self, page: &str) {
    match &self.settings {
      Some(settings) => {
        let _ = settings.set_string("manual-page", page);
      }
      None => *self.manual_page.borrow_mut() = page.to_string(),
    }
  }

  /// True when values are persisted by GSettings.
  pub fn is_persistent(&self) -> bool {
    self.settings.is_some()
  }

  /// Loads the layout; invalid stored values are clamped or replaced by defaults.
  pub fn load(&self) -> WindowLayout {
    let Some(settings) = &self.settings else {
      return self.memory.borrow().clone();
    };
    let default = WindowLayout::default();
    WindowLayout {
      width: settings.int("window-width"),
      height: settings.int("window-height"),
      maximized: settings.boolean("window-maximized"),
      browser_visible: settings.boolean("browser-visible"),
      properties_visible: settings.boolean("properties-visible"),
      browser_width: settings.int("browser-width"),
      properties_width: settings.int("properties-width"),
      mesh_preset: MeshPreset::parse(settings.string("mesh-preset").as_str()).unwrap_or(default.mesh_preset),
    }
    .clamped()
  }

  /// Stores the layout (clamped first). Write errors are ignored: losing the layout is harmless.
  pub fn save(&self, layout: &WindowLayout) {
    let layout = layout.clone().clamped();
    if let Some(settings) = &self.settings {
      Self::write(settings, &layout);
    }
    *self.memory.borrow_mut() = layout;
  }

  fn write(settings: &gio::Settings, layout: &WindowLayout) {
    let ints = [
      ("window-width", layout.width),
      ("window-height", layout.height),
      ("browser-width", layout.browser_width),
      ("properties-width", layout.properties_width),
    ];
    let bools = [
      ("window-maximized", layout.maximized),
      ("browser-visible", layout.browser_visible),
      ("properties-visible", layout.properties_visible),
    ];
    let _ = ints.iter().try_for_each(|(key, value)| settings.set_int(key, *value));
    let _ = bools
      .iter()
      .try_for_each(|(key, value)| settings.set_boolean(key, *value));
    let _ = settings.set_string("mesh-preset", layout.mesh_preset.as_str());
    gio::Settings::sync();
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn defaults_are_inside_the_valid_ranges() {
    let layout = WindowLayout::default();
    assert_eq!(layout.clone().clamped(), layout);
  }

  #[test]
  fn hostile_sizes_are_clamped() {
    let hostile = WindowLayout {
      width: i32::MAX,
      height: -5,
      browser_width: i32::MIN,
      properties_width: 100_000,
      ..WindowLayout::default()
    }
    .clamped();
    assert_eq!(hostile.width, MAX_WINDOW_WIDTH);
    assert_eq!(hostile.height, MIN_WINDOW_HEIGHT);
    assert_eq!(hostile.browser_width, MIN_PANEL_WIDTH);
    assert_eq!(hostile.properties_width, MAX_PANEL_WIDTH);
  }

  #[test]
  fn a_layout_saved_by_an_older_version_below_the_floor_is_raised_to_it() {
    let old = WindowLayout {
      width: 400,
      height: 300,
      ..WindowLayout::default()
    }
    .clamped();
    assert_eq!((old.width, old.height), (MIN_WINDOW_WIDTH, 300));
  }

  #[test]
  fn presets_map_to_the_kernel_presets_in_order() {
    use daidalos_kernel::MeshQuality;
    assert_eq!(MeshPreset::Coarse.quality(), MeshQuality::Coarse);
    assert_eq!(MeshPreset::Normal.quality(), MeshQuality::Normal);
    assert_eq!(MeshPreset::Fine.quality(), MeshQuality::Fine);
  }

  #[test]
  fn mesh_preset_round_trips_and_rejects_unknown() {
    for preset in [MeshPreset::Coarse, MeshPreset::Normal, MeshPreset::Fine] {
      assert_eq!(MeshPreset::parse(preset.as_str()), Some(preset));
    }
    assert_eq!(MeshPreset::parse("ultra"), None);
    assert_eq!(MeshPreset::parse(""), None);
  }

  #[test]
  fn memory_store_keeps_clamped_layout() {
    let store = LayoutStore::in_memory();
    assert!(!store.is_persistent());
    assert_eq!(store.load(), WindowLayout::default());
    store.save(&WindowLayout {
      width: -1,
      browser_visible: false,
      ..WindowLayout::default()
    });
    let loaded = store.load();
    assert_eq!(loaded.width, MIN_WINDOW_WIDTH);
    assert!(!loaded.browser_visible);
  }

  const SCHEMA_XML: &str = include_str!("../data/io.github.Wyrmaster.Daidalos.gschema.xml");

  /// The text between `<key name="name"` and `</key>`.
  fn key_xml(name: &str) -> &'static str {
    let start = SCHEMA_XML
      .find(&format!("<key name=\"{name}\""))
      .expect("key exists in the schema");
    let rest = &SCHEMA_XML[start..];
    &rest[..rest.find("</key>").expect("key is closed")]
  }

  fn attribute(xml: &str, name: &str) -> i32 {
    let start = xml.find(&format!("{name}=\"")).expect("attribute exists") + name.len() + 2;
    let end = start + xml[start..].find('"').expect("attribute is closed");
    xml[start..end].parse().expect("attribute is a number")
  }

  fn default_of(name: &str) -> &'static str {
    let xml = key_xml(name);
    let start = xml.find("<default>").expect("default exists") + "<default>".len();
    &xml[start..start + xml[start..].find("</default>").expect("default is closed")]
  }

  #[test]
  fn the_manual_page_is_remembered_and_defaults_to_the_index() {
    let store = LayoutStore::in_memory();
    assert_eq!(store.manual_page(), "index.md");
    store.set_manual_page("shortcuts.md");
    assert_eq!(store.manual_page(), "shortcuts.md");
    assert_eq!(default_of("manual-page"), format!("\"{DEFAULT_MANUAL_PAGE}\""));
  }

  #[test]
  fn schema_ranges_match_the_constants() {
    let ranges = [
      ("window-width", MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH),
      ("window-height", MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT),
      ("browser-width", MIN_PANEL_WIDTH, MAX_PANEL_WIDTH),
      ("properties-width", MIN_PANEL_WIDTH, MAX_PANEL_WIDTH),
    ];
    for (name, min, max) in ranges {
      let xml = key_xml(name);
      assert_eq!((attribute(xml, "min"), attribute(xml, "max")), (min, max), "{name}");
    }
  }

  #[test]
  fn schema_defaults_match_the_default_layout() {
    let layout = WindowLayout::default();
    let expected = [
      ("window-width", layout.width.to_string()),
      ("window-height", layout.height.to_string()),
      ("window-maximized", layout.maximized.to_string()),
      ("browser-visible", layout.browser_visible.to_string()),
      ("properties-visible", layout.properties_visible.to_string()),
      ("browser-width", layout.browser_width.to_string()),
      ("properties-width", layout.properties_width.to_string()),
      ("mesh-preset", format!("\"{}\"", layout.mesh_preset.as_str())),
    ];
    for (name, value) in expected {
      assert_eq!(default_of(name), value, "{name}");
    }
  }

  #[test]
  fn schema_choices_match_the_mesh_presets() {
    let xml = key_xml("mesh-preset");
    for preset in [MeshPreset::Coarse, MeshPreset::Normal, MeshPreset::Fine] {
      assert!(xml.contains(&format!("<choice value=\"{}\"/>", preset.as_str())));
    }
    assert_eq!(xml.matches("<choice ").count(), 3);
  }

  #[test]
  fn auto_fit_is_off_by_default_and_watchers_hear_about_changes() {
    let store = LayoutStore::in_memory();
    assert!(!store.auto_fit());
    assert_eq!(default_of("auto-fit"), "false");
    let seen = Rc::new(Cell::new(false));
    let sink = Rc::clone(&seen);
    store.watch_auto_fit(move |value| sink.set(value));
    store.set_auto_fit(true).unwrap();
    assert!(store.auto_fit() && seen.get());
    store.set_auto_fit(false).unwrap();
    assert!(!store.auto_fit() && !seen.get());
  }

  #[test]
  fn the_grid_precision_defaults_to_one_and_a_refused_value_changes_nothing() {
    let store = LayoutStore::in_memory();
    assert_eq!(store.grid_precision(), 1.0);
    assert_eq!(default_of("grid-precision"), "1.0");
    assert!(store.set_grid_precision(0.25).is_ok());
    assert_eq!(store.grid_precision(), 0.25);
    for bad in [0.0, -1.0, 0.0001, 5000.0, f64::NAN] {
      assert!(store.set_grid_precision(bad).is_err(), "{bad}");
      assert_eq!(store.grid_precision(), 0.25, "the previous value stays in use");
    }
  }

  /// A store on a settings file at `path`, as a real installation keeps them; `None` without the compiled schema.
  fn store_on_file(path: &std::path::Path) -> Option<LayoutStore> {
    let schema = find_schema()?;
    let backend = gio::keyfile_settings_backend_new(path.to_str()?, "/io/github/Wyrmaster/Daidalos/", Some("daidalos"));
    Some(LayoutStore::on_backend(&schema, Some(&backend)))
  }

  #[test]
  fn the_grid_precision_is_still_there_after_a_restart() {
    let directory = std::env::temp_dir().join(format!("daidalos-settings-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("settings.ini");
    let first = store_on_file(&file).expect("the schema is compiled by build.rs in a debug build");
    assert_eq!(first.grid_precision(), 1.0, "a fresh file gives the default");
    first.set_grid_precision(0.125).unwrap();
    drop(first);
    let second = store_on_file(&file).unwrap();
    assert_eq!(
      second.grid_precision(),
      0.125,
      "a new store, as after a restart, reads the stored value"
    );
    std::fs::remove_dir_all(&directory).unwrap();
  }

  #[test]
  fn watchers_hear_about_a_new_grid_precision() {
    let store = LayoutStore::in_memory();
    let heard = Rc::new(Cell::new(0.0));
    let seen = Rc::clone(&heard);
    store.watch_grid_precision(move |value| seen.set(value));
    store.set_grid_precision(0.5).unwrap();
    assert_eq!(heard.get(), 0.5);
    let _ = store.set_grid_precision(0.0);
    assert_eq!(heard.get(), 0.5, "a refused value is not announced");
  }

  #[test]
  fn the_schema_range_of_the_grid_precision_matches_the_limits() {
    let xml = key_xml("grid-precision");
    assert!(xml.contains("type=\"d\""));
    for (name, value) in [("min", grid_precision::MIN_MM), ("max", grid_precision::MAX_MM)] {
      let start = xml.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
      let end = start + xml[start..].find('"').unwrap();
      assert_eq!(xml[start..end].parse::<f64>().unwrap(), value, "{name}");
    }
  }
}
