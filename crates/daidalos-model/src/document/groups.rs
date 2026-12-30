//! Group operations of a document: create, rename, move, dissolve, the tree for the browser, selection helpers and
//! the upkeep of the membership after a rebuild.
//!
//! Every edit is atomic and leaves the document valid ([`Document::check_groups`] runs after each one). Groups never
//! change the timeline, the bodies or the geometry.

use std::collections::{BTreeMap, BTreeSet};

use super::Document;
use super::error::{DocumentError, DocumentResult};
use super::group::{Group, GroupEntry, GroupItem, GroupKind};
use super::ids::{BodyId, GroupId};
use super::names::check_name;
use super::step::StepKind;
use crate::rebuild::{Model, StepStatus};

/// The most groups a document holds.
pub const MAX_GROUPS: usize = 10_000;

fn bad(message: impl Into<String>) -> DocumentError {
  DocumentError::BadGroup(message.into())
}

impl Document {
  /// All groups in document order (the order among siblings).
  pub fn groups(&self) -> &[Group] {
    &self.groups
  }

  /// A group by id.
  pub fn group(&self, id: GroupId) -> Option<&Group> {
    self.groups.iter().find(|group| group.id == id)
  }

  /// The group an item is directly in, or `None` when it sits at the top of its section.
  pub fn group_of(&self, item: GroupItem) -> Option<GroupId> {
    self
      .groups
      .iter()
      .find(|group| group.members.contains(&item))
      .map(|group| group.id)
  }

  /// The group a sub-group is directly in.
  pub fn parent_of_group(&self, id: GroupId) -> Option<GroupId> {
    self.group(id).and_then(|group| group.parent)
  }

  /// Whether a sketch or body of the document exists.
  pub fn item_exists(&self, item: GroupItem) -> bool {
    match item {
      GroupItem::Body(id) => self.body(id).is_some(),
      GroupItem::Sketch(id) => self
        .step(id)
        .is_some_and(|step| matches!(step.kind, StepKind::Sketch(_))),
    }
  }

  /// The rows directly below `parent` (or at the top of the section of `kind` for `None`): sub-groups in document
  /// order first, then the items. At the top the items are those in no group: bodies in the order of their records,
  /// sketches in timeline order. Below a group they are its members in their saved order.
  pub fn group_children(&self, parent: Option<GroupId>, kind: GroupKind) -> Vec<GroupEntry> {
    let mut rows: Vec<GroupEntry> = self
      .groups
      .iter()
      .filter(|group| group.parent == parent && group.kind == kind)
      .map(|group| GroupEntry::Group(group.id))
      .collect();
    match parent {
      Some(id) => {
        let members = self.group(id).map(|group| group.members.as_slice()).unwrap_or_default();
        rows.extend(members.iter().map(|item| GroupEntry::Item(*item)));
      }
      None => rows.extend(self.ungrouped(kind).into_iter().map(GroupEntry::Item)),
    }
    rows
  }

  /// The items of a kind that are in no group.
  pub fn ungrouped(&self, kind: GroupKind) -> Vec<GroupItem> {
    let grouped: BTreeSet<GroupItem> = self
      .groups
      .iter()
      .flat_map(|group| group.members.iter().copied())
      .collect();
    let all: Vec<GroupItem> = match kind {
      GroupKind::Bodies => self.bodies.iter().map(|body| GroupItem::Body(body.id)).collect(),
      GroupKind::Sketches => self
        .timeline
        .iter()
        .filter(|step| matches!(step.kind, StepKind::Sketch(_)))
        .map(|step| GroupItem::Sketch(step.id))
        .collect(),
    };
    all.into_iter().filter(|item| !grouped.contains(item)).collect()
  }

  /// Every item inside a group, nested groups included, in browser order (sub-groups before the group's own items).
  pub fn group_items(&self, id: GroupId) -> DocumentResult<Vec<GroupItem>> {
    let group = self.group(id).ok_or(DocumentError::UnknownGroup(id))?;
    let mut found = Vec::new();
    let mut stack = vec![GroupEntry::Group(group.id)];
    while let Some(entry) = stack.pop() {
      match entry {
        GroupEntry::Item(item) => found.push(item),
        GroupEntry::Group(current) => {
          let rows = self.group_children(Some(current), group.kind);
          stack.extend(rows.into_iter().rev());
        }
      }
    }
    Ok(found)
  }

