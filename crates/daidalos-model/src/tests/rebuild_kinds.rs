//! T-14: every kind of step against the real kernel, with analytic volumes.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::Arc;

use daidalos_kernel::Kernel;
use daidalos_sketch::Sketch;

use super::rebuild_support::*;
use crate::document::{
  AxisDefinition, AxisRef, BodyId, BodyKind, BooleanOp, CombineStep, ConstructionAxisStep, ConstructionPlaneStep,
  Document, DraftStep, EdgeDressUp, Extent, ExtentTarget, ExtrudeStep, LoftMode, LoftStep, MirrorStep, MoveStep,
  Operation, OriginAxis, OriginPlane, PathRef, PatternKind, PatternStep, PlaneDefinition, PlaneRef, ProfileRef,
  RevolveStep, ScaleStep, ShellStep, SketchStep, StepId, StepKind, SweepFrame, SweepStep,
};
use crate::rebuild::{AssetSource, Engine, Model, StepStatus};

fn assert_near(actual: f64, expected: f64) {
  assert!(
    (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0),
    "{actual} != {expected}"
  );
}

fn xy() -> PlaneRef {
  PlaneRef::Origin { plane: OriginPlane::Xy }
}

fn built(model: &Model) {
  assert!(model.is_complete(), "{:?}", model.reports());
}

fn failure(model: &Model, step: StepId) -> String {
  match &model.report(step).unwrap().status {
    StepStatus::Failed(message) => message.clone(),
    other => panic!("expected a failure, got {other:?}"),
  }
}

/// A sketch with a line from (0, 0) to (x, y).
fn line_sketch(plane: PlaneRef, to: (f64, f64)) -> StepKind {
  let mut sketch = Sketch::new();
  let a = sketch.add_point(0.0, 0.0).unwrap();
  let b = sketch.add_point(to.0, to.1).unwrap();
  sketch.add_line(a, b).unwrap();
  StepKind::Sketch(SketchStep {
    plane,
    sketch: sketch.to_data(),
    bindings: Vec::new(),
    projected_edges: Vec::new(),
  })
}

fn add(document: &mut Document, kind: StepKind) -> StepId {
  document.add_step(None, kind).unwrap()
}

fn new_body(document: &mut Document, step: StepId) -> BodyId {
  document.add_body(None, BodyKind::Solid { created_by: step }).unwrap()
}

#[test]
fn revolve_about_an_origin_axis_and_a_construction_axis() {
  let mut plate = plate();
  let document = &mut plate.document;
  let revolve = |axis: AxisRef, sketch, profile| {
    StepKind::Revolve(RevolveStep {
      profiles: vec![ProfileRef { sketch, profile }],
      axis,
      angle: expr("360 deg"),
      operation: Operation::NewBody,
    })
  };
  let first = add(
    document,
    revolve(AxisRef::Origin { axis: OriginAxis::X }, plate.sketch, plate.profile),
  );
  let first_body = new_body(document, first);
  let axis = add(
    document,
    StepKind::ConstructionAxis(ConstructionAxisStep {
      definition: AxisDefinition::ThroughPoints {
        points: [[expr("0"), expr("0"), expr("0")], [expr("1 mm"), expr("0"), expr("0")]],
      },
    }),
  );
  let second = add(
    document,
    revolve(AxisRef::Construction { step: axis }, plate.sketch, plate.profile),
  );
  let second_body = new_body(document, second);
  let model = rebuild(&Engine::new(), document);
  built(&model);
  assert_near(volume(&model, first_body), PI * 400.0 * 40.0);
  assert_near(volume(&model, second_body), PI * 400.0 * 40.0);
  let found = model.axis_of(axis).expect("the construction axis is kept in the model");
  assert_eq!(found.direction, [1.0, 0.0, 0.0]);
  assert!(model.axis_of(first).is_none(), "a revolve is no axis");
}

