//! T-14: the rebuild engine against the real kernel.

use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::rebuild_support::*;
use crate::document::{BodyId, StepId, StepState};
use crate::rebuild::{Engine, Model, Progress, StepStatus};

const FILLET: f64 = 2.0;
const HOLE: f64 = 6.0;

/// The volume of the plate after the fillet of its four vertical edges and a through hole in the middle.
fn expected_volume(depth: f64, with_fillet: bool) -> f64 {
  let corners = if with_fillet {
    4.0 * (1.0 - PI / 4.0) * FILLET * FILLET * depth
  } else {
    0.0
  };
  40.0 * 20.0 * depth - corners - PI * (HOLE / 2.0) * (HOLE / 2.0) * depth
}

fn assert_near(actual: f64, expected: f64) {
  assert!(
    (actual - expected).abs() <= 1e-6 * expected.abs(),
    "{actual} != {expected}"
  );
}

/// The plate with a fillet (parameter `radius`) and a hole (parameter `bore`); returns the document and the steps.
fn finished_plate() -> (Plate, StepId, StepId, Arc<Model>) {
  let mut plate = plate();
  let engine = Engine::new();
  let first = rebuild(&engine, &plate.document);
  assert!(first.is_complete(), "{:?}", first.reports());
  set(&mut plate.document, "radius", "2 mm");
  set(&mut plate.document, "bore", "6 mm");
  let edges = vertical_edges(&first, plate.body, plate.extrude);
  assert_eq!(edges.len(), 4);
  let fillet = plate
    .document
    .add_step(None, fillet_step(plate.body, edges, "radius"))
    .unwrap();
  let second = rebuild(&engine, &plate.document);
  let face = top_face(&second, plate.body, fillet);
  let hole = plate
    .document
    .add_step(None, hole_step(plate.body, face, "bore"))
    .unwrap();
  let model = rebuild(&engine, &plate.document);
  (plate, fillet, hole, model)
}

#[test]
fn sketch_extrude_fillet_hole_gives_the_expected_volume() {
  let (plate, fillet, hole, model) = finished_plate();
  assert!(model.is_complete(), "{:?}", model.reports());
  let statuses: Vec<_> = model.reports().iter().map(|report| report.status.clone()).collect();
  assert_eq!(statuses, vec![StepStatus::Built; 4]);
  assert_eq!(model.reports()[2].id, fillet);
  assert_eq!(model.reports()[3].id, hole);
  assert_near(volume(&model, plate.body), expected_volume(10.0, true));
}

#[test]
fn a_rebuild_without_changes_runs_nothing() {
  let (plate, _, _, _) = finished_plate();
  let engine = Engine::new();
  let first = rebuild(&engine, &plate.document);
  assert_eq!(first.stats().executed.len(), 4);
  let again = rebuild(&engine, &plate.document);
  assert!(again.stats().executed.is_empty());
  assert_eq!(again.stats().reused, 4);
  assert_near(volume(&again, plate.body), expected_volume(10.0, true));
}

#[test]
fn a_parameter_rebuilds_only_from_the_first_step_that_reads_it() {
  let (mut plate, fillet, hole, _) = finished_plate();
  let engine = Engine::new();
  rebuild(&engine, &plate.document);
  set(&mut plate.document, "bore", "8 mm");
  let model = rebuild(&engine, &plate.document);
  assert_eq!(model.stats().executed, vec![hole], "only the hole reads `bore`");
  assert_eq!(model.stats().reused, 3);
  assert_near(
    volume(&model, plate.body),
    expected_volume(10.0, true) + PI * (9.0 - 16.0) * 10.0,
  );
  set(&mut plate.document, "depth", "15 mm");
  let deeper = rebuild(&engine, &plate.document);
  assert_eq!(deeper.stats().executed, vec![plate.extrude, fillet, hole]);
  assert_eq!(deeper.stats().reused, 1, "the sketch does not read `depth`");
  assert!(deeper.is_complete(), "{:?}", deeper.reports());
  let bore = 8.0;
  let corners = 4.0 * (1.0 - PI / 4.0) * FILLET * FILLET * 15.0;
  assert_near(
    volume(&deeper, plate.body),
    40.0 * 20.0 * 15.0 - corners - PI * bore * bore / 4.0 * 15.0,
  );
}

