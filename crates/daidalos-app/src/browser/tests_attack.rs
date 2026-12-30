//! Tester attacks on the drop rules of the browser groups (FR-24).

use daidalos_model::document::{GroupItem, GroupKind};

use super::drops;
use crate::session::groups::Moved;
use crate::viewport::demo::build_demo;

#[test]
fn drops_into_itself_a_descendant_the_wrong_kind_or_onto_sections_are_decided_right() {
  let mut document = daidalos_model::document::Document::clone(build_demo("block").unwrap().document());
  let body = document.bodies()[0].id;
  let outer = document.create_group("Outer".into(), GroupKind::Bodies, None).unwrap();
  let inner = document
    .create_group("Inner".into(), GroupKind::Bodies, Some(outer))
    .unwrap();
  let drawings = document
    .create_group("Drawings".into(), GroupKind::Sketches, None)
    .unwrap();
  document.move_item(GroupItem::Body(body), Some(inner), None).unwrap();
  let plan = |moved: &[Moved], target| drops::plan(&document, moved, target);
  assert!(plan(&[Moved::Group(outer)], drops::Target::Group(inner)).is_err());
  assert!(
    plan(&[Moved::Group(outer)], drops::Target::Group(outer))
      .unwrap()
      .is_none()
  );
  assert!(plan(&[Moved::Group(outer)], drops::Target::Group(drawings)).is_err());
  assert!(plan(&[Moved::Group(outer)], drops::Target::Section(GroupKind::Sketches)).is_err());
  assert!(plan(&[Moved::Group(outer)], drops::Target::Item(GroupItem::Body(body))).is_err());
}
