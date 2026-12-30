//! T-25: document operations for imports (STEP steps, mesh bodies, removing bodies, referenced assets).

use super::rebuild_support::*;
use crate::document::{
  BodyId, BodyKind, DELETED_BODY_DEPENDENCY, Document, DocumentError, MeshBody, MoveStep, ScaleStep, StepKind,
  StepState,
};
use crate::expr::Unit;

fn record(asset: &str) -> MeshBody {
  MeshBody {
    asset: asset.into(),
    vertices: 8,
    triangles: 12,
    unit: Unit::Mm,
    hash: 7,
  }
}

fn move_step(body: BodyId) -> StepKind {
  StepKind::Move(MoveStep {
    bodies: vec![body],
    translation: [expr("1 mm"), expr("0 mm"), expr("0 mm")],
    rotation: None,
    copy: false,
  })
}

fn scale_step(bodies: Vec<BodyId>) -> StepKind {
  StepKind::Scale(ScaleStep {
    bodies,
    factor: expr("2"),
    centre: crate::document::ScaleCentre::Origin,
    factors: None,
  })
}

#[test]
fn a_step_import_makes_a_step_and_a_body_with_unique_names() {
  let mut document = Document::new();
  let (step, body) = document.import_step_body("Bracket", "bracket-1.step".into()).unwrap();
  assert_eq!(document.step(step).unwrap().name, "Import Bracket");
  assert_eq!(document.body(body).unwrap().name, "Bracket");
  let (second, other) = document.import_step_body("Bracket", "bracket-2.step".into()).unwrap();
  assert_eq!(document.step(second).unwrap().name, "Import Bracket 2");
  assert_eq!(document.body(other).unwrap().name, "Bracket 2");
  document.validate().unwrap();
}

#[test]
fn a_refused_step_import_changes_nothing() {
  let mut document = Document::new();
  document.import_step_body("Part", "part.step".into()).unwrap();
  let before = document.clone();
  assert!(document.import_step_body("Part", "../evil.step".into()).is_err());
  assert!(document.import_step_body("", "x.step".into()).is_err());
  let too_long = "x".repeat(95);
  assert!(document.import_step_body(&too_long, "x.step".into()).is_err());
  assert_eq!(document, before);
}

#[test]
fn a_mesh_import_adds_a_validated_record() {
  let mut document = Document::new();
  let first = document.import_mesh_body("Scan", record("scan.stl")).unwrap();
  let second = document.import_mesh_body("Scan", record("scan2.stl")).unwrap();
  assert_eq!(document.body(first).unwrap().name, "Scan");
  assert_eq!(document.body(second).unwrap().name, "Scan 2");
  let before = document.clone();
  let bad_asset = document.import_mesh_body("Scan", record("a/b.stl"));
  assert!(matches!(bad_asset, Err(DocumentError::InvalidName { .. })));
  let angle = MeshBody {
    unit: Unit::Deg,
    ..record("x.stl")
  };
  assert!(document.import_mesh_body("Scan", angle).is_err());
  assert_eq!(document, before);
  document.validate().unwrap();
}

#[test]
fn removing_a_mesh_body_flags_the_steps_that_use_it() {
  let mut document = Document::new();
  let mesh = document.import_mesh_body("Scan", record("scan.stl")).unwrap();
  let other = document.import_mesh_body("Other", record("other.stl")).unwrap();
  let moved = document.add_step(None, move_step(mesh)).unwrap();
  let scaled = document.add_step(None, scale_step(vec![other, mesh])).unwrap();
  let safe = document.add_step(None, scale_step(vec![other])).unwrap();
  assert_eq!(document.body_users(mesh), [moved, scaled]);
  let flagged = document.remove_body(mesh).unwrap();
  assert_eq!(flagged, [moved, scaled]);
  assert!(document.body(mesh).is_none());
  for id in [moved, scaled] {
    let state = &document.step(id).unwrap().state;
    assert!(matches!(state, StepState::Error(message) if message.starts_with(DELETED_BODY_DEPENDENCY)));
    assert!(state.is_flagged_deleted());
  }
  assert_eq!(document.step(safe).unwrap().state, StepState::Ok);
  document.validate().unwrap();
}

#[test]
fn a_suppressed_user_stays_suppressed_when_the_body_goes() {
  let mut document = Document::new();
  let mesh = document.import_mesh_body("Scan", record("scan.stl")).unwrap();
  let moved = document.add_step(None, move_step(mesh)).unwrap();
  document.set_suppressed(moved, true).unwrap();
  assert_eq!(document.remove_body(mesh).unwrap(), [moved]);
  assert_eq!(document.step(moved).unwrap().state, StepState::Suppressed);
  document.validate().unwrap();
}

#[test]
fn removing_the_body_of_an_imported_step_deletes_the_step() {
  let mut document = Document::new();
  let (step, body) = document.import_step_body("Part", "part.step".into()).unwrap();
  let moved = document.add_step(None, move_step(body)).unwrap();
  let flagged = document.remove_body(body).unwrap();
  assert_eq!(flagged, [moved]);
  assert!(document.step(step).is_none() && document.body(body).is_none());
  assert!(document.step(moved).unwrap().state.is_flagged_deleted());
  document.validate().unwrap();
}

#[test]
fn a_solid_of_another_step_is_not_removed_alone() {
  let plate = plate();
  let mut document = plate.document;
  let before = document.clone();
  assert!(matches!(
    document.remove_body(plate.body),
    Err(DocumentError::BodyNotRemovable { .. })
  ));
  assert!(matches!(
    document.remove_body(BodyId(999)),
    Err(DocumentError::UnknownBody(_))
  ));
  assert_eq!(document, before);
}

#[test]
fn referenced_assets_lists_steps_and_mesh_bodies() {
  let mut document = Document::new();
  assert!(document.referenced_assets().is_empty());
  document.import_step_body("Part", "part.step".into()).unwrap();
  let mesh = document.import_mesh_body("Scan", record("scan.stl")).unwrap();
  let assets: Vec<&str> = document.referenced_assets().into_iter().collect();
  assert_eq!(assets, ["part.step", "scan.stl"]);
  document.remove_body(mesh).unwrap();
  let assets: Vec<&str> = document.referenced_assets().into_iter().collect();
  assert_eq!(assets, ["part.step"]);
  assert!(matches!(document.body(BodyId(1)).unwrap().kind, BodyKind::Solid { .. }));
}
