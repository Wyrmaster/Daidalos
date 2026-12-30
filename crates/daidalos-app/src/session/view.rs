//! What the browser and the viewport show, as opposed to what the document holds: the keys of rows, which items are
//! hidden and which row has the focus. None of it is part of the project file.

use std::collections::BTreeSet;

use daidalos_model::document::{BodyId, GroupId, StepId};

/// The four groups of the browser, in the order they are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
  Bodies,
  Sketches,
  Construction,
  Parameters,
}

impl Group {
  pub fn title(self) -> &'static str {
    match self {
      Self::Bodies => "Bodies",
      Self::Sketches => "Sketches",
      Self::Construction => "Construction",
      Self::Parameters => "Parameters",
    }
  }

  pub fn icon(self) -> &'static str {
    match self {
      Self::Bodies => "package-x-generic-symbolic",
      Self::Sketches => "document-edit-symbolic",
      Self::Construction => "view-grid-symbolic",
      Self::Parameters => "accessories-calculator-symbolic",
    }
  }
}

/// The identity of a row (and of what it stands for). A section header, a group of the owner (FR-24), a body, a step
/// (sketch, plane, axis) or a parameter (by name: names are unique).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowKey {
  Group(Group),
  UserGroup(GroupId),
  Body(BodyId),
  Step(StepId),
  Parameter(String),
}

impl RowKey {
  /// Whether the row has an eye (bodies, sketches, construction geometry and groups; a parameter has no shape to show).
  pub fn has_eye(&self) -> bool {
    matches!(self, Self::Body(_) | Self::Step(_) | Self::UserGroup(_))
  }

  /// Whether the view state keeps the visibility of the row: sketches and construction steps (a body's flag is in the
  /// document).
  pub fn can_hide(&self) -> bool {
    matches!(self, Self::Step(_))
  }

  /// Whether the user can rename what the row stands for.
  pub fn can_rename(&self) -> bool {
    !matches!(self, Self::Group(_))
  }
}

/// The view state of a session: hidden sketches and construction steps, and the row the properties panel shows while the
/// viewport selection is empty. The visibility of bodies is a flag in the document (`Body::visible`, an undoable edit);
/// sketches and construction steps have no such flag (T-35 draws them), so theirs lives here, is not saved and is kept
/// for deleted items so that an undo brings them back as they were.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewState {
  hidden: BTreeSet<RowKey>,
  /// The browser row that was picked last (not a body: bodies go through the viewport selection).
  pub focus: Option<RowKey>,
}

impl ViewState {
  pub fn is_visible(&self, key: &RowKey) -> bool {
    !self.hidden.contains(key)
  }

  /// Whether the rows look the same with `other` (everything but the focused row).
  pub fn same_rows(&self, other: &ViewState) -> bool {
    self.hidden == other.hidden
  }

  /// Returns whether anything changed.
  pub fn set_visible(&mut self, key: RowKey, visible: bool) -> bool {
    if !key.can_hide() {
      return false;
    }
    if visible {
      self.hidden.remove(&key)
    } else {
      self.hidden.insert(key)
    }
  }

  /// Hides everything in `all` except `keep`; returns whether anything changed.
  pub fn show_only(&mut self, keep: &RowKey, all: impl IntoIterator<Item = RowKey>) -> bool {
    let target: BTreeSet<RowKey> = all.into_iter().filter(|key| key != keep && key.can_hide()).collect();
    let changed = target != self.hidden;
    self.hidden = target;
    changed
  }

  /// Shows everything; returns whether anything was hidden.
  pub fn show_all(&mut self) -> bool {
    let changed = !self.hidden.is_empty();
    self.hidden.clear();
    changed
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const A: RowKey = RowKey::Step(StepId(1));
  const B: RowKey = RowKey::Step(StepId(2));

  #[test]
  fn items_are_visible_until_hidden() {
    let mut view = ViewState::default();
    assert!(view.is_visible(&A));
    assert!(view.set_visible(A, false));
    assert!(!view.is_visible(&A) && view.is_visible(&B));
    assert!(!view.set_visible(A, false), "hiding twice changes nothing");
    assert!(view.set_visible(A, true));
  }

  #[test]
  fn the_focus_does_not_change_the_rows() {
    let mut view = ViewState::default();
    let before = view.clone();
    view.focus = Some(A);
    assert!(view.same_rows(&before));
    view.set_visible(B, false);
    assert!(!view.same_rows(&before));
  }

  #[test]
  fn only_sketches_and_construction_steps_are_kept_here() {
    let mut view = ViewState::default();
    assert!(!view.set_visible(RowKey::Parameter("a".into()), false));
    assert!(!view.set_visible(RowKey::Group(Group::Bodies), false));
    assert!(
      !view.set_visible(RowKey::Body(BodyId(1)), false),
      "a body's flag is in the document"
    );
    assert!(RowKey::Body(BodyId(1)).has_eye() && !RowKey::Body(BodyId(1)).can_hide());
    assert!(!RowKey::Group(Group::Bodies).can_rename());
  }

  #[test]
  fn show_only_hides_the_rest_and_show_all_brings_them_back() {
    let mut view = ViewState::default();
    assert!(view.show_only(&A, [A, B]));
    assert!(view.is_visible(&A) && !view.is_visible(&B));
    assert!(!view.show_only(&A, [A, B]), "the same request changes nothing");
    assert!(view.show_all());
    assert!(!view.show_all());
  }
}
