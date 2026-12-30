//! Picks feed every tool (T-76 to T-78, T-82; AC-16.1 to AC-16.5, AC-17.1 to AC-17.5): the selection of the viewport goes
//! through the same router, expansion and tracker the dialogs use (`route.rs`, `capture.rs`, `pickset.rs`), with a lookup
//! that gives references to the faces and edges of a real block. Each tool takes the pick it asks for.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{BodyId, Document, OriginPlane, PlaneRef, StepId, StepKind};
use daidalos_model::rebuild::Model;

use super::capture::{Expander, expand_item, from_selection};
use super::combine::{self, CombineEditor};
use super::construct::{self, PlaneEditor};
use super::draft::{self, DraftEditor};
use super::dressup::{self, DressUpEditor};
use super::editor::StepEditor;
use super::extrude::{self, ExtrudeEditor};
use super::field::{RefKind, RefValue};
use super::hole::{self, HoleEditor};
use super::loft::{self, LoftEditor};
use super::mirror::{self, MirrorEditor};
use super::pattern::{self, PatternEditor};
use super::pickset::PickSet;
use super::revolve::{self, RevolveEditor};
use super::route::Router;
use super::session::{FormMode, FormSession};
use super::shell::{self, ShellEditor};
use super::sweep::{self, SweepEditor};
use super::testkit::*;
use super::transform::{self, MoveEditor, ScaleEditor};
use crate::tools::tool::fake::FakeBackend;
use crate::viewport::selection::SelectionItem;
use crate::viewport::widget::ItemReference;

const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

/// A dialog and what a click does to it: the same steps as `Picker`, without the widgets.
struct Probe {
  form: Rc<FormSession>,
  router: Router,
  trackers: HashMap<&'static str, PickSet>,
  faces: Vec<RefValue>,
  edges: Vec<RefValue>,
  /// What the viewport selection is now.
  selection: Vec<SelectionItem>,
}

struct Edges;

impl Expander for Edges {
  fn edges_of_face(&self, _: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
    Err("no faces here".to_string())
  }

  fn tangent_chain(&self, edge: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
    Ok(vec![*edge])
  }

  fn profiles_of(&self, _: u64) -> Result<Vec<SelectionItem>, String> {
    Err("no sketches here".to_string())
  }
}

impl Probe {
  fn new(form: Rc<FormSession>, block: Option<(&Kit, StepId, BodyId)>) -> Self {
    let (faces, edges) = block.map_or((Vec::new(), Vec::new()), |(kit, step, body)| {
      let model = rebuilt(&kit.document);
      (
        faces_where(&model, body, step, |_| true),
        edges_where(&model, body, step, |_| true),
      )
    });
    Self {
      form,
      router: Router::default(),
      trackers: HashMap::new(),
      faces,
      edges,
      selection: Vec::new(),
    }
  }

  fn lookup(&self, item: &SelectionItem) -> Result<ItemReference, String> {
    match item {
      SelectionItem::Face { index, .. } => match self.faces.get(*index as usize) {
        Some(RefValue::Face(face)) => Ok(ItemReference::Face(face.clone())),
        _ => Err("no such face".to_string()),
      },
      SelectionItem::Edge { index, .. } => match self.edges.get(*index as usize) {
        Some(RefValue::Edge(edge)) => Ok(ItemReference::Edge(edge.clone())),
        _ => Err("no such edge".to_string()),
      },
      SelectionItem::Vertex { index, .. } => Ok(ItemReference::Point([f64::from(*index), 0.0, 0.0])),
      _ => Err("no reference".to_string()),
    }
  }

  fn refs(&self, id: &'static str, kind: RefKind, item: &SelectionItem) -> Result<Vec<RefValue>, String> {
    struct Both<'a>(&'a FormSession);
    impl Expander for Both<'_> {
      fn edges_of_face(&self, _: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
        Err("no faces here".to_string())
      }

      fn tangent_chain(&self, edge: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
        Edges.tangent_chain(edge)
      }

