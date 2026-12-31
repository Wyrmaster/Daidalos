use std::sync::Arc;

use super::support::{expression, extrude_kind, parameter, sample_document, sketch_kind};
use crate::document::{
  AxisRef, Body, BodyId, BodyKind, Document, DocumentError, EdgeDressUp, EdgeRef, FORMAT_VERSION, FaceRef, MAX_STEPS,
  MoveStep, OriginAxis, StepId, StepKind, StepState, from_json, from_json_with, peek_version, to_json,
};
use crate::expr::Unit;
use serde_json::{Value, json};

#[test]
fn round_trip_keeps_everything() {
  let document = sample_document();
  let text = to_json(&document).unwrap();
  let loaded = from_json(&text).unwrap();
  assert_eq!(loaded, document);
  assert_eq!(peek_version(&text).unwrap(), u64::from(FORMAT_VERSION));
}

#[test]
fn serialization_is_stable() {
  let document = sample_document();
  let first = to_json(&document).unwrap();
  assert_eq!(to_json(&document).unwrap(), first);
  assert_eq!(to_json(&from_json(&first).unwrap()).unwrap(), first);
  assert!(first.starts_with("{\n  \"format_version\": 1,\n  \"document\": {"));
  let positions: Vec<usize> = [
    "\"parameters\"",
    "\"timeline\"",
    "\"bodies\"",
    "\"next_step_id\"",
    "\"next_body_id\"",
  ]
  .iter()
  .map(|key| first.find(key).unwrap())
  .collect();
  assert!(
    positions.windows(2).all(|pair| pair[0] < pair[1]),
    "fields keep their declared order"
  );
}

#[test]
fn step_kinds_and_states_use_readable_tags() {
  let mut document = sample_document();
  let id = document.timeline()[1].id;
  document
    .set_step_state(id, StepState::Error("fillet too large".into()))
    .unwrap();
  let value: Value = serde_json::from_str(&to_json(&document).unwrap()).unwrap();
  let step = &value["document"]["timeline"][1];
  assert_eq!(step["kind"]["kind"], "extrude");
  assert_eq!(
    step["state"],
    json!({ "state": "error", "message": "fillet too large" })
  );
  assert_eq!(value["document"]["timeline"][0]["state"], json!({ "state": "ok" }));
  assert_eq!(from_json(&to_json(&document).unwrap()).unwrap(), document);
}

#[test]
fn every_state_round_trips() {
  for state in [
    StepState::Ok,
    StepState::Suppressed,
    StepState::Stale,
    StepState::Error("x".into()),
  ] {
    let mut document = sample_document();
    let id = document.timeline()[0].id;
    document.set_step_state(id, state.clone()).unwrap();
    assert_eq!(
      from_json(&to_json(&document).unwrap()).unwrap().timeline()[0].state,
      state
    );
  }
}

#[test]
fn a_newer_version_is_refused_with_a_message() {
  let text = to_json(&sample_document())
    .unwrap()
    .replace("\"format_version\": 1", "\"format_version\": 2");
  let error = from_json(&text).unwrap_err();
  assert_eq!(error, DocumentError::TooNew { found: 2, supported: 1 });
  assert!(error.to_string().contains("update the program"));
  assert!(
    from_json_with(&text, &|_, value| Ok(value)).is_err(),
    "the hook is not asked about newer files"
  );
}

#[test]
fn an_older_version_goes_through_the_hook() {
  let text = to_json(&sample_document())
    .unwrap()
    .replace("\"format_version\": 1", "\"format_version\": 0");
  assert_eq!(from_json(&text).unwrap_err(), DocumentError::TooOld { found: 0 });
  let migrated = from_json_with(&text, &|from, mut value| {
    assert_eq!(from, 0);
    value["format_version"] = json!(1);
    Ok(value)
  })
  .unwrap();
  assert_eq!(migrated, sample_document());
}

