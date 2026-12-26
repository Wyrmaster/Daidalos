//! T-19: a bracket from sketch to file and back, checked against analytic volumes.
//!
//! A 80 x 40 x `thickness` plate centred on the origin, with two pockets (one mirrored), a pocket repeated by a
//! pattern, four rounded corners (fillet through stable references) and two through holes.

use std::f64::consts::PI;
use std::sync::Arc;

use super::model_support::*;
use super::rebuild_support::*;
use crate::document::{
  AxisRef, BodyId, BodyKind, Document, MirrorStep, Operation, OriginAxis, OriginPlane, PatternKind, PatternStep,
  PlaneRef, StepId, StepKind, from_json, to_json,
};
use crate::history::History;
use crate::rebuild::{Engine, Model};

const LENGTH: f64 = 80.0;
const WIDTH: f64 = 40.0;

struct Bracket {
  document: Document,
  body: BodyId,
  base: StepId,
  fillet: StepId,
}

fn near(actual: f64, expected: f64) {
  assert!(
    (actual - expected).abs() <= 1e-6 * expected.abs(),
    "{actual} != {expected}"
  );
}

/// The analytic volume: the plate minus the rounded corners, the holes and the pockets of depth `pocket`.
fn expected(thickness: f64, radius: f64, bore: f64, pocket: f64) -> f64 {
  let plate = LENGTH * WIDTH * thickness;
  let corners = 4.0 * (1.0 - PI / 4.0) * radius * radius * thickness;
  let holes = 2.0 * PI * (bore / 2.0) * (bore / 2.0) * thickness;
  // Two 10 x 10 pockets (one mirrored) and two 6 x 6 pockets (one repeated).
  let pockets = (2.0 * 100.0 + 2.0 * 36.0) * pocket;
  plate - corners - holes - pockets
}

fn assert_built(model: &Model) {
  assert!(model.is_complete(), "{:?}", model.reports());
}

fn bracket() -> (Bracket, Arc<Model>, Engine) {
  let mut builder = Document::builder();
  for (name, text) in [
    ("length", "80 mm"),
    ("width", "40 mm"),
    ("thickness", "6 mm"),
    ("radius", "4 mm"),
    ("bore", "6 mm"),
    ("pocket", "3 mm"),
    ("pocket_a", "10 mm"),
    ("pocket_b", "6 mm"),
  ] {
    builder.parameter(mm_parameter(name, text));
  }
  let (kind, profile) = rectangle_sketch(xy(), (-40.0, -20.0), (LENGTH, WIDTH), ("length", "width"));
  let sketch = builder.step(Some("Base sketch".into()), kind).unwrap();
  let base = builder
    .step(
      Some("Base".into()),
      extrude_of(sketch, profile, "thickness", Operation::NewBody),
    )
    .unwrap();
  let body = builder
    .body(Some("Bracket".into()), BodyKind::Solid { created_by: base })
    .unwrap();
  let engine = Engine::new();
  let model = rebuild(&engine, &builder.snapshot().unwrap());
  assert_built(&model);
  let edges = vertical_edges(&model, body, base);
  assert_eq!(edges.len(), 4);
  let fillet = builder
    .step(Some("Round corners".into()), fillet_step(body, edges, "radius"))
    .unwrap();
  let model = rebuild(&engine, &builder.snapshot().unwrap());
  assert_built(&model);
  let face = top_face(&model, body, fillet);
  let mut holes = hole_step(body, face, "bore");
  if let StepKind::Hole(hole) = &mut holes {
    hole.centers = vec![[expr("-12 mm"), expr("0 mm")], [expr("12 mm"), expr("0 mm")]];
  }
  builder.step(Some("Holes".into()), holes).unwrap();
  let (_, pocket) = add_pocket(
    &mut builder,
    (20.0, -8.0),
    (10.0, 10.0),
    ("pocket_a", "pocket_a"),
    "pocket",
    body,
  );
  builder
    .step(
      Some("Mirror pocket".into()),
      StepKind::Mirror(MirrorStep {
        bodies: Vec::new(),
        features: vec![pocket],
        plane: PlaneRef::Origin { plane: OriginPlane::Yz },
      }),
    )
    .unwrap();
  let (_, small) = add_pocket(
    &mut builder,
    (-3.0, -16.0),
    (6.0, 6.0),
    ("pocket_b", "pocket_b"),
    "pocket",
    body,
  );
  builder
    .step(
      Some("Repeat pocket".into()),
      StepKind::Pattern(PatternStep {
        bodies: Vec::new(),
        features: vec![small],
        pattern: PatternKind::Rectangular {
          direction_a: AxisRef::Origin { axis: OriginAxis::Y },
          count_a: expr("2"),
          spacing_a: expr("8 mm"),
          direction_b: None,
          count_b: expr("1"),
          spacing_b: expr("0 mm"),
        },
      }),
    )
    .unwrap();
  let document = builder.build().unwrap();
  let model = rebuild(&engine, &document);
  (
    Bracket {
      document,
      body,
      base,
      fillet,
    },
    model,
    engine,
  )
}

