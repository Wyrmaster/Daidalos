//! Groups (FR-24): the model side. Plain document tests first, then the ones that rebuild with the kernel.

use std::collections::BTreeSet;

use super::rebuild_support::*;
use crate::document::{
  BodyId, BodyKind, BooleanOp, CombineStep, Document, DocumentError, GroupEntry, GroupId, GroupItem, GroupKind,
  MoveStep, Operation, StepId, StepKind, from_json, to_json,
};
use crate::mesh::ExportGroup;
use crate::rebuild::Engine;

fn bodies_group(document: &mut Document, name: &str, parent: Option<GroupId>) -> GroupId {
  document.create_group(name.into(), GroupKind::Bodies, parent).unwrap()
}

/// A plate with a second sketch and a second body: sketches `[s1, s2]`, bodies `[b1, b2]`.
fn two_and_two() -> (Document, [StepId; 2], [BodyId; 2]) {
  let mut plate = plate();
  let (sketch, profile, first) = (plate.sketch, plate.profile, plate.body);
  let document = &mut plate.document;
  let (kind, _) = rectangle_step(
    crate::document::PlaneRef::Origin {
      plane: crate::document::OriginPlane::Xy,
    },
    "width",
    "height",
  );
  let second_sketch = document.add_step(None, kind).unwrap();
  let step = document
    .add_step(None, extrude(sketch, profile, "5 mm", Operation::NewBody))
    .unwrap();
  let second = document.add_body(None, BodyKind::Solid { created_by: step }).unwrap();
  (plate.document, [sketch, second_sketch], [first, second])
}

fn copy_step(body: BodyId) -> StepKind {
  StepKind::Move(MoveStep {
    bodies: vec![body],
    translation: [expr("100 mm"), expr("0 mm"), expr("0 mm")],
    rotation: None,
    copy: true,
  })
}

type Edit = Box<dyn Fn(&mut serde_json::Value)>;

fn raw_json(document: &Document) -> serde_json::Value {
  serde_json::from_str(&to_json(document).unwrap()).unwrap()
}

fn load_with(document: &Document, edit: impl FnOnce(&mut serde_json::Value)) -> Result<Document, DocumentError> {
  let mut json = raw_json(document);
  edit(&mut json["document"]);
  from_json(&json.to_string())
}

#[test]
fn groups_nest_to_any_depth_and_keep_their_kind() {
  let (mut document, [sketch, _], [body, _]) = two_and_two();
  let mut parent = None;
  let mut last = None;
  for depth in 0..50 {
    let id = bodies_group(&mut document, &format!("level {depth}"), parent);
    parent = Some(id);
    last = Some(id);
  }
  let last = last.unwrap();
  document.move_item(GroupItem::Body(body), Some(last), None).unwrap();
  assert_eq!(document.group_of(GroupItem::Body(body)), Some(last));
  assert_eq!(document.group_bodies(GroupId(1)).unwrap(), vec![body]);
  document.validate().unwrap();
  let sketches = document
    .create_group("Sketches".into(), GroupKind::Sketches, None)
    .unwrap();
  document
    .move_item(GroupItem::Sketch(sketch), Some(sketches), None)
    .unwrap();
  let wrong_parent = document.create_group("x".into(), GroupKind::Sketches, Some(last));
  assert!(
    matches!(wrong_parent, Err(DocumentError::BadGroup(_))),
    "{wrong_parent:?}"
  );
  assert!(document.move_group(sketches, Some(last)).is_err());
  assert_eq!(document.groups().len(), 51, "the refused edits left nothing behind");
}

#[test]
fn a_group_holds_one_kind_only() {
  let (mut document, [sketch, _], [body, _]) = two_and_two();
  let bodies = bodies_group(&mut document, "Bodies", None);
  let sketches = document
    .create_group("Sketches".into(), GroupKind::Sketches, None)
    .unwrap();
  let before = document.clone();
  assert!(matches!(
    document.move_item(GroupItem::Sketch(sketch), Some(bodies), None),
    Err(DocumentError::BadGroup(_))
  ));
  assert!(matches!(
    document.move_item(GroupItem::Body(body), Some(sketches), None),
    Err(DocumentError::BadGroup(_))
  ));
  assert_eq!(document, before, "a refused move changes nothing");
}