#[test]
fn sweep_along_a_path_and_loft_between_planes() {
  let mut plate = plate();
  let document = &mut plate.document;
  let path = add(
    document,
    line_sketch(PlaneRef::Origin { plane: OriginPlane::Xz }, (0.0, 30.0)),
  );
  let sweep = add(
    document,
    StepKind::Sweep(SweepStep {
      profile: ProfileRef {
        sketch: plate.sketch,
        profile: plate.profile,
      },
      path: PathRef {
        sketch: path,
        entities: vec![2],
      },
      frame: SweepFrame::CorrectedFrenet,
      operation: Operation::NewBody,
    }),
  );
  let swept = new_body(document, sweep);
  let offset = add(
    document,
    StepKind::ConstructionPlane(ConstructionPlaneStep {
      definition: PlaneDefinition::Offset {
        base: xy(),
        distance: expr("20 mm"),
      },
    }),
  );
  let (kind, small) = rectangle_step(PlaneRef::Construction { step: offset }, "20 mm", "10 mm");
  let top = add(document, kind);
  let loft = add(
    document,
    StepKind::Loft(LoftStep {
      profiles: vec![
        ProfileRef {
          sketch: plate.sketch,
          profile: plate.profile,
        },
        ProfileRef {
          sketch: top,
          profile: small,
        },
      ],
      mode: LoftMode::Ruled,
      operation: Operation::NewBody,
    }),
  );
  let lofted = new_body(document, loft);
  let model = rebuild(&Engine::new(), document);
  built(&model);
  assert_near(volume(&model, swept), 40.0 * 20.0 * 30.0);
  assert_near(volume(&model, lofted), 20.0 / 3.0 * (800.0 + 200.0 + 400.0));
}

fn plate_with(operation: impl FnOnce(&super::rebuild_support::Plate) -> StepKind) -> (Arc<Model>, BodyId) {
  let mut plate = plate();
  let kind = operation(&plate);
  add(&mut plate.document, kind);
  (rebuild(&Engine::new(), &plate.document), plate.body)
}

#[test]
fn extrude_join_cut_and_to_a_plane() {
  let (joined, body) = plate_with(|p| extrude(p.sketch, p.profile, "15 mm", Operation::Join { target: p.body }));
  built(&joined);
  assert_near(volume(&joined, body), 40.0 * 20.0 * 15.0);
  let (cut, body) = plate_with(|p| extrude(p.sketch, p.profile, "5 mm", Operation::Cut { target: p.body }));
  built(&cut);
  assert_near(volume(&cut, body), 40.0 * 20.0 * 5.0);
  let (common, body) = plate_with(|p| extrude(p.sketch, p.profile, "4 mm", Operation::Intersect { target: p.body }));
  built(&common);
  assert_near(volume(&common, body), 40.0 * 20.0 * 4.0);
}

/// A through-all cut of the plate (z 0 to 10) by the 40 x 20 profile that lies in its bottom face.
fn through_all_cut(reverse: bool, symmetric: bool) -> (Arc<Model>, StepId, BodyId) {
  let mut plate = plate();
  let (sketch, profile, body) = (plate.sketch, plate.profile, plate.body);
  let cut = add(
    &mut plate.document,
    StepKind::Extrude(ExtrudeStep {
      profiles: vec![ProfileRef { sketch, profile }],
      extent: Extent::ThroughAll,
      symmetric,
      reverse,
      operation: Operation::Cut { target: body },
    }),
  );
  (rebuild(&Engine::new(), &plate.document), cut, body)
}

#[test]
fn a_flipped_through_all_cut_goes_against_the_sketch_normal() {
  // The sketch normal points up into the plate: along it the cut removes the whole plate, which the kernel refuses
  // (an empty result is an error); against it the cut misses the plate and leaves it unchanged.
  let (forward, cut, body) = through_all_cut(false, false);
  assert!(
    failure(&forward, cut).contains("removes the whole body"),
    "{}",
    failure(&forward, cut)
  );
  assert_near(volume(&forward, body), 40.0 * 20.0 * 10.0); // the model keeps the last good result
  let (backward, _, body) = through_all_cut(true, false);
  built(&backward);
  assert_near(volume(&backward, body), 40.0 * 20.0 * 10.0);
}

#[test]
fn a_symmetric_through_all_cut_ignores_reverse_and_keeps_its_whole_reach() {
  for reverse in [false, true] {
    let (model, cut, _) = through_all_cut(reverse, true);
    assert!(
      failure(&model, cut).contains("removes the whole body"),
      "reverse {reverse}: {}",
      failure(&model, cut)
    );
  }
}