#[test]
fn a_missing_or_odd_version_is_corrupt() {
  assert!(matches!(from_json("{}"), Err(DocumentError::Corrupt(_))));
  assert!(matches!(from_json("[]"), Err(DocumentError::Corrupt(_))));
  assert!(matches!(from_json("not json"), Err(DocumentError::Corrupt(_))));
  assert!(matches!(
    from_json("{\"format_version\": \"1\"}"),
    Err(DocumentError::Corrupt(_))
  ));
  assert!(matches!(
    from_json("{\"format_version\": 1}"),
    Err(DocumentError::Corrupt(_))
  ));
  let extra = to_json(&sample_document())
    .unwrap()
    .replacen("\"document\"", "\"extra\": 1, \"document\"", 1);
  assert!(matches!(from_json(&extra), Err(DocumentError::Corrupt(_))));
}

#[test]
fn unknown_fields_and_kinds_are_refused() {
  let text = to_json(&sample_document()).unwrap();
  let with_field = text.replacen("\"next_step_id\"", "\"surprise\": true,\n    \"next_step_id\"", 1);
  assert!(matches!(from_json(&with_field), Err(DocumentError::Corrupt(_))));
  let unknown_kind = text.replace("\"extrude\"", "\"teleport\"");
  assert!(matches!(from_json(&unknown_kind), Err(DocumentError::Corrupt(_))));
  let long_expression = text.replace("\"height\"\n", &format!("\"{}\"\n", "x".repeat(2000)));
  assert!(from_json(&long_expression).is_err());
}

#[test]
fn oversized_input_is_refused() {
  let text = " ".repeat(crate::document::MAX_JSON_BYTES + 1);
  assert_eq!(
    from_json(&text).unwrap_err(),
    DocumentError::TooLarge(crate::document::MAX_JSON_BYTES)
  );
  let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
  assert!(matches!(from_json(&deep), Err(DocumentError::Corrupt(_))));
}

fn edit_json(change: impl FnOnce(&mut Value)) -> Result<Document, DocumentError> {
  let mut value: Value = serde_json::from_str(&to_json(&sample_document()).unwrap()).unwrap();
  change(&mut value["document"]);
  from_json(&value.to_string())
}

#[test]
fn invalid_documents_are_rejected() {
  assert!(edit_json(|_| {}).is_ok());
  let duplicate_step = edit_json(|d| d["timeline"][1]["name"] = json!("sketch"));
  assert!(matches!(duplicate_step, Err(DocumentError::DuplicateName(_))));
  let duplicate_id = edit_json(|d| d["timeline"][1]["id"] = d["timeline"][0]["id"].clone());
  assert!(matches!(duplicate_id, Err(DocumentError::BadId { what: "step", .. })));
  let id_beyond_counter = edit_json(|d| d["next_step_id"] = json!(1));
  assert!(matches!(id_beyond_counter, Err(DocumentError::BadId { .. })));
  let empty_name = edit_json(|d| d["timeline"][0]["name"] = json!(""));
  assert!(matches!(empty_name, Err(DocumentError::InvalidName { .. })));
  let forward_reference = edit_json(|d| d["timeline"].as_array_mut().unwrap().reverse());
  assert!(matches!(forward_reference, Err(DocumentError::BadReference { .. })));
  let unknown_body = edit_json(|d| d["bodies"][0]["kind"]["created_by"] = json!(99));
  assert!(matches!(unknown_body, Err(DocumentError::UnknownStep(_))));
  let duplicate_parameter = edit_json(|d| d["parameters"][1]["name"] = json!("width"));
  assert!(matches!(duplicate_parameter, Err(DocumentError::DuplicateName(_))));
  let bad_parameter = edit_json(|d| d["parameters"][0]["name"] = json!("mm"));
  assert!(matches!(bad_parameter, Err(DocumentError::InvalidParameter { .. })));
  let cycle = edit_json(|d| d["parameters"][0]["expression"] = json!("height"));
  assert!(matches!(cycle, Err(DocumentError::InvalidParameter { .. })));
}

#[test]
fn invalid_sketches_and_references_are_rejected() {
  let broken_sketch = edit_json(|d| d["timeline"][0]["kind"]["sketch"]["params"] = json!([]));
  assert!(matches!(broken_sketch, Err(DocumentError::InvalidSketch { .. })));
  let bad_binding =
    edit_json(|d| d["timeline"][0]["kind"]["bindings"] = json!([{ "constraint": 50, "expression": "1" }]));
  assert!(matches!(bad_binding, Err(DocumentError::InvalidSketch { .. })));
  let sketch_as_extrude_input = edit_json(|d| d["timeline"][1]["kind"]["profiles"][0]["sketch"] = json!(2));
  assert!(matches!(
    sketch_as_extrude_input,
    Err(DocumentError::BadReference { .. })
  ));
}