#[test]
fn names_are_free_but_valid_and_can_repeat() {
  let (mut document, _, _) = two_and_two();
  let a = bodies_group(&mut document, "Frame", None);
  let b = bodies_group(&mut document, "Frame", None);
  assert_ne!(a, b);
  document.rename_group(a, "Fasteners & more (ä)".into()).unwrap();
  assert_eq!(document.group(a).unwrap().name, "Fasteners & more (ä)");
  for bad in ["", " padded ", "line\nbreak"] {
    assert!(document.rename_group(a, bad.into()).is_err(), "{bad:?}");
    assert!(
      document.create_group(bad.into(), GroupKind::Bodies, None).is_err(),
      "{bad:?}"
    );
  }
  assert!(matches!(
    document.rename_group(GroupId(99), "x".into()),
    Err(DocumentError::UnknownGroup(_))
  ));
  assert_eq!(document.group(a).unwrap().name, "Fasteners & more (ä)");
}

#[test]
fn moving_a_group_into_itself_or_its_children_is_refused() {
  let (mut document, _, _) = two_and_two();
  let outer = bodies_group(&mut document, "outer", None);
  let inner = bodies_group(&mut document, "inner", Some(outer));
  let deepest = bodies_group(&mut document, "deepest", Some(inner));
  let before = document.clone();
  for target in [outer, inner, deepest] {
    assert!(document.move_group(outer, Some(target)).is_err(), "into {target}");
  }
  assert_eq!(document, before);
  document.move_group(deepest, Some(outer)).unwrap();
  assert_eq!(document.parent_of_group(deepest), Some(outer));
  document.move_group(deepest, None).unwrap();
  assert_eq!(document.parent_of_group(deepest), None);
  assert!(matches!(
    document.move_group(GroupId(77), None),
    Err(DocumentError::UnknownGroup(_))
  ));
  assert!(matches!(
    document.move_group(outer, Some(GroupId(77))),
    Err(DocumentError::BadGroup(_))
  ));
}

#[test]
fn an_item_is_in_one_group_and_moves_with_a_position() {
  let (mut document, _, [first, second]) = two_and_two();
  let a = bodies_group(&mut document, "a", None);
  let b = bodies_group(&mut document, "b", None);
  document.move_item(GroupItem::Body(first), Some(a), None).unwrap();
  document.move_item(GroupItem::Body(second), Some(a), Some(0)).unwrap();
  assert_eq!(
    document.group(a).unwrap().members,
    vec![GroupItem::Body(second), GroupItem::Body(first)]
  );
  document.move_item(GroupItem::Body(first), Some(b), Some(99)).unwrap();
  assert_eq!(document.group_of(GroupItem::Body(first)), Some(b));
  assert_eq!(document.group(a).unwrap().members, vec![GroupItem::Body(second)]);
  document.move_item(GroupItem::Body(first), Some(b), Some(0)).unwrap();
  assert_eq!(document.group(b).unwrap().members.len(), 1, "no duplicate");
  document.move_item(GroupItem::Body(first), None, None).unwrap();
  assert_eq!(document.group_of(GroupItem::Body(first)), None);
  assert!(matches!(
    document.move_item(GroupItem::Body(BodyId(99)), Some(a), None),
    Err(DocumentError::UnknownBody(_))
  ));
  assert!(matches!(
    document.move_item(GroupItem::Sketch(StepId(99)), Some(a), None),
    Err(DocumentError::UnknownStep(_))
  ));
  assert!(matches!(
    document.move_item(GroupItem::Body(second), Some(GroupId(99)), None),
    Err(DocumentError::UnknownGroup(_))
  ));
  assert_eq!(
    document.group_of(GroupItem::Body(second)),
    Some(a),
    "a refused move keeps the item where it was"
  );
}

#[test]
fn a_step_that_is_no_sketch_is_not_a_sketch_item() {
  let (mut document, _, _) = two_and_two();
  let group = document.create_group("s".into(), GroupKind::Sketches, None).unwrap();
  let extrude_step = document
    .timeline()
    .iter()
    .find(|s| matches!(s.kind, StepKind::Extrude(_)))
    .unwrap()
    .id;
  assert!(
    document
      .move_item(GroupItem::Sketch(extrude_step), Some(group), None)
      .is_err()
  );
}

