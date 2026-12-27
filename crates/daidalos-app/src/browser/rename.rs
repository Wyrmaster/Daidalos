//! A rename in progress and what keys and the loss of focus do to it. Plain data, so the rules are tested without a
//! display.

use crate::session::RowKey;

/// A row being renamed: what the field holds and what is wrong with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editing {
  pub key: RowKey,
  pub text: String,
  pub error: Option<String>,
}

/// What to do with the rename after an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
  /// Keep the field open.
  Stay,
  /// Drop the change.
  Cancel,
  /// Make the change.
  Commit,
}

impl Editing {
  pub fn new(key: RowKey, text: String) -> Self {
    Self { key, text, error: None }
  }

  /// Escape in the field.
  pub fn escape(&self) -> Outcome {
    Outcome::Cancel
  }

  /// The field lost the focus. A name that passes the checks is kept, one that does not is dropped. When the whole
  /// window lost the focus (the user switched to another application) nothing happens: the field is still there when
  /// the window comes back.
  pub fn focus_lost(&self, window_active: bool) -> Outcome {
    match (window_active, &self.error) {
      (false, _) => Outcome::Stay,
      (true, None) => Outcome::Commit,
      (true, Some(_)) => Outcome::Cancel,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn editing(error: Option<&str>) -> Editing {
    Editing {
      key: RowKey::Parameter("a".into()),
      text: "b".into(),
      error: error.map(str::to_string),
    }
  }

  #[test]
  fn escape_always_cancels() {
    assert_eq!(editing(None).escape(), Outcome::Cancel);
    assert_eq!(editing(Some("taken")).escape(), Outcome::Cancel);
  }

  #[test]
  fn losing_the_focus_keeps_a_valid_name_and_drops_an_invalid_one() {
    assert_eq!(editing(None).focus_lost(true), Outcome::Commit);
    assert_eq!(editing(Some("already in use")).focus_lost(true), Outcome::Cancel);
  }

  #[test]
  fn a_deactivated_window_does_not_end_the_rename() {
    assert_eq!(editing(None).focus_lost(false), Outcome::Stay);
    assert_eq!(editing(Some("bad")).focus_lost(false), Outcome::Stay);
  }

  #[test]
  fn a_new_rename_starts_without_a_problem() {
    let fresh = Editing::new(RowKey::Parameter("a".into()), "a".into());
    assert_eq!(fresh.error, None);
    assert_eq!(fresh.text, "a");
  }
}