#[test]
fn counts_are_limited() {
  let many_steps: Vec<Value> = (0..=MAX_STEPS)
    .map(|i| {
      json!({ "id": i, "name": format!("Plane {i}"), "kind": { "kind": "construction_plane",
        "definition": { "type": "offset", "base": { "type": "origin", "plane": "xy" }, "distance": "1" } } })
    })
    .collect();
  let error = edit_json(|d| {
    d["timeline"] = Value::Array(many_steps);
    d["next_step_id"] = json!(100_000);
    d["bodies"] = json!([]);
  });
  assert!(matches!(error, Err(DocumentError::TooMany { what: "steps", .. })));
  let full: Vec<Value> = (0..MAX_STEPS)
    .map(|i| {
      json!({ "id": i, "name": format!("Plane {i}"), "kind": { "kind": "construction_plane",
        "definition": { "type": "offset", "base": { "type": "origin", "plane": "xy" }, "distance": "1" } } })
    })
    .collect();
  let mut document = edit_json(|d| {
    d["timeline"] = Value::Array(full);
    d["next_step_id"] = json!(100_000);
    d["bodies"] = json!([]);
  })
  .unwrap();
  assert!(matches!(
    document.add_step(None, sketch_kind()),
    Err(DocumentError::TooMany { .. })
  ));
}

#[test]
fn clones_share_their_steps() {
  let document = sample_document();
  let copy = document.clone();
  for (a, b) in document.timeline().iter().zip(copy.timeline()) {
    assert!(Arc::ptr_eq(a, b));
  }
  let mut edited = copy.clone();
  let id = edited.timeline()[1].id;
  edited.rename_step(id, "Base".into()).unwrap();
  assert!(
    Arc::ptr_eq(&document.timeline()[0], &edited.timeline()[0]),
    "untouched steps stay shared"
  );
  assert!(
    !Arc::ptr_eq(&document.timeline()[1], &edited.timeline()[1]),
    "the changed step is copied"
  );
  assert_eq!(document.timeline()[1].name, "Extrude", "the original is untouched");
  assert_eq!(edited.timeline()[1].name, "Base");
}

#[test]
fn default_names_are_unique() {
  let mut document = Document::new();
  let first = document.add_step(None, sketch_kind()).unwrap();
  let second = document.add_step(None, sketch_kind()).unwrap();
  let third = document.add_step(None, sketch_kind()).unwrap();
  let names: Vec<&str> = document.timeline().iter().map(|step| step.name.as_str()).collect();
  assert_eq!(names, ["Sketch", "Sketch 2", "Sketch 3"]);
  assert!(first != second && second != third);
  document.rename_step(second, "Outline".into()).unwrap();
  let again = document.add_step(None, sketch_kind()).unwrap();
  assert_eq!(document.step(again).unwrap().name, "Sketch 2");
}

#[test]
fn name_rules_are_enforced() {
  let mut document = sample_document();
  let sketch = document.timeline()[0].id;
  let extrude = document.timeline()[1].id;
  assert!(matches!(
    document.rename_step(extrude, "SKETCH".into()),
    Err(DocumentError::DuplicateName(_))
  ));
  assert!(
    document.rename_step(sketch, "SKETCH".into()).is_ok(),
    "a step may change the case of its own name"
  );
  for bad in ["", " padded", "tab\there", &"x".repeat(101)] {
    assert!(
      matches!(
        document.rename_step(extrude, bad.into()),
        Err(DocumentError::InvalidName { .. })
      ),
      "{bad:?}"
    );
  }
  assert!(matches!(
    document.rename_step(StepId(999), "x".into()),
    Err(DocumentError::UnknownStep(_))
  ));
  let body = document.bodies()[0].id;
  let other = document
    .add_body(None, BodyKind::Solid { created_by: extrude })
    .unwrap();
  assert_eq!(document.body(other).unwrap().name, "Body 2");
  assert!(matches!(
    document.rename_body(other, "body".into()),
    Err(DocumentError::DuplicateName(_))
  ));
  assert!(document.rename_body(body, "Bracket".into()).is_ok());
  assert!(matches!(
    document.rename_body(BodyId(77), "x".into()),
    Err(DocumentError::UnknownBody(_))
  ));
  assert!(matches!(
    document.add_body(None, BodyKind::Solid { created_by: StepId(77) }),
    Err(DocumentError::UnknownStep(_))
  ));
}