#[test]
fn dissolving_moves_the_contents_up_and_deletes_nothing() {
  let (mut document, _, [first, second]) = two_and_two();
  let outer = bodies_group(&mut document, "outer", None);
  let inner = bodies_group(&mut document, "inner", Some(outer));
  let leaf = bodies_group(&mut document, "leaf", Some(inner));
  document.move_item(GroupItem::Body(first), Some(inner), None).unwrap();
  document.move_item(GroupItem::Body(second), Some(outer), None).unwrap();
  document.dissolve_group(inner).unwrap();
  assert!(document.group(inner).is_none());
  assert_eq!(document.parent_of_group(leaf), Some(outer));
  assert_eq!(
    document.group(outer).unwrap().members,
    vec![GroupItem::Body(second), GroupItem::Body(first)]
  );
  document.delete_group(outer).unwrap();
  assert_eq!(document.parent_of_group(leaf), None);
  assert_eq!(document.group_of(GroupItem::Body(first)), None);
  assert_eq!(document.bodies().len(), 2, "no body was deleted");
  assert!(matches!(
    document.dissolve_group(outer),
    Err(DocumentError::UnknownGroup(_))
  ));
  document.validate().unwrap();
}

#[test]
fn the_tree_lists_groups_before_items_and_ungrouped_items_at_the_top() {
  let (mut document, [s1, s2], [b1, b2]) = two_and_two();
  let group = bodies_group(&mut document, "g", None);
  let sub = bodies_group(&mut document, "sub", Some(group));
  document.move_item(GroupItem::Body(b1), Some(group), None).unwrap();
  assert_eq!(
    document.group_children(None, GroupKind::Bodies),
    vec![GroupEntry::Group(group), GroupEntry::Item(GroupItem::Body(b2))]
  );
  assert_eq!(
    document.group_children(Some(group), GroupKind::Bodies),
    vec![GroupEntry::Group(sub), GroupEntry::Item(GroupItem::Body(b1))]
  );
  assert_eq!(
    document.group_children(None, GroupKind::Sketches),
    vec![
      GroupEntry::Item(GroupItem::Sketch(s1)),
      GroupEntry::Item(GroupItem::Sketch(s2))
    ]
  );
  assert!(document.group_children(Some(GroupId(99)), GroupKind::Bodies).is_empty());
}

#[test]
fn a_selected_group_expands_to_its_bodies_including_nested_ones() {
  let (mut document, [sketch, _], [b1, b2]) = two_and_two();
  let outer = bodies_group(&mut document, "outer", None);
  let inner = bodies_group(&mut document, "inner", Some(outer));
  document.move_item(GroupItem::Body(b1), Some(inner), None).unwrap();
  document.move_item(GroupItem::Body(b2), Some(outer), None).unwrap();
  assert_eq!(document.group_bodies(outer).unwrap(), vec![b1, b2]);
  assert_eq!(
    document.expand_bodies(&[b2], &[outer]),
    vec![b2, b1],
    "picked bodies first, each once"
  );
  assert_eq!(document.expand_bodies(&[], &[inner, inner]), vec![b1]);
  assert!(document.expand_bodies(&[], &[GroupId(99)]).is_empty());
  let sketches = document.create_group("s".into(), GroupKind::Sketches, None).unwrap();
  document
    .move_item(GroupItem::Sketch(sketch), Some(sketches), None)
    .unwrap();
  assert!(
    document.expand_bodies(&[], &[sketches]).is_empty(),
    "sketches are not bodies"
  );
  assert_eq!(document.group_items(sketches).unwrap(), vec![GroupItem::Sketch(sketch)]);
}

fn creator_of(document: &Document, body: BodyId) -> StepId {
  match document.body(body).unwrap().kind {
    BodyKind::Solid { created_by } => created_by,
    BodyKind::Mesh { .. } => unreachable!(),
  }
}

#[test]
fn deleting_a_step_takes_its_sketch_and_bodies_out_of_their_groups() {
  let (mut document, [_, second_sketch], [first, second]) = two_and_two();
  let bodies = bodies_group(&mut document, "b", None);
  let sketches = document.create_group("s".into(), GroupKind::Sketches, None).unwrap();
  document.move_item(GroupItem::Body(first), Some(bodies), None).unwrap();
  document.move_item(GroupItem::Body(second), Some(bodies), None).unwrap();
  document
    .move_item(GroupItem::Sketch(second_sketch), Some(sketches), None)
    .unwrap();
  document.delete_step(second_sketch).unwrap();
  assert!(document.group(sketches).unwrap().members.is_empty());
  let creator = creator_of(&document, second);
  document.delete_step(creator).unwrap();
  assert_eq!(document.group(bodies).unwrap().members, vec![GroupItem::Body(first)]);
  document.validate().unwrap();
}

