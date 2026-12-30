//! T-18: mesh data, measuring, transforms, mesh bodies in the rebuild and export grouping.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use daidalos_kernel::{Kernel, MeshQuality};

use super::rebuild_support::*;
use crate::document::{BodyId, BodyKind, Document, MeshBody, MoveStep, ScaleStep, StepKind};
use crate::expr::Unit;
use crate::mesh::{ExportGroup, ExportSource, MAX_MESH_TRIANGLES, MeshData, MeshError};
use crate::rebuild::{AssetSource, BodyView, Engine, Model, StepStatus};

/// An outward-facing cube with the corner at the origin and the given edge length.
fn cube(size: f32) -> MeshData {
  let s = size;
  let positions = vec![
    [0.0, 0.0, 0.0],
    [s, 0.0, 0.0],
    [s, s, 0.0],
    [0.0, s, 0.0],
    [0.0, 0.0, s],
    [s, 0.0, s],
    [s, s, s],
    [0.0, s, s],
  ];
  MeshData::new(positions, cube_indices()).unwrap()
}

fn cube_indices() -> Vec<u32> {
  vec![
    0, 2, 1, 0, 3, 2, // bottom (-z)
    4, 5, 6, 4, 6, 7, // top (+z)
    0, 1, 5, 0, 5, 4, // front (-y)
    2, 3, 7, 2, 7, 6, // back (+y)
    0, 4, 7, 0, 7, 3, // left (-x)
    1, 2, 6, 1, 6, 5, // right (+x)
  ]
}

fn cube_positions(size: f32) -> Vec<[f32; 3]> {
  cube(size).positions().to_vec()
}

fn near(actual: f64, expected: f64) {
  assert!(
    (actual - expected).abs() <= 1e-4 * expected.abs().max(1.0),
    "{actual} != {expected}"
  );
}

#[test]
fn a_cube_has_the_analytic_volume_area_and_bounds() {
  let measure = cube(10.0).measure();
  near(measure.signed_volume, 1000.0);
  near(measure.area, 600.0);
  near(measure.volume().unwrap(), 1000.0);
  assert_eq!(measure.bounds.min, [0.0; 3]);
  assert_eq!(measure.bounds.max, [10.0; 3]);
  assert!(measure.topology.is_oriented());
  assert_eq!(measure.topology.edges, 18);
  assert_eq!(measure.degenerate_triangles, 0);
}

#[test]
fn a_cube_far_from_the_origin_keeps_its_volume() {
  let moved = cube(10.0).translated([1.0e6, -2.0e6, 3.0e5]).unwrap();
  near(moved.signed_volume(), 1000.0);
}

#[test]
fn flipped_winding_gives_a_negative_signed_volume_and_still_a_volume() {
  let flipped: Vec<u32> = cube_indices().chunks(3).flat_map(|t| [t[0], t[2], t[1]]).collect();
  let mesh = MeshData::new(cube_positions(10.0), flipped).unwrap();
  let measure = mesh.measure();
  near(measure.signed_volume, -1000.0);
  near(measure.volume().unwrap(), 1000.0);
}

#[test]
fn one_flipped_triangle_is_reported_and_hides_the_volume() {
  let mut indices = cube_indices();
  indices.swap(1, 2);
  let measure = MeshData::new(cube_positions(10.0), indices).unwrap().measure();
  assert_eq!(measure.topology.inconsistent_edges, 3);
  assert!(measure.topology.is_watertight());
  assert_eq!(measure.volume(), None);
}

#[test]
fn an_open_mesh_is_detected() {
  let mut indices = cube_indices();
  indices.truncate(30); // the right face is missing
  let measure = MeshData::new(cube_positions(10.0), indices).unwrap().measure();
  assert_eq!(measure.topology.open_edges, 4);
  assert!(!measure.topology.is_watertight());
  assert_eq!(measure.volume(), None);
}

