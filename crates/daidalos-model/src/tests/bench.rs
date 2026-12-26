//! T-19: a model of 50 steps (and a heavier one with `--ignored`): full rebuild, and the incremental rebuild after a
//! late and an early edit. The timings are printed (`--nocapture`) and quoted in the README.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::model_support::*;
use super::rebuild_support::*;
use crate::document::{
  AxisRef, BodyId, BodyKind, Document, FaceRef, MirrorStep, OriginAxis, OriginPlane, PatternKind, PatternStep,
  PlaneRef, StepId, StepKind,
};
use crate::rebuild::{Engine, Model};

/// A plate with many pockets, repeated pockets (pattern), mirrored pockets and holes.
struct Bench {
  document: Document,
  body: BodyId,
  /// The first step that reads the parameter `tail_depth` and the steps from there to the end.
  tail: Vec<StepId>,
  steps: usize,
}

/// Steps 1-4: sketch, extrude, fillet, hole; then `blocks` times sketch, cut, pattern of the cut, hole; then a mirror of
/// the last cut and a last hole. `4 + 4 * blocks + 2` steps.
fn bench_model(blocks: usize) -> Bench {
  let rows = blocks.div_ceil(12);
  let height = 20.0 + 10.0 * rows as f64;
  let mut builder = Document::builder();
  for (name, text) in [
    ("base_w", "200 mm"),
    ("base_h", &format!("{height} mm")),
    ("depth", "10 mm"),
    ("radius", "3 mm"),
    ("bore", "4 mm"),
    ("pocket", "6 mm"),
    ("pocket_depth", "5 mm"),
    ("pitch", "8 mm"),
    ("tail_depth", "5 mm"),
  ] {
    builder.parameter(mm_parameter(name, text));
  }
  let (kind, profile) = rectangle_sketch(xy(), (-100.0, -height / 2.0), (200.0, height), ("base_w", "base_h"));
  let sketch = builder.step(None, kind).unwrap();
  let base = builder
    .step(
      None,
      extrude_of(sketch, profile, "depth", crate::document::Operation::NewBody),
    )
    .unwrap();
  let body = builder.body(None, BodyKind::Solid { created_by: base }).unwrap();
  let engine = Engine::new();
  let first = builder.snapshot().unwrap();
  let model = rebuild(&engine, &first);
  assert!(model.is_complete(), "{:?}", model.reports());
  let mut builder = first.into_builder();
  let edges = vertical_edges(&model, body, base);
  let fillet = builder.step(None, fillet_step(body, edges, "radius")).unwrap();
  let model = rebuild(&engine, &builder.snapshot().unwrap());
  assert!(model.is_complete(), "{:?}", model.reports());
  let face = top_face(&model, body, fillet);
  builder.step(None, hole_step(body, face.clone(), "bore")).unwrap();
  let mut tail = Vec::new();
  for block in 0..blocks {
    let last = block + 1 == blocks;
    tail = add_block(&mut builder, body, &face, block, rows, last);
  }
  let mirrored = tail[1];
  builder
    .step(
      None,
      StepKind::Mirror(MirrorStep {
        bodies: Vec::new(),
        features: vec![mirrored],
        plane: PlaneRef::Origin { plane: OriginPlane::Yz },
      }),
    )
    .unwrap();
  let step = builder.step(None, hole_step(body, face, "bore")).unwrap();
  tail.push(step);
  let document = builder.build().unwrap();
  Bench {
    steps: document.timeline().len(),
    document,
    body,
    tail,
  }
}

fn add_block(
  builder: &mut crate::document::DocumentBuilder,
  body: BodyId,
  face: &FaceRef,
  block: usize,
  rows: usize,
  last: bool,
) -> Vec<StepId> {
  let (column, row) = ((block % 12) as f64, (block / 12) as f64);
  let height = 20.0 + 10.0 * rows as f64;
  let at = (-90.0 + 15.0 * column, -height / 2.0 + 6.0 + 10.0 * row);
  let depth = if last { "tail_depth" } else { "pocket_depth" };
  let (sketch, extrude) = add_pocket(builder, at, (6.0, 6.0), ("pocket", "pocket"), depth, body);
  let pattern = builder
    .step(
      None,
      StepKind::Pattern(PatternStep {
        bodies: Vec::new(),
        features: vec![extrude],
        pattern: PatternKind::Rectangular {
          direction_a: AxisRef::Origin { axis: OriginAxis::X },
          count_a: expr("2"),
          spacing_a: expr("pitch"),
          direction_b: None,
          count_b: expr("1"),
          spacing_b: expr("0 mm"),
        },
      }),
    )
    .unwrap();
  let hole = StepKind::Hole(crate::document::HoleStep {
    body,
    face: face.clone(),
    centers: vec![[
      expr(&format!("{} mm", -88.0 + 15.0 * column)),
      expr(&format!("{} mm", 10.0 * row - 5.0 * rows as f64 + 2.0)),
    ]],
    diameter: expr("bore"),
    head: crate::document::HoleKind::Simple,
    depth: crate::document::HoleDepth::Through,
  });
  let hole = builder.step(None, hole).unwrap();
  vec![sketch, extrude, pattern, hole]
}

fn timed(engine: &Engine, document: &Document) -> (Arc<Model>, Duration) {
  let start = Instant::now();
  let model = rebuild(engine, document);
  (model, start.elapsed())
}

