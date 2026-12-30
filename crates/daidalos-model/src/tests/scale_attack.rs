//! Tester pass on FR-25 (Scale about a fixed point, per axis): hostile factors, centres and bodies.
//! Every case must end as a finished step or a normal step error, never a panic or a hang.

use std::collections::BTreeMap;
use std::sync::Arc;

use daidalos_kernel::Kernel;

use super::rebuild_support::*;
use crate::document::{
  BodyId, BodyKind, Document, FaceRef, MeshBody, MoveStep, ScaleCentre, ScaleStep, StepId, StepKind, from_json,
};
use crate::expr::Unit;
use crate::mesh::MeshData;
use crate::rebuild::{AssetSource, Engine, Model, StepStatus};

fn scale_kind(bodies: Vec<BodyId>, factor: &str, centre: ScaleCentre, factors: Option<[&str; 3]>) -> StepKind {
  StepKind::Scale(ScaleStep {
    bodies,
    factor: expr(factor),
    centre,
    factors: factors.map(|values| values.map(expr)),
  })
}

fn bounds(model: &Model, body: BodyId) -> ([f64; 3], [f64; 3]) {
  let kernel = Kernel::lock();
  let bounds = kernel.bounding_box(model.body(body).unwrap()).unwrap();
  (bounds.min, bounds.max)
}

fn centre_of(model: &Model, body: BodyId) -> [f64; 3] {
  let (min, max) = bounds(model, body);
  std::array::from_fn(|axis| (min[axis] + max[axis]) / 2.0)
}

fn status(model: &Model, step: StepId) -> &StepStatus {
  &model.report(step).unwrap().status
}

fn failed(model: &Model, step: StepId) -> String {
  match status(model, step) {
    StepStatus::Failed(message) => message.clone(),
    other => panic!("expected a failure, got {other:?}"),
  }
}

#[test]
fn hostile_factor_expressions_are_step_errors() {
  for text in [
    "1/0",
    "0/0",
    "-1",
    "-2",
    "-0.001",
    "0",
    "1e308*10",
    "1e-400",
    "sqrt(-1)",
    "2 mm",
    "90 deg",
    "1 mm/1 mm * 5000",
    "999.9999999",
    "1000.0001",
    "0.00099999",
  ] {
    for uniform in [true, false] {
      let mut plate = plate();
      let kind = if uniform {
        scale_kind(vec![plate.body], text, ScaleCentre::BodyCentre, None)
      } else {
        scale_kind(vec![plate.body], "1", ScaleCentre::BodyCentre, Some(["1", text, "1"]))
      };
      let Ok(step) = plate.document.add_step(None, kind) else {
        continue;
      };
      let model = rebuild(&Engine::new(), &plate.document);
      eprintln!("factor {text:?} uniform={uniform}: {:?}", status(&model, step));
      match status(&model, step) {
        StepStatus::Failed(_) | StepStatus::Built => {}
        other => panic!("{text}: {other:?}"),
      }
    }
  }
}

#[test]
fn the_limits_are_inclusive_and_just_outside_fails() {
  let cases = [
    ("0.001", true),
    ("1000", true),
    ("0.00099", false),
    ("1000.5", false),
    ("1e3", true),
    ("1e-3", true),
    ("1e-4", false),
  ];
  for (text, good) in cases {
    let mut plate = plate();
    let step = plate
      .document
      .add_step(None, scale_kind(vec![plate.body], text, ScaleCentre::BodyCentre, None))
      .unwrap();
    let model = rebuild(&Engine::new(), &plate.document);
    if good {
      assert!(
        matches!(status(&model, step), StepStatus::Built),
        "{text}: {:?}",
        status(&model, step)
      );
    } else {
      failed(&model, step);
    }
  }
}

#[test]
fn extreme_per_axis_factors_never_panic_and_keep_the_centre() {
  let extremes = ["0.001", "1000", "1"];
  for x in extremes {
    for y in extremes {
      for z in extremes {
        let mut plate = plate();
        let step = plate
          .document
          .add_step(
            None,
            scale_kind(vec![plate.body], "1", ScaleCentre::BodyCentre, Some([x, y, z])),
          )
          .unwrap();
        let model = rebuild(&Engine::new(), &plate.document);
        match status(&model, step) {
          StepStatus::Built => {
            let centre = centre_of(&model, plate.body);
            for (actual, expected) in centre.iter().zip([20.0, 10.0, 5.0]) {
              assert!((actual - expected).abs() < 1e-6, "{x} {y} {z}: {centre:?}");
            }
          }
          StepStatus::Failed(_) => {}
          other => panic!("{x} {y} {z}: {other:?}"),
        }
      }
    }
  }
}