      fn profiles_of(&self, sketch: u64) -> Result<Vec<SelectionItem>, String> {
        self.0.sketch_profiles(sketch)
      }
    }
    let rules = self.form.pick_rules(id);
    let expanded = expand_item(kind, rules, item, &Both(&self.form))?;
    from_selection(kind, &expanded, &|found| match found {
      SelectionItem::SketchElement { sketch, element } => {
        self.form.path_through(*sketch, *element).map(ItemReference::Path)
      }
      other => self.lookup(other),
    })
  }

  /// The selection becomes `items` (a click, a Ctrl+click, a selection made before): the fields take what they fit.
  fn select(&mut self, items: &[SelectionItem], forced: Option<&'static str>) -> Vec<&'static str> {
    self.selection = items.to_vec();
    let targets = self.form.pick_targets();
    let routed = self.router.update(items, &targets, forced);
    for id in &routed.changed {
      let target = targets.iter().find(|target| target.id == *id).expect("a target");
      let owned = self.router.owned(id);
      if target.multiple {
        let current = self.form.values().refs(id).to_vec();
        let kind = target.kind;
        let mut tracker = self.trackers.remove(id).unwrap_or_default();
        let update = tracker.update(&owned, &current, &|item: &SelectionItem| self.refs(id, kind, item));
        self.trackers.insert(*id, tracker);
        self.form.set_refs(id, update.refs);
        self.form.set_note(Some(id), update.problem.as_deref().unwrap_or(""));
      } else if let Some(item) = owned.last() {
        match self.refs(id, target.kind, item) {
          Ok(found) => self.form.set_refs(id, found.into_iter().take(1).collect()),
          Err(message) => self.form.set_note(Some(id), &message),
        }
      }
    }
    routed.changed
  }

  fn click(&mut self, item: SelectionItem) -> Vec<&'static str> {
    self.select(&[item], None)
  }

  fn ctrl_click(&mut self, item: SelectionItem) -> Vec<&'static str> {
    let mut items = self.selection.clone();
    match items.iter().position(|held| *held == item) {
      Some(at) => {
        items.remove(at);
      }
      None => items.push(item),
    }
    self.select(&items, None)
  }

  fn field(&self, id: &str) -> Vec<RefValue> {
    self.form.values().refs(id).to_vec()
  }

  fn note(&self, id: &'static str) -> Option<String> {
    self
      .form
      .view()
      .fields
      .into_iter()
      .find(|field| field.id == id)
      .and_then(|field| field.note)
  }
}

fn face(body: BodyId, index: u32) -> SelectionItem {
  SelectionItem::Face { body, index }
}

fn edge(body: BodyId, index: u32) -> SelectionItem {
  SelectionItem::Edge { body, index }
}

fn fake(editor: impl StepEditor + 'static, document: &Document) -> Rc<FormSession> {
  FormSession::new(
    Rc::new(editor),
    Arc::new(document.clone()),
    FormMode::Create,
    Rc::new(FakeBackend::default()),
  )
  .unwrap()
}