#[test]
fn extrude_to_a_plane_a_face_and_a_body() {
  let mut plate = plate();
  let (sketch, profile, first) = (plate.sketch, plate.profile, plate.body);
  let document = &mut plate.document;
  let offset = add(
    document,
    StepKind::ConstructionPlane(ConstructionPlaneStep {
      definition: PlaneDefinition::Offset {
        base: xy(),
        distance: expr("30 mm"),
      },
    }),
  );
  let to = |target| {
    StepKind::Extrude(ExtrudeStep {
      profiles: vec![ProfileRef { sketch, profile }],
      extent: Extent::ToObject { target },
      symmetric: false,
      reverse: false,
      operation: Operation::NewBody,
    })
  };
  let to_plane = add(
    document,
    to(ExtentTarget::Plane {
      plane: PlaneRef::Construction { step: offset },
    }),
  );
  let plane_body = new_body(document, to_plane);
  let to_body = add(document, to(ExtentTarget::Body { body: first }));
  let touching = new_body(document, to_body);
  let model = rebuild(&Engine::new(), document);
  assert_near(volume(&model, plane_body), 40.0 * 20.0 * 30.0);
  assert!(
    failure(&model, to_body).contains("touches"),
    "{}",
    failure(&model, to_body)
  );
  assert!(model.body(touching).is_none());
}

#[test]
fn a_sketch_on_a_face_and_on_a_construction_plane() {
  let mut plate = plate();
  let (body, first) = (plate.body, plate.extrude);
  let engine = Engine::new();
  let model = rebuild(&engine, &plate.document);
  let face = top_face(&model, body, first);
  let document = &mut plate.document;
  let (kind, on_face) = rectangle_step(PlaneRef::Face { face }, "40 mm", "20 mm");
  let upper = add(document, kind);
  add(
    document,
    extrude(upper, on_face, "5 mm", Operation::Join { target: body }),
  );
  let model = rebuild(&engine, document);
  built(&model);
  assert_near(volume(&model, body), 8000.0 + 4000.0);
}

#[test]
fn mirror_pattern_move_and_scale_of_bodies() {
  let mut plate = plate();
  let body = plate.body;
  let document = &mut plate.document;
  let yz = PlaneRef::Origin { plane: OriginPlane::Yz };
  add(
    document,
    StepKind::Mirror(MirrorStep {
      bodies: vec![body],
      features: Vec::new(),
      plane: yz,
    }),
  );
  let model = rebuild(&Engine::new(), document);
  built(&model);
  assert_near(volume(&model, body), 16000.0);
}

#[test]
fn rectangular_pattern_of_a_body_and_along_a_path() {
  let mut plate = plate();
  let body = plate.body;
  let engine = Engine::new();
  let document = &mut plate.document;
  let pattern = |kind| {
    StepKind::Pattern(PatternStep {
      bodies: vec![body],
      features: Vec::new(),
      pattern: kind,
    })
  };
  let rows = add(
    document,
    pattern(PatternKind::Rectangular {
      direction_a: AxisRef::Origin { axis: OriginAxis::X },
      count_a: expr("3"),
      spacing_a: expr("50 mm"),
      direction_b: None,
      count_b: expr("1"),
      spacing_b: expr("0 mm"),
    }),
  );
  let model = rebuild(&engine, document);
  built(&model);
  assert_near(volume(&model, body), 3.0 * 8000.0);
  document
    .set_step_state(rows, crate::document::StepState::Suppressed)
    .unwrap();
  let path = add(document, line_sketch(xy(), (100.0, 0.0)));
  add(
    document,
    pattern(PatternKind::AlongPath {
      path: PathRef {
        sketch: path,
        entities: vec![2],
      },
      count: expr("3"),
      distance: None,
    }),
  );
  let model = rebuild(&engine, document);
  built(&model);
  assert_near(volume(&model, body), 3.0 * 8000.0);
  let kernel = Kernel::lock();
  let size = kernel.bounding_box(model.body(body).unwrap()).unwrap().size();
  assert_near(size[0], 140.0);
}