#[test]
fn steps_must_refer_to_what_exists() {
  let mut document = Document::new();
  assert!(matches!(
    document.add_step(None, extrude_kind(StepId(5))),
    Err(DocumentError::BadReference { .. })
  ));
  let sketch = document.add_step(None, sketch_kind()).unwrap();
  let wrong_kind = StepKind::Move(MoveStep {
    bodies: vec![BodyId(3)],
    translation: [expression("0"), expression("0"), expression("0")],
    rotation: None,
    copy: false,
  });
  assert!(matches!(
    document.add_step(None, wrong_kind),
    Err(DocumentError::BadReference { .. })
  ));
  let axis_on_sketch = StepKind::Move(MoveStep {
    bodies: Vec::new(),
    translation: [expression("0"), expression("0"), expression("0")],
    rotation: Some(crate::document::RotationSpec {
      axis: AxisRef::Construction { step: sketch },
      angle: expression("1 deg"),
    }),
    copy: false,
  });
  assert!(matches!(
    document.add_step(None, axis_on_sketch),
    Err(DocumentError::BadReference { .. })
  ));
  let axis_ok = StepKind::Move(MoveStep {
    bodies: Vec::new(),
    translation: [expression("0"), expression("0"), expression("0")],
    rotation: Some(crate::document::RotationSpec {
      axis: AxisRef::Origin { axis: OriginAxis::Z },
      angle: expression("1 deg"),
    }),
    copy: false,
  });
  assert!(document.add_step(None, axis_ok).is_ok());
  let fillet = StepKind::Fillet(EdgeDressUp {
    body: BodyId(1),
    edges: vec![EdgeRef {
      step: sketch,
      key: "e1".into(),
      body: None,
      hint: None,
    }],
    size: expression("1 mm"),
  });
  assert!(
    matches!(document.add_step(None, fillet), Err(DocumentError::BadReference { .. })),
    "no body 1 yet"
  );
  assert_eq!(document.timeline().len(), 2, "refused steps are not added");
  let _ = FaceRef {
    step: sketch,
    key: String::new(),
    body: None,
    hint: None,
  };
}

#[test]
fn inserting_checks_against_the_steps_before() {
  let mut document = Document::new();
  let sketch = document.add_step(None, sketch_kind()).unwrap();
  assert!(
    document.insert_step(0, None, extrude_kind(sketch)).is_err(),
    "the sketch would come later"
  );
  assert!(document.insert_step(1, None, extrude_kind(sketch)).is_ok());
  assert!(
    document.insert_step(99, None, sketch_kind()).is_ok(),
    "positions past the end append"
  );
}

#[test]
fn parameters_are_edited_with_validation() {
  let mut document = sample_document();
  assert!(document.set_parameter(parameter("width", "50 mm", Unit::Mm)).is_ok());
  assert_eq!(document.parameters().len(), 2);
  assert_eq!(document.parameters()[0].expression, "50 mm", "replaced in place");
  let cycle = document.set_parameter(parameter("width", "height * 2", Unit::Mm));
  assert!(matches!(cycle, Err(DocumentError::InvalidParameter { .. })));
  assert_eq!(document.parameters()[0].expression, "50 mm");
  assert!(document.set_parameter(parameter("pi", "3", Unit::None)).is_err());
  assert!(document.set_parameter(parameter("x", "1 +", Unit::None)).is_err());
  let table = document.parameter_table();
  assert_eq!(table.value("height").unwrap().unwrap(), 25.0);
  assert!(document.remove_parameter("height").is_ok());
  assert!(matches!(
    document.remove_parameter("height"),
    Err(DocumentError::UnknownParameter(_))
  ));
}