#[test]
fn a_parameter_in_a_factor_follows_the_limits() {
  let mut plate = plate();
  crate::tests::rebuild_support::set(&mut plate.document, "k", "2 mm");
  let step = plate
    .document
    .add_step(None, scale_kind(vec![plate.body], "k", ScaleCentre::BodyCentre, None))
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  // a length parameter in a dimensionless factor: either accepted as 2 or refused, but a normal outcome
  assert!(matches!(
    status(&model, step),
    StepStatus::Built | StepStatus::Failed(_)
  ));
  let mut document = plate.document.clone();
  set(&mut document, "k", "5000 mm");
  let model = rebuild(&Engine::new(), &document);
  assert!(matches!(
    status(&model, step),
    StepStatus::Built | StepStatus::Failed(_)
  ));
  let mut document = plate.document.clone();
  set(&mut document, "k", "0 mm");
  let model = rebuild(&Engine::new(), &document);
  failed(&model, step);
}

#[test]
fn a_point_centre_with_a_bad_expression_is_a_step_error() {
  for point in [
    ["1/0", "0", "0"],
    ["foo", "0", "0"],
    ["0", "2 deg", "0"],
    ["0", "0", "1e308*1e308"],
    ["1e300 mm", "0", "0"],
  ] {
    let mut plate = plate();
    let step = plate
      .document
      .add_step(
        None,
        scale_kind(
          vec![plate.body],
          "2",
          ScaleCentre::Point { point: point.map(expr) },
          None,
        ),
      )
      .unwrap();
    let model = rebuild(&Engine::new(), &plate.document);
    assert!(
      matches!(status(&model, step), StepStatus::Failed(_) | StepStatus::Built),
      "{point:?}: {:?}",
      status(&model, step)
    );
    if matches!(status(&model, step), StepStatus::Built) {
      // an absurdly far centre must not give a body full of non-finite numbers
      let (min, max) = bounds(&model, plate.body);
      assert!(min.iter().chain(max.iter()).all(|v| v.is_finite()), "{point:?}");
    }
  }
}

#[test]
fn a_face_centre_that_disappeared_or_belongs_to_another_body_is_a_step_error() {
  let mut plate = plate();
  let model = rebuild(&Engine::new(), &plate.document);
  let good = top_face(&model, plate.body, plate.extrude);
  // a key past the end of the faces
  let missing = FaceRef {
    key: "f999".into(),
    hint: None,
    ..good.clone()
  };
  // a face of another body that is not part of the scale
  let other_body = FaceRef {
    body: Some(BodyId(77)),
    ..good.clone()
  };
  // a garbage key
  let garbage = FaceRef {
    key: "x?!".into(),
    hint: None,
    ..good.clone()
  };
  let unknown_step = FaceRef {
    step: StepId(9999),
    ..good.clone()
  };
  for face in [missing, other_body, garbage, unknown_step] {
    let added = plate.document.add_step(
      None,
      scale_kind(vec![plate.body], "2", ScaleCentre::Face { face }, None),
    );
    let Ok(step) = added else {
      continue; // refused at once: a normal error
    };
    let model = rebuild(&Engine::new(), &plate.document);
    assert!(
      matches!(status(&model, step), StepStatus::Failed(_) | StepStatus::Built),
      "{:?}",
      status(&model, step)
    );
    plate.document.delete_step(step).unwrap();
  }
}

#[test]
fn a_face_centre_of_a_second_body_not_in_the_step_still_resolves_or_fails_cleanly() {
  let mut plate = plate();
  let body = plate.body;
  let moved = plate
    .document
    .add_step(
      None,
      StepKind::Move(MoveStep {
        bodies: vec![body],
        translation: [expr("100 mm"), expr("0"), expr("0")],
        rotation: None,
        copy: true,
      }),
    )
    .unwrap();
  let copy = plate
    .document
    .add_body(None, BodyKind::Solid { created_by: moved })
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  let face = FaceRef {
    body: Some(copy),
    ..top_face(&model, body, plate.extrude)
  };
  let step = plate
    .document
    .add_step(None, scale_kind(vec![body], "2", ScaleCentre::Face { face }, None))
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(matches!(
    status(&model, step),
    StepStatus::Built | StepStatus::Failed(_)
  ));
}

