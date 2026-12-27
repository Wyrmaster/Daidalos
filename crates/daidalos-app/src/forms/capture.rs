//! A reference field in "select" mode takes what the user picks in the viewport: this turns the selection into the
//! references the field wants (pure; the lookup of face and edge references is passed in).

use daidalos_model::document::{AxisRef, PlaneRef, ProfileRef, StepId};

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
    RefKind::Profile | RefKind::Sketch => Some(PickFilter::Profiles),
    RefKind::Plane => Some(PickFilter::Faces),
    RefKind::Axis => Some(PickFilter::Edges),
    RefKind::Path => None,
  }
}

fn reference(
  kind: RefKind,
  item: &SelectionItem,
  lookup: &dyn Fn(&SelectionItem) -> Result<ItemReference, String>,
) -> Result<Option<RefValue>, String> {
  match (kind, item.kind(), item) {
    (RefKind::Body, ItemKind::Body, SelectionItem::Body(id)) => Ok(Some(RefValue::Body(*id))),
    (RefKind::Profile, ItemKind::Profile, SelectionItem::Profile { sketch, profile }) => {
      Ok(Some(RefValue::Profile(ProfileRef {
        sketch: StepId(*sketch),
        profile: *profile,
      })))
    }
    (RefKind::Sketch, ItemKind::Profile, SelectionItem::Profile { sketch, .. }) => {
      Ok(Some(RefValue::Sketch(StepId(*sketch))))
    }
    (RefKind::Face | RefKind::Plane, ItemKind::Face, _) | (RefKind::Edge | RefKind::Axis, ItemKind::Edge, _) => {
      Ok(Some(face_or_edge(kind, lookup(item)?)))
    }
    _ => Ok(None),
  }
}

/// A planar face is also a plane and a straight edge an axis (the kernel checks that when the step is built).
fn face_or_edge(kind: RefKind, found: ItemReference) -> RefValue {
  match (kind, found) {
    (RefKind::Plane, ItemReference::Face(face)) => RefValue::Plane(PlaneRef::Face { face }),
    (RefKind::Axis, ItemReference::Edge(edge)) => RefValue::Axis(AxisRef::Edge { edge }),
    (_, ItemReference::Face(face)) => RefValue::Face(face),
    (_, ItemReference::Edge(edge)) => RefValue::Edge(edge),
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
  fn profiles_are_picked_with_the_profile_filter_and_other_items_are_skipped() {
    let items = [
      SelectionItem::Body(BodyId(1)),
      SelectionItem::Profile { sketch: 4, profile: 99 },
      SelectionItem::Profile { sketch: 4, profile: 7 },
    ];
    assert_eq!(
      from_selection(RefKind::Profile, &items, &lookup),
      Ok(vec![
        RefValue::Profile(ProfileRef {
          sketch: StepId(4),
          profile: 99
        }),
        RefValue::Profile(ProfileRef {
          sketch: StepId(4),
          profile: 7
        })
      ])
    );
    assert_eq!(
      filter_for(RefKind::Profile),
      Some(crate::viewport::selection::PickFilter::Profiles)
    );
    assert_eq!(from_selection(RefKind::Body, &items[1..], &lookup), Ok(Vec::new()));
  }
}