#[test]
fn removing_the_bodies_of_a_step_takes_them_out_of_their_group() {
  let (mut document, _, [first, _]) = two_and_two();
  let group = bodies_group(&mut document, "b", None);
  document.move_item(GroupItem::Body(first), Some(group), None).unwrap();
  let creator = creator_of(&document, first);
  document.remove_bodies_created_by(creator).unwrap();
  assert!(document.group(group).unwrap().members.is_empty());
  document.validate().unwrap();
}

fn grouped_document() -> Document {
  let (mut document, [sketch, _], [first, second]) = two_and_two();
  let outer = bodies_group(&mut document, "Frame", None);
  let inner = bodies_group(&mut document, "Screws", Some(outer));
  document.move_item(GroupItem::Body(first), Some(inner), None).unwrap();
  document.move_item(GroupItem::Body(second), Some(outer), None).unwrap();
  let sketches = document
    .create_group("Drawings".into(), GroupKind::Sketches, None)
    .unwrap();
  document
    .move_item(GroupItem::Sketch(sketch), Some(sketches), None)
    .unwrap();
  document
}

#[test]
fn groups_survive_a_file_round_trip_as_saved() {
  let document = grouped_document();
  let text = to_json(&document).unwrap();
  let loaded = from_json(&text).unwrap();
  assert_eq!(loaded, document);
  assert_eq!(loaded.groups(), document.groups());
  assert_eq!(to_json(&loaded).unwrap(), text, "the output is stable");
  assert_eq!(raw_json(&document)["format_version"], 1, "the format version stays 1");
  let created = loaded
    .clone()
    .create_group("more".into(), GroupKind::Bodies, None)
    .unwrap();
  assert_eq!(created, GroupId(4), "the counter was saved");
}

#[test]
fn a_file_without_groups_loads_without_groups_and_writes_none() {
  let (document, _, _) = two_and_two();
  let json = raw_json(&document);
  assert!(json["document"].get("groups").is_none());
  assert!(json["document"].get("next_group_id").is_none());
  let loaded = from_json(&json.to_string()).unwrap();
  assert!(loaded.groups().is_empty());
  assert_eq!(loaded, document);
  let mut old = loaded;
  assert_eq!(bodies_group(&mut old, "first", None), GroupId(1));
}

#[test]
fn a_broken_group_file_is_refused() {
  let document = grouped_document();
  let broken: Vec<(&str, Edit)> = vec![
    (
      "duplicate id",
      Box::new(|d| d["groups"][1]["id"] = d["groups"][0]["id"].clone()),
    ),
    ("id not below the counter", Box::new(|d| d["next_group_id"] = 1.into())),
    ("counter zero", Box::new(|d| d["next_group_id"] = 0.into())),
    ("unknown parent", Box::new(|d| d["groups"][1]["parent"] = 99.into())),
    (
      "cycle",
      Box::new(|d| d["groups"][0]["parent"] = d["groups"][1]["id"].clone()),
    ),
    (
      "self parent",
      Box::new(|d| d["groups"][0]["parent"] = d["groups"][0]["id"].clone()),
    ),
    (
      "parent of the other kind",
      Box::new(|d| d["groups"][1]["parent"] = d["groups"][2]["id"].clone()),
    ),
    (
      "member that does not exist",
      Box::new(|d| d["groups"][0]["members"] = serde_json::json!([{ "body": 99 }])),
    ),
    (
      "sketch that does not exist",
      Box::new(|d| d["groups"][2]["members"] = serde_json::json!([{ "sketch": 99 }])),
    ),
    (
      "wrong kind of member",
      Box::new(|d| d["groups"][0]["members"] = serde_json::json!([{ "sketch": 1 }])),
    ),
    (
      "a step that is no sketch",
      Box::new(|d| d["groups"][2]["members"] = serde_json::json!([{ "sketch": 2 }])),
    ),
    (
      "in two groups",
      Box::new(|d| d["groups"][0]["members"] = d["groups"][1]["members"].clone()),
    ),
    (
      "twice in one group",
      Box::new(|d| {
        d["groups"][0]["members"] = serde_json::json!([{ "body": 2 }, { "body": 2 }]);
      }),
    ),
    ("bad name", Box::new(|d| d["groups"][0]["name"] = "".into())),
    ("unknown field", Box::new(|d| d["groups"][0]["colour"] = "red".into())),
    ("unknown kind", Box::new(|d| d["groups"][0]["kind"] = "faces".into())),
  ];
  for (what, edit) in broken {
    assert!(load_with(&document, edit).is_err(), "{what} was accepted");
  }
  assert!(load_with(&document, |_| {}).is_ok());
}