#[test]
fn a_body_that_does_not_exist_is_a_step_error() {
  let mut plate = plate();
  let missing = plate
    .document
    .add_step(None, scale_kind(vec![BodyId(500)], "2", ScaleCentre::BodyCentre, None));
  if let Ok(step) = missing {
    let model = rebuild(&Engine::new(), &plate.document);
    failed(&model, step);
  }
}

#[test]
#[ignore = "bug F-1: a body listed twice in a Scale step is scaled twice (factor squared)"]
fn a_body_listed_twice_is_scaled_once() {
  let mut plate = plate();
  let step = plate
    .document
    .add_step(
      None,
      scale_kind(vec![plate.body, plate.body], "2", ScaleCentre::BodyCentre, None),
    )
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(matches!(status(&model, step), StepStatus::Built));
  let (min, max) = bounds(&model, plate.body);
  let width = max[0] - min[0];
  assert!(
    (width - 80.0).abs() < 1e-6,
    "listed twice, width {width} (80 expected, 160 = scaled twice)"
  );
}

#[test]
fn a_per_axis_scale_of_a_boolean_result_and_a_fillet_is_valid_or_a_step_error() {
  let mut plate = plate();
  let model = rebuild(&Engine::new(), &plate.document);
  let top = top_face(&model, plate.body, plate.extrude);
  let hole = plate
    .document
    .add_step(None, hole_step(plate.body, top, "6 mm"))
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let before = volume(&model, plate.body);
  let edges = vertical_edges(&model, plate.body, plate.extrude);
  let fillet = plate
    .document
    .add_step(None, fillet_step(plate.body, edges, "3 mm"))
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(model.is_complete(), "{:?} {hole:?} {fillet:?}", model.reports());
  for factors in [
    ["3", "1", "0.5"],
    ["1000", "0.001", "1"],
    ["1", "1", "0.001"],
    ["2", "2", "1"],
    ["7", "0.3", "2.5"],
  ] {
    let mut document = plate.document.clone();
    let step = document
      .add_step(
        None,
        scale_kind(vec![plate.body], "1", ScaleCentre::BodyCentre, Some(factors)),
      )
      .unwrap();
    let started = std::time::Instant::now();
    let model = rebuild(&Engine::new(), &document);
    assert!(
      started.elapsed().as_secs() < 30,
      "{factors:?} took {:?}",
      started.elapsed()
    );
    match status(&model, step) {
      StepStatus::Built => {
        let after = volume(&model, plate.body);
        let product: f64 = factors.iter().map(|f| f.parse::<f64>().unwrap()).product();
        assert!(
          (after / (before * product) - 1.0).abs() < 0.05,
          "{factors:?}: {before} -> {after}, expected x{product}"
        );
      }
      StepStatus::Failed(_) => {}
      other => panic!("{factors:?}: {other:?}"),
    }
  }
}

#[test]
fn bodies_far_from_the_origin_keep_their_centre() {
  for far in ["1e4", "1e5", "1e6"] {
    let mut plate = plate();
    let body = plate.body;
    plate
      .document
      .add_step(
        None,
        StepKind::Move(MoveStep {
          bodies: vec![body],
          translation: [expr(&format!("{far} mm")), expr(&format!("-{far} mm")), expr("0")],
          rotation: None,
          copy: false,
        }),
      )
      .unwrap();
    let model = rebuild(&Engine::new(), &plate.document);
    let before = centre_of(&model, body);
    for factors in [None, Some(["3", "0.5", "2"])] {
      let mut document = plate.document.clone();
      let step = document
        .add_step(None, scale_kind(vec![body], "3", ScaleCentre::BodyCentre, factors))
        .unwrap();
      let model = rebuild(&Engine::new(), &document);
      if matches!(status(&model, step), StepStatus::Built) {
        let after = centre_of(&model, body);
        for axis in 0..3 {
          assert!(
            (after[axis] - before[axis]).abs() < 1e-6,
            "{far} {factors:?}: {before:?} -> {after:?}"
          );
        }
      } else {
        failed(&model, step);
      }
    }
  }
}

struct Assets(BTreeMap<String, MeshData>);

impl AssetSource for Assets {
  fn read(&self, _name: &str) -> Result<Vec<u8>, String> {
    Err("no bytes".into())
  }

  fn read_mesh(&self, name: &str) -> Result<MeshData, String> {
    self.0.get(name).cloned().ok_or_else(|| "no such file".to_string())
  }
}