#[test]
fn mesh_bodies_round_trip() {
  let mut document = sample_document();
  document
    .add_body(
      Some("Imported".into()),
      BodyKind::Mesh {
        mesh: crate::document::MeshBody {
          asset: "3f2a.stl".into(),
          vertices: 8,
          triangles: 12,
          unit: Unit::Mm,
          hash: 0,
        },
      },
    )
    .unwrap();
  let loaded = from_json(&to_json(&document).unwrap()).unwrap();
  assert_eq!(loaded, document);
  let _: &Body = &loaded.bodies()[1];
}

#[test]
fn every_kind_of_step_round_trips() {
  use super::support::every_kind_document;
  let document = every_kind_document();
  let text = to_json(&document).unwrap();
  let value: Value = serde_json::from_str(&text).unwrap();
  let kinds: std::collections::BTreeSet<&str> = value["document"]["timeline"]
    .as_array()
    .unwrap()
    .iter()
    .map(|step| step["kind"]["kind"].as_str().unwrap())
    .collect();
  assert_eq!(kinds.len(), StepKind::COUNT, "{kinds:?}");
  let loaded = from_json(&text).unwrap();
  assert_eq!(loaded, document);
  assert_eq!(to_json(&loaded).unwrap(), text);
  assert_eq!(loaded.rollback(), document.rollback());
  assert!(text.contains("\"head\""), "holes call their head `head`, not `kind`");
}

#[test]
fn id_counters_cannot_overflow() {
  let max = edit_json(|d| d["next_step_id"] = json!(u64::MAX));
  assert!(matches!(max, Err(DocumentError::BadId { .. })));
  let max_body = edit_json(|d| d["next_body_id"] = json!(u64::MAX));
  assert!(matches!(max_body, Err(DocumentError::BadId { .. })));
  let mut document = edit_json(|d| {
    d["next_step_id"] = json!(u64::MAX - 1);
    d["next_body_id"] = json!(u64::MAX - 1);
  })
  .unwrap();
  let before = document.clone();
  assert!(matches!(
    document.add_step(None, sketch_kind()),
    Err(DocumentError::BadId { .. })
  ));
  let extrude = document.timeline()[1].id;
  assert!(matches!(
    document.add_body(None, BodyKind::Solid { created_by: extrude }),
    Err(DocumentError::BadId { .. })
  ));
  assert!(matches!(
    document.add_imported_step(None, "a.step".into()),
    Err(DocumentError::BadId { .. })
  ));
  assert_eq!(document, before, "failed additions change nothing");
}

#[test]
fn edit_step_keeps_the_document_valid() {
  let mut document = sample_document();
  let before = document.clone();
  let (sketch, extrude) = (document.timeline()[0].id, document.timeline()[1].id);
  assert!(
    document.edit_step(extrude, |step| step.name = "Sketch".into()).is_err(),
    "duplicate name"
  );
  assert!(
    document.edit_step(extrude, |step| step.name = String::new()).is_err(),
    "empty name"
  );
  assert!(
    document.edit_step(extrude, |step| step.id = StepId(77)).is_err(),
    "id changed"
  );
  assert!(
    document
      .edit_step(extrude, |step| step.kind = extrude_kind(StepId(99)))
      .is_err(),
    "bad reference"
  );
  assert!(
    document
      .edit_step(extrude, |step| step.kind = extrude_kind(extrude))
      .is_err(),
    "refers to itself"
  );
  assert!(
    document
      .edit_step(extrude, |step| step.state = StepState::Error("x".repeat(5000)))
      .is_err(),
    "huge message"
  );
  let mut broken = sketch_kind();
  if let StepKind::Sketch(step) = &mut broken {
    step.sketch.params.clear();
  }
  assert!(
    document.edit_step(sketch, |step| step.kind = broken).is_err(),
    "damaged sketch"
  );
  assert!(
    document
      .edit_step(sketch, |step| step.kind = sketch_kind_on_plane_of(extrude))
      .is_err(),
    "the sketch would refer to a later step and the extrude would lose its sketch"
  );
  assert_eq!(document, before, "every failed edit is rolled back");
  assert!(Arc::ptr_eq(&document.timeline()[0], &before.timeline()[0]));
  document.edit_step(extrude, |step| step.name = "Base".into()).unwrap();
  document.validate().unwrap();
}