#[test]
fn the_bracket_has_the_analytic_volume() {
  let (bracket, model, _) = bracket();
  assert_built(&model);
  assert_eq!(bracket.document.timeline().len(), 10);
  near(volume(&model, bracket.body), expected(6.0, 4.0, 6.0, 3.0));
}

#[test]
fn a_parameter_change_updates_the_volume_and_undo_restores_it() {
  let (bracket, model, engine) = bracket();
  let original = volume(&model, bracket.body);
  let mut history = History::new(bracket.document.clone());
  history
    .edit("thickness", |document| {
      document.set_parameter(mm_parameter("thickness", "8 mm"))
    })
    .unwrap();
  history
    .edit("bore", |document| document.set_parameter(mm_parameter("bore", "5 mm")))
    .unwrap();
  let changed = rebuild(&engine, history.document());
  assert_built(&changed);
  near(volume(&changed, bracket.body), expected(8.0, 4.0, 5.0, 3.0));
  assert!(changed.stats().reused < 10);

  assert_eq!(history.undo().as_deref(), Some("bore"));
  assert_eq!(history.undo().as_deref(), Some("thickness"));
  let restored = rebuild(&engine, history.document());
  assert_built(&restored);
  near(volume(&restored, bracket.body), original);
  assert_eq!(**history.document(), bracket.document);
  assert_eq!(history.redo().as_deref(), Some("thickness"));
}

#[test]
fn references_survive_a_step_inserted_before_them() {
  let (bracket, _, engine) = bracket();
  let mut document = bracket.document.clone();
  let at = document.step_index(bracket.fillet).unwrap();
  // A blind pocket (5 x 6 x 2) in the plate before the fillet: it renumbers the faces and adds vertical edges.
  let (kind, profile) = rectangle_sketch(xy(), (33.0, -3.0), (5.0, 6.0), ("5 mm", "6 mm"));
  let sketch = document.insert_step(at, Some("Notch sketch".into()), kind).unwrap();
  document
    .insert_step(
      at + 1,
      Some("Notch".into()),
      extrude_of(sketch, profile, "2 mm", Operation::Cut { target: bracket.body }),
    )
    .unwrap();
  let model = rebuild(&engine, &document);
  assert_built(&model);
  near(
    volume(&model, bracket.body),
    expected(6.0, 4.0, 6.0, 3.0) - 5.0 * 6.0 * 2.0,
  );
  // Only the steps from the inserted one on were rebuilt.
  assert_eq!(model.stats().reused, at);
  assert_eq!(bracket.base, document.timeline()[at - 1].id);
}

#[test]
fn a_saved_and_loaded_bracket_rebuilds_to_the_same_volume() {
  let (bracket, model, _) = bracket();
  let json = to_json(&bracket.document).unwrap();
  let loaded = from_json(&json).unwrap();
  assert_eq!(loaded, bracket.document);
  let fresh = rebuild(&Engine::new(), &loaded);
  assert_built(&fresh);
  assert_eq!(volume(&fresh, bracket.body), volume(&model, bracket.body));
}
