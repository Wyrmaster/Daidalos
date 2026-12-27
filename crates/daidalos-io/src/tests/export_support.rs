//! Models for the export and import tests: a plate, a filleted and holed bracket (as an imported STEP, so the test
//! needs no sketch), meshes with defects.

use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use daidalos_kernel::{HoleDepth, HoleKind, HoleParams, Kernel};
use daidalos_model::document::{BodyId, Document};
use daidalos_model::mesh::MeshData;
use daidalos_model::rebuild::{Engine, Model};

use super::support::cube_mesh;
use crate::project::Assets;

pub const BRACKET_LENGTH: f64 = 80.0;
pub const BRACKET_WIDTH: f64 = 40.0;
pub const BRACKET_THICKNESS: f64 = 6.0;
pub const BRACKET_RADIUS: f64 = 4.0;
pub const BRACKET_BORE: f64 = 6.0;

/// The exact volume of the bracket: plate minus four rounded corners minus two through holes.
pub fn bracket_volume() -> f64 {
  let plate = BRACKET_LENGTH * BRACKET_WIDTH * BRACKET_THICKNESS;
  let corners = 4.0 * (1.0 - PI / 4.0) * BRACKET_RADIUS * BRACKET_RADIUS * BRACKET_THICKNESS;
  let holes = 2.0 * PI * (BRACKET_BORE / 2.0) * (BRACKET_BORE / 2.0) * BRACKET_THICKNESS;
  plate - corners - holes
}

/// The STEP file of the bracket: an 80 x 40 x 6 plate with rounded vertical edges and two through holes.
pub fn bracket_step() -> Vec<u8> {
  let kernel = Kernel::lock();
  let plate = kernel
    .make_box(BRACKET_LENGTH, BRACKET_WIDTH, BRACKET_THICKNESS)
    .unwrap();
  let vertical: Vec<usize> = kernel
    .edge_infos(&plate)
    .unwrap()
    .iter()
    .enumerate()
    .filter(|(_, edge)| (edge.midpoint[2] - BRACKET_THICKNESS / 2.0).abs() < 1e-6)
    .map(|(index, _)| index)
    .collect();
  assert_eq!(vertical.len(), 4);
  let mut shape = kernel.fillet(&plate, &vertical, BRACKET_RADIUS).unwrap();
  for x in [20.0, 60.0] {
    let hole = HoleParams {
      position: [x, 20.0, BRACKET_THICKNESS],
      direction: [0.0, 0.0, -1.0],
      diameter: BRACKET_BORE,
      kind: HoleKind::Simple,
      depth: HoleDepth::Through,
    };
    shape = kernel.hole(&shape, &hole).unwrap();
  }
  kernel.write_step_bytes(&[&shape]).unwrap()
}

/// A document with the bracket imported from `bracket.step`, and the assets that hold the file.
pub fn bracket_document() -> (Document, BodyId, Assets) {
  let mut document = Document::new();
  let (_, body) = document.import_step_body("Bracket", "bracket.step".into()).unwrap();
  let mut assets = Assets::new();
  assets.insert("bracket.step", bracket_step());
  (document, body, assets)
}

pub fn rebuild_with(assets: &Assets, document: &Document) -> Arc<Model> {
  daidalos_kernel::ensure_test_worker().unwrap();
  let engine = Engine::with_assets(Arc::new(assets.clone()));
  let model = engine.rebuild_blocking(Arc::new(document.clone()), &AtomicBool::new(false), &mut |_| {});
  assert!(model.is_complete(), "{:?}", model.reports());
  model
}

/// A cube of `size` with one triangle removed: one hole of three open edges.
pub fn open_cube(size: f32) -> MeshData {
  let cube = cube_mesh(size, [0.0; 3]);
  MeshData::new(cube.positions().to_vec(), cube.indices()[3..].to_vec()).unwrap()
}

/// A cube with the winding of one triangle reversed.
pub fn flipped_cube(size: f32) -> MeshData {
  let cube = cube_mesh(size, [0.0; 3]);
  let mut indices = cube.indices().to_vec();
  indices.swap(1, 2);
  MeshData::new(cube.positions().to_vec(), indices).unwrap()
}

/// Embeds `mesh` as a binary STL asset and adds a mesh body for it (unit mm).
pub fn add_mesh(document: &mut Document, assets: &mut Assets, name: &str, mesh: &MeshData) -> BodyId {
  let bytes = crate::stl::stl_binary_bytes(mesh).unwrap();
  let read = crate::stl::read_stl(&bytes).unwrap();
  let asset = format!("{name}.stl");
  assets.insert(asset.clone(), bytes);
  let record = daidalos_model::document::MeshBody {
    asset,
    vertices: read.vertex_count() as u64,
    triangles: read.triangle_count() as u64,
    unit: daidalos_model::expr::Unit::Mm,
    hash: read.content_hash(),
  };
  document.import_mesh_body(name, record).unwrap()
}

/// A document with one imported body made from `shape` (through a STEP file), and its assets.
pub fn shape_document(shape: &daidalos_kernel::Shape) -> (Document, BodyId, Assets) {
  let bytes = Kernel::lock().write_step_bytes(&[shape]).unwrap();
  let mut document = Document::new();
  let (_, body) = document.import_step_body("Shape", "shape.step".into()).unwrap();
  let mut assets = Assets::new();
  assets.insert("shape.step", bytes);
  (document, body, assets)
}