fn sketch_kind_on_plane_of(step: StepId) -> StepKind {
  let mut kind = sketch_kind();
  if let StepKind::Sketch(sketch) = &mut kind {
    sketch.plane = crate::document::PlaneRef::Construction { step };
  }
  kind
}

#[test]
fn bodies_must_exist_before_the_step_that_uses_them() {
  let mut document = Document::new();
  let sketch = document.add_step(None, sketch_kind()).unwrap();
  let extrude = document.add_step(None, extrude_kind(sketch)).unwrap();
  let body = document
    .add_body(None, BodyKind::Solid { created_by: extrude })
    .unwrap();
  let scale = |body| {
    StepKind::Scale(crate::document::ScaleStep {
      bodies: vec![body],
      factor: expression("2"),
      centre: crate::document::ScaleCentre::Origin,
      factors: None,
    })
  };
  assert!(
    document.insert_step(1, None, scale(body)).is_err(),
    "the body is made by a later step"
  );
  assert!(document.insert_step(2, None, scale(body)).is_ok());
  let text = to_json(&document).unwrap();
  let mut value: Value = serde_json::from_str(&text).unwrap();
  value["document"]["timeline"].as_array_mut().unwrap().swap(1, 2);
  assert!(matches!(
    from_json(&value.to_string()),
    Err(DocumentError::BadReference { .. })
  ));
}

#[test]
fn imported_steps_own_their_body() {
  let mut document = Document::new();
  let (step, body) = document
    .add_imported_step(Some("Part".into()), "part.step".into())
    .unwrap();
  assert_eq!(document.body(body).unwrap().kind, BodyKind::Solid { created_by: step });
  assert_eq!(from_json(&to_json(&document).unwrap()).unwrap(), document);
  let foreign = StepKind::Imported(crate::document::ImportedStep {
    asset: "x.step".into(),
    body,
  });
  assert!(
    document.add_step(None, foreign).is_err(),
    "the body belongs to another step"
  );
  let missing = StepKind::Imported(crate::document::ImportedStep {
    asset: "x.step".into(),
    body: BodyId(50),
  });
  assert!(document.add_step(None, missing).is_err());
  assert!(document.add_imported_step(None, "../etc/passwd".into()).is_err());
  assert_eq!(document.timeline().len(), 1);
  assert_eq!(document.bodies().len(), 1, "a refused import leaves no body behind");
}

#[test]
fn asset_names_and_mesh_units_are_checked() {
  for bad in ["", "..", "a/b", "a\\b", ".hidden", "a..b", "a b", &"x".repeat(129)] {
    assert!(crate::document::check_asset_name(bad).is_err(), "{bad:?}");
  }
  assert!(crate::document::check_asset_name("3f2a-7.stl").is_ok());
  let mesh = |asset: &str, unit: Unit| BodyKind::Mesh {
    mesh: crate::document::MeshBody {
      asset: asset.into(),
      vertices: 3,
      triangles: 1,
      unit,
      hash: 0,
    },
  };
  let mut document = Document::new();
  let valid = document.add_body(None, mesh("a.stl", Unit::Mm)).unwrap();
  assert!(document.body(valid).is_some());
  let text = to_json(&document).unwrap();
  assert!(from_json(&text.replace("a.stl", "../a.stl")).is_err());
  assert!(from_json(&text.replace("\"unit\": \"mm\"", "\"unit\": \"deg\"")).is_err());
  assert!(from_json(&text.replace("\"unit\": \"mm\"", "\"unit\": \"none\"")).is_err());
}

#[test]
fn rollback_must_name_a_step() {
  let mut document = sample_document();
  assert!(document.set_rollback(Some(StepId(99))).is_err());
  let id = document.timeline()[0].id;
  document.set_rollback(Some(id)).unwrap();
  assert_eq!(from_json(&to_json(&document).unwrap()).unwrap().rollback(), Some(id));
  assert!(edit_json(|d| d["rollback"] = json!(99)).is_err());
  assert!(
    edit_json(|d| {
      d.as_object_mut().unwrap().remove("rollback");
    })
    .is_ok(),
    "files without a marker still load"
  );
}