#[test]
fn a_parameter_that_drives_the_sketch_rebuilds_everything_and_keeps_the_references() {
  let (mut plate, _, _, _) = finished_plate();
  let engine = Engine::new();
  rebuild(&engine, &plate.document);
  set(&mut plate.document, "width", "60 mm");
  let model = rebuild(&engine, &plate.document);
  assert_eq!(model.stats().executed.len(), 4);
  assert!(model.is_complete(), "{:?}", model.reports());
  let corners = 4.0 * (1.0 - PI / 4.0) * FILLET * FILLET * 10.0;
  assert_near(
    volume(&model, plate.body),
    60.0 * 20.0 * 10.0 - corners - PI * 9.0 * 10.0,
  );
}

#[test]
fn editing_a_late_step_leaves_the_early_ones_cached() {
  let (mut plate, fillet, hole, _) = finished_plate();
  let engine = Engine::new();
  rebuild(&engine, &plate.document);
  plate
    .document
    .edit_step(hole, |step| {
      if let crate::document::StepKind::Hole(hole) = &mut step.kind {
        hole.diameter = expr("5 mm");
      }
    })
    .unwrap();
  let model = rebuild(&engine, &plate.document);
  assert_eq!(model.stats().executed, vec![hole]);
  assert_eq!(model.stats().reused, 3);
  assert_eq!(fillet, model.reports()[2].id);
  assert_near(
    volume(&model, plate.body),
    40.0 * 20.0 * 10.0 - 4.0 * (1.0 - PI / 4.0) * 40.0 - PI * 25.0 / 4.0 * 10.0,
  );
}

#[test]
fn an_error_in_a_middle_step_marks_the_later_steps_stale() {
  let (mut plate, fillet, hole, _) = finished_plate();
  let engine = Engine::new();
  set(&mut plate.document, "radius", "50 mm");
  let model = rebuild(&engine, &plate.document);
  assert!(!model.is_complete());
  let statuses: Vec<_> = model.reports().iter().map(|report| report.status.clone()).collect();
  assert_eq!(statuses[0], StepStatus::Built);
  assert_eq!(statuses[1], StepStatus::Built);
  assert!(
    matches!(&statuses[2], StepStatus::Failed(message) if !message.is_empty()),
    "{statuses:?}"
  );
  assert_eq!(statuses[3], StepStatus::Stale);
  assert_eq!(
    model.stats().executed,
    vec![plate.sketch, plate.extrude, fillet],
    "the hole is not run"
  );
  assert_near(volume(&model, plate.body), 8000.0);
  let states = model.document_states();
  assert!(matches!(&states[2], (id, StepState::Error(_)) if *id == fillet));
  assert_eq!(states[3], (hole, StepState::Stale));
  // Fixing the parameter rebuilds from the fillet only.
  set(&mut plate.document, "radius", "2 mm");
  let fixed = rebuild(&engine, &plate.document);
  assert_eq!(fixed.stats().executed, vec![fillet, hole]);
  assert!(fixed.is_complete(), "{:?}", fixed.reports());
  // The failure itself is cached: the same broken input is not built twice.
  set(&mut plate.document, "radius", "50 mm");
  rebuild(&engine, &plate.document);
  let again = rebuild(&engine, &plate.document);
  assert!(again.stats().executed.is_empty());
  assert!(matches!(again.reports()[2].status, StepStatus::Failed(_)));
}

