//! Tests of the T-39 dialogs that change one body (fillet, chamfer, shell, hole, draft): the form model, the previews on the
//! real kernel with analytic volumes, loading back, one undo step and the failure paths (AC-4.10).

use std::f64::consts::PI;
use std::rc::Rc;

use daidalos_kernel::Kernel;
use daidalos_model::document::{
  AxisRef, BodyId, Document, GeometryHint, HoleDepth, HoleKind, OriginAxis, OriginPlane, PlaneRef, StepId, StepKind,
  StepState,
};

use super::draft::{self, DraftEditor};
use super::dressup::{self, DressUpEditor};
use super::editor::StepEditor;
use super::field::{FieldValue, RefKind, RefValue};
use super::hole::{self, HoleEditor};
use super::preview::PreviewStatus;
use super::session::{FieldStatus, FormMode, FormSession};
use super::shell::{self, ShellEditor};
use super::testkit::*;
use crate::session::Session;
use crate::tools::tool::fake::FakeBackend;

const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

fn near(actual: f64, expected: f64) {
  assert!(
    (actual - expected).abs() < 1e-3 * expected.abs().max(1.0),
    "{actual} != {expected}"
  );
}

fn fake(editor: impl StepEditor + 'static, document: &Document, mode: FormMode) -> Rc<FormSession> {
  FormSession::new(
    Rc::new(editor),
    document.clone().into(),
    mode,
    Rc::new(FakeBackend::default()),
  )
  .unwrap()
}

fn status(form: &FormSession, id: &str) -> FieldStatus {
  form
    .view()
    .fields
    .into_iter()
    .find(|field| field.id == id)
    .unwrap()
    .status
}

fn visible(form: &FormSession, id: &str) -> bool {
  form
    .view()
    .fields
    .into_iter()
    .find(|field| field.id == id)
    .unwrap()
    .visible
}

fn made(form: &FormSession, document: &Document) -> StepKind {
  let mut copy = document.clone();
  let id = form.confirm().unwrap().run_on(&mut copy).unwrap().unwrap();
  copy.step(id).unwrap().kind.clone()
}

