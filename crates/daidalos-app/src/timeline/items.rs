//! What the timeline shows, as plain data (no GTK): one item per step with its icon, its state and whether the rollback
//! marker has put it out of the model, the position of the marker, and the arithmetic of dragging it.

use daidalos_model::document::{Document, StepId, StepKind, StepState};

/// How a step is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
  /// Built, or not rebuilt yet.
  Normal,
  /// Switched off by the user.
  Suppressed,
  /// The last rebuild failed with this message (or a step it depended on was deleted).
  Failed(String),
}

/// One step of the timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
  pub id: StepId,
  pub name: String,
  pub icon: String,
  pub mark: Mark,
  /// After the rollback marker: not part of the model for now.
  pub rolled_back: bool,
}

impl Item {
  /// The error message of a failed step.
  pub fn error(&self) -> Option<&str> {
    match &self.mark {
      Mark::Failed(message) => Some(message),
      _ => None,
    }
  }

  pub fn is_suppressed(&self) -> bool {
    self.mark == Mark::Suppressed
  }
}

/// The icon of a kind of step: the icon of the tool that makes it, a pencil for sketches.
pub fn icon_name(kind: &StepKind) -> String {
  match kind {
    StepKind::Sketch(_) => "document-edit-symbolic".to_string(),
    StepKind::Imported(_) => "document-open-symbolic".to_string(),
    other => format!("daidalos-{}-symbolic", other.default_name().to_lowercase()),
  }
}

fn mark_of(state: &StepState) -> Mark {
  match state {
    StepState::Suppressed => Mark::Suppressed,
    StepState::Error(message) => Mark::Failed(message.clone()),
    StepState::Ok | StepState::Stale => Mark::Normal,
  }
}

/// The items of the document, in timeline order.
pub fn items(document: &Document) -> Vec<Item> {
  let counted = marker_gap(document);
  document
    .timeline()
    .iter()
    .enumerate()
    .map(|(index, step)| Item {
      id: step.id,
      name: step.name.clone(),
      icon: icon_name(&step.kind),
      mark: mark_of(&step.state),
      rolled_back: index >= counted,
    })
    .collect()
}

/// Where the rollback marker is: the number of steps before it (1 to the length; the length when it is at the end).
pub fn marker_gap(document: &Document) -> usize {
  let length = document.timeline().len();
  document
    .rollback()
    .and_then(|id| document.step_index(id))
    .map_or(length, |index| index + 1)
}

/// The step to roll back to for a marker in `gap`; `None` for the end of the timeline. A gap before the first step
/// is the first step.
pub fn rollback_for(document: &Document, gap: usize) -> Option<StepId> {
  let steps = document.timeline();
  if gap >= steps.len() {
    return None;
  }
  steps.get(gap.max(1) - 1).map(|step| step.id)
}

/// The gap the marker is in when the pointer is at `x`, from the horizontal centres of the steps (in order): the gap
/// after the last step whose centre lies left of the pointer, but never before the first step.
pub fn gap_at(x: f64, centres: &[f64]) -> usize {
  let passed = centres.iter().filter(|centre| **centre < x).count();
  passed.clamp(1.min(centres.len()), centres.len())
}

/// The entries of the context menu of a step (and what they do); the widget builds the menu from this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
  Edit,
  Rename,
  Suppress,
  Unsuppress,
  RollbackHere,
  RollForward,
  MoveEarlier,
  MoveLater,
  Delete,
}

impl MenuAction {
  /// The name of the action in the `timeline` group.
  pub fn name(self) -> &'static str {
    match self {
      Self::Edit => "edit",
      Self::Rename => "rename",
      Self::Suppress => "suppress",
      Self::Unsuppress => "unsuppress",
      Self::RollbackHere => "rollback",
      Self::RollForward => "roll-forward",
      Self::MoveEarlier => "move-earlier",
      Self::MoveLater => "move-later",
      Self::Delete => "delete",
    }
  }

  pub fn label(self) -> &'static str {
    match self {
      Self::Edit => "_Edit\u{2026}",
      Self::Rename => "_Rename\u{2026}",
      Self::Suppress => "_Suppress",
      Self::Unsuppress => "_Unsuppress",
      Self::RollbackHere => "Roll _Back to Here",
      Self::RollForward => "Roll _Forward to End",
      Self::MoveEarlier => "Move E_arlier",
      Self::MoveLater => "Move _Later",
      Self::Delete => "_Delete\u{2026}",
    }
  }
}

