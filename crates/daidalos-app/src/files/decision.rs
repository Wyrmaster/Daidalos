//! The decisions of file handling that need no widgets: what an answer means, what the dialogs say, how the recent
//! list looks. Kept apart so they are tested.

/// What the unsaved changes are about to be dropped for. Open is asked once, after the file was chosen and read (so a
/// cancelled chooser or an unreadable file never asks), not before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
  Close,
  New,
  /// Opening the project with this name.
  Open(String),
}

impl Reason {
  /// The sentence under the heading of the question.
  pub fn detail(&self) -> String {
    match self {
      Self::Close => "If you do not save, the changes since the last save are lost.".to_string(),
      Self::New => {
        "If you do not save, the changes since the last save are lost when the new document is made.".to_string()
      }
      Self::Open(name) => format!(
        "Opening \u{201c}{name}\u{201d} replaces the document. If you do not save, the changes since the last save are lost."
      ),
    }
  }
}

/// The answer to "save the changes first?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
  Save,
  Discard,
  Cancel,
}

/// The response id of the dialog as an answer; anything unknown (Esc included) cancels.
pub fn answer_of(response: &str) -> Answer {
  match response {
    "save" => Answer::Save,
    "discard" => Answer::Discard,
    _ => Answer::Cancel,
  }
}

/// Whether the action that waited for the answer (close, New, Open) may run. `save` is only called for Save, and the
/// action runs only when it worked: a failed save must never be followed by the thing that drops the document.
pub fn proceeds(answer: Answer, save: impl FnOnce() -> bool) -> bool {
  match answer {
    Answer::Discard => true,
    Answer::Save => save(),
    Answer::Cancel => false,
  }
}

/// What a finished write means for the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveState {
  /// The file holds what the document still is: it counts as saved.
  Saved,
  /// The document was edited, undone or replaced while the file was written: the file exists, but the document is still
  /// unsaved.
  Changed,
}

/// Compares the `Session::serial` the saved state was captured at with the one now.
pub fn save_state(started: u64, now: u64) -> SaveState {
  if started == now {
    SaveState::Saved
  } else {
    SaveState::Changed
  }
}

/// The answer to the offer to recover copies left by a crash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAnswer {
  Recover,
  /// Delete all copies.
  Discard,
  /// Decide at the next start: nothing is deleted. Also what closing the dialog means.
  Later,
}

pub fn recovery_answer_of(response: &str) -> RecoveryAnswer {
  match response {
    "recover" => RecoveryAnswer::Recover,
    "discard" => RecoveryAnswer::Discard,
    _ => RecoveryAnswer::Later,
  }
}

/// The text of the recovery offer: what was found and what each answer does to the copies.
pub fn recovery_text(count: usize, original: Option<&str>) -> String {
  let what = original.map_or_else(
    || "an unsaved document".to_string(),
    |path| format!("\u{201c}{path}\u{201d}"),
  );
  let more = match count {
    0 | 1 => String::new(),
    n => format!(" {} older copies were found as well.", n - 1),
  };
  format!(
    "Daidalos did not close properly. A copy of {what} was saved automatically.{more}\n\n\
     Recover opens the newest copy and, once it is safe again, deletes all older ones. Discard deletes all copies. \
     Later keeps them and asks again at the next start."
  )
}

/// A recent entry: its label and URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentEntry {
  pub label: String,
  pub uri: String,
}

/// The entries of the recent menu from `(uri, base name)` pairs; a URI without a base name is its own label.
pub fn recent_entries(items: Vec<(String, Option<String>)>) -> Vec<RecentEntry> {
  items
    .into_iter()
    .map(|(uri, name)| RecentEntry {
      label: name.unwrap_or_else(|| uri.clone()),
      uri,
    })
    .collect()
}

/// The name of the document in the title, the dialogs and the suggested file name.
pub const UNTITLED: &str = "Untitled";

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_question_for_open_names_the_file_that_replaces_the_document() {
    assert!(
      Reason::Open("part".into())
        .detail()
        .contains("\u{201c}part\u{201d} replaces the document")
    );
    assert!(!Reason::Close.detail().contains("replaces"));
    assert!(Reason::New.detail().contains("new document"));
  }

  #[test]
  fn a_save_counts_only_when_the_document_did_not_move() {
    assert_eq!(save_state(4, 4), SaveState::Saved);
    assert_eq!(save_state(4, 5), SaveState::Changed);
  }

  #[test]
  fn escape_and_unknown_responses_cancel() {
    assert_eq!(answer_of("save"), Answer::Save);
    assert_eq!(answer_of("discard"), Answer::Discard);
    assert_eq!(answer_of("cancel"), Answer::Cancel);
    assert_eq!(answer_of("close"), Answer::Cancel);
  }

  #[test]
  fn the_action_runs_after_a_discard_or_a_successful_save_only() {
    assert!(proceeds(Answer::Discard, || panic!("nothing is saved")));
    assert!(proceeds(Answer::Save, || true));
    assert!(!proceeds(Answer::Save, || false), "a failed save keeps the document");
    assert!(!proceeds(Answer::Cancel, || panic!("nothing is saved")));
  }

  #[test]
  fn closing_the_recovery_dialog_keeps_the_copies() {
    assert_eq!(recovery_answer_of("recover"), RecoveryAnswer::Recover);
    assert_eq!(recovery_answer_of("discard"), RecoveryAnswer::Discard);
    assert_eq!(recovery_answer_of("later"), RecoveryAnswer::Later);
    assert_eq!(recovery_answer_of("close"), RecoveryAnswer::Later);
  }

  #[test]
  fn the_recovery_text_names_the_file_the_older_copies_and_the_answers() {
    let text = recovery_text(3, Some("/a/part.daidalos"));
    assert!(text.contains("\u{201c}/a/part.daidalos\u{201d}") && text.contains("2 older copies"));
    assert!(text.contains("deletes all older ones") && text.contains("Later keeps them"));
    let single = recovery_text(1, None);
    assert!(single.contains("an unsaved document") && !single.contains("older copies were"));
  }

  #[test]
  fn recent_entries_are_labelled_by_file_name() {
    let entries = recent_entries(vec![
      ("file:///a/part.daidalos".into(), Some("part.daidalos".into())),
      ("sftp://host/b".into(), None),
    ]);
    assert_eq!(entries[0].label, "part.daidalos");
    assert_eq!(entries[1].label, "sftp://host/b");
  }
}