/// A 40 x 20 x 10 mm block at the origin: the document, the extrusion and the body.
fn block() -> (Kit, StepId, BodyId) {
  let mut kit = Kit::new();
  let (_, step, body) = kit.block(XY, (0.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  (kit, step, body)
}

fn near_point(hint: &GeometryHint, point: [f64; 3]) -> bool {
  hint
    .centroid
    .iter()
    .zip(point)
    .all(|(found, wanted)| (found - wanted).abs() < 1e-6)
}

/// The edge along x at the front of the top face (y = 0, z = 10).
fn top_front_edge(kit: &Kit, step: StepId, body: BodyId) -> RefValue {
  let model = rebuilt(&kit.document);
  edges_where(&model, body, step, |hint| near_point(hint, [20.0, 0.0, 10.0]))
    .into_iter()
    .next()
    .expect("the edge exists")
}

fn top_edges(kit: &Kit, step: StepId, body: BodyId) -> Vec<RefValue> {
  let model = rebuilt(&kit.document);
  edges_where(&model, body, step, |hint| (hint.centroid[2] - 10.0).abs() < 1e-6)
}

fn dress_form(kit: &Kit, editor: DressUpEditor, edges: Vec<RefValue>, size: &str) -> Rc<FormSession> {
  let form = real_form(editor, kit.shared(), FormMode::Create);
  form.set_refs(dressup::EDGES, edges);
  form.set_text(dressup::SIZE, size);
  form
}

// ----- fillet and chamfer -----

#[test]
fn a_fillet_of_a_box_edge_removes_the_corner_of_the_round() {
  let (kit, step, body) = block();
  let edge = top_front_edge(&kit, step, body);
  let form = dress_form(&kit, DressUpEditor::fillet(), vec![edge], "2 mm");
  // (1 - pi / 4) r^2 L
  near(preview_volume(&form), 8000.0 - (1.0 - PI / 4.0) * 4.0 * 40.0);
}

#[test]
fn a_chamfer_of_a_box_edge_removes_a_triangle() {
  let (kit, step, body) = block();
  let edge = top_front_edge(&kit, step, body);
  let form = dress_form(&kit, DressUpEditor::chamfer(), vec![edge], "2 mm");
  near(preview_volume(&form), 8000.0 - 2.0 * 40.0);
}

#[test]
fn all_the_edges_of_a_face_can_be_rounded_together() {
  let (kit, step, body) = block();
  let edges = top_edges(&kit, step, body);
  assert_eq!(edges.len(), 4);
  let form = dress_form(&kit, DressUpEditor::chamfer(), edges, "1 mm");
  // Half a square millimetre along 120 mm of edge, and each of the four corners where two chamfers meet counted twice
  // (d^3 / 3).
  near(preview_volume(&form), 8000.0 - 0.5 * 120.0 + 4.0 / 3.0);
}

#[test]
fn fillet_and_chamfer_build_load_back_and_refuse_each_others_steps() {
  let (kit, step, body) = block();
  let edge = top_front_edge(&kit, step, body);
  for (editor, other) in [
    (DressUpEditor::fillet(), DressUpEditor::chamfer()),
    (DressUpEditor::chamfer(), DressUpEditor::fillet()),
  ] {
    let form = dress_form(&kit, editor, vec![edge.clone()], "1.5 mm");
    let kind = made(&form, &kit.document);
    let editor = if matches!(kind, StepKind::Fillet(_)) {
      DressUpEditor::fillet()
    } else {
      DressUpEditor::chamfer()
    };
    let loaded = editor.load(&kind, &kit.document).unwrap();
    assert_eq!(editor.build(&loaded, &kit.document).unwrap(), kind);
    assert_eq!(loaded.text(dressup::SIZE), "1.5 mm");
    assert!(other.load(&kind, &kit.document).is_err());
  }
}

#[test]
fn the_edge_field_needs_edges_and_the_size_a_positive_number() {
  let (kit, step, body) = block();
  let form = fake(DressUpEditor::fillet(), &kit.document, FormMode::Create);
  assert!(matches!(status(&form, dressup::EDGES), FieldStatus::Missing(text) if text.contains("an edge")));
  assert!(!form.view().can_confirm);
  form.set_refs(dressup::EDGES, vec![top_front_edge(&kit, step, body)]);
  assert!(form.view().can_confirm);
  for text in ["0 mm", "-1 mm", "abc", ""] {
    form.set_text(dressup::SIZE, text);
    assert!(status(&form, dressup::SIZE).is_problem(), "{text}");
  }
}

#[test]
fn the_pick_rules_follow_the_tangent_chain_switch() {
  let (kit, ..) = block();
  let form = fake(DressUpEditor::fillet(), &kit.document, FormMode::Create);
  let rules = form.pick_rules(dressup::EDGES);
  assert!(rules.face_edges && !rules.tangent_chain);
  form.set_bool(dressup::CHAIN, true);
  assert!(form.pick_rules(dressup::EDGES).tangent_chain);
  assert!(!form.pick_rules(dressup::SIZE).face_edges);
}

#[test]
fn edges_of_two_bodies_cannot_be_dressed_in_one_step() {
  let mut kit = Kit::new();
  let (_, first, a) = kit.block(XY, (0.0, 0.0), (10.0, 10.0), "5 mm", "A");
  let (_, second, b) = kit.block(XY, (50.0, 0.0), (10.0, 10.0), "5 mm", "B");
  let model = rebuilt(&kit.document);
  let on_a = edges_where(&model, a, first, |hint| hint.centroid[2] > 4.0)[0].clone();
  let on_b = edges_where(&model, b, second, |hint| hint.centroid[2] > 4.0)[0].clone();
  let form = fake(DressUpEditor::fillet(), &kit.document, FormMode::Create);
  form.set_refs(dressup::EDGES, vec![on_a, on_b]);
  let view = form.view();
  assert!(!view.can_confirm);
  assert!(
    view
      .fields
      .iter()
      .any(|field| field.id == dressup::EDGES && field.status.is_problem())
  );
}

#[test]
fn a_radius_that_is_too_large_is_the_kernels_message_in_the_dialog() {
  let (kit, step, body) = block();
  let edge = top_front_edge(&kit, step, body);
  let form = dress_form(&kit, DressUpEditor::fillet(), vec![edge], "50 mm");
  wait_for_preview(&form);
  let PreviewStatus::Failed(message) = form.preview_status() else {
    panic!("the radius is larger than the box: {:?}", form.preview_status());
  };
  assert!(!message.is_empty());
  assert!(!form.view().can_confirm);
}

/// Commits the form although its preview failed (OK pressed before the preview finished) and checks what AC-4.10 asks:
/// the step is on the timeline with its error, and the model before it is still there.
fn committed_failure_keeps_the_model(session: &Rc<Session>, form: &FormSession, title: &str) {
  form.confirm().unwrap().execute(session).unwrap();
  wait_idle(session);
  let document = session.document();
  let last = document.timeline().last().unwrap();
  assert!(matches!(last.state, StepState::Error(_)), "{title}: {:?}", last.state);
  let model = session.model().unwrap();
  assert!(!model.is_complete(), "{title}");
  assert!(
    !model.bodies().is_empty(),
    "{title}: the model before the step stays usable"
  );
  session.undo();
  assert!(
    session.document().timeline().len() < document.timeline().len(),
    "{title}"
  );
}

#[test]
fn a_fillet_the_kernel_refuses_stays_on_the_timeline_with_its_error() {
  let (kit, step, body) = block();
  let session = session_of(&kit.document);
  let form = real_form(DressUpEditor::fillet(), session.document(), FormMode::Create);
  form.set_refs(dressup::EDGES, vec![top_front_edge(&kit, step, body)]);
  form.set_text(dressup::SIZE, "50 mm");
  committed_failure_keeps_the_model(&session, &form, "fillet");
}

#[test]
fn a_dressup_is_one_undo_step_and_editing_it_changes_the_volume() {
  let (kit, step, body) = block();
  let session = session_of(&kit.document);
  let form = real_form(DressUpEditor::chamfer(), session.document(), FormMode::Create);
  form.set_refs(dressup::EDGES, vec![top_front_edge(&kit, step, body)]);
  form.set_text(dressup::SIZE, "1 mm");
  form.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Chamfer"));
  wait_idle(&session);
  near(volumes(&session.model().unwrap())[0], 8000.0 - 0.5 * 40.0);
  let added = session.document().timeline().last().unwrap().id;
  let edit = real_form(DressUpEditor::chamfer(), session.document(), FormMode::Edit(added));
  assert_eq!(edit.heading(), "Edit Chamfer");
  edit.set_text(dressup::SIZE, "2 mm");
  edit.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Edit Chamfer"));
  wait_idle(&session);
  near(volumes(&session.model().unwrap())[0], 8000.0 - 2.0 * 40.0);
  session.undo();
  session.undo();
  assert_eq!(session.document().timeline().len(), kit.document.timeline().len());
}

// ----- tangent chains on a real body -----

#[test]
fn the_top_outline_of_a_rounded_plate_is_one_tangent_chain() {
  use super::chain::{ends_of_polyline, tangent_chain};
  let (mut kit, step, body) = block();
  let model = rebuilt(&kit.document);
  let vertical = edges_where(&model, body, step, |hint| {
    hint.normal.is_some_and(|dir| dir[2].abs() > 0.99)
  });
  assert_eq!(vertical.len(), 4);
  let round = kit.add(
    StepKind::Fillet(daidalos_model::document::EdgeDressUp {
      body,
      edges: vertical
        .iter()
        .map(|value| match value {
          RefValue::Edge(edge) => edge.clone(),
          _ => unreachable!(),
        })
        .collect(),
      size: daidalos_model::document::Expression::new("3 mm").unwrap(),
    }),
    "Round",
  );
  let model = rebuilt(&kit.document);
  assert!(model.is_complete());
  let kernel = Kernel::lock();
  let shape = model.body(body).unwrap();
  let faces = kernel.edge_face_map(shape).unwrap();
  let mesh = kernel.mesh(shape, daidalos_kernel::MeshQuality::Normal).unwrap();
  let ends: Vec<_> = mesh.edge_polylines.iter().map(|line| ends_of_polyline(line)).collect();
  assert_eq!(faces.len(), ends.len());
  let infos = kernel.edge_infos(shape).unwrap();
  let on_top = |index: usize| (infos[index].centroid[2] - 10.0).abs() < 1e-6;
  let line = (0..infos.len())
    .find(|&index| on_top(index) && (infos[index].length - 34.0).abs() < 1e-6)
    .expect("the long straight edge of the top outline");
  let chain = tangent_chain(line, &ends, &faces);
  assert_eq!(chain.len(), 8, "four lines and four arcs");
  assert!(chain.iter().all(|&index| on_top(index)));
  assert_eq!(round, kit.document.timeline().last().unwrap().id);
}

// ----- shell -----

fn shell_form(kit: &Kit, step: StepId, body: BodyId, thickness: &str) -> Rc<FormSession> {
  let model = rebuilt(&kit.document);
  let top = faces_where(&model, body, step, |hint| hint.normal.is_some_and(|n| n[2] > 0.99));
  let form = real_form(ShellEditor, kit.shared(), FormMode::Create);
  form.set_refs(shell::BODY, vec![RefValue::Body(body)]);
  form.set_refs(shell::FACES, top);
  form.set_text(shell::THICKNESS, thickness);
  form
}

#[test]
fn a_box_shelled_with_its_top_open_has_the_volume_of_its_walls() {
  let (kit, step, body) = block();
  let form = shell_form(&kit, step, body, "2 mm");
  // The cavity is 36 x 16 x 8 mm: the floor and the walls are what is left.
  near(preview_volume(&form), 8000.0 - 36.0 * 16.0 * 8.0);
}

#[test]
fn the_shell_dialog_needs_a_body_faces_and_keeps_the_faces_on_the_body() {
  let (kit, _, body) = block();
  let form = fake(ShellEditor, &kit.document, FormMode::Create);
  assert_eq!(
    form.values().refs(shell::BODY),
    [RefValue::Body(body)],
    "the only body is preselected"
  );
  assert!(matches!(status(&form, shell::FACES), FieldStatus::Missing(_)));
  assert!(!form.view().can_confirm);
  let mut other = Kit::new();
  let (_, first, a) = other.block(XY, (0.0, 0.0), (10.0, 10.0), "5 mm", "A");
  other.block(XY, (50.0, 0.0), (10.0, 10.0), "5 mm", "B");
  let model = rebuilt(&other.document);
  let faces = faces_where(&model, a, first, |hint| hint.normal.is_some_and(|n| n[2] > 0.99));
  let mixed = fake(ShellEditor, &other.document, FormMode::Create);
  mixed.set_refs(shell::BODY, vec![RefValue::Body(BodyId(a.0 + 1))]);
  mixed.set_refs(shell::FACES, faces);
  assert!(
    mixed
      .view()
      .fields
      .iter()
      .any(|field| field.id == shell::FACES && field.status.is_problem())
  );
}

#[test]
fn a_shell_loads_back_and_a_wall_that_is_too_thick_is_a_kernel_error() {
  let (kit, step, body) = block();
  let form = shell_form(&kit, step, body, "3 mm");
  let kind = made(&form, &kit.document);
  let loaded = ShellEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(ShellEditor.build(&loaded, &kit.document).unwrap(), kind);
  let thick = shell_form(&kit, step, body, "30 mm");
  wait_for_preview(&thick);
  assert!(matches!(thick.preview_status(), PreviewStatus::Failed(_)));
  let session = session_of(&kit.document);
  let again = real_form(ShellEditor, session.document(), FormMode::Create);
  again.set_refs(shell::BODY, vec![RefValue::Body(body)]);
  again.set_refs(shell::FACES, thick.values().refs(shell::FACES).to_vec());
  again.set_text(shell::THICKNESS, "30 mm");
  committed_failure_keeps_the_model(&session, &again, "shell");
}

// ----- hole -----

fn top_face_of(kit: &Kit, step: StepId, body: BodyId) -> RefValue {
  let model = rebuilt(&kit.document);
  faces_where(&model, body, step, |hint| hint.normal.is_some_and(|n| n[2] > 0.99))
    .into_iter()
    .next()
    .unwrap()
}

fn hole_form(kit: &Kit, face: RefValue, diameter: &str) -> Rc<FormSession> {
  let form = real_form(HoleEditor, kit.shared(), FormMode::Create);
  form.set_refs(hole::FACE, vec![face]);
  form.set_text(hole::DIAMETER, diameter);
  form
}

#[test]
fn simple_counterbore_and_countersink_holes_remove_their_analytic_volumes() {
  let (kit, step, body) = block();
  let face = top_face_of(&kit, step, body);
  let form = hole_form(&kit, face, "5 mm");
  form.set_text(hole::DEPTH, "4 mm");
  near(preview_volume(&form), 8000.0 - PI * 6.25 * 4.0);
  form.set_choice(hole::TYPE, 1);
  form.set_text(hole::HEAD_DIAMETER, "10 mm");
  form.set_text(hole::HEAD_DEPTH, "3 mm");
  form.set_text(hole::DEPTH, "8 mm");
  // The head (10 mm wide, 3 deep) and the shaft below it down to a depth of 8 mm.
  near(preview_volume(&form), 8000.0 - PI * 25.0 * 3.0 - PI * 6.25 * 5.0);
  form.set_choice(hole::TYPE, 2);
  form.set_text(hole::ANGLE, "90 deg");
  // The cone from 10 mm to 5 mm at 90 degrees is 2.5 mm deep; the shaft goes on to 8 mm.
  let cone = PI / 3.0 * 2.5 * (25.0 + 12.5 + 6.25);
  near(preview_volume(&form), 8000.0 - cone - PI * 6.25 * 5.5);
  form.set_choice(hole::DEPTH_MODE, 1);
  near(preview_volume(&form), 8000.0 - cone - PI * 6.25 * 7.5);
}

#[test]
fn the_fields_of_a_hole_follow_its_type_and_depth() {
  let (kit, ..) = block();
  let form = fake(HoleEditor, &kit.document, FormMode::Create);
  assert!(!visible(&form, hole::HEAD_DIAMETER) && !visible(&form, hole::HEAD_DEPTH) && !visible(&form, hole::ANGLE));
  form.set_choice(hole::TYPE, 1);
  assert!(visible(&form, hole::HEAD_DIAMETER) && visible(&form, hole::HEAD_DEPTH) && !visible(&form, hole::ANGLE));
  form.set_choice(hole::TYPE, 2);
  assert!(visible(&form, hole::HEAD_DIAMETER) && !visible(&form, hole::HEAD_DEPTH) && visible(&form, hole::ANGLE));
  assert!(visible(&form, hole::DEPTH));
  form.set_choice(hole::DEPTH_MODE, 1);
  assert!(!visible(&form, hole::DEPTH));
  assert!(visible(&form, hole::FACE) && visible(&form, hole::CENTER_X) && !visible(&form, hole::SKETCH));
  form.set_choice(hole::POSITION, 1);
  assert!(!visible(&form, hole::FACE) && !visible(&form, hole::CENTER_X) && visible(&form, hole::SKETCH));
  form.set_text(hole::ANGLE, "0 deg");
  assert!(status(&form, hole::ANGLE).is_problem(), "a flat cone is no countersink");
}

#[test]
fn a_hole_loads_back_with_its_type_and_depth() {
  let (kit, step, body) = block();
  let face = top_face_of(&kit, step, body);
  let form = hole_form(&kit, face, "6 mm");
  form.set_text(hole::CENTER_X, "5 mm");
  form.set_text(hole::CENTER_Y, "-3 mm");
  form.set_choice(hole::TYPE, 1);
  form.set_choice(hole::DEPTH_MODE, 1);
  let kind = made(&form, &kit.document);
  let StepKind::Hole(step) = &kind else {
    panic!("a hole step");
  };
  assert!(matches!(step.head, HoleKind::Counterbore { .. }) && step.depth == HoleDepth::Through);
  assert_eq!(step.centers.len(), 1);
  let loaded = HoleEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(HoleEditor.build(&loaded, &kit.document).unwrap(), kind);
}

/// A sketch on the top face with two points and a circle.
fn sketch_on_face(kit: &mut Kit, face: RefValue) -> StepId {
  let RefValue::Face(face) = face else {
    panic!("a face");
  };
  let mut sketch = daidalos_sketch::Sketch::new();
  sketch.add_point(-10.0, 0.0).unwrap();
  sketch.add_point(10.0, 4.0).unwrap();
  let centre = sketch.add_point(0.0, -5.0).unwrap();
  sketch.add_circle(centre, 2.0).unwrap();
  let a = sketch.add_point(5.0, 5.0).unwrap();
  let b = sketch.add_point(8.0, 5.0).unwrap();
  sketch.add_line(a, b).unwrap();
  kit.add(sketch_step(PlaneRef::Face { face }, &sketch), "Hole sketch")
}

#[test]
fn a_sketch_on_the_face_gives_one_hole_per_point_and_circle_centre() {
  let (mut kit, step, body) = block();
  let face = top_face_of(&kit, step, body);
  let sketch = sketch_on_face(&mut kit, face);
  let form = real_form(HoleEditor, kit.shared(), FormMode::Create);
  form.set_choice(hole::POSITION, 1);
  form.set_refs(hole::SKETCH, vec![RefValue::Sketch(sketch)]);
  form.set_text(hole::DIAMETER, "4 mm");
  form.set_text(hole::DEPTH, "5 mm");
  let kind = made(&form, &kit.document);
  let StepKind::Hole(hole_step) = &kind else {
    panic!("a hole step");
  };
  assert_eq!(
    hole_step.centers.len(),
    3,
    "two points and the circle's centre, not the line's ends"
  );
  near(preview_volume(&form), 8000.0 - 3.0 * PI * 4.0 * 5.0);
  assert!(
    HoleEditor.load(&kind, &kit.document).is_err(),
    "several positions are not edited here"
  );
  let hint = form
    .view()
    .fields
    .into_iter()
    .find(|field| field.id == hole::SKETCH)
    .and_then(|field| field.hint);
  assert_eq!(hint.as_deref(), Some("3 holes at the points of the sketch"));
}

#[test]
fn a_sketch_that_is_not_on_a_face_or_has_no_points_is_refused_on_its_field() {
  let (mut kit, ..) = block();
  let plain = kit.add(circle_sketch(OriginPlane::Xy, (0.0, 0.0), 3.0), "Circle on the plane");
  let form = fake(HoleEditor, &kit.document, FormMode::Create);
  form.set_choice(hole::POSITION, 1);
  form.set_refs(hole::SKETCH, vec![RefValue::Sketch(plain)]);
  assert!(matches!(status(&form, hole::SKETCH), FieldStatus::Error { message, .. } if message.contains("face")));
  assert!(!form.view().can_confirm);
}

#[test]
fn a_hole_that_misses_the_body_fails_in_the_kernel_and_stays_on_the_timeline() {
  let (kit, step, body) = block();
  let face = top_face_of(&kit, step, body);
  let session = session_of(&kit.document);
  let form = real_form(HoleEditor, session.document(), FormMode::Create);
  form.set_refs(hole::FACE, vec![face]);
  form.set_text(hole::CENTER_X, "500 mm");
  wait_for_preview(&form);
  assert!(
    matches!(form.preview_status(), PreviewStatus::Failed(_)),
    "{:?}",
    form.preview_status()
  );
  assert!(!form.view().can_confirm);
  committed_failure_keeps_the_model(&session, &form, "hole");
}

// ----- draft -----

#[test]
fn drafting_the_four_sides_of_a_box_makes_a_frustum() {
  let mut kit = Kit::new();
  let (_, step, body) = kit.block(XY, (0.0, 0.0), (20.0, 20.0), "10 mm", "Block");
  let model = rebuilt(&kit.document);
  let sides = faces_where(&model, body, step, |hint| {
    hint.normal.is_some_and(|n| n[2].abs() < 1e-6)
  });
  assert_eq!(sides.len(), 4);
  let form = real_form(DraftEditor, kit.shared(), FormMode::Create);
  form.set_refs(draft::FACES, sides);
  form.set_refs(draft::PLANE, vec![RefValue::Plane(XY)]);
  form.set_text(draft::ANGLE, "5 deg");
  let top = 20.0 - 2.0 * 10.0 * 5.0_f64.to_radians().tan();
  let (bottom_area, top_area) = (400.0, top * top);
  near(
    preview_volume(&form),
    10.0 / 3.0 * (bottom_area + top_area + (bottom_area * top_area).sqrt()),
  );
  let kind = made(&form, &kit.document);
  let loaded = DraftEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(DraftEditor.build(&loaded, &kit.document).unwrap(), kind);
  let StepKind::Draft(step) = kind else {
    panic!("a draft step");
  };
  assert_eq!(
    step.pull,
    AxisRef::Origin { axis: OriginAxis::Z },
    "the pull direction defaults to Z"
  );
}

#[test]
fn the_draft_dialog_needs_faces_a_neutral_plane_and_an_angle_the_kernel_accepts() {
  let (kit, step, body) = block();
  let form = fake(DraftEditor, &kit.document, FormMode::Create);
  assert!(!form.view().can_confirm);
  let model = rebuilt(&kit.document);
  let sides = faces_where(&model, body, step, |hint| {
    hint.normal.is_some_and(|n| n[0].abs() > 0.99)
  });
  form.set_refs(draft::FACES, sides.clone());
  assert!(!form.view().can_confirm, "the neutral plane is missing");
  form.set_refs(draft::PLANE, vec![RefValue::Plane(XY)]);
  assert!(form.view().can_confirm);
  for text in ["90 deg", "-90 deg"] {
    form.set_text(draft::ANGLE, text);
    assert!(status(&form, draft::ANGLE).is_problem(), "{text}");
  }
  let session = session_of(&kit.document);
  let zero = real_form(DraftEditor, session.document(), FormMode::Create);
  zero.set_refs(draft::FACES, sides);
  zero.set_refs(draft::PLANE, vec![RefValue::Plane(XY)]);
  zero.set_text(draft::ANGLE, "0 deg");
  wait_for_preview(&zero);
  assert!(matches!(zero.preview_status(), PreviewStatus::Failed(_)));
  committed_failure_keeps_the_model(&session, &zero, "draft");
}

#[test]
fn every_modify_dialog_commits_one_undo_step_with_its_title() {
  let (kit, step, body) = block();
  let session = session_of(&kit.document);
  let face = top_face_of(&kit, step, body);
  let edge = top_front_edge(&kit, step, body);
  let forms: Vec<(Rc<FormSession>, &str)> = vec![
    (dress_form(&kit, DressUpEditor::fillet(), vec![edge], "1 mm"), "Fillet"),
    (hole_form(&kit, face, "4 mm"), "Hole"),
    (shell_form(&kit, step, body, "1 mm"), "Shell"),
  ];
  for (form, title) in forms {
    let before = session.document().timeline().len();
    let fresh = real_form_from(&form, session.document());
    fresh.confirm().unwrap().execute(&session).unwrap();
    assert_eq!(session.undo_label().as_deref(), Some(title));
    assert_eq!(session.document().timeline().len(), before + 1);
    session.undo();
    assert_eq!(session.document().timeline().len(), before);
  }
}

/// A form of the same kind and values on another document (the session's).
fn real_form_from(form: &FormSession, document: std::sync::Arc<Document>) -> Rc<FormSession> {
  let editor: Rc<dyn StepEditor> = match form.title() {
    "Fillet" => Rc::new(DressUpEditor::fillet()),
    "Hole" => Rc::new(HoleEditor),
    _ => Rc::new(ShellEditor),
  };
  let backend = Rc::new(FakeBackend::default());
  let fresh = FormSession::new(editor, document, FormMode::Create, backend).unwrap();
  let values = form.values();
  for desc in form.descs() {
    match values.get(desc.id) {
      Some(FieldValue::Refs(refs)) => fresh.set_refs(desc.id, refs.clone()),
      Some(FieldValue::Text(text)) => fresh.set_text(desc.id, text),
      Some(FieldValue::Bool(flag)) => fresh.set_bool(desc.id, *flag),
      Some(FieldValue::Choice(index)) => fresh.set_choice(desc.id, *index),
      None => {}
    }
  }
  fresh
}

#[test]
fn the_pickers_offer_bodies_planes_and_axes_but_never_faces_or_edges() {
  let (kit, ..) = block();
  let shell = fake(ShellEditor, &kit.document, FormMode::Create);
  assert_eq!(shell.candidates(shell::BODY, RefKind::Body).len(), 1);
  assert!(shell.candidates(shell::FACES, RefKind::Face).is_empty());
  let draft = fake(DraftEditor, &kit.document, FormMode::Create);
  assert_eq!(draft.candidates(draft::PLANE, RefKind::Plane).len(), 3);
  assert!(draft.candidates(draft::PULL, RefKind::Axis).len() >= 3);
}

#[test]
fn drafting_the_four_sides_of_an_oblong_block_narrows_both_directions() {
  let mut kit = Kit::new();
  let (_, step, body) = kit.block(XY, (-20.0, -10.0), (40.0, 20.0), "10 mm", "Block");
  let model = rebuilt(&kit.document);
  let sides = faces_where(&model, body, step, |hint| {
    hint.normal.is_some_and(|n| n[2].abs() < 1e-6)
  });
  let form = real_form(DraftEditor, kit.shared(), FormMode::Create);
  form.set_refs(draft::FACES, sides);
  form.set_refs(draft::PLANE, vec![RefValue::Plane(XY)]);
  form.set_text(draft::ANGLE, "5 deg");
  // The cross section is (40 - 2 t x)(20 - 2 t x) at the height x, t = tan 5 degrees.
  let t = 5.0_f64.to_radians().tan();
  near(
    preview_volume(&form),
    8000.0 - 120.0 * t * 50.0 + 4.0 / 3.0 * t * t * 1000.0,
  );
}