/// A shallower last pocket: only the steps from the tail on run.
fn check_late_edit(bench: &Bench, engine: &Engine, volume_before: f64) -> (Document, Duration, usize) {
  let document = &bench.document;
  let mut late = document.clone();
  set(&mut late, "tail_depth", "4 mm");
  let (model, time) = timed(engine, &late);
  assert!(model.is_complete(), "{:?}", failures(&model));
  let start = document.step_index(bench.tail[1]).unwrap();
  let expected: Vec<StepId> = document.timeline()[start..].iter().map(|step| step.id).collect();
  assert_eq!(
    model.stats().executed,
    expected,
    "only the steps from the late pocket on run"
  );
  assert_eq!(model.stats().reused, bench.steps - expected.len());
  assert!(
    volume(&model, bench.body) > volume_before,
    "a shallower last pocket leaves more material"
  );
  (late, time, expected.len())
}

/// A new base width: the first step reads it, so everything runs.
fn check_early_edit(bench: &Bench, engine: &Engine, late: &Document) -> Duration {
  let mut early = late.clone();
  set(&mut early, "base_w", "190 mm");
  let (model, time) = timed(engine, &early);
  assert!(model.is_complete(), "{:?}", failures(&model));
  assert_eq!(
    model.stats().executed.len(),
    bench.steps,
    "the first step reads the parameter"
  );
  assert_eq!(model.stats().reused, 0);
  time
}

fn report(bench: &Bench, blocks: usize) {
  assert_eq!(bench.steps, 4 + 4 * blocks + 2);
  let engine = Engine::new();
  let (model, full) = timed(&engine, &bench.document);
  assert!(model.is_complete(), "{:?}", failures(&model));
  let volume_before = volume(&model, bench.body);
  let (again, cached) = timed(&engine, &bench.document);
  assert!(again.stats().executed.is_empty());
  assert_eq!(again.stats().reused, bench.steps);
  let (late, late_time, late_steps) = check_late_edit(bench, &engine, volume_before);
  let early_time = check_early_edit(bench, &engine, &late);
  // AC-5.6: a generous bound for a 50-step model (debug builds are several times slower than release).
  if blocks == 11 {
    let limit = if cfg!(debug_assertions) { 10 } else { 2 };
    assert!(full.as_secs() < limit, "the full rebuild took {full:?}");
  }
  eprintln!(
    "T-19 {} steps: full {full:?}, cached {cached:?}, late edit {late_time:?} ({late_steps} steps), early edit {early_time:?} ({} steps)",
    bench.steps, bench.steps
  );
  assert!(
    late_time < full,
    "the incremental rebuild must be cheaper than the full one"
  );
}

fn failures(model: &Model) -> Vec<String> {
  model
    .reports()
    .iter()
    .filter(|report| !matches!(report.status, crate::rebuild::StepStatus::Built))
    .map(|report| format!("{:?}: {:?}", report.id, report.status))
    .collect()
}

#[test]
fn fifty_steps_rebuild_fully_and_incrementally() {
  let bench = bench_model(11);
  report(&bench, 11);
}

/// 202 steps; run with `ulimit -v 12000000 cargo test -p daidalos-model bench -- --ignored --nocapture`.
#[test]
#[ignore = "heavy: 202 steps"]
fn two_hundred_steps_rebuild_fully_and_incrementally() {
  let bench = bench_model(49);
  report(&bench, 49);
}

#[test]
fn the_bulk_builder_gives_the_same_document_as_adding_one_by_one() {
  let by_hand = plate().document;
  let mut builder = Document::builder();
  for parameter in by_hand.parameters() {
    builder.parameter(parameter.clone());
  }
  for step in by_hand.timeline() {
    builder.step(None, step.kind.clone()).unwrap();
  }
  for body in by_hand.bodies() {
    builder.body(None, body.kind.clone()).unwrap();
  }
  assert_eq!(builder.build().unwrap(), by_hand);
  let steps = by_hand
    .timeline()
    .iter()
    .map(|step| (None, step.kind.clone()))
    .collect();
  let bodies = by_hand.bodies().iter().map(|body| (None, body.kind.clone())).collect();
  let bulk = Document::from_steps(by_hand.parameters().to_vec(), steps, bodies).unwrap();
  assert_eq!(bulk, by_hand);
}

#[test]
fn the_bulk_builder_refuses_what_validation_refuses() {
  let mut builder = Document::builder();
  let (kind, profile) = rectangle_sketch(xy(), (0.0, 0.0), (1.0, 1.0), ("5 mm", "5 mm"));
  let first = builder.step(Some("Same".into()), kind.clone()).unwrap();
  builder
    .step(
      Some("same".into()),
      extrude_of(first, profile, "1 mm", crate::document::Operation::NewBody),
    )
    .unwrap();
  assert!(builder.snapshot().is_err(), "duplicate names");
  let mut late = Document::builder();
  late
    .step(
      None,
      extrude_of(StepId(99), 1, "1 mm", crate::document::Operation::NewBody),
    )
    .unwrap();
  assert!(late.build().is_err(), "a reference to a step that does not exist");
  // Too many steps are refused when they are appended.
  let mut many = Document::builder();
  for _ in 0..crate::document::MAX_STEPS {
    many.step(None, kind.clone()).unwrap();
  }
  assert!(many.step(None, kind.clone()).is_err());
}

#[test]
fn a_big_document_survives_the_json_round_trip() {
  let bench = bench_model(11);
  let json = crate::document::to_json(&bench.document).unwrap();
  assert_eq!(crate::document::from_json(&json).unwrap(), bench.document);
}
