//! A reference field in "select" mode takes what the user picks in the viewport: this turns the selection into the
//! references the field wants (pure; the lookup of face and edge references is passed in).

use super::field::{RefKind, RefValue};
use crate::viewport::selection::{ItemKind, SelectionItem};
use crate::viewport::widget::ItemReference;

/// The selection filter that makes picking the thing easy.
pub fn filter_for(kind: RefKind) -> Option<crate::viewport::selection::PickFilter> {
  use crate::viewport::selection::PickFilter;
  match kind {
    RefKind::Face => Some(PickFilter::Faces),
    RefKind::Edge => Some(PickFilter::Edges),
    RefKind::Body => Some(PickFilter::Bodies),
    RefKind::Profile => None,
  }
}

fn reference(
  kind: RefKind,
  item: &SelectionItem,
  lookup: &dyn Fn(&SelectionItem) -> Result<ItemReference, String>,
) -> Result<Option<RefValue>, String> {
  match (kind, item.kind(), item) {
    (RefKind::Body, ItemKind::Body, SelectionItem::Body(id)) => Ok(Some(RefValue::Body(*id))),
    (RefKind::Face, ItemKind::Face, _) | (RefKind::Edge, ItemKind::Edge, _) => match lookup(item)? {
      ItemReference::Face(face) => Ok(Some(RefValue::Face(face))),
      ItemReference::Edge(edge) => Ok(Some(RefValue::Edge(edge))),
    },
    _ => Ok(None),
  }
}

/// The references of the items that fit `kind`; items of other kinds are skipped. The message says why a face or edge
/// could not be referenced (the selection is stale while a rebuild runs).
pub fn from_selection(
  kind: RefKind,
  items: &[SelectionItem],
  lookup: &dyn Fn(&SelectionItem) -> Result<ItemReference, String>,
) -> Result<Vec<RefValue>, String> {
  let mut found = Vec::new();
  for item in items {
    found.extend(reference(kind, item, lookup)?);
  }
  Ok(found)
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_model::document::BodyId;

  fn lookup(_: &SelectionItem) -> Result<ItemReference, String> {
    Err("stale".to_string())
  }

  #[test]
  fn bodies_are_taken_and_other_kinds_are_skipped() {
    let items = [
      SelectionItem::Body(BodyId(2)),
      SelectionItem::Face {
        body: BodyId(2),
        index: 1,
      },
    ];
    let found = from_selection(RefKind::Body, &items, &lookup).unwrap();
    assert_eq!(found, vec![RefValue::Body(BodyId(2))]);
  }

  #[test]
  fn a_face_that_cannot_be_referenced_gives_the_reason() {
    let items = [SelectionItem::Face {
      body: BodyId(1),
      index: 0,
    }];
    assert_eq!(from_selection(RefKind::Face, &items, &lookup), Err("stale".to_string()));
    assert_eq!(from_selection(RefKind::Edge, &items, &lookup), Ok(Vec::new()));
  }

  #[test]
  fn a_profile_cannot_be_picked_in_the_viewport_yet() {
    let items = [SelectionItem::Body(BodyId(1))];
    assert_eq!(from_selection(RefKind::Profile, &items, &lookup), Ok(Vec::new()));
    assert_eq!(filter_for(RefKind::Profile), None);
  }
}