#[test]
fn a_group_cycle_is_found_in_a_long_chain_too() {
  let (mut document, _, _) = two_and_two();
  let ids: Vec<GroupId> = (0..200)
    .map(|i| {
      let parent = (i > 0).then_some(GroupId(i));
      bodies_group(&mut document, "g", parent)
    })
    .collect();
  let result = load_with(&document, |d| d["groups"][0]["parent"] = serde_json::json!(ids[199].0));
  assert!(result.is_err());
}

#[test]
fn a_chain_of_ten_thousand_groups_is_checked_quickly_and_its_cycle_found() {
  let chain = |closed: bool| {
    let groups: Vec<_> = (1..=10_000u64)
      .map(|id| {
        let parent = if id > 1 { Some(id - 1) } else { closed.then_some(10_000) };
        serde_json::json!({ "id": id, "name": "g", "kind": "bodies", "parent": parent })
      })
      .collect();
    serde_json::json!({
      "format_version": 1,
      "document": {
        "parameters": [], "timeline": [], "bodies": [], "next_step_id": 1, "next_body_id": 1,
        "groups": groups, "next_group_id": 10_001
      }
    })
    .to_string()
  };
  let started = std::time::Instant::now();
  assert_eq!(from_json(&chain(false)).unwrap().groups().len(), 10_000);
  assert!(from_json(&chain(true)).is_err());
  assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}

#[test]
fn a_million_duplicate_members_are_refused_fast() {
  let (document, _, _) = two_and_two();
  let started = std::time::Instant::now();
  let result = load_with(&document, |d| {
    d["next_group_id"] = 2.into();
    d["groups"] = serde_json::json!([{
      "id": 1, "name": "g", "kind": "bodies",
      "members": vec![serde_json::json!({ "body": 1 }); 1_000_000]
    }]);
  });
  assert!(matches!(result, Err(DocumentError::BadGroup(_))), "{result:?}");
  assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}

#[test]
fn the_group_count_is_limited() {
  let document = Document::new();
  let groups: Vec<_> = (1..=crate::document::MAX_GROUPS as u64 + 1)
    .map(|id| serde_json::json!({ "id": id, "name": "g", "kind": "bodies" }))
    .collect();
  let json = serde_json::json!({
    "format_version": 1,
    "document": {
      "parameters": [], "timeline": [], "bodies": [], "next_step_id": 1, "next_body_id": 1,
      "groups": groups, "next_group_id": 20_000
    }
  });
  assert!(matches!(
    from_json(&json.to_string()),
    Err(DocumentError::TooMany { .. })
  ));
  document.validate().unwrap();
}

#[test]
fn history_style_clones_keep_the_groups_apart() {
  let mut document = grouped_document();
  let snapshot = document.clone();
  document.rename_group(GroupId(1), "Renamed".into()).unwrap();
  assert_eq!(snapshot.group(GroupId(1)).unwrap().name, "Frame");
}

// ---- membership after a rebuild (kernel) ----

fn known(document: &Document) -> BTreeSet<BodyId> {
  document.bodies().iter().map(|body| body.id).collect()
}

fn add_copy(document: &mut Document, source: BodyId) -> BodyId {
  let step = document.add_step(None, copy_step(source)).unwrap();
  document.add_body(None, BodyKind::Solid { created_by: step }).unwrap()
}

