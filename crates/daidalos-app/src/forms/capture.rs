//! A reference field in "select" mode takes what the user picks in the viewport: this turns the selection into the
//! references the field wants (pure; the lookup of face and edge references is passed in).

use daidalos_model::document::{AxisRef, PlaneRef, ProfileRef, StepId};

use super::field::{RefKind, RefValue};
use crate::viewport::origin::{OriginPick, OriginWanted};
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
    RefKind::Point => Some(PickFilter::Vertices),
    RefKind::Path => Some(PickFilter::Profiles),
    RefKind::Feature => None,
  }
}

/// What a click on the origin axes or planes of the viewport stands for in a field of this kind (FR-27): the three axis
/// lines for an axis field, the three quads for a plane field, nothing for the others.
pub fn origin_wanted(kind: RefKind) -> OriginWanted {
  OriginWanted {
    axes: kind == RefKind::Axis,
    planes: kind == RefKind::Plane,
  }
}

/// The reference a field of this kind takes from a click on an origin axis or plane (the same as its list choice);
/// `None` when the field asks for something else.
pub fn origin_value(kind: RefKind, pick: OriginPick) -> Option<RefValue> {
  match (kind, pick) {
    (RefKind::Axis, OriginPick::Axis(axis)) => Some(RefValue::Axis(AxisRef::Origin { axis })),
    (RefKind::Plane, OriginPick::Plane(plane)) => Some(RefValue::Plane(PlaneRef::Origin { plane })),
    _ => None,
  }
}

/// What a pick stands for besides itself in a field that collects edges: the edges of a picked face, the tangent chain of
/// a picked edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PickRules {
  pub tangent_chain: bool,
  pub face_edges: bool,
}

/// The filter of a field's select mode: faces are pickable too when their edges are wanted.
pub fn filter_with(kind: RefKind, rules: PickRules) -> Option<crate::viewport::selection::PickFilter> {
  match (kind, rules.face_edges) {
    (RefKind::Edge, true) => Some(crate::viewport::selection::PickFilter::Smart),
    _ => filter_for(kind),
  }
}

/// What the viewport gives for expanding a pick: the edges of a face and the tangent chain of an edge.
pub trait Expander {
  fn edges_of_face(&self, face: &SelectionItem) -> Result<Vec<SelectionItem>, String>;
  fn tangent_chain(&self, edge: &SelectionItem) -> Result<Vec<SelectionItem>, String>;
  /// The closed profiles of a sketch (as selection items); the message says why there are none.
  fn profiles_of(&self, sketch: u64) -> Result<Vec<SelectionItem>, String>;
}

/// The items one pick stands for under the rules (the pick itself when nothing applies).
pub fn expand_item(
  kind: RefKind,
  rules: PickRules,
  item: &SelectionItem,
  expander: &dyn Expander,
) -> Result<Vec<SelectionItem>, String> {
  match (kind, item.kind()) {
    (RefKind::Edge, ItemKind::Face) if rules.face_edges => expander.edges_of_face(item),
    (RefKind::Edge, ItemKind::Edge) if rules.tangent_chain => expander.tangent_chain(item),
    (RefKind::Profile, ItemKind::Sketch | ItemKind::SketchElement) => item
      .sketch()
      .map_or_else(|| Ok(vec![*item]), |sketch| expander.profiles_of(sketch)),
    _ => Ok(vec![*item]),
  }
}

