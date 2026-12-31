//! Tester pass on AC-26.4: a pointer drag (the handle core with a real camera, the way the viewport feeds it) of the handle of
//! Revolve (angle), Offset plane, Fillet, Chamfer, Shell, Hole depth and Linear pattern spacing. Each test compares the field
//! after the drag with the value the pointer's way gives, waits for the preview, commits and compares the committed step with
//! the field. The camera is never touched by a drag.

use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{AxisRef, Document, OriginAxis, OriginPlane, PlaneRef, StepId, StepKind};
use glam::Vec2;

use super::construct::{self, PlaneEditor};
use super::dressup::{self, DressUpEditor};
use super::field::RefValue;
use super::handles::FormHandles;
use super::hole::{self, HoleEditor};
use super::pattern::{self, PatternEditor};
use super::revolve::{self, RevolveEditor};
use super::session::{FormMode, FormSession};
use super::shell::{self, ShellEditor};
use super::testkit::{Kit, edges_where, faces_where, preview_volume, real_form, rebuilt, session_of, wait_for_preview};
use crate::session::Session;
use crate::viewport::camera::Camera;
use crate::viewport::handle_core::{HandleCore, HandleHost};
use crate::viewport::handles::{HandleModel, HandleShape, HandleView, ScreenHandle, line_parameter, place};
use crate::viewport::pose::Pose;

const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

/// A camera looking at the middle of the work (the block is 10..50 x 0..20 x 0..10) from the isometric corner.
fn camera() -> Camera {
  let mut camera = Camera::default();
  let mut pose = camera.pose();
  pose.target = glam::Vec3::new(30.0, 10.0, 5.0);
  camera.set_pose(pose);
  camera
}

/// What one drag gave.
struct Dragged {
  /// The world value the drag must leave (arrows), `None` for a ring.
  wanted: Option<f64>,
  before: f64,
  field: String,
  pose_kept: bool,
}

fn model_of(host: &Rc<dyn HandleHost>, id: &str) -> HandleModel {
  host.handles().into_iter().find(|handle| handle.id == id).expect(id)
}

fn number(text: &str) -> f64 {
  text.split_whitespace().next().unwrap().parse().unwrap()
}

/// A pointer drag of handle `id`: pressed on the arrow 30 pixels from the grip, moved 40 pixels further along it, and
/// released. For a ring: from the ring's third point to its fifteenth (a sixth of a turn the positive way).
fn drag(form: &Rc<FormSession>, id: &'static str, field: &str, pixels: f32) -> Dragged {
  let host = FormHandles::host(form);
  let camera = camera();
  let pose_before: Pose = camera.pose();
  let project = camera.projector(None);
  let view = HandleView {
    project: &project,
    pixel_size: &|_| camera.pixel_size(),
    view_direction: &|_| -camera.eye().normalize(),
  };
  let model = model_of(&host, id);
  let screen = place(&model, &view).expect("the handle is on the screen");
  let core = HandleCore::default();
  core.install(Rc::clone(&host));
  let (grab, target, wanted) = match (&screen, model.shape) {
    (ScreenHandle::Arrow(arrow), HandleShape::Arrow { origin, direction }) => {
      assert!(arrow.pixels_per_unit > 0.1, "{id} is seen end-on from the corner");
      let grab = arrow.grip + arrow.unit * 30.0;
      let target = arrow.grip + arrow.unit * (30.0 + pixels);
      let at = |pixel: Vec2| line_parameter(origin, direction, &camera.ray(pixel)).unwrap();
      (grab, target, Some(model.value + at(target) - at(grab)))
    }
    (ScreenHandle::Ring(ring), _) => {
      let points: Vec<Vec2> = ring.points.iter().flatten().copied().collect();
      (points[2], points[14], None)
    }
    _ => panic!("handle and shape differ"),
  };
  core.begin((&model, screen), camera.clone(), grab);
  // The pointer reaches the target in several moves, as a real drag does.
  for part in 1..=4 {
    core.drag_to(grab + (target - grab) * (part as f32 / 4.0), false, 0.5);
  }
  assert!(core.release());
  Dragged {
    wanted,
    before: model.value,
    field: form.values().text(field).to_string(),
    pose_kept: camera.pose() == pose_before,
  }
}

