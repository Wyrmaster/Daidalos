//! The dialogs of file handling: save-changes question, errors and the file choosers.

use super::decision::{Answer, Reason, RecoveryAnswer, answer_of, recovery_answer_of, recovery_text};
use adw::prelude::*;
use gtk::{gio, glib};
use std::path::PathBuf;

/// Asks what to do with the changes of the document called `name`.
pub async fn ask_unsaved(window: &adw::ApplicationWindow, name: &str, reason: &Reason) -> Answer {
  let dialog = adw::AlertDialog::new(
    Some(&format!("Save changes to \u{201c}{name}\u{201d}?")),
    Some(&reason.detail()),
  );
  dialog.add_responses(&[("cancel", "_Cancel"), ("discard", "_Discard"), ("save", "_Save")]);
  dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
  dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
  dialog.set_default_response(Some("save"));
  dialog.set_close_response("cancel");
  answer_of(dialog.choose_future(Some(window)).await.as_str())
}

/// Tells the user why something failed.
pub fn show_error(window: &adw::ApplicationWindow, heading: &str, message: &str) {
  let dialog = adw::AlertDialog::new(Some(heading), Some(message));
  dialog.add_response("ok", "_OK");
  dialog.present(Some(window));
}

/// Asks whether the recovery copies found at start should be restored; closing the dialog answers "later".
pub async fn ask_recovery(window: &adw::ApplicationWindow, count: usize, original: Option<&str>) -> RecoveryAnswer {
  let dialog = adw::AlertDialog::new(Some("Recover your work?"), Some(&recovery_text(count, original)));
  dialog.add_responses(&[("later", "_Later"), ("discard", "_Discard"), ("recover", "_Recover")]);
  dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
  dialog.set_response_appearance("recover", adw::ResponseAppearance::Suggested);
  dialog.set_default_response(Some("recover"));
  dialog.set_close_response("later");
  recovery_answer_of(dialog.choose_future(Some(window)).await.as_str())
}

/// Asks whether the file `name` that already exists may be replaced.
pub async fn ask_overwrite(window: &adw::ApplicationWindow, name: &str) -> bool {
  let dialog = adw::AlertDialog::new(
    Some(&format!("Replace \u{201c}{name}\u{201d}?")),
    Some("A file with this name exists already. Saving replaces it."),
  );
  dialog.add_responses(&[("cancel", "_Cancel"), ("replace", "_Replace")]);
  dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
  dialog.set_close_response("cancel");
  dialog.choose_future(Some(window)).await == "replace"
}

fn project_dialog(title: &str) -> gtk::FileDialog {
  let filter = gtk::FileFilter::new();
  filter.set_name(Some("Daidalos projects"));
  filter.add_suffix(daidalos_io::project::PROJECT_EXTENSION);
  let filters = gio::ListStore::new::<gtk::FileFilter>();
  filters.append(&filter);
  gtk::FileDialog::builder()
    .title(title)
    .filters(&filters)
    .default_filter(&filter)
    .build()
}

/// The path the user picked, `None` when the chooser was dismissed.
fn picked(result: Result<gio::File, glib::Error>) -> Option<PathBuf> {
  result.ok().and_then(|file| file.path())
}

/// Lets the user pick a project to open.
pub async fn choose_open(window: &adw::ApplicationWindow) -> Option<PathBuf> {
  picked(project_dialog("Open Project").open_future(Some(window)).await)
}

/// Lets the user pick where to save; `name` is the suggested file name.
pub async fn choose_save(window: &adw::ApplicationWindow, name: &str) -> Option<PathBuf> {
  let dialog = project_dialog("Save Project");
  dialog.set_initial_name(Some(name));
  picked(dialog.save_future(Some(window)).await)
}