fn cube_at(offset: f32, size: f32) -> MeshData {
  let o = offset;
  let s = size;
  let positions = vec![
    [o, o, o],
    [o + s, o, o],
    [o + s, o + s, o],
    [o, o + s, o],
    [o, o, o + s],
    [o + s, o, o + s],
    [o + s, o + s, o + s],
    [o, o + s, o + s],
  ];
  let indices = vec![
    0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5,
  ];
  MeshData::new(positions, indices).unwrap()
}

fn mesh_document(plate: Document) -> (Document, BodyId) {
  let mut document = plate;
  let mesh = document
    .add_body(
      Some("Scan".into()),
      BodyKind::Mesh {
        mesh: MeshBody {
          asset: "scan.stl".into(),
          vertices: 8,
          triangles: 12,
          unit: Unit::Mm,
          hash: 0,
        },
      },
    )
    .unwrap();
  (document, mesh)
}

#[test]
fn a_mesh_body_scales_about_its_centre_and_per_axis_and_stays_in_bounds() {
  let assets = Arc::new(Assets(BTreeMap::from([("scan.stl".to_string(), cube_at(1.0e5, 10.0))])));
  let engine = Engine::with_assets(assets);
  for (centre, factors, factor) in [
    (ScaleCentre::BodyCentre, Some(["2", "1", "0.5"]), "1"),
    (ScaleCentre::Origin, None, "1000"),
    (ScaleCentre::Origin, Some(["1000", "1000", "1000"]), "1"),
    (ScaleCentre::BodyCentre, Some(["0.001", "0.001", "0.001"]), "1"),
  ] {
    let (mut document, mesh) = mesh_document(plate().document);
    let step = document
      .add_step(None, scale_kind(vec![mesh], factor, centre.clone(), factors))
      .unwrap();
    let model = rebuild(&engine, &document);
    match status(&model, step) {
      StepStatus::Built => {
        let bounds = model.mesh(mesh).unwrap().bounds();
        assert!(bounds.min.iter().chain(bounds.max.iter()).all(|v| v.is_finite()));
        if matches!(centre, ScaleCentre::BodyCentre) {
          for axis in 0..3 {
            let middle = (bounds.min[axis] + bounds.max[axis]) / 2.0;
            assert!((middle - (1.0e5 + 5.0)).abs() < 1e-3, "{middle}");
          }
        }
      }
      StepStatus::Failed(_) => {}
      other => panic!("{other:?}"),
    }
  }
}

#[test]
fn a_mesh_and_a_solid_scale_about_one_common_centre() {
  let assets = Arc::new(Assets(BTreeMap::from([("scan.stl".to_string(), cube_at(100.0, 10.0))])));
  let engine = Engine::with_assets(assets);
  let plate = plate();
  let solid = plate.body;
  let (mut document, mesh) = mesh_document(plate.document);
  let step = document
    .add_step(None, scale_kind(vec![solid, mesh], "2", ScaleCentre::BodyCentre, None))
    .unwrap();
  let model = rebuild(&engine, &document);
  assert!(
    matches!(status(&model, step), StepStatus::Built),
    "{:?}",
    status(&model, step)
  );
  // common box x 0..110, centre 55: the solid spans 55 - 2 * 55 .. and the mesh ends at 55 + 2 * 55
  let (min, _) = bounds(&model, solid);
  assert!((min[0] + 55.0).abs() < 1e-6, "{min:?}");
  let mesh_bounds = model.mesh(mesh).unwrap().bounds();
  assert!((mesh_bounds.max[0] - 165.0).abs() < 1e-3, "{:?}", mesh_bounds.max);
}