#[test]
fn oversized_error_messages_are_refused_on_load() {
  let long = "e".repeat(crate::document::MAX_ERROR_MESSAGE_CHARS + 1);
  let result = edit_json(|d| d["timeline"][0]["state"] = json!({ "state": "error", "message": long }));
  assert!(matches!(result, Err(DocumentError::TooMany { .. })));
  let long_comment = "c".repeat(crate::document::MAX_COMMENT_CHARS + 1);
  assert!(edit_json(|d| d["parameters"][0]["comment"] = json!(long_comment)).is_err());
}

#[test]
fn only_sixteen_mebibytes_are_read() {
  assert_eq!(crate::document::MAX_JSON_BYTES, 16 * 1024 * 1024);
  let text = format!(
    "{{\"format_version\": 1, \"x\": \"{}\"}}",
    "a".repeat(crate::document::MAX_JSON_BYTES)
  );
  assert!(matches!(from_json(&text), Err(DocumentError::TooLarge(_))));
  assert!(matches!(peek_version(&text), Err(DocumentError::TooLarge(_))));
}

#[test]
fn imports_respect_the_body_limit() {
  let bodies: Vec<Value> = (1..=crate::document::MAX_BODIES)
    .map(|i| {
      json!({ "id": i, "name": format!("B{i}"), "kind": { "type": "mesh", "mesh":
      { "asset": "a.stl", "vertices": 3, "triangles": 1, "unit": "mm" } } })
    })
    .collect();
  let mut document = edit_json(|d| {
    d["bodies"] = Value::Array(bodies);
    d["timeline"] = json!([]);
    d["next_body_id"] = json!(100_000);
  })
  .unwrap();
  let before = document.clone();
  assert!(matches!(
    document.add_imported_step(None, "a.step".into()),
    Err(DocumentError::TooMany { .. })
  ));
  assert_eq!(document, before);
}

#[test]
fn a_body_can_be_hidden_and_shown_and_the_flag_is_saved() {
  let mut document = sample_document();
  let body = document.bodies()[0].id;
  document.set_body_visible(body, false).unwrap();
  assert!(!document.body(body).unwrap().visible);
  let loaded = from_json(&to_json(&document).unwrap()).unwrap();
  assert!(!loaded.body(body).unwrap().visible);
  document.set_body_visible(body, false).unwrap();
  document.set_body_visible(body, true).unwrap();
  assert!(document.body(body).unwrap().visible);
  assert_eq!(
    document.set_body_visible(BodyId(77), true),
    Err(DocumentError::UnknownBody(BodyId(77)))
  );
  document.set_body_visible(body, false).unwrap();
  assert!(!crate::mesh::ExportGroup::visible(&document).bodies.contains(&body));
}

#[test]
fn parameter_users_are_found_by_expression_not_by_field_name() {
  let mut document = Document::new();
  let plain = |name: &str, expression: &str| crate::parameters::Parameter {
    name: name.into(),
    expression: expression.into(),
    unit: Unit::Mm,
    comment: String::new(),
  };
  for name in ["diameter", "size", "depth", "width"] {
    document.set_parameter(plain(name, "5 mm")).unwrap();
  }
  let sketch = document.add_step(None, sketch_kind()).unwrap();
  let step = document.add_step(None, extrude_kind(sketch)).unwrap();
  let users = |name: &str| document.parameter_users(name);
  assert!(users("diameter").is_empty() && users("size").is_empty() && users("depth").is_empty());
  document
    .edit_step(step, |step| {
      if let StepKind::Extrude(extrude) = &mut step.kind {
        extrude.extent = crate::document::Extent::Distance {
          distance: expression("depth * 2 + width"),
        };
      }
    })
    .unwrap();
  assert_eq!(document.parameter_users("depth"), vec![step]);
  assert_eq!(document.parameter_users("width"), vec![step]);
  assert!(
    document.parameter_users("diameter").is_empty(),
    "a field is called distance, `diameter` is not used"
  );
  assert!(document.parameter_users("size").is_empty());
}

