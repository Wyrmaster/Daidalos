//! Named groups: a tidy-up of sketches or bodies in the browser. Groups are not steps; the timeline and the
//! geometry never depend on them.

use serde::{Deserialize, Serialize};

use super::ids::{BodyId, GroupId, StepId};

/// What a group holds. A group holds one kind only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupKind {
  /// Bodies.
  Bodies,
  /// Sketches (sketch steps).
  Sketches,
}

/// A sketch or a body that can be a member of a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupItem {
  /// A body.
  Body(BodyId),
  /// A sketch, by the id of its step.
  Sketch(StepId),
}

impl GroupItem {
  /// The kind of group that may hold this item.
  pub fn kind(self) -> GroupKind {
    match self {
      Self::Body(_) => GroupKind::Bodies,
      Self::Sketch(_) => GroupKind::Sketches,
    }
  }
}

/// A group. Sub-groups name their parent; the order of the groups in the document is the order among siblings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
  /// The id.
  pub id: GroupId,
  /// A free name; duplicates are allowed.
  pub name: String,
  /// What it holds.
  pub kind: GroupKind,
  /// The group above, or `None` for the top of the Sketches or Bodies section.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub parent: Option<GroupId>,
  /// The items directly in this group, in browser order; sub-groups are not listed here.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub members: Vec<GroupItem>,
}

/// One row below a parent in the browser tree: a sub-group or an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupEntry {
  /// A sub-group.
  Group(GroupId),
  /// A sketch or body.
  Item(GroupItem),
}