/// The sections of the context menu of the step at `index` of `items`; `editable` says whether a dialog edits it and `gap` is where the marker is.
pub fn menu_sections(items: &[Item], index: usize, editable: bool, gap: usize) -> Vec<Vec<MenuAction>> {
  let Some(item) = items.get(index) else {
    return Vec::new();
  };
  let mut sections = Vec::new();
  let mut first = Vec::new();
  if editable {
    first.push(MenuAction::Edit);
  }
  first.push(MenuAction::Rename);
  first.push(if item.is_suppressed() {
    MenuAction::Unsuppress
  } else {
    MenuAction::Suppress
  });
  sections.push(first);
  let mut marker = Vec::new();
  if gap != index + 1 {
    marker.push(MenuAction::RollbackHere);
  }
  if gap < items.len() {
    marker.push(MenuAction::RollForward);
  }
  if !marker.is_empty() {
    sections.push(marker);
  }
  let mut moves = Vec::new();
  if index > 0 {
    moves.push(MenuAction::MoveEarlier);
  }
  if index + 1 < items.len() {
    moves.push(MenuAction::MoveLater);
  }
  if !moves.is_empty() {
    sections.push(moves);
  }
  sections.push(vec![MenuAction::Delete]);
  sections
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::demo::build_demo;
  use daidalos_model::document::Document;

  fn solids() -> Document {
    Document::clone(build_demo("solids").unwrap().document())
  }

  fn plain(name: &str) -> Item {
    Item {
      id: StepId(1),
      name: name.into(),
      icon: String::new(),
      mark: Mark::Normal,
      rolled_back: false,
    }
  }

  #[test]
  fn every_step_has_an_item_with_the_icon_of_its_tool() {
    let document = solids();
    let shown = items(&document);
    assert_eq!(shown.len(), document.timeline().len());
    assert_eq!(shown[0].name, "Base sketch");
    assert_eq!(shown[0].icon, "document-edit-symbolic");
    assert_eq!(shown[4].icon, "daidalos-plane-symbolic");
    assert!(shown.iter().all(|item| !item.rolled_back && item.mark == Mark::Normal));
  }

  #[test]
  fn every_kind_of_step_has_an_icon_that_exists_in_the_icon_files() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/icons/scalable/actions");
    let kinds = [
      "extrude", "revolve", "sweep", "loft", "fillet", "chamfer", "shell", "hole", "draft", "mirror", "pattern",
      "move", "scale", "combine", "plane", "axis",
    ];
    for kind in kinds {
      assert!(
        directory.join(format!("daidalos-{kind}-symbolic.svg")).exists(),
        "{kind}"
      );
    }
  }

  #[test]
  fn the_marker_hides_the_steps_after_it() {
    let mut document = solids();
    assert_eq!(marker_gap(&document), 6);
    let third = document.timeline()[2].id;
    document.set_rollback(Some(third)).unwrap();
    assert_eq!(marker_gap(&document), 3);
    let flags: Vec<bool> = items(&document).iter().map(|item| item.rolled_back).collect();
    assert_eq!(flags, [false, false, false, true, true, true]);
    assert_eq!(rollback_for(&document, 3), Some(third));
    assert_eq!(rollback_for(&document, 6), None);
    assert_eq!(
      rollback_for(&document, 0),
      Some(document.timeline()[0].id),
      "never before the first step"
    );
  }

  #[test]
  fn states_become_marks() {
    let mut document = solids();
    let (first, second) = (document.timeline()[0].id, document.timeline()[1].id);
    document.set_step_state(first, StepState::Suppressed).unwrap();
    document
      .set_step_state(second, StepState::Error("radius is too large".into()))
      .unwrap();
    let shown = items(&document);
    assert!(shown[0].is_suppressed() && shown[0].error().is_none());
    assert_eq!(shown[1].error(), Some("radius is too large"));
    assert_eq!(shown[2].error(), None);
  }

  #[test]
  fn the_pointer_picks_the_gap_by_the_centres_of_the_steps() {
    let centres = [50.0, 150.0, 250.0];
    assert_eq!(gap_at(-20.0, &centres), 1, "never before the first step");
    assert_eq!(gap_at(100.0, &centres), 1);
    assert_eq!(gap_at(151.0, &centres), 2);
    assert_eq!(gap_at(200.0, &centres), 2);
    assert_eq!(gap_at(260.0, &centres), 3);
    assert_eq!(gap_at(9999.0, &centres), 3);
    assert_eq!(gap_at(10.0, &[]), 0);
  }

  #[test]
  fn the_menu_offers_what_applies() {
    let mut shown = vec![plain("a"), plain("b"), plain("c")];
    shown[1].mark = Mark::Suppressed;
    let first = menu_sections(&shown, 0, true, 3);
    assert_eq!(first[0], [MenuAction::Edit, MenuAction::Rename, MenuAction::Suppress]);
    assert_eq!(first[1], [MenuAction::RollbackHere]);
    assert_eq!(first[2], [MenuAction::MoveLater]);
    assert_eq!(first.last().unwrap(), &[MenuAction::Delete]);
    let middle = menu_sections(&shown, 1, false, 2);
    assert_eq!(middle[0], [MenuAction::Rename, MenuAction::Unsuppress]);
    assert_eq!(
      middle[1],
      [MenuAction::RollForward],
      "the marker is already after this step"
    );
    assert_eq!(middle[2], [MenuAction::MoveEarlier, MenuAction::MoveLater]);
    let last = menu_sections(&shown, 2, false, 3);
    assert_eq!(last[1], [MenuAction::MoveEarlier], "nothing to roll at the end");
    assert!(menu_sections(&shown, 9, true, 3).is_empty());
    assert_eq!(
      menu_sections(&shown[..1], 0, false, 1).len(),
      2,
      "a lone step cannot move or roll"
    );
  }
}