#[test]
fn a_non_manifold_edge_is_detected() {
  let mut positions = cube_positions(10.0);
  positions.push([5.0, 5.0, 20.0]);
  let mut indices = cube_indices();
  // A fin on the edge 4-5 (top, front): shared by the top, the front and the fin.
  indices.extend([4, 5, 8]);
  let topology = MeshData::new(positions, indices).unwrap().topology();
  assert_eq!(topology.non_manifold_edges, 1);
  assert!(!topology.is_watertight());
}

#[test]
fn vertices_at_the_same_position_are_welded_for_the_edge_check() {
  let cube = cube(10.0);
  let positions: Vec<[f32; 3]> = cube.indices().iter().map(|&i| cube.positions()[i as usize]).collect();
  let indices: Vec<u32> = (0..positions.len() as u32).collect();
  let soup = MeshData::new(positions, indices).unwrap();
  assert_eq!(soup.vertex_count(), 36);
  assert!(soup.topology().is_oriented());
  near(soup.measure().volume().unwrap(), 1000.0);
}

#[test]
fn degenerate_triangles_are_counted_not_refused() {
  let mut positions = cube_positions(10.0);
  positions.push([20.0, 0.0, 0.0]);
  let mut indices = cube_indices();
  indices.extend([0, 0, 1]); // repeated vertex
  indices.extend([0, 1, 8]); // three points on a line
  let mesh = MeshData::new(positions, indices).unwrap();
  assert_eq!(mesh.degenerate_triangles(), 2);
  assert_eq!(mesh.measure().degenerate_triangles, 2);
}

#[test]
fn normals_are_computed_on_demand() {
  let mesh = cube(10.0);
  let normals = mesh.triangle_normals();
  assert_eq!(normals.len(), 12);
  assert_eq!(normals[0], [0.0, 0.0, -1.0]);
  assert_eq!(normals[2], [0.0, 0.0, 1.0]);
  let vertex = mesh.vertex_normals();
  assert_eq!(vertex.len(), 8);
  assert!(
    vertex
      .iter()
      .all(|n| (n[0] * n[0] + n[1] * n[1] + n[2] * n[2] - 1.0).abs() < 1e-5)
  );
}

#[test]
fn hostile_meshes_are_refused() {
  let triangle = vec![0, 1, 2];
  let flat = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
  assert!(MeshData::new(flat.clone(), triangle.clone()).is_ok());
  assert_eq!(MeshData::new(flat.clone(), vec![]).unwrap_err(), MeshError::Empty);
  assert_eq!(
    MeshData::new(flat.clone(), vec![0, 1]).unwrap_err(),
    MeshError::BadIndexCount(2)
  );
  assert!(matches!(
    MeshData::new(flat.clone(), vec![0, 1, 3]).unwrap_err(),
    MeshError::IndexOutOfRange { index: 3, at: 2, .. }
  ));
  assert!(matches!(
    MeshData::new(flat.clone(), vec![0, 1, u32::MAX]).unwrap_err(),
    MeshError::IndexOutOfRange { .. }
  ));
  for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
    let mut positions = flat.clone();
    positions[1][2] = bad;
    assert_eq!(
      MeshData::new(positions, triangle.clone()).unwrap_err(),
      MeshError::NotFinite(1)
    );
  }
  let mut far = flat.clone();
  far[2][0] = 2.0e9;
  assert_eq!(MeshData::new(far, triangle).unwrap_err(), MeshError::TooLarge(2));
  let too_many = vec![0; (MAX_MESH_TRIANGLES + 1) * 3];
  assert!(matches!(
    MeshData::new(flat, too_many).unwrap_err(),
    MeshError::TooManyTriangles { .. }
  ));
}

