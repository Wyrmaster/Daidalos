//! The questions and file choosers of export and import.

use adw::prelude::*;
use daidalos_io::export::ExportFormat;
use gtk::{gio, glib};
use std::path::{Path, PathBuf};

/// Tells the user why something failed.
pub fn show_error(window: &adw::ApplicationWindow, heading: &str, message: &str) {
  let dialog = adw::AlertDialog::new(Some(heading), Some(message));
  dialog.add_response("ok", "_OK");
  dialog.present(Some(window));
}

/// Shows what the export found (open meshes, skipped bodies) and asks whether to write the file anyway.
pub async fn ask_export_anyway(window: &adw::ApplicationWindow, warnings: &str) -> bool {
  let dialog = adw::AlertDialog::new(Some("Export with warnings?"), Some(warnings));
  dialog.add_responses(&[("cancel", "_Cancel"), ("export", "_Export Anyway")]);
  dialog.set_response_appearance("export", adw::ResponseAppearance::Suggested);
  dialog.set_close_response("cancel");
  dialog.choose_future(Some(window)).await == "export"
}

/// Asks whether the file `name` that already exists may be replaced.
pub async fn ask_overwrite(window: &adw::ApplicationWindow, name: &str) -> bool {
  let dialog = adw::AlertDialog::new(
    Some(&format!("Replace \u{201c}{name}\u{201d}?")),
    Some("A file with this name exists already. Exporting replaces it."),
  );
  dialog.add_responses(&[("cancel", "_Cancel"), ("replace", "_Replace")]);
  dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
  dialog.set_close_response("cancel");
  dialog.choose_future(Some(window)).await == "replace"
}

fn filters_of(filters: &[gtk::FileFilter]) -> gio::ListStore {
  let store = gio::ListStore::new::<gtk::FileFilter>();
  for filter in filters {
    store.append(filter);
  }
  store
}

fn filter(name: &str, suffixes: &[&str]) -> gtk::FileFilter {
  let filter = gtk::FileFilter::new();
  filter.set_name(Some(name));
  for suffix in suffixes {
    filter.add_suffix(suffix);
  }
  filter
}

/// The path the user picked, `None` when the chooser was dismissed.
fn picked(result: Result<gio::File, glib::Error>) -> Option<PathBuf> {
  result.ok().and_then(|file| file.path())
}

/// Lets the user pick where to write; `name` is the suggested file name.
pub async fn choose_export(window: &adw::ApplicationWindow, name: &str, format: ExportFormat) -> Option<PathBuf> {
  let only = filter(format.label(), &[format.extension()]);
  let dialog = gtk::FileDialog::builder()
    .title("Export")
    .filters(&filters_of(std::slice::from_ref(&only)))
    .default_filter(&only)
    .build();
  dialog.set_initial_name(Some(name));
  picked(dialog.save_future(Some(window)).await)
}

/// Lets the user pick a STEP, STL or 3MF file. The format is detected by content, so every file may be chosen.
pub async fn choose_import(window: &adw::ApplicationWindow) -> Option<PathBuf> {
  let models = filter("3D models (STEP, STL, 3MF)", &["step", "stp", "stl", "3mf"]);
  let all = filter("All files", &[]);
  all.add_pattern("*");
  let dialog = gtk::FileDialog::builder()
    .title("Import")
    .filters(&filters_of(&[models.clone(), all]))
    .default_filter(&models)
    .build();
  picked(dialog.open_future(Some(window)).await)
}

/// The path with `extension` added when the name has none (a typed name without one); `true` when it was added.
pub fn with_extension(path: PathBuf, extension: &str) -> (PathBuf, bool) {
  if path.extension().is_some() {
    return (path, false);
  }
  (Path::new(&path).with_added_extension(extension), true)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_name_without_extension_gets_the_one_of_the_format() {
    assert_eq!(
      with_extension(PathBuf::from("/tmp/part"), "stl"),
      (PathBuf::from("/tmp/part.stl"), true)
    );
    assert_eq!(
      with_extension(PathBuf::from("/tmp/part.v2"), "3mf"),
      (PathBuf::from("/tmp/part.v2"), false)
    );
    assert_eq!(
      with_extension(PathBuf::from("/tmp/part.step"), "stl"),
      (PathBuf::from("/tmp/part.step"), false)
    );
  }
}
