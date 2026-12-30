//! F-1: a body listed twice in a step's body list is processed once (Move, Mirror, Pattern and Combine).

use daidalos_kernel::Kernel;

use super::rebuild_support::*;
use crate::document::{
  AxisRef, BodyId, BodyKind, BooleanOp, CombineStep, Document, MirrorStep, MoveStep, Operation, OriginAxis,
  OriginPlane, PatternKind, PatternStep, PlaneRef, StepId, StepKind,
};
use crate::rebuild::{Engine, Model};

fn built(model: &Model) {
  assert!(model.is_complete(), "{:?}", model.reports());
}

fn min_x(model: &Model, body: BodyId) -> f64 {
  let kernel = Kernel::lock();
  kernel.bounding_box(model.body(body).unwrap()).unwrap().min[0]
}

fn move_kind(bodies: Vec<BodyId>, copy: bool) -> StepKind {
  StepKind::Move(MoveStep {
    bodies,
    translation: [expr("5 mm"), expr("0"), expr("0")],
    rotation: None,
    copy,
  })
}

fn new_body(document: &mut Document, step: StepId) -> BodyId {
  document.add_body(None, BodyKind::Solid { created_by: step }).unwrap()
}

#[test]
fn a_body_listed_twice_is_moved_once() {
  let mut plate = plate();
  let start = min_x(&rebuild(&Engine::new(), &plate.document), plate.body);
  let step = plate
    .document
    .add_step(None, move_kind(vec![plate.body, plate.body], false))
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  built(&model);
  assert!((min_x(&model, plate.body) - start - 5.0).abs() < 1e-6, "{step:?}");
}

#[test]
fn a_body_listed_twice_is_copied_once() {
  let mut plate = plate();
  let step = plate
    .document
    .add_step(None, move_kind(vec![plate.body, plate.body], true))
    .unwrap();
  let copy = new_body(&mut plate.document, step);
  let model = rebuild(&Engine::new(), &plate.document);
  built(&model);
  assert!((volume(&model, copy) - 8000.0).abs() < 1e-6);
  assert_eq!(model.bodies().len(), 2);
}

#[test]
fn a_body_listed_twice_is_mirrored_once() {
  let mut plate = plate();
  let kind = |bodies| {
    StepKind::Mirror(MirrorStep {
      bodies,
      features: Vec::new(),
      plane: PlaneRef::Origin { plane: OriginPlane::Yz },
    })
  };
  let step = plate
    .document
    .add_step(None, kind(vec![plate.body, plate.body]))
    .unwrap();
  let twice = rebuild(&Engine::new(), &plate.document);
  built(&twice);
  plate
    .document
    .edit_step(step, |step| step.kind = kind(vec![plate.body]))
    .unwrap();
  let once = rebuild(&Engine::new(), &plate.document);
  assert!((volume(&twice, plate.body) - volume(&once, plate.body)).abs() < 1e-6);
  assert!((volume(&twice, plate.body) - 16000.0).abs() < 1e-6);
}

#[test]
fn a_body_listed_twice_is_repeated_once() {
  let mut plate = plate();
  let step = plate
    .document
    .add_step(
      None,
      StepKind::Pattern(PatternStep {
        bodies: vec![plate.body, plate.body],
        features: Vec::new(),
        pattern: PatternKind::Rectangular {
          direction_a: AxisRef::Origin { axis: OriginAxis::X },
          count_a: expr("3"),
          spacing_a: expr("50 mm"),
          direction_b: None,
          count_b: expr("1"),
          spacing_b: expr("0 mm"),
        },
      }),
    )
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  built(&model);
  assert!((volume(&model, plate.body) - 24000.0).abs() < 1e-6, "{step:?}");
}

#[test]
fn a_tool_listed_twice_is_combined_once_and_removed() {
  let mut plate = plate();
  let extrude_tool = plate
    .document
    .add_step(None, extrude(plate.sketch, plate.profile, "5 mm", Operation::NewBody))
    .unwrap();
  let tool = new_body(&mut plate.document, extrude_tool);
  plate
    .document
    .add_step(
      None,
      StepKind::Combine(CombineStep {
        target: plate.body,
        tools: vec![tool, tool],
        operation: BooleanOp::Cut,
        keep_tools: false,
      }),
    )
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  built(&model);
  assert!((volume(&model, plate.body) - 4000.0).abs() < 1e-6);
  assert!(model.body(tool).is_none());
}