#[test]
fn a_renamed_parameter_keeps_its_place_and_bad_names_change_nothing() {
  let mut document = Document::new();
  for name in ["a", "b", "c"] {
    document.set_parameter(parameter(name, "1 mm", Unit::Mm)).unwrap();
  }
  document.rename_parameter("b", "middle").unwrap();
  let names: Vec<&str> = document
    .parameters()
    .iter()
    .map(|parameter| parameter.name.as_str())
    .collect();
  assert_eq!(names, ["a", "middle", "c"]);
  let before = document.clone();
  assert!(matches!(
    document.rename_parameter("a", "c"),
    Err(DocumentError::DuplicateName(_))
  ));
  assert!(document.rename_parameter("a", "1x").is_err());
  assert!(matches!(
    document.rename_parameter("zz", "y"),
    Err(DocumentError::UnknownParameter(_))
  ));
  assert_eq!(document, before);
}

#[test]
fn set_parameters_checks_the_final_list_whatever_its_order() {
  let p = |name: &str, text: &str| parameter(name, text, Unit::None);
  let mut document = Document::new();
  document.set_parameter(p("a", "1")).unwrap();
  document.set_parameter(p("b", "a")).unwrap();
  // The swap and a parameter that uses one further down the list: fine as a whole.
  document
    .set_parameters(vec![p("a", "b"), p("b", "1"), p("c", "d + 1"), p("d", "2")])
    .unwrap();
  let names: Vec<&str> = document.parameters().iter().map(|p| p.name.as_str()).collect();
  assert_eq!(names, ["a", "b", "c", "d"]);
  // A cycle, a repeated name and too many are refused and change nothing.
  let before = document.parameters().to_vec();
  assert!(document.set_parameters(vec![p("a", "b"), p("b", "a")]).is_err());
  assert!(document.set_parameters(vec![p("a", "1"), p("a", "2")]).is_err());
  let many = (0..=crate::document::MAX_PARAMETERS)
    .map(|i| p(&format!("p{i}"), "1"))
    .collect();
  assert!(document.set_parameters(many).is_err());
  assert_eq!(document.parameters(), before);
}

#[test]
fn documents_that_differ_only_in_visibility_are_the_same_for_a_dialog() {
  let document = sample_document();
  let body = document.bodies()[0].id;
  let mut hidden = document.clone();
  hidden.set_body_visible(body, false).unwrap();
  assert!(document.same_except_visibility(&hidden));
  assert!(hidden.same_except_visibility(&document));
  let mut renamed = document.clone();
  renamed.rename_body(body, "Other".to_string()).unwrap();
  assert!(!document.same_except_visibility(&renamed), "a rename is a real change");
}

#[test]
fn same_except_visibility_still_sees_real_edits_next_to_a_visibility_change() {
  let document = sample_document();
  let body = document.bodies()[0].id;
  let mut hidden = document.clone();
  hidden.set_body_visible(body, false).unwrap();
  hidden.rename_body(body, "Other".to_string()).unwrap();
  assert!(
    !document.same_except_visibility(&hidden),
    "visibility plus an edit is a change"
  );
  let mut removed = document.clone();
  let creator = match &document.bodies()[0].kind {
    crate::document::BodyKind::Solid { created_by } => *created_by,
    other => panic!("{other:?}"),
  };
  removed.delete_step(creator).unwrap();
  assert!(removed.bodies().iter().all(|b| b.id != body), "the body is gone");
  assert!(!document.same_except_visibility(&removed), "a removed body is a change");
}

#[test]
fn a_hidden_body_toggle_with_groups_is_only_a_visibility_change() {
  let mut document = sample_document();
  let body = document.bodies()[0].id;
  let group = document
    .create_group("Parts".to_string(), crate::document::GroupKind::Bodies, None)
    .unwrap();
  document
    .move_item(crate::document::GroupItem::Body(body), Some(group), None)
    .unwrap();
  let mut hidden = document.clone();
  hidden.set_body_visible(body, false).unwrap();
  assert!(document.same_except_visibility(&hidden));
  assert!(hidden.same_except_visibility(&document));
}
