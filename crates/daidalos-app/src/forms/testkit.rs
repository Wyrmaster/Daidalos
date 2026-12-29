//! Helpers for the tests of the feature dialogs: documents built from sketches on the origin planes, a form on the real
//! kernel, and waiting for its preview.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use daidalos_kernel::Kernel;
use daidalos_model::document::{
  BodyId, BodyKind, Document, Expression, Extent, ExtrudeStep, FaceRef, Operation, OriginPlane, PlaneDefinition,
  PlaneRef, ProfileRef, SketchStep, StepId, StepKind,
};
use daidalos_model::naming::BodyTopology;
use daidalos_model::rebuild::{Engine, Model};
use daidalos_sketch::{Position, ProfileOptions, Sketch};

use super::editor::StepEditor;
use super::field::RefValue;
use super::preview::{EnginePreview, PreviewStatus};
use super::session::{FormMode, FormSession};
use crate::session::Session;

/// A rectangle with its lower left corner at `at`, as a sketch step on `plane`.
pub fn rectangle_sketch(plane: OriginPlane, at: (f64, f64), size: (f64, f64)) -> StepKind {
  rectangle_on(PlaneRef::Origin { plane }, at, size)
}

pub fn rectangle_on(plane: PlaneRef, at: (f64, f64), size: (f64, f64)) -> StepKind {
  let sketch = crate::viewport::demo::rectangle(at.0, at.1, size.0, size.1).unwrap();
  sketch_step(plane, &sketch)
}

pub fn sketch_step(plane: PlaneRef, sketch: &Sketch) -> StepKind {
  StepKind::Sketch(SketchStep {
    plane,
    sketch: sketch.to_data(),
    bindings: Vec::new(),
    projected_edges: Vec::new(),
  })
}

/// A circle about `centre`.
pub fn circle_sketch(plane: OriginPlane, centre: (f64, f64), radius: f64) -> StepKind {
  let mut sketch = Sketch::new();
  let middle = sketch.add_point(centre.0, centre.1).unwrap();
  sketch.add_circle(middle, radius).unwrap();
  sketch
    .add_constraint(Position::Fix {
      point: middle,
      x: centre.0,
      y: centre.1,
    })
    .unwrap();
  sketch_step(PlaneRef::Origin { plane }, &sketch)
}

/// Connected line segments through the points.
pub fn polyline_sketch(plane: OriginPlane, points: &[(f64, f64)]) -> StepKind {
  let mut sketch = Sketch::new();
  let ids: Vec<_> = points.iter().map(|(x, y)| sketch.add_point(*x, *y).unwrap()).collect();
  for pair in ids.windows(2) {
    sketch.add_line(pair[0], pair[1]).unwrap();
  }
  sketch_step(PlaneRef::Origin { plane }, &sketch)
}

/// A document under construction.
pub struct Kit {
  pub document: Document,
}

impl Kit {
  pub fn new() -> Self {
    Self {
      document: Document::new(),
    }
  }

  pub fn add(&mut self, kind: StepKind, name: &str) -> StepId {
    self.document.add_step(Some(name.to_string()), kind).unwrap()
  }

  /// A construction plane `distance` away from `base`.
  pub fn offset_plane(&mut self, base: OriginPlane, distance: &str, name: &str) -> StepId {
    let kind = StepKind::ConstructionPlane(daidalos_model::document::ConstructionPlaneStep {
      definition: PlaneDefinition::Offset {
        base: PlaneRef::Origin { plane: base },
        distance: daidalos_model::document::Expression::new(distance).unwrap(),
      },
    });
    self.add(kind, name)
  }

  /// The first profile of a sketch step.
  pub fn profile(&self, sketch: StepId) -> ProfileRef {
    let StepKind::Sketch(step) = &self.document.step(sketch).unwrap().kind else {
      panic!("a sketch step");
    };
    let profiles = Sketch::from_data(&step.sketch)
      .unwrap()
      .profiles(&ProfileOptions::default())
      .unwrap();
    ProfileRef {
      sketch,
      profile: profiles[0].id.value(),
    }
  }

  pub fn profile_value(&self, sketch: StepId) -> RefValue {
    RefValue::Profile(self.profile(sketch))
  }

  pub fn shared(&self) -> Arc<Document> {
    Arc::new(self.document.clone())
  }
}

/// A form on the real kernel.
pub fn real_form(editor: impl StepEditor + 'static, document: Arc<Document>, mode: FormMode) -> Rc<FormSession> {
  let backend = Rc::new(EnginePreview::new(Engine::new()));
  FormSession::new(Rc::new(editor), document, mode, backend).unwrap()
}

