//! The `heavy` demo (T-33): the scene the performance numbers of AC-2.7 are measured on. A 300 x 120 x 8 mm plate with a
//! grid of through holes (many faces and edges, a kernel body) and an imported-mesh-like torus (a `MeshData` body that
//! comes from an in-code asset source), about 50 000 triangles together at the default quality. Deterministic.

use std::sync::Arc;

use daidalos_model::document::{
  BodyId, BodyKind, Document, DocumentBuilder, Expression, HoleDepth, HoleKind, HoleStep, MeshBody, Operation, StepId,
  StepKind,
};
use daidalos_model::expr::Unit;
use daidalos_model::mesh::MeshData;
use daidalos_model::rebuild::{AssetSource, Engine, Model};

use super::demo::{Context, DemoResult, built, expr, extrude, parameter, rebuild, rectangle_step, top_face};

/// Holes in x and y; the pitch is 15 mm, so the grid stays inside the 300 x 120 plate.
const HOLE_COLUMNS: i32 = 19;
const HOLE_ROWS: i32 = 7;
const HOLE_PITCH: i32 = 15;

/// Segments around the torus and around its tube: `2 * RING * TUBE` triangles.
const RING: u32 = 170;
const TUBE: u32 = 90;
/// Where the torus lies, beside the plate (centre x, major radius, minor radius, in mm).
const TORUS_CENTER_X: f32 = 220.0;
const TORUS_MAJOR: f32 = 38.0;
const TORUS_MINOR: f32 = 12.0;
/// Size of the bumps of the surface in mm.
const BUMP: f32 = 3.5;

const SCAN_ASSET: &str = "heavy-scan.stl";

/// The torus as a mesh: `RING * TUBE` vertices on a grid that wraps around both ways, two triangles per cell.
pub fn torus() -> DemoResult<MeshData> {
  let mut positions = Vec::with_capacity((RING * TUBE) as usize);
  for i in 0..RING {
    let around = std::f32::consts::TAU * i as f32 / RING as f32;
    for j in 0..TUBE {
      let tube = std::f32::consts::TAU * j as f32 / TUBE as f32;
      // A scan is never smooth: a fixed pattern of bumps makes most edges crease edges (many drawn segments).
      let bump = ((i * 31 + j * 17) % 7) as f32 / 6.0 - 0.5;
      let radius = TORUS_MAJOR + (TORUS_MINOR + BUMP * bump) * tube.cos();
      positions.push([
        TORUS_CENTER_X + radius * around.cos(),
        radius * around.sin(),
        TORUS_MINOR * tube.sin() + TORUS_MINOR,
      ]);
    }
  }
  let vertex = |i: u32, j: u32| (i % RING) * TUBE + (j % TUBE);
  let mut indices = Vec::with_capacity((RING * TUBE * 6) as usize);
  for i in 0..RING {
    for j in 0..TUBE {
      let (a, b, c, d) = (vertex(i, j), vertex(i + 1, j), vertex(i + 1, j + 1), vertex(i, j + 1));
      indices.extend([a, b, c, a, c, d]);
    }
  }
  MeshData::new(positions, indices).map_err(|error| format!("demo: the torus is invalid: {error}"))
}

/// Gives the torus to the rebuild as the "file" the mesh body refers to.
struct ScanAssets;

impl AssetSource for ScanAssets {
  fn read(&self, name: &str) -> Result<Vec<u8>, String> {
    Err(format!("'{name}' has no bytes"))
  }

  fn read_mesh(&self, name: &str) -> Result<MeshData, String> {
    if name == SCAN_ASSET {
      torus()
    } else {
      Err(format!("no such asset '{name}'"))
    }
  }
}

fn hole_centers() -> DemoResult<Vec<[Expression; 2]>> {
  let mut centers = Vec::new();
  for column in 0..HOLE_COLUMNS {
    for row in 0..HOLE_ROWS {
      let x = (column - HOLE_COLUMNS / 2) * HOLE_PITCH;
      let y = (row - HOLE_ROWS / 2) * HOLE_PITCH;
      centers.push([expr(&format!("{x} mm"))?, expr(&format!("{y} mm"))?]);
    }
  }
  Ok(centers)
}

/// The plate: sketch, extrusion and body. Returns the body and the extrusion step.
fn plate(builder: &mut DocumentBuilder) -> DemoResult<(BodyId, StepId)> {
  builder.parameter(parameter("thickness", "8 mm"));
  let (sketch, profile) = rectangle_step(builder, (-150.0, -60.0), (300.0, 120.0), "Plate sketch")?;
  let base = extrude(sketch, profile, "thickness", Operation::NewBody)?;
  let base = builder.step(Some("Plate".into()), base).context("plate")?;
  let kind = BodyKind::Solid { created_by: base };
  let body = builder.body(Some("Plate".into()), kind).context("plate body")?;
  Ok((body, base))
}

/// The grid of holes through the top face of the plate.
fn drill(builder: &mut DocumentBuilder, model: &Model, plate: (BodyId, StepId)) -> DemoResult<()> {
  let holes = HoleStep {
    body: plate.0,
    face: top_face(model, plate.0, plate.1)?,
    centers: hole_centers()?,
    diameter: expr("6 mm")?,
    head: HoleKind::Simple,
    depth: HoleDepth::Through,
  };
  let step = builder.step(Some("Holes".into()), StepKind::Hole(holes));
  step.map(|_| ()).context("holes")
}

/// The torus as an imported mesh body.
fn add_scan(builder: &mut DocumentBuilder) -> DemoResult<()> {
  let mesh = MeshBody {
    asset: SCAN_ASSET.into(),
    vertices: u64::from(RING * TUBE),
    triangles: u64::from(2 * RING * TUBE),
    unit: Unit::Mm,
    hash: 0,
  };
  let body = builder.body(Some("Scan".into()), BodyKind::Mesh { mesh });
  body.map(|_| ()).context("scan body")
}

fn rebuilt(engine: &Engine, builder: &DocumentBuilder) -> DemoResult<Arc<Model>> {
  let model = rebuild(engine, &builder.snapshot().context("document")?);
  built(&model)?;
  Ok(model)
}

/// The plate with its holes and the torus as two bodies, rebuilt with the engine that built them.
pub fn heavy() -> DemoResult<(Arc<Model>, Engine)> {
  let mut builder = Document::builder();
  let plate = plate(&mut builder)?;
  let engine = Engine::with_assets(Arc::new(ScanAssets));
  let model = rebuilt(&engine, &builder)?;
  drill(&mut builder, &model, plate)?;
  add_scan(&mut builder)?;
  Ok((rebuilt(&engine, &builder)?, engine))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_torus_has_the_announced_counts() {
    let mesh = torus().unwrap();
    assert_eq!(mesh.vertex_count(), (RING * TUBE) as usize);
    assert_eq!(mesh.triangle_count(), (2 * RING * TUBE) as usize);
  }

  #[test]
  fn the_heavy_demo_builds_a_plate_with_holes_and_a_mesh() {
    let model = super::super::demo::build_demo("heavy").unwrap();
    assert_eq!(model.bodies().len(), 1);
    assert_eq!(model.meshes().len(), 1);
  }
}