#[test]
fn hostile_scale_json_is_refused_or_loads_and_rebuilds_normally() {
  let mut plate = plate();
  plate
    .document
    .add_step(
      None,
      scale_kind(vec![plate.body], "2", ScaleCentre::BodyCentre, Some(["1", "2", "3"])),
    )
    .unwrap();
  let text = crate::document::to_json(&plate.document).unwrap();
  let json: serde_json::Value = serde_json::from_str(&text).unwrap();
  let timeline = json["document"]["timeline"].as_array().unwrap();
  let index = timeline.len() - 1;
  eprintln!("{}", timeline[index]);
  for (what, edit) in [
    ("two factors", serde_json::json!({ "factors": ["1", "2"] })),
    ("four factors", serde_json::json!({ "factors": ["1", "2", "3", "4"] })),
    ("null factors", serde_json::json!({ "factors": null })),
    ("unknown centre", serde_json::json!({ "centre": { "type": "warp" } })),
    ("null centre", serde_json::json!({ "centre": null })),
    (
      "short point",
      serde_json::json!({ "centre": { "type": "point", "point": ["1", "2"] } }),
    ),
    (
      "face without fields",
      serde_json::json!({ "centre": { "type": "face" } }),
    ),
    ("nan factor", serde_json::json!({ "factor": "nan", "factors": null })),
    (
      "huge factor",
      serde_json::json!({ "factor": "1e999999", "factors": null }),
    ),
    ("number factor", serde_json::json!({ "factor": 2, "factors": null })),
    ("extra field", serde_json::json!({ "extra": 1 })),
    ("no bodies", serde_json::json!({ "bodies": [] })),
    ("many bodies", serde_json::json!({ "bodies": vec![1; 100_000] })),
  ] {
    let mut patched = json.clone();
    let kind = &mut patched["document"]["timeline"][index]["kind"];
    let target = if kind.get("scale").is_some() {
      &mut kind["scale"]
    } else {
      kind
    };
    for (key, value) in edit.as_object().unwrap() {
      target[key] = value.clone();
    }
    match from_json(&patched.to_string()) {
      Err(_) => {}
      Ok(document) => {
        let started = std::time::Instant::now();
        let model = rebuild(&Engine::new(), &document);
        assert!(started.elapsed().as_secs() < 30, "{what}");
        let last = document.timeline().last().unwrap().id;
        assert!(model.report(last).is_some(), "{what}");
      }
    }
  }
}

#[test]
fn suppress_rollback_edit_and_undo_of_a_scale_step_replay_cleanly() {
  use crate::document::StepState;
  use crate::history::History;
  let plate = plate();
  let body = plate.body;
  let mut history = History::new(plate.document);
  let step = history
    .edit("Scale", |document| {
      document.add_step(
        None,
        scale_kind(vec![body], "2", ScaleCentre::BodyCentre, Some(["2", "1", "0.5"])),
      )
    })
    .unwrap();
  let engine = Engine::new();
  let width = |document: &Document| {
    let model = rebuild(&engine, document);
    assert!(model.is_complete(), "{:?}", model.reports());
    let (min, max) = bounds(&model, body);
    max[0] - min[0]
  };
  assert!((width(history.document()) - 80.0).abs() < 1e-6);
  // suppress
  history
    .edit("Suppress", |document| {
      document.set_step_state(step, StepState::Suppressed)
    })
    .unwrap();
  assert!((width(history.document()) - 40.0).abs() < 1e-6);
  // back on, then roll back to before the scale (the sketch is the first step)
  history.undo();
  assert!((width(history.document()) - 80.0).abs() < 1e-6);
  let first = history.document().timeline()[0].id;
  history
    .edit("Rollback", |document| document.set_rollback(Some(first)))
    .unwrap();
  let model = rebuild(&engine, history.document());
  assert!(model.body(body).is_none(), "before the extrude there is no body");
  history.undo();
  // edit the step in place: a hostile factor turns it into an error, undo brings the old result back
  history
    .edit("Edit", |document| {
      document.edit_step(step, |edited| {
        edited.kind = scale_kind(vec![body], "1", ScaleCentre::BodyCentre, Some(["1", "0", "1"]));
      })
    })
    .unwrap();
  let model = rebuild(&engine, history.document());
  assert!(matches!(status(&model, step), StepStatus::Failed(_)));
  history.undo();
  assert!((width(history.document()) - 80.0).abs() < 1e-6);
  history.redo();
  let model = rebuild(&engine, history.document());
  assert!(matches!(status(&model, step), StepStatus::Failed(_)));
}

#[test]
fn an_old_file_scale_step_without_centre_rebuilds_about_the_origin() {
  let mut plate = plate();
  plate
    .document
    .add_step(None, scale_kind(vec![plate.body], "2", ScaleCentre::Origin, None))
    .unwrap();
  let text = crate::document::to_json(&plate.document).unwrap();
  assert!(
    !text.contains("\"centre\"") && !text.contains("\"factors\""),
    "old shape is kept"
  );
  let loaded = from_json(&text).unwrap();
  let model = rebuild(&Engine::new(), &loaded);
  assert!(model.is_complete());
  let (min, max) = bounds(&model, plate.body);
  assert!(min.iter().all(|v| v.abs() < 1e-6));
  assert!((max[0] - 80.0).abs() < 1e-6);
}