pub fn wait_for_preview(form: &FormSession) {
  let started = Instant::now();
  let mut now = 1000;
  while !matches!(form.preview_status(), PreviewStatus::Ready | PreviewStatus::Failed(_)) {
    assert!(
      started.elapsed() < Duration::from_secs(60),
      "the preview did not finish"
    );
    form.tick(now);
    now += 20;
    std::thread::sleep(Duration::from_millis(5));
  }
}

pub fn wait_idle(session: &Session) {
  let started = Instant::now();
  while session.poll() {
    assert!(
      started.elapsed() < Duration::from_secs(60),
      "the rebuild did not finish"
    );
    std::thread::sleep(Duration::from_millis(5));
  }
}

pub fn volume(model: &Model, id: BodyId) -> f64 {
  let kernel = Kernel::lock();
  model.measure(&kernel, id).unwrap().volume.unwrap()
}

/// The volumes of the bodies of a model, by body id.
pub fn volumes(model: &Model) -> Vec<f64> {
  model.bodies().keys().map(|id| volume(model, *id)).collect()
}

/// The volume of the only body of the form's preview (the preview must be ready).
pub fn preview_volume(form: &FormSession) -> f64 {
  wait_for_preview(form);
  let preview = form
    .preview_model()
    .unwrap_or_else(|| panic!("a preview model, got {:?}", form.preview_status()));
  let volumes = volumes(&preview);
  assert_eq!(volumes.len(), 1, "one body: {volumes:?}");
  volumes[0]
}

/// A session that has rebuilt `document`.
pub fn session_of(document: &Document) -> Rc<Session> {
  let engine = Engine::new();
  let model = engine.rebuild_blocking(
    Arc::new(document.clone()),
    &std::sync::atomic::AtomicBool::new(false),
    &mut |_| {},
  );
  let session = Session::new();
  session.load_built(engine, model);
  session
}

/// An extrusion of the first profile of `sketch` by a distance.
pub fn extrude_kind(profile: ProfileRef, distance: &str, operation: Operation) -> StepKind {
  StepKind::Extrude(ExtrudeStep {
    profiles: vec![profile],
    extent: Extent::Distance {
      distance: Expression::new(distance).unwrap(),
    },
    symmetric: false,
    reverse: false,
    operation,
  })
}

impl Kit {
  /// A sketch with a rectangle and its extrusion as a new body; returns (sketch, extrusion, body).
  pub fn block(
    &mut self,
    plane: PlaneRef,
    at: (f64, f64),
    size: (f64, f64),
    height: &str,
    name: &str,
  ) -> (StepId, StepId, BodyId) {
    let sketch = self.add(rectangle_on(plane, at, size), &format!("{name} sketch"));
    let step = self.add(extrude_kind(self.profile(sketch), height, Operation::NewBody), name);
    let body = self
      .document
      .add_body(Some(name.to_string()), BodyKind::Solid { created_by: step })
      .unwrap();
    (sketch, step, body)
  }
}

/// A reference to the planar face of a body that looks up (+z).
pub fn top_face(model: &Model, body: BodyId, step: StepId) -> FaceRef {
  let kernel = Kernel::lock();
  let shape = model.body(body).expect("the body is built");
  let topology = BodyTopology::new(&kernel, shape);
  let faces = topology.faces().unwrap();
  let index = faces
    .iter()
    .position(|face| face.normal.is_some_and(|normal| normal[2] > 0.999))
    .expect("a top face");
  topology.face_ref(step, Some(body), index).unwrap()
}

pub fn rebuilt(document: &Document) -> Arc<Model> {
  Engine::new().rebuild_blocking(
    Arc::new(document.clone()),
    &std::sync::atomic::AtomicBool::new(false),
    &mut |_| {},
  )
}

/// The references to the faces of a body (as `RefValue::Face`) whose signature `keep` accepts.
pub fn faces_where(
  model: &Model,
  body: BodyId,
  step: StepId,
  keep: impl Fn(&daidalos_model::document::GeometryHint) -> bool,
) -> Vec<RefValue> {
  let kernel = Kernel::lock();
  let topology = BodyTopology::new(&kernel, model.body(body).expect("the body is built"));
  let hints = topology.faces().unwrap().to_vec();
  (0..hints.len())
    .filter(|&index| keep(&hints[index]))
    .map(|index| RefValue::Face(topology.face_ref(step, Some(body), index).unwrap()))
    .collect()
}

/// The same for edges.
pub fn edges_where(
  model: &Model,
  body: BodyId,
  step: StepId,
  keep: impl Fn(&daidalos_model::document::GeometryHint) -> bool,
) -> Vec<RefValue> {
  let kernel = Kernel::lock();
  let topology = BodyTopology::new(&kernel, model.body(body).expect("the body is built"));
  let hints = topology.edges().unwrap().to_vec();
  (0..hints.len())
    .filter(|&index| keep(&hints[index]))
    .map(|index| RefValue::Edge(topology.edge_ref(step, Some(body), index).unwrap()))
    .collect()
}
