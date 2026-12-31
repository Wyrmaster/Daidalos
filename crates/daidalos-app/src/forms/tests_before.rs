//! The base model of an edited step (T-132): the arrows of Move stand at the bodies before the step, whatever comes before
//! it (suppressed steps, the rollback marker, the first step), and the dialog gets the model once, without a rebuild per
//! mouse move.

use std::rc::Rc;
use std::time::{Duration, Instant};

use daidalos_model::document::{Expression, MoveStep, OriginPlane, PlaneRef, StepId, StepKind, StepState};
use daidalos_model::rebuild::{Engine, Model};
use glam::Vec3;

use super::before::{document_before, start};
use super::handles::FormHandles;
use super::preview::{EnginePreview, PreviewBackend, PreviewJob};
use super::session::{FormMode, FormSession};
use super::testkit::{Kit, real_form, session_of};
use super::transform::MoveEditor;
use crate::tools::builtin;
use crate::tools::feature::FeatureTool;
use crate::tools::tool::Tool;
use crate::tools::tool::fake::FakeHost;
use crate::viewport::handles::HandleShape;
use std::sync::Arc;

const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

struct Steps {
  sketch: StepId,
  extrude: StepId,
  moved: StepId,
}

/// A 40 x 20 x 10 block from x = 10 (centre 30, 10, 5), moved by 15 mm in x (centre 45 after the move).
fn moved_block() -> (Kit, Steps) {
  let mut kit = Kit::new();
  let (sketch, extrude, body) = kit.block(XY, (10.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  let moved = kit.add(
    StepKind::Move(MoveStep {
      bodies: vec![body],
      translation: [
        Expression::new("15 mm").unwrap(),
        Expression::new("0").unwrap(),
        Expression::new("0").unwrap(),
      ],
      rotation: None,
      copy: false,
    }),
    "Move",
  );
  (kit, Steps { sketch, extrude, moved })
}

fn backend() -> Rc<dyn PreviewBackend> {
  Rc::new(EnginePreview::new(Engine::new()))
}

fn finish(mut job: Box<dyn PreviewJob>) -> Option<Arc<Model>> {
  let started = Instant::now();
  loop {
    if let Some(result) = job.poll() {
      return result.model;
    }
    assert!(
      started.elapsed() < Duration::from_secs(60),
      "the rebuild did not finish"
    );
    std::thread::sleep(Duration::from_millis(5));
  }
}

fn arrow_x(form: &Rc<FormSession>) -> Option<f32> {
  let handles = FormHandles::host(form).handles();
  match handles.iter().find(|handle| handle.id == "x")?.shape {
    HandleShape::Arrow { origin, .. } => Some(origin.x),
    HandleShape::Ring { .. } => None,
  }
}

#[test]
fn nothing_comes_before_the_first_step() {
  let (kit, steps) = moved_block();
  assert!(document_before(&kit.document, steps.sketch).is_none());
  assert!(start(&kit.document, steps.sketch, &backend()).is_none());
}

#[test]
fn the_cut_ends_on_the_step_before_and_skips_suppressed_steps() {
  let (mut kit, steps) = moved_block();
  let (cut, target) = document_before(&kit.document, steps.moved).unwrap();
  assert_eq!((target, cut.rollback()), (steps.extrude, Some(steps.extrude)));
  assert_eq!(kit.document.rollback(), None, "the form's document is left alone");
  kit
    .document
    .set_step_state(steps.extrude, StepState::Suppressed)
    .unwrap();
  let (_, target) = document_before(&kit.document, steps.moved).unwrap();
  assert_eq!(
    target, steps.sketch,
    "a suppressed step passes the bodies on, the one before it ends the cut"
  );
  kit
    .document
    .set_step_state(steps.sketch, StepState::Suppressed)
    .unwrap();
  assert!(
    document_before(&kit.document, steps.moved).is_none(),
    "every earlier step is suppressed"
  );
}

#[test]
fn a_rollback_marker_above_the_edited_step_or_below_it_is_respected() {
  let (mut kit, steps) = moved_block();
  kit.document.set_rollback(Some(steps.sketch)).unwrap();
  let (_, target) = document_before(&kit.document, steps.moved).unwrap();
  assert_eq!(
    target, steps.sketch,
    "the marker is earlier than the step before: the cut stops there"
  );
  kit.document.set_rollback(Some(steps.moved)).unwrap();
  let (cut, target) = document_before(&kit.document, steps.moved).unwrap();
  assert_eq!((target, cut.rollback()), (steps.extrude, Some(steps.extrude)));
}

#[test]
fn the_move_arrows_stand_at_the_block_as_it_was_before_the_step() {
  let (kit, steps) = moved_block();
  let form = real_form(MoveEditor, kit.shared(), FormMode::Edit(steps.moved));
  assert_eq!(arrow_x(&form), None, "no base model yet: no arrow, not a wrong one");
  let model = finish(start(&kit.document, steps.moved, &backend()).unwrap()).expect("the model before the step");
  assert_eq!(model.bodies().len(), 1);
  form.set_base_model(Some(model));
  let x = arrow_x(&form).expect("the arrow");
  assert!(
    (x - 30.0).abs() < 1e-3,
    "before the move the block's centre is at 30, not 45: {x}"
  );
  FormHandles::host(&form).set_value("x", 20.0);
  assert_eq!(form.values().text("x"), "20 mm", "the drag still writes the field");
}

#[test]
fn an_earlier_step_that_fails_gives_no_base_model() {
  let (mut kit, steps) = moved_block();
  kit
    .document
    .edit_step(steps.extrude, |step| {
      if let StepKind::Extrude(extrude) = &mut step.kind {
        extrude.extent = daidalos_model::document::Extent::Distance {
          distance: Expression::new("0 mm").unwrap(),
        };
      }
    })
    .unwrap();
  let job = start(&kit.document, steps.moved, &backend()).unwrap();
  assert!(finish(job).is_none());
}

#[test]
fn the_tool_hands_the_dialog_the_model_before_the_edited_step_once_it_is_built() {
  let (kit, steps) = moved_block();
  let session = session_of(&kit.document);
  let mut host = FakeHost::new(kit.document.clone());
  host.session = Some(Rc::clone(&session));
  host.backend_override = Some(backend());
  let mut tool = FeatureTool::edit(builtin::MOVE, Rc::new(MoveEditor), steps.moved);
  tool.activate(&mut host);
  let form = Rc::clone(host.form.as_ref().expect("the dialog is open"));
  assert_eq!(arrow_x(&form), None, "the base model is still being built");
  let started = Instant::now();
  let mut now = 1000;
  while arrow_x(&form).is_none() {
    assert!(started.elapsed() < Duration::from_secs(60), "no arrow");
    now += 20;
    tool.tick(now, &mut host);
    std::thread::sleep(Duration::from_millis(5));
  }
  let x = arrow_x(&form).unwrap();
  assert!((x - 30.0).abs() < 1e-3, "{x}");
  let origin = Vec3::new(x, 0.0, 0.0);
  assert!(origin.is_finite());
  tool.cancel(&mut host);
}

#[test]
fn a_new_step_still_takes_the_model_on_screen() {
  let (kit, _) = moved_block();
  let session = session_of(&kit.document);
  let mut host = FakeHost::new(kit.document.clone());
  host.session = Some(session);
  host.backend_override = Some(backend());
  let mut tool = FeatureTool::create(builtin::MOVE, Rc::new(MoveEditor));
  tool.activate(&mut host);
  let form = Rc::clone(host.form.as_ref().unwrap());
  form.set_refs(
    super::transform::BODIES,
    vec![super::field::RefValue::Body(kit.document.bodies()[0].id)],
  );
  let x = arrow_x(&form).expect("the arrow stands at once");
  assert!(
    (x - 45.0).abs() < 1e-3,
    "the model on screen has the block after the move: {x}"
  );
  tool.cancel(&mut host);
}