#[test]
fn a_new_body_joins_the_group_of_the_body_it_came_from() {
  let mut plate = plate();
  let document = &mut plate.document;
  let group = bodies_group(document, "Parts", None);
  document
    .move_item(GroupItem::Body(plate.body), Some(group), None)
    .unwrap();
  let before = known(document);
  let copy = add_copy(document, plate.body);
  let model = rebuild(&Engine::new(), document);
  assert!(model.is_complete());
  assert!(document.apply_model_groups(&before, &model));
  assert_eq!(document.group_of(GroupItem::Body(copy)), Some(group));
  assert!(
    !document.apply_model_groups(&known(document), &model),
    "nothing more to do"
  );
  document.validate().unwrap();
}

#[test]
fn a_body_without_a_group_source_stays_in_the_section_and_old_bodies_stay_put() {
  let mut plate = plate();
  let document = &mut plate.document;
  let before = known(document);
  let copy = add_copy(document, plate.body);
  let model = rebuild(&Engine::new(), document);
  assert!(!document.apply_model_groups(&before, &model));
  assert_eq!(document.group_of(GroupItem::Body(copy)), None);
  let group = bodies_group(document, "Parts", None);
  document
    .move_item(GroupItem::Body(plate.body), Some(group), None)
    .unwrap();
  let again = document.apply_model_groups(&known(document), &model);
  assert!(
    !again,
    "a body the owner took out of a group is not pulled back: it is known"
  );
  document.move_item(GroupItem::Body(copy), None, None).unwrap();
  assert!(!document.apply_model_groups(&known(document), &model));
  assert_eq!(document.group_of(GroupItem::Body(copy)), None);
}

#[test]
fn the_first_body_of_the_step_decides_between_groups() {
  let mut plate = plate();
  let (sketch, profile, first) = (plate.sketch, plate.profile, plate.body);
  let document = &mut plate.document;
  let step = document
    .add_step(None, extrude(sketch, profile, "5 mm", Operation::NewBody))
    .unwrap();
  let second = document.add_body(None, BodyKind::Solid { created_by: step }).unwrap();
  let (a, b) = (bodies_group(document, "a", None), bodies_group(document, "b", None));
  document.move_item(GroupItem::Body(first), Some(a), None).unwrap();
  document.move_item(GroupItem::Body(second), Some(b), None).unwrap();
  let before = known(document);
  let both = document
    .add_step(
      None,
      StepKind::Move(MoveStep {
        bodies: vec![second, first],
        translation: [expr("100 mm"), expr("0 mm"), expr("0 mm")],
        rotation: None,
        copy: true,
      }),
    )
    .unwrap();
  let copy = document.add_body(None, BodyKind::Solid { created_by: both }).unwrap();
  let model = rebuild(&Engine::new(), document);
  document.apply_model_groups(&before, &model);
  assert_eq!(
    document.group_of(GroupItem::Body(copy)),
    Some(b),
    "the first referenced body"
  );
}

#[test]
fn a_combined_away_tool_leaves_its_group_and_the_target_keeps_its_own() {
  let mut plate = plate();
  let (sketch, profile, target) = (plate.sketch, plate.profile, plate.body);
  let document = &mut plate.document;
  let step = document
    .add_step(None, extrude(sketch, profile, "5 mm", Operation::NewBody))
    .unwrap();
  let tool = document.add_body(None, BodyKind::Solid { created_by: step }).unwrap();
  let (a, b) = (
    bodies_group(document, "target", None),
    bodies_group(document, "tools", None),
  );
  document.move_item(GroupItem::Body(target), Some(a), None).unwrap();
  document.move_item(GroupItem::Body(tool), Some(b), None).unwrap();
  document
    .add_step(
      None,
      StepKind::Combine(CombineStep {
        target,
        tools: vec![tool],
        operation: BooleanOp::Join,
        keep_tools: false,
      }),
    )
    .unwrap();
  let model = rebuild(&Engine::new(), document);
  assert!(model.is_complete());
  assert!(model.body(tool).is_none());
  assert!(document.apply_model_groups(&known(document), &model));
  assert_eq!(document.group_of(GroupItem::Body(target)), Some(a));
  assert_eq!(
    document.group_of(GroupItem::Body(tool)),
    None,
    "the vanished body left its group"
  );
  assert!(document.group(b).unwrap().members.is_empty());
  document.validate().unwrap();
}