  /// The bodies inside a group, nested groups included. A group of sketches gives none.
  pub fn group_bodies(&self, id: GroupId) -> DocumentResult<Vec<BodyId>> {
    Ok(
      self
        .group_items(id)?
        .into_iter()
        .filter_map(|item| match item {
          GroupItem::Body(body) => Some(body),
          GroupItem::Sketch(_) => None,
        })
        .collect(),
    )
  }

  /// The selection helper: the bodies picked one by one followed by the bodies of the picked groups (nested ones
  /// included), each body once. Unknown groups and groups of sketches add nothing (AC-24.5).
  pub fn expand_bodies(&self, bodies: &[BodyId], groups: &[GroupId]) -> Vec<BodyId> {
    let mut seen = BTreeSet::new();
    let from_groups = groups.iter().flat_map(|id| self.group_bodies(*id).unwrap_or_default());
    bodies
      .iter()
      .copied()
      .chain(from_groups)
      .filter(|body| seen.insert(*body))
      .collect()
  }

  /// Makes an empty group at the end of its siblings. The parent, when given, must be a group of the same kind.
  pub fn create_group(&mut self, name: String, kind: GroupKind, parent: Option<GroupId>) -> DocumentResult<GroupId> {
    check_name(&name)?;
    self.edit_groups(|document| {
      if document.groups.len() >= MAX_GROUPS {
        return Err(DocumentError::TooMany {
          what: "groups",
          limit: MAX_GROUPS,
        });
      }
      let id = GroupId(document.next_group_id);
      document.next_group_id = super::next_id(document.next_group_id, "group")?;
      document.groups.push(Group {
        id,
        name,
        kind,
        parent,
        members: Vec::new(),
      });
      Ok(id)
    })
  }

  /// Renames a group; any valid name, duplicates allowed.
  pub fn rename_group(&mut self, id: GroupId, name: String) -> DocumentResult<()> {
    check_name(&name)?;
    self.edit_groups(|document| {
      document.group_mut(id)?.name = name;
      Ok(())
    })
  }

  /// Moves a group into another group of the same kind, or to the top (`None`); it becomes the last of its new
  /// siblings. Refused for a group of the other kind, for itself and for one of its own sub-groups.
  pub fn move_group(&mut self, id: GroupId, to: Option<GroupId>) -> DocumentResult<()> {
    self.edit_groups(|document| {
      let index = document
        .groups
        .iter()
        .position(|group| group.id == id)
        .ok_or(DocumentError::UnknownGroup(id))?;
      let mut group = document.groups.remove(index);
      group.parent = to;
      document.groups.push(group);
      Ok(())
    })
  }

  /// Moves a sketch or body into a group (`Some`) at `index` among its members (the end when `None` or too large), or
  /// out of every group to the top of its section (`None`). Refused for an item that does not exist and for a group
  /// of the other kind.
  pub fn move_item(&mut self, item: GroupItem, to: Option<GroupId>, index: Option<usize>) -> DocumentResult<()> {
    if !self.item_exists(item) {
      return Err(match item {
        GroupItem::Body(id) => DocumentError::UnknownBody(id),
        GroupItem::Sketch(id) => DocumentError::UnknownStep(id),
      });
    }
    self.edit_groups(|document| {
      document
        .groups
        .iter_mut()
        .for_each(|group| group.members.retain(|member| *member != item));
      if let Some(target) = to {
        let group = document.group_mut(target)?;
        let at = index.unwrap_or(group.members.len()).min(group.members.len());
        group.members.insert(at, item);
      }
      Ok(())
    })
  }

  /// Dissolves a group: its sub-groups and items move to the group above (or to the section) and the group is
  /// removed. Nothing inside is deleted (AC-24.6).
  pub fn dissolve_group(&mut self, id: GroupId) -> DocumentResult<()> {
    self.edit_groups(|document| {
      let index = document
        .groups
        .iter()
        .position(|group| group.id == id)
        .ok_or(DocumentError::UnknownGroup(id))?;
      let removed = document.groups.remove(index);
      document
        .groups
        .iter_mut()
        .filter(|group| group.parent == Some(id))
        .for_each(|group| group.parent = removed.parent);
      if let Some(parent) = removed.parent {
        document.group_mut(parent)?.members.extend(removed.members);
      }
      Ok(())
    })
  }