/// Preview ready and OK: the last step of the document after the command ran.
fn commit(form: &Rc<FormSession>, session: &Session) -> StepKind {
  wait_for_preview(form);
  assert!(
    matches!(form.preview_status(), super::preview::PreviewStatus::Ready),
    "{:?}",
    form.preview_status()
  );
  form.confirm().unwrap().execute(session).unwrap();
  session.document().timeline().last().unwrap().kind.clone()
}

fn check_arrow(dragged: &Dragged) {
  assert!(dragged.pose_kept);
  let value = number(&dragged.field);
  let wanted = dragged.wanted.unwrap();
  assert!(
    (value - wanted).abs() <= 0.26,
    "field {:?} (was {}) but the pointer's way gives {wanted}",
    dragged.field,
    dragged.before
  );
  assert!(
    (value - dragged.before).abs() > 1.0,
    "the drag changed the field a little only"
  );
}

fn block_kit() -> (
  Kit,
  std::sync::Arc<daidalos_model::rebuild::Model>,
  StepId,
  daidalos_model::document::BodyId,
) {
  let mut kit = Kit::new();
  let (_, step, body) = kit.block(XY, (10.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  let model = rebuilt(&kit.document);
  (kit, model, step, body)
}

#[test]
fn a_pointer_drag_of_the_fillet_and_chamfer_arrows_sets_the_size_the_preview_and_the_step() {
  for chamfer in [false, true] {
    let (kit, model, step, body) = block_kit();
    let edge = edges_where(&model, body, step, |hint| {
      (hint.centroid[2] - 10.0).abs() < 1e-6 && hint.centroid[1].abs() < 1e-6
    });
    let editor = if chamfer {
      DressUpEditor::chamfer()
    } else {
      DressUpEditor::fillet()
    };
    let form = real_form(editor, kit.shared(), FormMode::Create);
    form.set_refs(dressup::EDGES, edge);
    let dragged = drag(&form, dressup::SIZE, dressup::SIZE, 6.0);
    let size = number(&dragged.field);
    assert!(size > 0.0, "{}", dragged.field);
    // The sign of the way: the arrow may point either side of the edge; the size stays positive and the preview is smaller.
    let volume = preview_volume(&form);
    assert!(
      volume < 8000.0 - 1.0 && volume > 5000.0,
      "chamfer {chamfer}: preview volume {volume} for {size} mm"
    );
    let session = session_of(&kit.document);
    let committed = commit(&form, &session);
    let text = match committed {
      StepKind::Fillet(step) | StepKind::Chamfer(step) => step.size.as_str().to_string(),
      other => panic!("{other:?}"),
    };
    assert_eq!(text, dragged.field);
  }
}

#[test]
fn a_pointer_drag_of_the_shell_arrow_sets_the_thickness_the_preview_and_the_step() {
  let (kit, model, step, body) = block_kit();
  let top = faces_where(&model, body, step, |hint| {
    hint.normal.is_some_and(|normal| normal[2] > 0.999)
  });
  let form = real_form(ShellEditor, kit.shared(), FormMode::Create);
  form.set_refs(shell::FACES, top);
  let dragged = drag(&form, shell::THICKNESS, shell::THICKNESS, 6.0);
  assert!(dragged.pose_kept && number(&dragged.field) > 0.0, "{}", dragged.field);
  let volume = preview_volume(&form);
  assert!(volume < 8000.0 && volume > 0.0, "{volume}");
  let session = session_of(&kit.document);
  let StepKind::Shell(shelled) = commit(&form, &session) else {
    panic!("a shell step");
  };
  assert_eq!(shelled.thickness.as_str(), dragged.field);
}

#[test]
fn a_pointer_drag_of_the_hole_arrow_sets_the_depth_the_preview_and_the_step() {
  let (kit, model, step, body) = block_kit();
  let top = faces_where(&model, body, step, |hint| {
    hint.normal.is_some_and(|normal| normal[2] > 0.999)
  });
  let form = real_form(HoleEditor, kit.shared(), FormMode::Create);
  form.set_refs(hole::FACE, top);
  let dragged = drag(&form, hole::DEPTH, hole::DEPTH, 40.0);
  assert!(dragged.pose_kept && number(&dragged.field) > 0.0, "{}", dragged.field);
  let session = session_of(&kit.document);
  let StepKind::Hole(made) = commit(&form, &session) else {
    panic!("a hole step");
  };
  assert!(
    format!("{made:?}").contains(&dragged.field),
    "{made:?} lacks {}",
    dragged.field
  );
}

#[test]
fn a_pointer_drag_of_the_linear_pattern_arrow_sets_the_spacing_the_preview_and_the_step() {
  let (kit, model, _, body) = block_kit();
  let form = real_form(PatternEditor, kit.shared(), FormMode::Create);
  form.set_base_model(Some(model));
  form.set_refs(pattern::BODIES, vec![RefValue::Body(body)]);
  form.set_refs(
    pattern::DIRECTION_A,
    vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::X })],
  );
  let dragged = drag(&form, pattern::SPACING_A, pattern::SPACING_A, 40.0);
  check_arrow(&dragged);
  wait_for_preview(&form);
  assert!(form.preview_model().is_some());
  let session = session_of(&kit.document);
  let StepKind::Pattern(made) = commit(&form, &session) else {
    panic!("a pattern step");
  };
  assert!(
    format!("{made:?}").contains(&dragged.field),
    "{made:?} lacks {}",
    dragged.field
  );
}