#[test]
fn a_suppressed_step_is_skipped() {
  let (mut plate, fillet, _, _) = finished_plate();
  let engine = Engine::new();
  rebuild(&engine, &plate.document);
  plate.document.set_step_state(fillet, StepState::Suppressed).unwrap();
  let model = rebuild(&engine, &plate.document);
  assert_eq!(model.report(fillet).unwrap().status, StepStatus::Suppressed);
  assert!(model.is_complete(), "{:?}", model.reports());
  assert_near(volume(&model, plate.body), expected_volume(10.0, false));
  assert_eq!(
    model.stats().executed.len(),
    2,
    "the suppressed step itself and the hole after it"
  );
}

#[test]
fn the_rollback_marker_limits_the_walk() {
  let (mut plate, _, _, _) = finished_plate();
  let engine = Engine::new();
  rebuild(&engine, &plate.document);
  plate.document.set_rollback(Some(plate.extrude)).unwrap();
  let model = rebuild(&engine, &plate.document);
  let statuses: Vec<_> = model.reports().iter().map(|report| report.status.clone()).collect();
  assert_eq!(
    statuses,
    [
      StepStatus::Built,
      StepStatus::Built,
      StepStatus::RolledBack,
      StepStatus::RolledBack
    ]
  );
  assert!(
    model.stats().executed.is_empty(),
    "everything up to the marker is cached"
  );
  assert_near(volume(&model, plate.body), 8000.0);
  plate.document.set_rollback(None).unwrap();
  let full = rebuild(&engine, &plate.document);
  assert!(
    full.stats().executed.is_empty(),
    "the steps after the marker were cached too"
  );
  assert_near(volume(&full, plate.body), expected_volume(10.0, true));
}

#[test]
fn cancelling_stops_before_the_next_step() {
  let (plate, _, _, _) = finished_plate();
  let engine = Engine::new();
  let cancel = AtomicBool::new(false);
  let mut seen = Vec::new();
  let model = engine.rebuild_blocking(Arc::new(plate.document.clone()), &cancel, &mut |progress: Progress| {
    seen.push((progress.current, progress.total));
    if progress.current == 3 {
      cancel.store(true, Ordering::Relaxed);
    }
  });
  assert!(model.is_cancelled());
  assert_eq!(model.stats().executed.len(), 2);
  assert_eq!(seen, [(1, 4), (2, 4), (3, 4)]);
  assert_eq!(model.reports()[2].status, StepStatus::Stale);
  assert_near(volume(&model, plate.body), 8000.0);
  // The next rebuild continues from the cache.
  let resumed = rebuild(&engine, &plate.document);
  assert_eq!(resumed.stats().reused, 2);
  assert!(resumed.is_complete());
}

#[test]
fn the_worker_thread_publishes_a_snapshot_with_progress() {
  let (plate, _, _, _) = finished_plate();
  let engine = Engine::new();
  let handle = engine.rebuild(Arc::new(plate.document.clone()));
  let model = {
    let progress: Vec<Progress> = handle.progress().iter().collect();
    let model = handle.join();
    assert_eq!(progress.len(), 4);
    assert_eq!(progress.last().map(|p| (p.current, p.total)), Some((4, 4)));
    model
  };
  assert!(model.is_complete(), "{:?}", model.reports());
  assert_near(volume(&model, plate.body), expected_volume(10.0, true));
  // The snapshot can be read from another thread while the engine rebuilds again.
  let shared = Arc::clone(&model);
  let reader = std::thread::spawn(move || shared.reports().len());
  let handle = engine.rebuild(Arc::new(plate.document.clone()));
  handle.cancel();
  let second = handle.join();
  assert_eq!(reader.join().unwrap(), 4);
  assert!(second.is_cancelled() || second.is_complete());
}

#[test]
fn counts_are_whole_numbers_clamped_to_the_kernel_limit() {
  use crate::rebuild::Evaluator;
  let eval = Evaluator::new(&[]);
  let count = |text: &str| eval.count(&expr(text));
  assert_eq!(count("3").unwrap().value, 3);
  assert_eq!(
    (count("1e12").unwrap().value, count("1e12").unwrap().clamped),
    (1000, true)
  );
  assert!(!count("1000").unwrap().clamped);
  for bad in [
    "2.5", "0", "-3", "1 / 0", "1e999", "5 mm", "sqrt(-1)", "nonsense", "(((", "",
  ] {
    assert!(count(bad).is_err(), "{bad}");
  }
  assert!(eval.length(&expr("1e300 mm")).is_err());
  assert!(eval.length(&expr("5")).is_ok_and(|value| value == 5.0));
  assert!(
    eval
      .angle(&expr("90"))
      .is_ok_and(|value| (value - PI / 2.0).abs() < 1e-12)
  );
}