  /// Deleting a group is dissolving it: the contents are never deleted with it.
  pub fn delete_group(&mut self, id: GroupId) -> DocumentResult<()> {
    self.dissolve_group(id)
  }

  /// After an edit that added steps or bodies and was rebuilt: new bodies join the group of the body they were made
  /// from. A body counts as new when it is not in `known` (the body ids from before that edit), is in no group, and
  /// its step refers to a body that is in a group; the first body the step refers to decides (the target of a
  /// Combine). Returns the bodies that joined. Pass `known` only after such an edit, never on undo, redo, load or a
  /// stale rebuild: there every body that came back would count as new and be pulled into a group.
  pub fn adopt_new_bodies(&mut self, known: &BTreeSet<BodyId>) -> Vec<BodyId> {
    let mut joined = Vec::new();
    let mut membership = self.membership();
    for body in self.bodies.clone() {
      let item = GroupItem::Body(body.id);
      if known.contains(&body.id) || membership.contains_key(&item) {
        continue;
      }
      let super::body::BodyKind::Solid { created_by } = body.kind else {
        continue;
      };
      let source = self
        .step(created_by)
        .and_then(|step| step.kind.references().bodies.first().copied());
      let target = source.and_then(|source| membership.get(&GroupItem::Body(source)).copied());
      if let Some(group) = target.and_then(|id| self.group_mut(id).ok()) {
        group.members.push(item);
        membership.insert(item, group.id);
        joined.push(body.id);
      }
    }
    joined
  }

  /// After a rebuild: a body whose step was built but that is not in the model any more (a Combine tool, for
  /// example) leaves its group. Bodies of steps that were not built (suppressed, failed, rolled back) stay. Returns
  /// the bodies that left. The model must be the model of this document.
  pub fn drop_vanished_bodies(&mut self, model: &Model) -> Vec<BodyId> {
    if model.is_cancelled() {
      return Vec::new();
    }
    let membership = self.membership();
    let gone: BTreeSet<BodyId> = self
      .bodies
      .iter()
      .filter(|body| membership.contains_key(&GroupItem::Body(body.id)))
      .filter(|body| Self::vanished(body, model))
      .map(|body| body.id)
      .collect();
    for group in &mut self.groups {
      group
        .members
        .retain(|member| !matches!(member, GroupItem::Body(id) if gone.contains(id)));
    }
    gone.into_iter().collect()
  }

  fn vanished(body: &super::body::Body, model: &Model) -> bool {
    match body.kind {
      super::body::BodyKind::Solid { created_by } => {
        model.body(body.id).is_none()
          && model
            .report(created_by)
            .is_some_and(|report| report.status == StepStatus::Built)
      }
      super::body::BodyKind::Mesh { .. } => false,
    }
  }

  /// Both rebuild upkeep steps in the right order (new bodies first, so one that came from a vanished body still
  /// joins its group). `known` follows the rule of [`Document::adopt_new_bodies`]: only after an edit that added
  /// steps or bodies, never on undo, redo, load or a stale rebuild. Returns whether any membership changed.
  pub fn apply_model_groups(&mut self, known: &BTreeSet<BodyId>, model: &Model) -> bool {
    if model.is_cancelled() {
      return false;
    }
    let joined = self.adopt_new_bodies(known);
    let left = self.drop_vanished_bodies(model);
    !joined.is_empty() || !left.is_empty()
  }

  /// Takes out the members that do not exist any more; called where bodies and steps are removed.
  pub(super) fn prune_groups(&mut self) {
    let existing = self.existing_items();
    for group in &mut self.groups {
      group.members.retain(|item| existing.contains(item));
    }
  }