fn sketch_document() -> Arc<Document> {
  Arc::clone(crate::viewport::demo::build_demo("sketch").unwrap().document())
}

#[test]
fn a_pointer_drag_of_the_offset_plane_arrow_sets_the_distance_and_the_step() {
  let document = sketch_document();
  let form = real_form(PlaneEditor, Arc::clone(&document), FormMode::Create);
  form.set_refs(construct::BASE, vec![RefValue::Plane(XY)]);
  let dragged = drag(&form, construct::DISTANCE, construct::DISTANCE, 40.0);
  check_arrow(&dragged);
  let session = session_of(&document);
  let StepKind::ConstructionPlane(made) = commit(&form, &session) else {
    panic!("a plane step");
  };
  assert!(
    format!("{made:?}").contains(&dragged.field),
    "{made:?} lacks {}",
    dragged.field
  );
}

#[test]
fn a_pointer_drag_of_the_revolve_ring_raises_the_angle_the_preview_and_the_step() {
  // A rectangle 10..30 x 0..10 on XY, entirely on one side of the Y axis it turns about.
  let mut kit = Kit::new();
  let sketch = kit.add(super::testkit::rectangle_on(XY, (10.0, 0.0), (20.0, 10.0)), "Profile");
  let form = real_form(RevolveEditor, kit.shared(), FormMode::Create);
  form.set_refs(revolve::PROFILE, vec![kit.profile_value(sketch)]);
  form.set_refs(
    revolve::AXIS,
    vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Y })],
  );
  form.set_bool(revolve::FULL, false);
  let dragged = drag(&form, revolve::ANGLE, revolve::ANGLE, 0.0);
  assert!(dragged.pose_kept);
  let turned = number(&dragged.field) - dragged.before.to_degrees();
  assert!(
    (5.0..180.0).contains(&turned),
    "the ring turned a sixth of a turn the positive way: {turned} deg ({:?})",
    dragged.field
  );
  wait_for_preview(&form);
  let session = session_of(&kit.document);
  let StepKind::Revolve(made) = commit(&form, &session) else {
    panic!("a revolve step");
  };
  assert!(
    format!("{made:?}").contains(&dragged.field),
    "{made:?} lacks {}",
    dragged.field
  );
}