#[test]
fn hostile_pattern_counts_fail_the_step_without_a_crash() {
  use crate::document::{AxisRef, OriginAxis, PatternKind, PatternStep, StepKind};
  let mut plate = plate();
  let mut pattern = |count_a: &str, count_b: &str| {
    let kind = StepKind::Pattern(PatternStep {
      bodies: vec![plate.body],
      features: Vec::new(),
      pattern: PatternKind::Rectangular {
        direction_a: AxisRef::Origin { axis: OriginAxis::X },
        count_a: expr(count_a),
        spacing_a: expr("50 mm"),
        direction_b: Some(AxisRef::Origin { axis: OriginAxis::Y }),
        count_b: expr(count_b),
        spacing_b: expr("30 mm"),
      },
    });
    plate.document.add_step(None, kind).unwrap()
  };
  let ids = [
    pattern("5000", "2"),
    pattern("2.5", "1"),
    pattern("0", "1"),
    pattern("1e308 * 10", "1"),
  ];
  let engine = Engine::new();
  for id in ids {
    let mut document = plate.document.clone();
    for other in ids.iter().filter(|other| **other != id) {
      document.set_step_state(*other, StepState::Suppressed).unwrap();
    }
    let model = rebuild(&engine, &document);
    let status = &model.report(id).unwrap().status;
    assert!(
      matches!(status, StepStatus::Failed(message) if !message.is_empty()),
      "{status:?}"
    );
  }
}

#[test]
fn a_fork_starts_with_the_cache_of_its_parent_and_leaves_the_parent_alone() {
  let (mut plate, _, hole, _) = finished_plate();
  let parent = Engine::new();
  rebuild(&parent, &plate.document);
  let fork = parent.fork();
  plate
    .document
    .edit_step(hole, |step| {
      if let crate::document::StepKind::Hole(hole) = &mut step.kind {
        hole.diameter = expr("5 mm");
      }
    })
    .unwrap();
  let scratch = rebuild(&fork, &plate.document);
  assert_eq!(
    scratch.stats().executed,
    vec![hole],
    "the steps before the edit come from the parent's cache"
  );
  assert_eq!(scratch.stats().reused, 3);
  let untouched = rebuild(&parent, &plate.document);
  assert_eq!(
    untouched.stats().executed,
    vec![hole],
    "the fork's work did not reach the parent"
  );
}

#[test]
fn the_model_hands_out_the_solved_sketch_and_the_planes_for_drawing_and_editing() {
  let plate = plate();
  let model = rebuild(&Engine::new(), &plate.document);
  let output = model.sketch_output(plate.sketch).expect("the sketch was built");
  assert_eq!(output.profiles.len(), 1);
  assert_eq!(model.plane_of(plate.sketch), Some(output.plane));
  assert!(model.sketch_output(plate.extrude).is_none());
  assert!(model.plane_of(plate.extrude).is_none());
  let top = top_face(&model, plate.body, plate.extrude);
  assert_eq!(top.step, plate.extrude);
  let faces = with_topology(&model, plate.body, |topology| {
    topology.faces().map(|faces| faces.len()).unwrap()
  });
  let planes: Vec<_> = (0..faces)
    .filter_map(|index| model.face_plane(plate.body, index))
    .collect();
  assert_eq!(planes.len(), 6, "every face of a box is planar");
  assert!(
    planes
      .iter()
      .any(|plane| (plane.origin[2] - 10.0).abs() < 1e-6 && plane.normal[2] > 0.99)
  );
  assert!(model.face_plane(BodyId(99), 0).is_none());
}