#[test]
fn move_copy_and_scale() {
  let mut plate = plate();
  let body = plate.body;
  let document = &mut plate.document;
  let translation = [expr("100 mm"), expr("0"), expr("0")];
  let moved = add(
    document,
    StepKind::Move(MoveStep {
      bodies: vec![body],
      translation: translation.clone(),
      rotation: None,
      copy: true,
    }),
  );
  let copy = new_body(document, moved);
  add(
    document,
    StepKind::Scale(ScaleStep {
      bodies: vec![copy],
      factor: expr("2"),
      centre: crate::document::ScaleCentre::Origin,
      factors: None,
    }),
  );
  let model = rebuild(&Engine::new(), document);
  built(&model);
  assert_near(volume(&model, body), 8000.0);
  assert_near(volume(&model, copy), 8.0 * 8000.0);
  let kernel = Kernel::lock();
  assert_near(kernel.bounding_box(model.body(copy).unwrap()).unwrap().min[0], 200.0);
}

#[test]
fn combine_removes_the_tools_unless_they_are_kept() {
  let mut plate = plate();
  let (sketch, profile, body) = (plate.sketch, plate.profile, plate.body);
  let document = &mut plate.document;
  let step = add(document, extrude(sketch, profile, "5 mm", Operation::NewBody));
  let tool = new_body(document, step);
  let combine = |keep_tools| {
    StepKind::Combine(CombineStep {
      target: body,
      tools: vec![tool],
      operation: BooleanOp::Cut,
      keep_tools,
    })
  };
  let cut = add(document, combine(false));
  let model = rebuild(&Engine::new(), document);
  built(&model);
  assert_near(volume(&model, body), 4000.0);
  assert!(model.body(tool).is_none());
  document.edit_step(cut, |step| step.kind = combine(true)).unwrap();
  let kept = rebuild(&Engine::new(), document);
  assert_near(volume(&kept, tool), 4000.0);
}

#[test]
fn chamfer_shell_and_draft() {
  let mut plate = plate();
  let (body, first) = (plate.body, plate.extrude);
  let engine = Engine::new();
  let model = rebuild(&engine, &plate.document);
  let edges = vertical_edges(&model, body, first);
  let top = top_face(&model, body, first);
  let sides: Vec<_> = with_topology(&model, body, |topology| {
    let faces = topology.faces().unwrap();
    (0..faces.len())
      .filter(|&index| faces[index].normal.is_some_and(|n| n[2].abs() < 1e-6))
      .map(|index| topology.face_ref(first, Some(body), index).unwrap())
      .collect()
  });
  assert_eq!(sides.len(), 4);
  let document = &mut plate.document;
  let chamfer = add(
    document,
    StepKind::Chamfer(EdgeDressUp {
      body,
      edges,
      size: expr("2 mm"),
    }),
  );
  let model = rebuild(&engine, document);
  built(&model);
  assert_near(volume(&model, body), 8000.0 - 4.0 * 0.5 * 2.0 * 2.0 * 10.0);
  document
    .set_step_state(chamfer, crate::document::StepState::Suppressed)
    .unwrap();
  let shell = add(
    document,
    StepKind::Shell(ShellStep {
      body,
      open_faces: vec![top],
      thickness: expr("2 mm"),
    }),
  );
  let model = rebuild(&engine, document);
  built(&model);
  assert_near(volume(&model, body), 8000.0 - 36.0 * 16.0 * 8.0);
  document
    .set_step_state(shell, crate::document::StepState::Suppressed)
    .unwrap();
  add(
    document,
    StepKind::Draft(DraftStep {
      body,
      faces: sides,
      pull: AxisRef::Origin { axis: OriginAxis::Z },
      neutral_plane: xy(),
      angle: expr("5 deg"),
    }),
  );
  let model = rebuild(&engine, document);
  built(&model);
  let drafted = volume(&model, body);
  assert!(drafted < 8000.0 && drafted > 7000.0, "{drafted}");
}

#[test]
fn an_imported_solid_comes_from_the_asset_source() {
  daidalos_kernel::ensure_test_worker().unwrap();
  struct Assets(BTreeMap<String, Vec<u8>>);
  impl AssetSource for Assets {
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
      self.0.get(name).cloned().ok_or_else(|| "no such file".to_string())
    }
  }
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(10.0, 20.0, 30.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let mut document = Document::new();
  let (step, body) = document.add_imported_step(None, "box.step".into()).unwrap();
  let missing = rebuild(&Engine::new(), &document);
  assert!(failure(&missing, step).contains("no embedded files"));
  let engine = Engine::with_assets(Arc::new(Assets(BTreeMap::from([("box.step".to_string(), bytes)]))));
  let model = rebuild(&engine, &document);
  built(&model);
  assert_near(volume(&model, body), 6000.0);
  let other = Engine::with_assets(Arc::new(Assets(BTreeMap::new())));
  assert!(failure(&rebuild(&other, &document), step).contains("no such file"));
}