#[test]
fn bodies_of_steps_that_were_not_built_stay_in_their_group() {
  let mut plate = plate();
  let document = &mut plate.document;
  let group = bodies_group(document, "g", None);
  document
    .move_item(GroupItem::Body(plate.body), Some(group), None)
    .unwrap();
  document.set_suppressed(plate.extrude, true).unwrap();
  let model = rebuild(&Engine::new(), document);
  assert!(model.body(plate.body).is_none());
  assert!(!document.apply_model_groups(&known(document), &model));
  assert_eq!(document.group_of(GroupItem::Body(plate.body)), Some(group));
}

#[test]
fn a_cancelled_model_changes_no_membership() {
  let mut plate = plate();
  let document = &mut plate.document;
  let group = bodies_group(document, "g", None);
  document
    .move_item(GroupItem::Body(plate.body), Some(group), None)
    .unwrap();
  let cancelled = std::sync::atomic::AtomicBool::new(true);
  let model = Engine::new().rebuild_blocking(std::sync::Arc::new(document.clone()), &cancelled, &mut |_| {});
  assert!(model.is_cancelled());
  assert!(!document.apply_model_groups(&BTreeSet::new(), &model));
  assert_eq!(document.group_of(GroupItem::Body(plate.body)), Some(group));
}

#[test]
fn the_timeline_and_the_geometry_are_the_same_with_and_without_groups() {
  let mut plate = plate();
  add_copy(&mut plate.document, plate.body);
  let plain = plate.document.clone();
  let mut grouped = plain.clone();
  let outer = bodies_group(&mut grouped, "outer", None);
  let inner = bodies_group(&mut grouped, "inner", Some(outer));
  grouped
    .move_item(GroupItem::Body(BodyId(1)), Some(inner), None)
    .unwrap();
  grouped
    .move_item(GroupItem::Body(BodyId(2)), Some(outer), None)
    .unwrap();
  grouped.move_item(GroupItem::Sketch(plate.sketch), None, None).unwrap();
  assert_eq!(grouped.timeline(), plain.timeline());
  assert_eq!(grouped.bodies(), plain.bodies());
  let engine = Engine::new();
  let (a, b) = (rebuild(&engine, &plain), rebuild(&engine, &grouped));
  assert!(a.is_complete() && b.is_complete());
  assert_eq!(a.document_states(), b.document_states());
  for body in plain.bodies() {
    assert_eq!(volume(&a, body.id), volume(&b, body.id));
  }
  assert_eq!(
    a.bodies().keys().collect::<Vec<_>>(),
    b.bodies().keys().collect::<Vec<_>>()
  );
}

#[test]
fn export_and_measuring_ignore_groups() {
  let mut plate = plate();
  add_copy(&mut plate.document, plate.body);
  let plain = plate.document.clone();
  let mut grouped = plain.clone();
  let group = bodies_group(&mut grouped, "g", None);
  grouped
    .move_item(GroupItem::Body(BodyId(2)), Some(group), None)
    .unwrap();
  let hidden = bodies_group(&mut grouped, "h", Some(group));
  grouped.dissolve_group(hidden).unwrap();
  let engine = Engine::new();
  let (a, b) = (rebuild(&engine, &plain), rebuild(&engine, &grouped));
  let kernel = daidalos_kernel::Kernel::lock();
  let quality = daidalos_kernel::MeshQuality::Coarse;
  let (list_a, list_b) = (
    a.export_list(&kernel, &ExportGroup::visible(&plain), quality).unwrap(),
    b.export_list(&kernel, &ExportGroup::visible(&grouped), quality)
      .unwrap(),
  );
  assert_eq!(ExportGroup::visible(&plain), ExportGroup::visible(&grouped));
  assert_eq!(list_a.parts.len(), 2);
  for (x, y) in list_a.parts.iter().zip(&list_b.parts) {
    assert_eq!((x.body, &x.name), (y.body, &y.name));
    assert_eq!(x.mesh.content_hash(), y.mesh.content_hash());
  }
  let measure = |model: &crate::rebuild::Model| model.measure(&kernel, BodyId(2)).unwrap();
  assert_eq!(measure(&a), measure(&b));
  assert_eq!(
    a.bounds(&kernel, BodyId(2)).unwrap(),
    b.bounds(&kernel, BodyId(2)).unwrap()
  );
  assert_eq!(
    a.distance(&kernel, BodyId(1), BodyId(2)).unwrap(),
    b.distance(&kernel, BodyId(1), BodyId(2)).unwrap()
  );
}