/// A 40 x 20 x 10 mm block at the origin, and a second 10 mm cube beside it.
fn two_blocks() -> (Kit, StepId, BodyId, BodyId) {
  let mut kit = Kit::new();
  let (_, step, first) = kit.block(XY, (0.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  let (_, _, second) = kit.block(XY, (60.0, 0.0), (10.0, 10.0), "10 mm", "Cube");
  (kit, step, first, second)
}

fn one_block() -> (Kit, StepId, BodyId) {
  let mut kit = Kit::new();
  let (_, step, body) = kit.block(XY, (0.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  (kit, step, body)
}

// ----- FR-17: every tool takes the pick of its field -----

#[test]
fn fillet_and_chamfer_take_edges_add_and_remove_them_and_keep_them_when_nothing_changes() {
  for editor in [DressUpEditor::fillet(), DressUpEditor::chamfer()] {
    let (kit, step, body) = one_block();
    let mut probe = Probe::new(fake(editor, &kit.document), Some((&kit, step, body)));
    assert_eq!(probe.click(edge(body, 1)), vec![dressup::EDGES]);
    assert_eq!(probe.field(dressup::EDGES).len(), 1);
    probe.ctrl_click(edge(body, 2));
    assert_eq!(probe.field(dressup::EDGES).len(), 2, "Ctrl+click adds");
    let same = probe.selection.clone();
    assert!(
      probe.select(&same, None).is_empty(),
      "a click on empty space changes nothing"
    );
    assert_eq!(probe.field(dressup::EDGES).len(), 2);
    probe.ctrl_click(edge(body, 1));
    assert_eq!(
      probe.field(dressup::EDGES).len(),
      1,
      "Ctrl+click on an item that is in the field removes it"
    );
    assert_eq!(
      probe.form.waiting().map(|(id, _)| id),
      None,
      "with edges in it the field waits no more"
    );
  }
}

#[test]
fn a_selection_made_before_the_dialog_is_taken_over_and_what_does_not_fit_is_ignored_with_a_note() {
  let (kit, step, body) = one_block();
  let mut probe = Probe::new(fake(DressUpEditor::fillet(), &kit.document), Some((&kit, step, body)));
  let vertex = SelectionItem::Vertex { body, index: 0 };
  probe.select(&[edge(body, 3), vertex], None);
  assert_eq!(probe.field(dressup::EDGES).len(), 1, "the edge is taken");
  let targets = probe.form.pick_targets();
  let routed = Router::default().update(&[vertex], &targets, None);
  assert_eq!(routed.ignored, vec![vertex], "a corner fits no field of a fillet");
}

#[test]
fn shell_takes_the_body_and_then_the_faces_to_open() {
  let (kit, step, first, _) = two_blocks();
  let mut probe = Probe::new(fake(ShellEditor, &kit.document), Some((&kit, step, first)));
  assert_eq!(probe.click(SelectionItem::Body(first)), vec![shell::BODY]);
  assert_eq!(probe.field(shell::BODY), vec![RefValue::Body(first)]);
  assert_eq!(
    probe.click(face(first, 0)),
    vec![shell::FACES],
    "a face goes to the face field, not the body field"
  );
  assert_eq!(probe.field(shell::FACES).len(), 1);
  probe.ctrl_click(face(first, 1));
  assert_eq!(probe.field(shell::FACES).len(), 2);
}

#[test]
fn draft_takes_faces_a_plane_and_a_pull_direction_when_each_is_asked_for() {
  let (kit, step, body) = one_block();
  let mut probe = Probe::new(fake(DraftEditor, &kit.document), Some((&kit, step, body)));
  assert_eq!(probe.click(face(body, 0)), vec![draft::FACES]);
  let forced = probe.select(&[face(body, 0), face(body, 1)], Some(draft::PLANE));
  assert_eq!(
    forced,
    vec![draft::PLANE],
    "with the plane's select mode on the face is the plane"
  );
  assert!(matches!(
    probe.field(draft::PLANE).first(),
    Some(RefValue::Plane(PlaneRef::Face { .. }))
  ));
  let pull = probe.select(&[face(body, 0), face(body, 1), edge(body, 2)], Some(draft::PULL));
  assert_eq!(pull, vec![draft::PULL]);
  assert!(matches!(probe.field(draft::PULL).first(), Some(RefValue::Axis(_))));
}

#[test]
fn a_hole_takes_the_face_and_a_sketch_on_it() {
  let (mut kit, step, body) = one_block();
  let top = top_face(&rebuilt(&kit.document), body, step);
  let sketch = kit.add(
    rectangle_on(PlaneRef::Face { face: top }, (0.0, 0.0), (4.0, 4.0)),
    "On the face",
  );
  let mut probe = Probe::new(fake(HoleEditor, &kit.document), Some((&kit, step, body)));
  assert_eq!(probe.click(face(body, 0)), vec![hole::FACE]);
  probe.form.set_choice(hole::POSITION, 1);
  let picked = probe.select(&[SelectionItem::Sketch { sketch: sketch.0 }], Some(hole::SKETCH));
  assert_eq!(picked, vec![hole::SKETCH]);
  assert_eq!(probe.field(hole::SKETCH), vec![RefValue::Sketch(sketch)]);
}

#[test]
fn combine_takes_the_target_first_and_then_the_tools() {
  let (kit, step, first, second) = two_blocks();
  let mut probe = Probe::new(fake(CombineEditor::default(), &kit.document), Some((&kit, step, first)));
  probe.form.set_refs(combine::TARGET, Vec::new());
  assert_eq!(probe.click(SelectionItem::Body(first)), vec![combine::TARGET]);
  assert_eq!(probe.ctrl_click(SelectionItem::Body(second)), vec![combine::TOOLS]);
  assert_eq!(probe.field(combine::TOOLS), vec![RefValue::Body(second)]);
  probe.ctrl_click(SelectionItem::Body(second));
  assert!(
    probe.field(combine::TOOLS).is_empty(),
    "Ctrl+click on a tool takes it out again"
  );
}

#[test]
fn two_bodies_selected_before_the_dialog_fill_the_target_and_the_tools() {
  let (kit, step, first, second) = two_blocks();
  let mut probe = Probe::new(fake(CombineEditor::default(), &kit.document), Some((&kit, step, first)));
  probe.form.set_refs(combine::TARGET, Vec::new());
  let items = [SelectionItem::Body(first), SelectionItem::Body(second)];
  assert_eq!(probe.select(&items, None), vec![combine::TARGET, combine::TOOLS]);
  assert_eq!(probe.field(combine::TARGET), vec![RefValue::Body(first)]);
  assert_eq!(probe.field(combine::TOOLS), vec![RefValue::Body(second)]);
}

#[test]
fn three_bodies_selected_before_the_dialog_make_the_first_the_target_and_the_other_two_the_tools() {
  let (mut kit, step, first, second) = two_blocks();
  let (_, _, third) = kit.block(XY, (100.0, 0.0), (10.0, 10.0), "10 mm", "Third");
  let mut probe = Probe::new(fake(CombineEditor::default(), &kit.document), Some((&kit, step, first)));
  probe.form.set_refs(combine::TARGET, Vec::new());
  let items = [first, second, third].map(SelectionItem::Body);
  probe.select(&items, None);
  assert_eq!(probe.field(combine::TARGET), vec![RefValue::Body(first)]);
  assert_eq!(
    probe.field(combine::TOOLS),
    vec![RefValue::Body(second), RefValue::Body(third)]
  );
}

#[test]
fn a_click_on_the_face_of_a_body_is_a_click_on_the_body_for_a_body_field() {
  let (kit, step, first, _) = two_blocks();
  let mut probe = Probe::new(fake(MirrorEditor, &kit.document), Some((&kit, step, first)));
  assert_eq!(
    probe.select(&[face(first, 0)], Some(mirror::BODIES)),
    vec![mirror::BODIES]
  );
  assert_eq!(probe.field(mirror::BODIES), vec![RefValue::Body(first)]);
  // A form that takes several makes a plain click add (the viewport is in additive mode): the body stays picked.
  assert_eq!(
    probe.ctrl_click(face(first, 1)),
    vec![mirror::PLANE],
    "the next face is the mirror plane"
  );
  assert!(matches!(probe.field(mirror::PLANE).first(), Some(RefValue::Plane(_))));
}

#[test]
fn pattern_move_and_scale_take_bodies_and_pattern_an_axis() {
  let (kit, step, first, second) = two_blocks();
  let mut pattern_probe = Probe::new(fake(PatternEditor, &kit.document), Some((&kit, step, first)));
  assert_eq!(pattern_probe.click(SelectionItem::Body(first)), vec![pattern::BODIES]);
  pattern_probe.ctrl_click(SelectionItem::Body(second));
  assert_eq!(pattern_probe.field(pattern::BODIES).len(), 2);
  let mut with_edge = pattern_probe.selection.clone();
  with_edge.push(edge(first, 0));
  let axis = pattern_probe.select(&with_edge, Some(pattern::DIRECTION_A));
  assert_eq!(axis, vec![pattern::DIRECTION_A]);
  assert!(matches!(
    pattern_probe.field(pattern::DIRECTION_A).first(),
    Some(RefValue::Axis(_))
  ));
  let mut moved = Probe::new(fake(MoveEditor, &kit.document), None);
  assert_eq!(moved.click(SelectionItem::Body(second)), vec![transform::BODIES]);
  assert_eq!(moved.field(transform::BODIES), vec![RefValue::Body(second)]);
  let mut scaled = Probe::new(fake(ScaleEditor, &kit.document), None);
  assert_eq!(
    scaled.click(face(first, 2)),
    vec![transform::BODIES],
    "a face of a body picks the body"
  );
  assert_eq!(scaled.field(transform::BODIES), vec![RefValue::Body(first)]);
}

#[test]
fn a_construction_plane_takes_a_face_as_its_base() {
  let (kit, step, body) = one_block();
  let mut probe = Probe::new(fake(PlaneEditor, &kit.document), Some((&kit, step, body)));
  assert_eq!(probe.click(face(body, 0)), vec![construct::BASE]);
  assert!(matches!(
    probe.field(construct::BASE).first(),
    Some(RefValue::Plane(PlaneRef::Face { .. }))
  ));
}

// ----- FR-16: a sketch is the pick of the profile fields -----

/// A sketch of one rectangle on the XY plane, and another on a face of the block it makes.
struct Scene {
  kit: Kit,
  plane_sketch: StepId,
  face_sketch: StepId,
}

fn scene() -> Scene {
  let mut kit = Kit::new();
  let (plane_sketch, step, body) = kit.block(XY, (0.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  let top = top_face(&rebuilt(&kit.document), body, step);
  let face_sketch = kit.add(
    rectangle_on(PlaneRef::Face { face: top }, (-10.0, -5.0), (20.0, 10.0)),
    "On the top face",
  );
  Scene {
    kit,
    plane_sketch,
    face_sketch,
  }
}

#[test]
fn a_sketch_picked_for_extrude_fills_the_profile_field_with_its_closed_profiles() {
  let scene = scene();
  let mut probe = Probe::new(fake(ExtrudeEditor, &scene.kit.document), None);
  let sketch = SelectionItem::Sketch {
    sketch: scene.face_sketch.0,
  };
  assert_eq!(probe.click(sketch), vec![extrude::PROFILE]);
  assert_eq!(
    probe.field(extrude::PROFILE),
    vec![scene.kit.profile_value(scene.face_sketch)]
  );
  // A click on one closed profile of another sketch replaces the field, adds with Ctrl.
  let other = scene.kit.profile(scene.plane_sketch);
  let profile = SelectionItem::Profile {
    sketch: other.sketch.0,
    profile: other.profile,
  };
  probe.ctrl_click(profile);
  assert_eq!(probe.field(extrude::PROFILE).len(), 2, "Ctrl adds");
  probe.ctrl_click(profile);
  assert_eq!(probe.field(extrude::PROFILE).len(), 1, "Ctrl on it again takes it out");
}

#[test]
fn the_edge_of_a_sketch_is_a_click_on_the_sketch_and_a_corner_too() {
  let scene = scene();
  let mut probe = Probe::new(fake(ExtrudeEditor, &scene.kit.document), None);
  probe.click(SelectionItem::SketchElement {
    sketch: scene.plane_sketch.0,
    element: 4,
  });
  assert_eq!(
    probe.field(extrude::PROFILE),
    vec![scene.kit.profile_value(scene.plane_sketch)]
  );
}

#[test]
fn a_sketch_without_a_closed_profile_says_why_on_the_field() {
  let mut kit = Kit::new();
  let open = kit.add(
    polyline_sketch(OriginPlane::Xy, &[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0)]),
    "Open",
  );
  let mut probe = Probe::new(fake(ExtrudeEditor, &kit.document), None);
  probe.click(SelectionItem::Sketch { sketch: open.0 });
  assert!(probe.field(extrude::PROFILE).is_empty());
  let note = probe.note(extrude::PROFILE).expect("the field says why");
  assert!(note.contains("no closed profile"), "{note}");
  assert!(!probe.form.view().can_confirm);
}

#[test]
fn revolve_sweep_and_loft_take_the_same_pick() {
  let mut kit = Kit::new();
  let first = kit.add(rectangle_sketch(OriginPlane::Xy, (0.0, 0.0), (10.0, 10.0)), "First");
  let second_plane = kit.offset_plane(OriginPlane::Xy, "20 mm", "Higher");
  let second = kit.add(
    rectangle_on(PlaneRef::Construction { step: second_plane }, (0.0, 0.0), (10.0, 10.0)),
    "Second",
  );
  let path = kit.add(
    polyline_sketch(OriginPlane::Xz, &[(5.0, 0.0), (5.0, 10.0), (8.0, 20.0)]),
    "Path",
  );
  let mut revolve = Probe::new(fake(RevolveEditor, &kit.document), None);
  revolve.click(SelectionItem::Sketch { sketch: first.0 });
  assert_eq!(revolve.field(revolve::PROFILE), vec![kit.profile_value(first)]);

  let mut sweep = Probe::new(fake(SweepEditor, &kit.document), None);
  sweep.click(SelectionItem::Sketch { sketch: first.0 });
  assert_eq!(sweep.field(sweep::PROFILE), vec![kit.profile_value(first)]);
  let picked = sweep.select(
    &[
      SelectionItem::Sketch { sketch: first.0 },
      SelectionItem::SketchElement {
        sketch: path.0,
        element: 4,
      },
    ],
    Some(sweep::PATH),
  );
  assert_eq!(
    picked,
    vec![sweep::PATH],
    "a click on a curve picks the path through it"
  );
  let Some(RefValue::Path(found)) = sweep.field(sweep::PATH).first().cloned() else {
    panic!("a path");
  };
  assert_eq!(found.sketch, path);
  assert_eq!(found.entities.len(), 2, "both lines of the chain");

  let mut lofted = Probe::new(fake(LoftEditor, &kit.document), None);
  lofted.click(SelectionItem::Sketch { sketch: first.0 });
  lofted.ctrl_click(SelectionItem::Sketch { sketch: second.0 });
  assert_eq!(
    lofted.field(loft::PROFILES),
    vec![kit.profile_value(first), kit.profile_value(second)],
    "the sections come in the order they were picked"
  );
}

// ----- FR-16: the plane frames and the result -----

#[test]
fn a_sketch_on_a_face_or_a_construction_plane_has_a_frame_from_the_model() {
  let scene = scene();
  let model: Arc<Model> = rebuilt(&scene.kit.document);
  let document = &scene.kit.document;
  assert!(
    super::profiles::sketch_frame(document, None, scene.face_sketch).is_none(),
    "the document alone cannot"
  );
  let frame = super::profiles::sketch_frame(document, Some(&model), scene.face_sketch).expect("a frame");
  assert!((frame.normal().z - 1.0).abs() < 1e-9, "the top face looks up");
  assert!(
    (frame.origin.z - 10.0).abs() < 1e-6,
    "and lies at the top of the block: {:?}",
    frame.origin
  );
  let origin_plane =
    super::profiles::sketch_frame(document, None, scene.plane_sketch).expect("an origin plane needs none");
  assert!(origin_plane.origin.z.abs() < 1e-9);
}

#[test]
fn extruding_a_sketch_on_a_face_adds_to_the_block_and_the_dialog_draws_its_arrow() {
  let scene = scene();
  let form = real_form(ExtrudeEditor, scene.kit.shared(), FormMode::Create);
  let mut probe = Probe::new(Rc::clone(&form), None);
  probe.click(SelectionItem::Sketch {
    sketch: scene.face_sketch.0,
  });
  form.set_text(extrude::DISTANCE, "5 mm");
  wait_for_preview(&form);
  let preview = form.preview_model().expect("a preview");
  // 40 x 20 x 10 = 8000 for the block, 20 x 10 x 5 = 1000 on top (a body of its own: the default operation).
  let mut found = volumes(&preview);
  found.sort_by(f64::total_cmp);
  assert!(
    (found[0] - 1000.0).abs() < 1e-3 && (found[1] - 8000.0).abs() < 1e-3,
    "{found:?}"
  );
  assert!(
    !form.overlay().is_empty(),
    "the arrow of the distance stands on the face sketch"
  );
}

#[test]
fn extruding_a_sketch_on_a_construction_plane_that_is_not_an_offset_works_too() {
  let mut kit = Kit::new();
  let (_, _, _) = kit.block(XY, (0.0, 0.0), (10.0, 10.0), "10 mm", "Block");
  let plane = kit.add(
    StepKind::ConstructionPlane(daidalos_model::document::ConstructionPlaneStep {
      definition: daidalos_model::document::PlaneDefinition::ThroughPoints {
        points: [
          [expr("0 mm"), expr("0 mm"), expr("15 mm")],
          [expr("10 mm"), expr("0 mm"), expr("15 mm")],
          [expr("0 mm"), expr("10 mm"), expr("15 mm")],
        ],
      },
    }),
    "Through three points",
  );
  let sketch = kit.add(
    rectangle_on(PlaneRef::Construction { step: plane }, (0.0, 0.0), (5.0, 5.0)),
    "On the plane",
  );
  let form = real_form(ExtrudeEditor, kit.shared(), FormMode::Create);
  let mut probe = Probe::new(Rc::clone(&form), None);
  probe.click(SelectionItem::Sketch { sketch: sketch.0 });
  form.set_text(extrude::DISTANCE, "4 mm");
  wait_for_preview(&form);
  let model = form.preview_model().expect("a preview");
  let frame = super::profiles::sketch_frame(&kit.document, Some(&model), sketch).expect("a frame");
  assert!((frame.origin.z - 15.0).abs() < 1e-6, "{:?}", frame.origin);
  assert!(!form.overlay().is_empty());
}

fn expr(text: &str) -> daidalos_model::document::Expression {
  daidalos_model::document::Expression::new(text).unwrap()
}

// ----- AC-17.4: what the viewport asks for -----

#[test]
fn the_viewport_is_told_what_each_dialog_waits_for_and_stops_when_it_has_it() {
  use super::capture::filter_with;
  use super::picker::waiting_hint;
  use crate::viewport::selection::PickFilter;
  let (kit, step, body) = one_block();
  let mut probe = Probe::new(fake(DressUpEditor::fillet(), &kit.document), Some((&kit, step, body)));
  assert_eq!(
    waiting_hint(&probe.form).as_deref(),
    Some("Pick edges in the viewport.")
  );
  let (id, kind) = probe.form.waiting().expect("the fillet waits for edges");
  assert_eq!(id, dressup::EDGES);
  assert_eq!(
    filter_with(kind, probe.form.pick_rules(id)),
    Some(PickFilter::Smart),
    "edges, and the faces whose edges they stand for"
  );
  probe.click(edge(body, 1));
  assert_eq!(waiting_hint(&probe.form), None);

  let scene = scene();
  let extrude = fake(ExtrudeEditor, &scene.kit.document);
  extrude.set_refs(extrude::PROFILE, Vec::new());
  let (id, kind) = extrude.waiting().expect("a profile is waited for");
  assert_eq!((id, kind), (extrude::PROFILE, RefKind::Profile));
  assert_eq!(filter_with(kind, extrude.pick_rules(id)), Some(PickFilter::Profiles));
  assert_eq!(
    waiting_hint(&extrude).as_deref(),
    Some("Pick profiles in the viewport.")
  );

  let shell_form = fake(ShellEditor, &two_blocks().0.document);
  assert_eq!(
    waiting_hint(&shell_form).as_deref(),
    Some("Pick bodies in the viewport.")
  );
}

// ----- FR-27: origin axes and planes are asked for by the field that waits -----

#[test]
fn a_mirror_dialog_asks_for_a_plane_and_says_so() {
  use super::capture::origin_wanted;
  use super::picker::waiting_hint;
  let (kit, ..) = one_block();
  let form = fake(MirrorEditor, &kit.document);
  let (id, kind) = form.asked().expect("the mirror plane is asked for");
  assert_eq!((id, kind), (mirror::PLANE, RefKind::Plane));
  assert!(origin_wanted(kind).planes && !origin_wanted(kind).axes);
  assert_eq!(waiting_hint(&form).as_deref(), Some("Pick a plane in the viewport."));
  form.set_refs(
    mirror::PLANE,
    vec![RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Yz })],
  );
  assert_eq!(form.asked(), None, "a filled field asks for nothing");
}

#[test]
fn a_rotating_move_asks_for_an_axis_and_a_field_in_select_mode_asks_before_the_waiting_one() {
  use super::capture::{origin_value, origin_wanted};
  use super::picker::waiting_hint;
  use crate::viewport::origin::OriginPick;
  let (kit, ..) = one_block();
  let form = fake(MoveEditor, &kit.document);
  form.set_bool(transform::ROTATE, true);
  form.set_refs(transform::BODIES, vec![RefValue::Body(BodyId(1))]);
  let (id, kind) = form.asked().expect("the axis is asked for");
  assert_eq!((id, kind), (transform::AXIS, RefKind::Axis));
  assert!(origin_wanted(kind).axes);
  assert_eq!(waiting_hint(&form).as_deref(), Some("Pick an axis in the viewport."));
  let axis = OriginPick::Axis(daidalos_model::document::OriginAxis::Z);
  form.set_refs(transform::AXIS, vec![origin_value(kind, axis).unwrap()]);
  assert_eq!(form.asked(), None);
  form.set_selecting(Some((transform::AXIS, RefKind::Axis)));
  assert_eq!(
    form.asked(),
    Some((transform::AXIS, RefKind::Axis)),
    "select mode of a filled field"
  );
  form.set_selecting(None);
  assert_eq!(form.asked(), None);
}

#[test]
fn a_dialog_without_an_axis_or_plane_field_asks_for_no_origin_pick() {
  use super::capture::origin_wanted;
  let (kit, ..) = one_block();
  let form = fake(DressUpEditor::fillet(), &kit.document);
  let (_, kind) = form.asked().expect("edges are asked for");
  assert!(!origin_wanted(kind).any());
}

#[test]
fn a_sketch_selected_in_the_browser_shows_the_properties_of_its_step() {
  use crate::properties::data::{Subject, subject_of};
  use crate::session::RowKey;
  let sketch = SelectionItem::Sketch { sketch: 3 };
  assert_eq!(subject_of(vec![sketch], None), Subject::Row(RowKey::Step(StepId(3))));
  assert!(matches!(subject_of(vec![sketch, sketch], None), Subject::Items(_)));
}

#[test]
fn ten_selected_bodies_make_the_first_the_target_and_nine_tools_with_no_duplicates() {
  let (mut kit, step, first, second) = two_blocks();
  let mut all = vec![first, second];
  for number in 2..10 {
    let name: &'static str = Box::leak(format!("More {number}").into_boxed_str());
    let (_, _, body) = kit.block(XY, (100.0 + 20.0 * f64::from(number), 0.0), (10.0, 10.0), "10 mm", name);
    all.push(body);
  }
  let mut probe = Probe::new(fake(CombineEditor::default(), &kit.document), Some((&kit, step, first)));
  probe.form.set_refs(combine::TARGET, Vec::new());
  // The same body listed twice is no reason for a second tool entry.
  let mut items: Vec<SelectionItem> = all.iter().copied().map(SelectionItem::Body).collect();
  items.push(SelectionItem::Body(second));
  probe.select(&items, None);
  assert_eq!(probe.field(combine::TARGET), vec![RefValue::Body(first)]);
  let tools = probe.field(combine::TOOLS);
  assert_eq!(tools.len(), 9, "nine tools: {tools:?}");
  assert!(
    !tools.contains(&RefValue::Body(first)),
    "the target is not its own tool"
  );
}
