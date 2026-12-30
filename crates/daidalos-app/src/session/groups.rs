//! The edits of the browser groups (FR-24): making, filling, moving and dissolving groups, the visibility of a group
//! and the upkeep after a rebuild. Group edits are undoable document edits that need no rebuild.

use daidalos_model::document::{BodyId, Document, GroupId, GroupItem, GroupKind};
use daidalos_model::rebuild::Model;

use super::{Change, EditError, EditResult, RowKey, Session};

/// Something the owner moves between groups: a sketch or a body, or a whole group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
  Item(GroupItem),
  Group(GroupId),
}

impl Moved {
  /// The kind of group that may hold it.
  pub fn kind(self, document: &Document) -> Option<GroupKind> {
    match self {
      Self::Item(item) => Some(item.kind()),
      Self::Group(id) => document.group(id).map(|group| group.kind),
    }
  }
}

/// Where moved things go: into a group (or the top of the section), at a place among its members when `index` is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
  pub to: Option<GroupId>,
  pub index: Option<usize>,
}

/// Moves `moved` to `place`, one by one in order; an edit of a `Document`.
pub fn apply_move(document: &mut Document, moved: &[Moved], place: Place) -> EditResult<()> {
  let mut index = place.index;
  for thing in moved {
    match *thing {
      Moved::Item(item) => {
        document.move_item(item, place.to, index)?;
        index = index.map(|at| at + 1);
      }
      Moved::Group(id) => document.move_group(id, place.to)?,
    }
  }
  Ok(())
}

impl Session {
  /// Makes a group below `parent` and moves `members` into it, as one undo entry.
  pub fn group_things(
    &self,
    name: &str,
    kind: GroupKind,
    parent: Option<GroupId>,
    members: &[Moved],
  ) -> EditResult<GroupId> {
    self.edit_no_rebuild(format!("Group into '{name}'"), |document| {
      let id = document.create_group(name.to_string(), kind, parent)?;
      apply_move(
        document,
        members,
        Place {
          to: Some(id),
          index: None,
        },
      )?;
      Ok(id)
    })
  }

  /// Moves things into a group, to the top of their section or before an item (one undo entry). A move that changes nothing makes no undo entry.
  pub fn move_things(&self, moved: &[Moved], place: Place) -> EditResult<()> {
    let mut copy = Document::clone(&self.document());
    apply_move(&mut copy, moved, place)?;
    if copy == *self.document() {
      return Ok(());
    }
    self.edit_no_rebuild("Move to group", |document| apply_move(document, moved, place))
  }

  /// Shows or hides everything in a group, nested groups included: bodies by their flag (one undo entry), sketches in
  /// the view state.
  pub(super) fn set_group_visible(&self, id: GroupId, visible: bool) {
    let items = self.document().group_items(id).unwrap_or_default();
    let bodies: Vec<BodyId> = items
      .iter()
      .filter_map(|item| match item {
        GroupItem::Body(body) => Some(*body),
        GroupItem::Sketch(_) => None,
      })
      .collect();
    self.set_bodies_of_group(id, &bodies, visible);
    let mut changed = false;
    for item in items {
      if let GroupItem::Sketch(step) = item {
        changed |= self.inner.borrow_mut().view.set_visible(RowKey::Step(step), visible);
      }
    }
    if changed {
      self.notify(Change::View);
    }
  }

  fn set_bodies_of_group(&self, id: GroupId, bodies: &[BodyId], visible: bool) {
    if bodies.is_empty() {
      return;
    }
    let name = self.name_of(&RowKey::UserGroup(id)).unwrap_or_default();
    let label = format!("{} '{name}'", if visible { "Show" } else { "Hide" });
    let result = self.edit_no_rebuild(label, |document| {
      bodies
        .iter()
        .try_for_each(|body| document.set_body_visible(*body, visible).map_err(EditError::from))
    });
    if let Err(error) = result {
      eprintln!("daidalos: {error}");
    }
  }

  /// After a rebuild that became the newest model: new bodies join the group of the body they came from and bodies a
  /// Combine tool used up leave theirs (T-109). Returns whether a membership changed. `known` is used up once.
  pub(super) fn store_groups(&self, model: &Model) -> bool {
    let mut inner = self.inner.borrow_mut();
    let known = inner.known_bodies.take();
    if inner.history.document().groups().is_empty() {
      return false;
    }
    let result = inner.history.amend(|document| {
      Ok::<_, std::convert::Infallible>(match &known {
        Some(known) => document.apply_model_groups(known, model),
        None => !document.drop_vanished_bodies(model).is_empty(),
      })
    });
    result.unwrap_or(false)
  }
}