fn reference(
  kind: RefKind,
  item: &SelectionItem,
  lookup: &dyn Fn(&SelectionItem) -> Result<ItemReference, String>,
) -> Result<Option<RefValue>, String> {
  match (kind, item.kind(), item) {
    (RefKind::Body, _, other) => Ok(other.body().map(RefValue::Body)),
    (RefKind::Profile, ItemKind::Profile, SelectionItem::Profile { sketch, profile }) => {
      Ok(Some(RefValue::Profile(ProfileRef {
        sketch: StepId(*sketch),
        profile: *profile,
      })))
    }
    (RefKind::Sketch, ItemKind::Profile | ItemKind::Sketch | ItemKind::SketchElement, other) => {
      Ok(other.sketch().map(|sketch| RefValue::Sketch(StepId(sketch))))
    }
    (RefKind::Face | RefKind::Plane, ItemKind::Face, _)
    | (RefKind::Edge | RefKind::Axis, ItemKind::Edge, _)
    | (RefKind::Point, ItemKind::Vertex, _)
    | (RefKind::Path, ItemKind::SketchElement, _) => Ok(Some(face_or_edge(kind, lookup(item)?))),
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
    (_, ItemReference::Point(point)) => RefValue::Point(point),
    (_, ItemReference::Path(path)) => RefValue::Path(path),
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
    let value = reference(kind, item, lookup)?;
    found.extend(value.filter(|value| !found.contains(value)));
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
      SelectionItem::Profile { sketch: 1, profile: 2 },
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

  /// Edge 7 of body 1 is the tangent chain 7, 8, 9; face 2 has the edges 4, 5, 6.
  struct Fake;

  impl Expander for Fake {
    fn edges_of_face(&self, face: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
      let SelectionItem::Face { body, .. } = face else {
        return Err("not a face".to_string());
      };
      Ok((4..7).map(|index| SelectionItem::Edge { body: *body, index }).collect())
    }

    fn tangent_chain(&self, edge: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
      let SelectionItem::Edge { body, .. } = edge else {
        return Err("not an edge".to_string());
      };
      Ok(
        (7..10)
          .map(|index| SelectionItem::Edge { body: *body, index })
          .collect(),
      )
    }

    /// Sketch 4 has two profiles, every other sketch none.
    fn profiles_of(&self, sketch: u64) -> Result<Vec<SelectionItem>, String> {
      if sketch != 4 {
        return Err("no closed profile".to_string());
      }
      Ok(
        (1..3)
          .map(|profile| SelectionItem::Profile { sketch, profile })
          .collect(),
      )
    }
  }

  #[test]
  fn a_sketch_stands_for_its_profiles_for_a_profile_field_and_for_itself_for_a_sketch_field() {
    let rules = PickRules::default();
    let sketch = SelectionItem::Sketch { sketch: 4 };
    let edge = SelectionItem::SketchElement { sketch: 4, element: 2 };
    assert_eq!(expand_item(RefKind::Profile, rules, &sketch, &Fake).unwrap().len(), 2);
    assert_eq!(expand_item(RefKind::Profile, rules, &edge, &Fake).unwrap().len(), 2);
    let profile = SelectionItem::Profile { sketch: 4, profile: 1 };
    assert_eq!(expand_item(RefKind::Profile, rules, &profile, &Fake), Ok(vec![profile]));
    assert_eq!(
      expand_item(RefKind::Profile, rules, &SelectionItem::Sketch { sketch: 9 }, &Fake),
      Err("no closed profile".to_string()),
      "a sketch without a closed profile says why"
    );
    let lookup = |_: &SelectionItem| Err("unused".to_string());
    assert_eq!(
      from_selection(RefKind::Sketch, &[sketch, edge, profile], &lookup),
      Ok(vec![RefValue::Sketch(StepId(4))])
    );
  }

  #[test]
  fn any_part_of_a_body_is_a_click_on_the_body() {
    let lookup = |_: &SelectionItem| Err("unused".to_string());
    let face = SelectionItem::Face {
      body: BodyId(3),
      index: 1,
    };
    assert_eq!(
      from_selection(RefKind::Body, &[face], &lookup),
      Ok(vec![RefValue::Body(BodyId(3))])
    );
  }

  #[test]
  fn a_face_stands_for_its_edges_and_an_edge_for_its_chain_only_when_the_rules_ask() {
    let face = SelectionItem::Face {
      body: BodyId(1),
      index: 2,
    };
    let edge = SelectionItem::Edge {
      body: BodyId(1),
      index: 7,
    };
    let none = PickRules::default();
    let both = PickRules {
      tangent_chain: true,
      face_edges: true,
    };
    assert_eq!(expand_item(RefKind::Edge, none, &face, &Fake), Ok(vec![face]));
    assert_eq!(expand_item(RefKind::Edge, none, &edge, &Fake), Ok(vec![edge]));
    assert_eq!(expand_item(RefKind::Edge, both, &face, &Fake).unwrap().len(), 3);
    assert_eq!(expand_item(RefKind::Edge, both, &edge, &Fake).unwrap().len(), 3);
    assert_eq!(
      expand_item(RefKind::Face, both, &face, &Fake),
      Ok(vec![face]),
      "a face field takes the face"
    );
    assert_eq!(
      filter_with(RefKind::Edge, both),
      Some(crate::viewport::selection::PickFilter::Smart)
    );
    assert_eq!(
      filter_with(RefKind::Edge, none),
      Some(crate::viewport::selection::PickFilter::Edges)
    );
  }

  #[test]
  fn an_axis_field_takes_the_origin_axes_and_a_plane_field_the_origin_planes() {
    use daidalos_model::document::{OriginAxis, OriginPlane};
    let axis = OriginPick::Axis(OriginAxis::Y);
    let plane = OriginPick::Plane(OriginPlane::Xz);
    assert_eq!(
      origin_value(RefKind::Axis, axis),
      Some(RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Y }))
    );
    assert_eq!(
      origin_value(RefKind::Plane, plane),
      Some(RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Xz }))
    );
    assert_eq!(origin_value(RefKind::Axis, plane), None);
    assert_eq!(origin_value(RefKind::Plane, axis), None);
    assert_eq!(origin_value(RefKind::Edge, axis), None);
    assert_eq!(origin_value(RefKind::Body, plane), None);
  }

  #[test]
  fn only_axis_and_plane_fields_ask_for_the_origin() {
    for kind in [
      RefKind::Face,
      RefKind::Edge,
      RefKind::Body,
      RefKind::Point,
      RefKind::Profile,
      RefKind::Path,
    ] {
      assert!(!origin_wanted(kind).any(), "{kind:?}");
    }
    assert_eq!(
      origin_wanted(RefKind::Axis),
      OriginWanted {
        axes: true,
        planes: false
      }
    );
    assert_eq!(
      origin_wanted(RefKind::Plane),
      OriginWanted {
        axes: false,
        planes: true
      }
    );
  }

  #[test]
  fn corners_are_points_and_features_are_picked_from_a_list_only() {
    let corner = SelectionItem::Vertex {
      body: BodyId(1),
      index: 3,
    };
    let lookup = |_: &SelectionItem| Ok(ItemReference::Point([1.0, 2.0, 3.0]));
    assert_eq!(
      from_selection(RefKind::Point, std::slice::from_ref(&corner), &lookup),
      Ok(vec![RefValue::Point([1.0, 2.0, 3.0])])
    );
    assert_eq!(
      filter_for(RefKind::Point),
      Some(crate::viewport::selection::PickFilter::Vertices)
    );
    assert_eq!(filter_for(RefKind::Feature), None);
    assert_eq!(from_selection(RefKind::Edge, &[corner], &lookup), Ok(Vec::new()));
  }
}