#[test]
fn transforms_move_scale_and_rotate() {
  let mesh = cube(10.0);
  let moved = mesh.translated([5.0, 0.0, -2.0]).unwrap();
  assert_eq!(moved.bounds().min, [5.0, 0.0, -2.0]);
  assert_eq!(moved.bounds().max, [15.0, 10.0, 8.0]);
  let scaled = mesh.scaled(2.0).unwrap();
  near(scaled.signed_volume(), 8000.0);
  near(scaled.surface_area(), 2400.0);
  let turned = mesh.rotated([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap();
  let bounds = turned.bounds();
  near(bounds.min[0], -10.0);
  near(bounds.max[0], 0.0);
  near(bounds.max[1], 10.0);
  near(turned.signed_volume(), 1000.0);
  let inches = mesh.to_mm(Unit::In).unwrap();
  near(inches.bounds().max[0], 254.0);
  assert_eq!(mesh.to_mm(Unit::Mm).unwrap(), mesh);
}

#[test]
fn bad_transforms_are_refused() {
  let mesh = cube(10.0);
  for factor in [0.0, -1.0, f64::NAN, f64::INFINITY] {
    assert!(matches!(mesh.scaled(factor), Err(MeshError::BadTransform(_))));
  }
  assert!(mesh.translated([f64::NAN, 0.0, 0.0]).is_err());
  assert!(mesh.rotated([0.0; 3], [0.0; 3], 1.0).is_err());
  assert!(mesh.rotated([0.0; 3], [0.0, 0.0, 1.0], f64::NAN).is_err());
  // Valid numbers that leave the coordinate limit.
  assert!(mesh.translated([1.0e10, 0.0, 0.0]).is_err());
}

struct Assets(BTreeMap<String, MeshData>);

impl AssetSource for Assets {
  fn read(&self, _name: &str) -> Result<Vec<u8>, String> {
    Err("no bytes".into())
  }

  fn read_mesh(&self, name: &str) -> Result<MeshData, String> {
    self.0.get(name).cloned().ok_or_else(|| "no such file".to_string())
  }
}

fn record(asset: &str, unit: Unit) -> BodyKind {
  BodyKind::Mesh {
    mesh: MeshBody {
      asset: asset.into(),
      vertices: 8,
      triangles: 12,
      unit,
      hash: 0,
    },
  }
}

fn engine_with(name: &str, mesh: MeshData) -> Engine {
  Engine::with_assets(Arc::new(Assets(BTreeMap::from([(name.to_string(), mesh)]))))
}

/// The plate (40 x 20 x 10 at the origin) plus a mesh body.
fn plate_and_mesh(unit: Unit) -> (Document, BodyId, BodyId) {
  plate_and_record(record("scan.stl", unit))
}

fn plate_and_record(kind: BodyKind) -> (Document, BodyId, BodyId) {
  let mut plate = plate();
  let mesh = plate.document.add_body(Some("Scan".into()), kind).unwrap();
  (plate.document, plate.body, mesh)
}

fn move_mesh(body: BodyId, x: &str) -> StepKind {
  StepKind::Move(MoveStep {
    bodies: vec![body],
    translation: [expr(x), expr("0 mm"), expr("0 mm")],
    rotation: None,
    copy: false,
  })
}

#[test]
fn a_mesh_body_appears_in_the_model_next_to_the_solid() {
  let (document, solid, mesh) = plate_and_mesh(Unit::Cm);
  let engine = engine_with("scan.stl", cube(1.0));
  let model = rebuild(&engine, &document);
  assert!(model.is_complete(), "{:?}", model.reports());
  assert!(model.mesh_problems().is_empty());
  assert!(model.body(mesh).is_none() && model.mesh(mesh).is_some());
  let kernel = Kernel::lock();
  let measure = model.measure(&kernel, mesh).unwrap();
  near(measure.bounds.max[0], 10.0);
  near(measure.area, 600.0);
  near(measure.volume.unwrap(), 1000.0);
  assert!(measure.mesh.unwrap().is_watertight());
  let plate = model.measure(&kernel, solid).unwrap();
  near(plate.volume.unwrap(), 8000.0);
  assert!(plate.mesh.is_none());
  assert!(matches!(
    model.view(&kernel, mesh, MeshQuality::Coarse).unwrap(),
    BodyView::Mesh(_)
  ));
  assert!(matches!(
    model.view(&kernel, solid, MeshQuality::Coarse).unwrap(),
    BodyView::Solid(_)
  ));
  let bounds = model.bounds(&kernel, mesh).unwrap();
  near(bounds.size()[2], 10.0);
}

#[test]
fn distances_with_a_mesh_body_are_bounding_box_distances() {
  let (mut document, solid, mesh) = plate_and_mesh(Unit::Mm);
  document.add_step(None, move_mesh(mesh, "100 mm")).unwrap();
  let model = rebuild(&engine_with("scan.stl", cube(10.0)), &document);
  let kernel = Kernel::lock();
  let distance = model.distance(&kernel, solid, mesh).unwrap();
  assert!(!distance.exact);
  near(distance.distance, 60.0); // plate ends at x = 40, the cube starts at 100
  let other = model.distance(&kernel, mesh, mesh).unwrap();
  assert_eq!(other.distance, 0.0);
  let ids = model.distance(&kernel, solid, solid).unwrap();
  assert!(ids.exact);
  assert!(model.distance(&kernel, solid, BodyId(999)).is_err());
}

#[test]
fn move_and_scale_steps_place_a_mesh_body() {
  let (mut document, _, mesh) = plate_and_mesh(Unit::Mm);
  document.add_step(None, move_mesh(mesh, "5 mm")).unwrap();
  document
    .add_step(
      None,
      StepKind::Scale(ScaleStep {
        bodies: vec![mesh],
        factor: expr("2"),
        centre: crate::document::ScaleCentre::Origin,
        factors: None,
      }),
    )
    .unwrap();
  let model = rebuild(&engine_with("scan.stl", cube(10.0)), &document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let bounds = model.mesh(mesh).unwrap().bounds();
  assert_eq!(bounds.min, [10.0, 0.0, 0.0]);
  assert_eq!(bounds.max, [30.0, 20.0, 20.0]);
}

#[test]
fn a_mesh_body_scales_about_the_body_centre_and_per_axis() {
  let (mut document, _, mesh) = plate_and_mesh(Unit::Mm);
  document
    .add_step(
      None,
      StepKind::Scale(ScaleStep {
        bodies: vec![mesh],
        factor: expr("1"),
        centre: crate::document::ScaleCentre::BodyCentre,
        factors: Some([expr("2"), expr("1"), expr("0.5")]),
      }),
    )
    .unwrap();
  let model = rebuild(&engine_with("scan.stl", cube(10.0)), &document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let bounds = model.mesh(mesh).unwrap().bounds();
  assert_eq!(bounds.min, [-5.0, 0.0, 2.5]);
  assert_eq!(bounds.max, [15.0, 10.0, 7.5]);
}

#[test]
fn scaled_about_keeps_its_centre_and_refuses_bad_factors() {
  let mesh = cube(10.0);
  let scaled = mesh.scaled_about([10.0, 0.0, 0.0], [2.0, 2.0, 2.0]).unwrap();
  assert_eq!(scaled.bounds().min, [-10.0, 0.0, 0.0]);
  assert_eq!(scaled.bounds().max, [10.0, 20.0, 20.0]);
  assert!(mesh.scaled_about([0.0; 3], [1.0, 0.0, 1.0]).is_err());
  assert!(mesh.scaled_about([f64::NAN, 0.0, 0.0], [1.0; 3]).is_err());
}

#[test]
fn steps_that_do_not_apply_to_a_mesh_body_fail_with_a_message() {
  let (mut document, _, mesh) = plate_and_mesh(Unit::Mm);
  let copy = document
    .add_step(
      None,
      StepKind::Move(MoveStep {
        bodies: vec![mesh],
        translation: [expr("1 mm"), expr("0 mm"), expr("0 mm")],
        rotation: None,
        copy: true,
      }),
    )
    .unwrap();
  let model = rebuild(&engine_with("scan.stl", cube(10.0)), &document);
  let StepStatus::Failed(message) = &model.report(copy).unwrap().status else {
    panic!("expected a failure");
  };
  assert!(message.contains("cannot be copied"), "{message}");
  let mirror = crate::document::MirrorStep {
    bodies: vec![mesh],
    features: Vec::new(),
    plane: crate::document::PlaneRef::Origin {
      plane: crate::document::OriginPlane::Xy,
    },
  };
  let mut second = document.clone();
  second.delete_step(copy).unwrap();
  let id = second.add_step(None, StepKind::Mirror(mirror)).unwrap();
  let model = rebuild(&engine_with("scan.stl", cube(10.0)), &second);
  let StepStatus::Failed(message) = &model.report(id).unwrap().status else {
    panic!("expected a failure");
  };
  assert!(message.contains("imported mesh"), "{message}");
}

#[test]
fn a_mesh_that_cannot_be_loaded_is_a_problem_not_a_crash() {
  let (document, solid, mesh) = plate_and_mesh(Unit::Mm);
  let without = rebuild(&Engine::new(), &document);
  assert!(without.mesh(mesh).is_none());
  assert_eq!(without.mesh_problems().len(), 1);
  assert_eq!(without.mesh_problems()[0].body, mesh);
  assert!(without.body(solid).is_some());
  let wrong_count = rebuild(&engine_with("scan.stl", cube_with_extra_vertex()), &document);
  assert!(wrong_count.mesh_problems()[0].message.contains("9 vertices"));
  let missing = rebuild(&engine_with("other.stl", cube(10.0)), &document);
  assert!(missing.mesh_problems()[0].message.contains("no such file"));
  let kernel = Kernel::lock();
  assert!(wrong_count.measure(&kernel, mesh).is_err());
}

fn cube_with_extra_vertex() -> MeshData {
  let mut positions = cube_positions(10.0);
  positions.push([0.0; 3]);
  MeshData::new(positions, cube_indices()).unwrap()
}

fn run(engine: &Engine, document: &Document) -> Arc<Model> {
  engine.rebuild_blocking(Arc::new(document.clone()), &AtomicBool::new(false), &mut |_| {})
}

#[test]
fn the_rebuild_caches_with_a_mesh_body_and_reloads_when_the_record_changes() {
  let (mut document, _, mesh) = plate_and_mesh(Unit::Mm);
  document.add_step(None, move_mesh(mesh, "5 mm")).unwrap();
  set(&mut document, "shift", "7 mm");
  let second = document.add_step(None, move_mesh(mesh, "shift")).unwrap();
  let engine = engine_with("scan.stl", cube(10.0));
  let model = run(&engine, &document);
  assert_eq!(model.stats().executed.len(), 4);
  near(model.mesh(mesh).unwrap().bounds().min[0], 12.0);
  let again = run(&engine, &document);
  assert!(again.stats().executed.is_empty());
  assert_eq!(again.stats().reused, 4);
  assert!(Arc::ptr_eq(model.mesh(mesh).unwrap(), again.mesh(mesh).unwrap()));
  set(&mut document, "shift", "9 mm");
  let edited = run(&engine, &document);
  assert_eq!(edited.stats().executed, vec![second]);
  near(edited.mesh(mesh).unwrap().bounds().min[0], 14.0);
  // Another unit changes the record: everything is rebuilt and the mesh is read again.
  let (mut changed, _, same) = plate_and_mesh(Unit::Cm);
  assert_eq!(same, mesh);
  changed.add_step(None, move_mesh(mesh, "5 mm")).unwrap();
  set(&mut changed, "shift", "7 mm");
  changed.add_step(None, move_mesh(mesh, "shift")).unwrap();
  let rebuilt = run(&engine, &changed);
  assert_eq!(rebuilt.stats().executed.len(), 4);
  near(rebuilt.mesh(mesh).unwrap().bounds().max[1], 100.0);
}

#[test]
fn a_group_of_a_solid_and_a_mesh_body_gives_one_mesh_list() {
  let (document, solid, mesh) = plate_and_mesh(Unit::Mm);
  let model = rebuild(&engine_with("scan.stl", cube(10.0)), &document);
  let kernel = Kernel::lock();
  let group = ExportGroup::visible(model.document());
  assert_eq!(group.bodies, vec![solid, mesh]);
  let list = model.export_list(&kernel, &group, MeshQuality::Normal).unwrap();
  assert_eq!(list.parts.len(), 2);
  assert_eq!(list.parts[0].source, ExportSource::Solid);
  assert_eq!(list.parts[0].name, "Body");
  assert_eq!(list.parts[1].source, ExportSource::Mesh);
  assert_eq!(list.parts[1].name, "Scan");
  assert_eq!(list.triangle_count(), 12 + list.parts[0].mesh.triangle_count());
  assert!(list.open_parts().is_empty(), "{:?}", list.open_parts());
  near(list.parts[0].mesh.measure().volume().unwrap(), 8000.0);
  let merged = list.merged().unwrap();
  assert_eq!(merged.triangle_count(), list.triangle_count());
  near(merged.signed_volume(), 9000.0);
  let only = model
    .export_list(&kernel, &ExportGroup::new(vec![mesh]), MeshQuality::Coarse)
    .unwrap();
  assert_eq!(only.parts.len(), 1);
  assert!(
    model
      .export_list(&kernel, &ExportGroup::new(vec![BodyId(42)]), MeshQuality::Coarse)
      .is_err()
  );
}

#[test]
fn an_open_mesh_body_is_named_in_the_export_warning() {
  let (changed, _, _) = plate_and_record(BodyKind::Mesh {
    mesh: MeshBody {
      asset: "scan.stl".into(),
      vertices: 8,
      triangles: 11,
      unit: Unit::Mm,
      hash: 0,
    },
  });
  let mut indices = cube_indices();
  indices.truncate(33);
  let open = MeshData::new(cube_positions(10.0), indices).unwrap();
  let model = rebuild(&engine_with("scan.stl", open), &changed);
  let kernel = Kernel::lock();
  let list = model
    .export_list(&kernel, &ExportGroup::visible(model.document()), MeshQuality::Coarse)
    .unwrap();
  assert_eq!(list.open_parts(), vec!["Scan"]);
}

fn hashed(mesh: &MeshData) -> BodyKind {
  BodyKind::Mesh {
    mesh: MeshBody {
      asset: "scan.stl".into(),
      vertices: 8,
      triangles: 12,
      unit: Unit::Mm,
      hash: mesh.content_hash(),
    },
  }
}

#[test]
fn the_content_hash_tells_files_of_the_same_name_and_counts_apart() {
  let (small, big) = (cube(10.0), cube(20.0));
  assert_ne!(small.content_hash(), big.content_hash());
  assert_eq!(small.content_hash(), cube(10.0).content_hash());
  assert_ne!(small.content_hash(), 0);
  // A record with the hash of the old content refuses the new file under the same name.
  let (document, _, mesh) = plate_and_record(hashed(&small));
  let engine = engine_with("scan.stl", small.clone());
  assert!(rebuild(&engine, &document).mesh(mesh).is_some());
  let stale = engine_with("scan.stl", big.clone());
  let model = rebuild(&stale, &document);
  assert!(model.mesh(mesh).is_none());
  assert!(model.mesh_problems()[0].message.contains("hash differs"));
  // A re-import records the new hash: the key changes, the cache is dropped and the new mesh is used.
  let (reimported, _, same) = plate_and_record(hashed(&big));
  assert_eq!(same, mesh);
  let model = rebuild(&engine, &reimported);
  assert!(model.mesh(mesh).is_none(), "the old source still holds the old file");
  let model = rebuild(&stale, &reimported);
  near(model.mesh(mesh).unwrap().bounds().max[0], 20.0);
}

struct Flaky(std::sync::atomic::AtomicBool, MeshData);

impl AssetSource for Flaky {
  fn read(&self, _name: &str) -> Result<Vec<u8>, String> {
    Err("no bytes".into())
  }

  fn read_mesh(&self, _name: &str) -> Result<MeshData, String> {
    if self.0.swap(true, std::sync::atomic::Ordering::SeqCst) {
      Ok(self.1.clone())
    } else {
      Err("disk busy".into())
    }
  }
}

#[test]
fn a_failed_mesh_load_is_retried_on_the_next_rebuild() {
  let (document, _, mesh) = plate_and_mesh(Unit::Mm);
  let engine = Engine::with_assets(Arc::new(Flaky(false.into(), cube(10.0))));
  let first = rebuild(&engine, &document);
  assert!(first.mesh(mesh).is_none());
  assert!(first.mesh_problems()[0].message.contains("disk busy"));
  let second = rebuild(&engine, &document);
  assert!(second.mesh(mesh).is_some());
  assert!(second.mesh_problems().is_empty());
}

#[test]
fn moving_a_mesh_body_that_did_not_load_names_the_load_error() {
  let (mut document, _, mesh) = plate_and_mesh(Unit::Mm);
  let step = document.add_step(None, move_mesh(mesh, "5 mm")).unwrap();
  let scale = document
    .add_step(
      None,
      StepKind::Scale(ScaleStep {
        bodies: vec![mesh],
        factor: expr("2"),
        centre: crate::document::ScaleCentre::Origin,
        factors: None,
      }),
    )
    .unwrap();
  let model = rebuild(&engine_with("other.stl", cube(10.0)), &document);
  let StepStatus::Failed(message) = &model.report(step).unwrap().status else {
    panic!("expected a failure");
  };
  assert!(
    message.contains("could not be loaded") && message.contains("no such file"),
    "{message}"
  );
  let mut only_scale = document.clone();
  only_scale.delete_step(step).unwrap();
  let model = rebuild(&engine_with("other.stl", cube(10.0)), &only_scale);
  let StepStatus::Failed(message) = &model.report(scale).unwrap().status else {
    panic!("expected a failure");
  };
  assert!(message.contains("could not be loaded"), "{message}");
}

#[test]
fn the_topology_is_computed_once_per_mesh() {
  let mesh = cube(10.0);
  let first = mesh.topology();
  assert_eq!(mesh.measure().topology, first);
  assert_eq!(mesh.clone(), mesh);
}

#[test]
fn a_collapsed_triangle_does_not_spoil_the_edge_check() {
  let mut indices = cube_indices();
  // A pole-like triangle that repeats vertex 0 and shares the edge 0-1 with the cube.
  indices.extend([0, 0, 1]);
  let mesh = MeshData::new(cube_positions(10.0), indices).unwrap();
  assert_eq!(mesh.degenerate_triangles(), 1);
  assert!(mesh.topology().is_oriented());
}

#[test]
fn a_kernel_mesh_loses_its_collapsed_triangles_but_not_its_slivers() {
  let mesh = daidalos_kernel::Mesh {
    positions: vec![[0.0; 3], [0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
    indices: vec![0, 1, 2, 0, 2, 4, 0, 2, 3],
    ..Default::default()
  };
  let data = MeshData::from_kernel_mesh(&mesh).unwrap();
  assert_eq!(data.triangle_count(), 2, "(0,1,2) repeats a position");
  assert_eq!(
    data.degenerate_triangles(),
    1,
    "the collinear sliver stays and is counted"
  );
}
