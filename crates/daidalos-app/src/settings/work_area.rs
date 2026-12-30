//! The colour scheme of the 3D work area (FR-22, T-99): follow the application, or stay light or dark. Only the work
//! area uses it; menus, header, timeline, browser and properties keep the application's scheme. The pure enum is here
//! with the store methods that persist it; the schema choices repeat the three names (a test compares them).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gio;
use gtk::gio::prelude::*;

use super::LayoutStore;

/// The settings key.
const KEY: &str = "work-area-scheme";

/// What the work area looks like, whatever the application's scheme is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkAreaScheme {
  #[default]
  Follow,
  Light,
  Dark,
}

impl WorkAreaScheme {
  /// Every choice in the order of the settings window.
  pub const ALL: [Self; 3] = [Self::Follow, Self::Light, Self::Dark];

  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Follow => "follow",
      Self::Light => "light",
      Self::Dark => "dark",
    }
  }

  /// The name shown in the settings window.
  pub const fn label(self) -> &'static str {
    match self {
      Self::Follow => "Follow the app",
      Self::Light => "Light",
      Self::Dark => "Dark",
    }
  }

  /// Parses a stored value; anything unknown gives `None`.
  pub fn parse(text: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|scheme| scheme.as_str() == text)
  }

  /// Whether the work area is dark when the application is dark (`app_dark`) or light.
  pub const fn is_dark(self, app_dark: bool) -> bool {
    match self {
      Self::Follow => app_dark,
      Self::Light => false,
      Self::Dark => true,
    }
  }
}

/// The observers of the work-area scheme.
type Watchers = RefCell<Vec<Box<dyn Fn(WorkAreaScheme)>>>;

/// The scheme and its observers inside a `LayoutStore` (the scheme itself only when there are no settings).
#[derive(Default)]
pub struct State {
  memory: Cell<WorkAreaScheme>,
  watchers: Rc<Watchers>,
}

impl LayoutStore {
  /// The stored work-area scheme; an unknown stored value gives `Follow`.
  pub fn work_area(&self) -> WorkAreaScheme {
    match &self.settings {
      Some(settings) => WorkAreaScheme::parse(settings.string(KEY).as_str()).unwrap_or_default(),
      None => self.work_area.memory.get(),
    }
  }

  /// Stores the scheme and tells the watchers.
  pub fn set_work_area(&self, scheme: WorkAreaScheme) {
    match &self.settings {
      Some(settings) => {
        let _ = settings.set_string(KEY, scheme.as_str());
        gio::Settings::sync();
      }
      None => self.work_area.memory.set(scheme),
    }
    self
      .work_area
      .watchers
      .borrow()
      .iter()
      .for_each(|watcher| watcher(scheme));
  }

  /// Calls `on_change` with the new scheme whenever it is set, here or from outside (`gsettings set`).
  pub fn watch_work_area(&self, on_change: impl Fn(WorkAreaScheme) + 'static) {
    self.work_area.watchers.borrow_mut().push(Box::new(on_change));
  }

  /// Makes changes made from outside the application reach the watchers.
  pub fn follow_outside_work_area_changes(&self) {
    let Some(settings) = &self.settings else {
      return;
    };
    let watchers = Rc::clone(&self.work_area.watchers);
    settings.connect_changed(Some(KEY), move |settings, key| {
      let scheme = WorkAreaScheme::parse(settings.string(key).as_str()).unwrap_or_default();
      watchers.borrow().iter().for_each(|watcher| watcher(scheme));
    });
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn names_round_trip_and_unknown_ones_are_refused() {
    for scheme in WorkAreaScheme::ALL {
      assert_eq!(WorkAreaScheme::parse(scheme.as_str()), Some(scheme));
    }
    assert_eq!(WorkAreaScheme::parse("sepia"), None);
    assert_eq!(WorkAreaScheme::parse(""), None);
    assert_eq!(WorkAreaScheme::parse("Light"), None);
  }

  #[test]
  fn the_default_follows_the_app() {
    assert_eq!(WorkAreaScheme::default(), WorkAreaScheme::Follow);
    assert_eq!(LayoutStore::in_memory().work_area(), WorkAreaScheme::Follow);
  }

  #[test]
  fn the_work_area_is_dark_by_choice_or_by_the_app() {
    assert!(WorkAreaScheme::Follow.is_dark(true));
    assert!(!WorkAreaScheme::Follow.is_dark(false));
    for app_dark in [true, false] {
      assert!(!WorkAreaScheme::Light.is_dark(app_dark));
      assert!(WorkAreaScheme::Dark.is_dark(app_dark));
    }
  }

  #[test]
  fn a_new_scheme_is_kept_and_announced() {
    let store = LayoutStore::in_memory();
    let heard = Rc::new(Cell::new(WorkAreaScheme::Follow));
    let seen = Rc::clone(&heard);
    store.watch_work_area(move |scheme| seen.set(scheme));
    store.set_work_area(WorkAreaScheme::Dark);
    assert_eq!(store.work_area(), WorkAreaScheme::Dark);
    assert_eq!(heard.get(), WorkAreaScheme::Dark);
  }

  fn schema_key() -> &'static str {
    let xml = include_str!("../../data/io.github.Wyrmaster.Daidalos.gschema.xml");
    let start = xml
      .find(&format!("<key name=\"{KEY}\""))
      .expect("the key is in the schema");
    &xml[start..start + xml[start..].find("</key>").unwrap()]
  }

  #[test]
  fn the_schema_choices_and_default_match_the_enum() {
    let xml = schema_key();
    for scheme in WorkAreaScheme::ALL {
      assert!(xml.contains(&format!("<choice value=\"{}\"/>", scheme.as_str())));
    }
    assert_eq!(xml.matches("<choice ").count(), WorkAreaScheme::ALL.len());
    assert!(xml.contains(&format!(
      "<default>\"{}\"</default>",
      WorkAreaScheme::default().as_str()
    )));
  }

  #[test]
  fn the_scheme_is_still_there_after_a_restart() {
    let directory = std::env::temp_dir().join(format!("daidalos-work-area-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("settings.ini");
    let open = || {
      let schema = super::super::find_schema().expect("the schema is compiled by build.rs in a debug build");
      let path = file.to_str().unwrap();
      let backend = gio::keyfile_settings_backend_new(path, "/io/github/Wyrmaster/Daidalos/", Some("daidalos"));
      LayoutStore::on_backend(&schema, Some(&backend))
    };
    let first = open();
    assert_eq!(
      first.work_area(),
      WorkAreaScheme::Follow,
      "a fresh file gives the default"
    );
    first.set_work_area(WorkAreaScheme::Light);
    drop(first);
    assert_eq!(open().work_area(), WorkAreaScheme::Light);
    std::fs::remove_dir_all(&directory).unwrap();
  }
}