  /// Every sketch and body of the document, once.
  fn existing_items(&self) -> BTreeSet<GroupItem> {
    let bodies = self.bodies.iter().map(|body| GroupItem::Body(body.id));
    let sketches = self
      .timeline
      .iter()
      .filter(|step| matches!(step.kind, StepKind::Sketch(_)))
      .map(|step| GroupItem::Sketch(step.id));
    bodies.chain(sketches).collect()
  }

  /// The group of every grouped item, built once for loops.
  fn membership(&self) -> BTreeMap<GroupItem, GroupId> {
    self
      .groups
      .iter()
      .flat_map(|group| group.members.iter().map(|item| (*item, group.id)))
      .collect()
  }

  fn group_mut(&mut self, id: GroupId) -> DocumentResult<&mut Group> {
    self
      .groups
      .iter_mut()
      .find(|group| group.id == id)
      .ok_or(DocumentError::UnknownGroup(id))
  }

  /// Runs an edit; when it or the check afterwards fails, the groups are put back as they were.
  fn edit_groups<T>(&mut self, edit: impl FnOnce(&mut Self) -> DocumentResult<T>) -> DocumentResult<T> {
    let saved = (self.groups.clone(), self.next_group_id);
    let result = edit(self).and_then(|value| self.check_groups().map(|()| value));
    if result.is_err() {
      (self.groups, self.next_group_id) = saved;
    }
    result
  }

  /// The group rules: limits, ids, names, parents (they exist, same kind, no cycle) and members (they exist, of the
  /// group's kind, in one group only).
  pub(super) fn check_groups(&self) -> DocumentResult<()> {
    if self.groups.len() > MAX_GROUPS {
      return Err(DocumentError::TooMany {
        what: "groups",
        limit: MAX_GROUPS,
      });
    }
    if self.next_group_id == 0 || self.next_group_id == u64::MAX {
      return Err(DocumentError::BadId {
        what: "group counter",
        id: self.next_group_id,
      });
    }
    let mut kinds = BTreeMap::new();
    for group in &self.groups {
      if group.id.0 >= self.next_group_id || kinds.insert(group.id, group.kind).is_some() {
        return Err(DocumentError::BadId {
          what: "group",
          id: group.id.0,
        });
      }
      check_name(&group.name)?;
    }
    self.check_group_parents(&kinds)?;
    self.check_group_members()
  }

  fn check_group_parents(&self, kinds: &BTreeMap<GroupId, GroupKind>) -> DocumentResult<()> {
    for group in &self.groups {
      if let Some(parent) = group.parent {
        match kinds.get(&parent) {
          None => return Err(bad(format!("group {} is in the unknown group {parent}", group.id))),
          Some(kind) if *kind != group.kind => {
            return Err(bad(format!(
              "group {} is in group {parent} of the other kind",
              group.id
            )));
          }
          Some(_) => {}
        }
      }
    }
    self.check_group_cycles()
  }

  fn check_group_cycles(&self) -> DocumentResult<()> {
    let parents: BTreeMap<GroupId, Option<GroupId>> =
      self.groups.iter().map(|group| (group.id, group.parent)).collect();
    let mut sound = BTreeSet::new();
    for group in &self.groups {
      let mut path = BTreeSet::new();
      let mut current = Some(group.id);
      while let Some(id) = current.filter(|id| !sound.contains(id)) {
        if !path.insert(id) {
          return Err(bad(format!("group {id} is inside itself")));
        }
        current = parents[&id];
      }
      sound.extend(path);
    }
    Ok(())
  }

  fn check_group_members(&self) -> DocumentResult<()> {
    let total: usize = self.groups.iter().map(|group| group.members.len()).sum();
    if total > self.bodies.len() + self.timeline.len() {
      return Err(bad("the groups hold more items than the document has"));
    }
    let existing = self.existing_items();
    let mut seen = BTreeSet::new();
    for group in &self.groups {
      for item in &group.members {
        if item.kind() != group.kind {
          return Err(bad(format!("group {} holds an item of the other kind", group.id)));
        }
        if !seen.insert(*item) {
          return Err(bad(format!("{item:?} is in more than one group")));
        }
        if !existing.contains(item) {
          return Err(bad(format!("group {} holds {item:?}, which does not exist", group.id)));
        }
      }
    }
    Ok(())
  }
}