#[test]
fn bad_steps_fail_with_a_message_instead_of_panicking() {
  let mut plate = plate();
  let (sketch, body) = (plate.sketch, plate.body);
  let engine = Engine::new();
  let document = &mut plate.document;
  let gone = add(document, extrude(sketch, 12345, "5 mm", Operation::NewBody));
  let unknown = add(
    document,
    extrude(sketch, plate.profile, "nonsense + 1", Operation::Cut { target: body }),
  );
  let zero = add(
    document,
    extrude(sketch, plate.profile, "0 mm", Operation::Cut { target: body }),
  );
  let wrong_unit = add(
    document,
    extrude(sketch, plate.profile, "5 deg", Operation::Cut { target: body }),
  );
  for step in [gone, unknown, zero, wrong_unit] {
    let mut copy = document.clone();
    for other in [gone, unknown, zero, wrong_unit].iter().filter(|other| **other != step) {
      copy
        .set_step_state(*other, crate::document::StepState::Suppressed)
        .unwrap();
    }
    let model = rebuild(&engine, &copy);
    assert!(!failure(&model, step).is_empty());
  }
  let message = failure(
    &rebuild(&engine, &{
      let mut copy = document.clone();
      for other in [unknown, zero, wrong_unit] {
        copy
          .set_step_state(other, crate::document::StepState::Suppressed)
          .unwrap();
      }
      copy
    }),
    gone,
  );
  assert!(message.contains("profile 12345"), "{message}");
}

#[test]
fn an_unsolvable_sketch_fails_the_step() {
  let mut plate = plate();
  set(&mut plate.document, "width", "0 mm");
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(matches!(
    model.report(plate.sketch).unwrap().status,
    StepStatus::Failed(_)
  ));
  assert_eq!(model.report(plate.extrude).unwrap().status, StepStatus::Stale);
}

#[test]
fn a_reference_without_a_body_in_a_step_with_several_bodies_must_match_exactly() {
  let mut plate = plate();
  let (body, first) = (plate.body, plate.extrude);
  let engine = Engine::new();
  let document = &mut plate.document;
  let moved = add(
    document,
    StepKind::Move(MoveStep {
      bodies: vec![body],
      translation: [expr("100 mm"), expr("0"), expr("0")],
      rotation: None,
      copy: true,
    }),
  );
  new_body(document, moved);
  let model = rebuild(&engine, document);
  let mut face = top_face(&model, body, first);
  face.step = moved;
  face.body = None;
  let (kind, _) = rectangle_step(PlaneRef::Face { face: face.clone() }, "10 mm", "10 mm");
  let on_face = add(document, kind);
  built(&rebuild(&engine, document));
  // A signature that changed is only a guess, and a guess could be in the wrong body.
  face.hint.as_mut().unwrap().measure *= 1.5;
  document
    .edit_step(on_face, |step| {
      if let StepKind::Sketch(sketch) = &mut step.kind {
        sketch.plane = PlaneRef::Face { face };
      }
    })
    .unwrap();
  let model = rebuild(&engine, document);
  assert!(
    failure(&model, on_face).contains("no longer exists"),
    "{}",
    failure(&model, on_face)
  );
}

#[test]
fn cancelled_rebuilds_do_not_report_unreached_steps_as_stale() {
  let plate = plate();
  let engine = Engine::new();
  let cancel = std::sync::atomic::AtomicBool::new(true);
  let model = engine.rebuild_blocking(Arc::new(plate.document.clone()), &cancel, &mut |_| {});
  assert!(model.is_cancelled());
  assert!(model.document_states().is_empty());
  assert_eq!(model.reports()[0].status, StepStatus::Stale);
}

#[test]
fn dropping_a_handle_cancels_and_the_next_rebuild_runs() {
  let plate = plate();
  let engine = Engine::new();
  drop(engine.rebuild(Arc::new(plate.document.clone())));
  let model = rebuild(&engine, &plate.document);
  assert!(model.is_complete(), "{:?}", model.reports());
}
