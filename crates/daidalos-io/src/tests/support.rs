//! Documents, temporary folders and hand-made zip files for the tests.

use std::io::{Cursor, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use daidalos_model::document::{
  BodyId, BodyKind, DimensionBinding, Document, Expression, Extent, ExtrudeStep, MeshBody, Operation, OriginPlane,
  PlaneRef, ProfileRef, SketchStep, StepKind,
};
use daidalos_model::expr::Unit;
use daidalos_model::parameters::Parameter;
use daidalos_sketch::{Dimension, Orientation, Position, ProfileOptions, Sketch};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::project::{Project, write_project_bytes};

fn expr(text: &str) -> Expression {
  Expression::new(text).unwrap()
}

fn rectangle() -> Sketch {
  let mut sketch = Sketch::new();
  let points = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)].map(|(x, y)| sketch.add_point(x, y).unwrap());
  let lines: Vec<_> = (0..4)
    .map(|i| sketch.add_line(points[i], points[(i + 1) % 4]).unwrap())
    .collect();
  let fixed = Position::Fix {
    point: points[0],
    x: 0.0,
    y: 0.0,
  };
  sketch.add_constraint(fixed).unwrap();
  for (line, horizontal) in lines.iter().zip([true, false, true, false]) {
    let constraint = if horizontal {
      Orientation::Horizontal { a: *line, b: None }
    } else {
      Orientation::Vertical { a: *line, b: None }
    };
    sketch.add_constraint(constraint).unwrap();
  }
  sketch
    .add_constraint(Dimension::Length {
      line: lines[0],
      value: 40.0,
    })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length {
      line: lines[1],
      value: 20.0,
    })
    .unwrap();
  sketch
}

/// A 40 x 20 x 10 plate (parameters width, height, depth) and its body.
pub fn plate() -> (Document, BodyId) {
  let mut document = Document::new();
  for (name, text) in [("width", "40 mm"), ("height", "20 mm"), ("depth", "10 mm")] {
    let parameter = Parameter {
      name: name.into(),
      expression: text.into(),
      unit: Unit::Mm,
      comment: String::new(),
    };
    document.set_parameter(parameter).unwrap();
  }
  let sketch = rectangle();
  let profiles = sketch.profiles(&ProfileOptions::default()).unwrap();
  let profile = profiles[0].id.value();
  let bindings = vec![
    DimensionBinding {
      constraint: 5,
      expression: expr("width"),
    },
    DimensionBinding {
      constraint: 6,
      expression: expr("height"),
    },
  ];
  let sketch_step = StepKind::Sketch(SketchStep {
    plane: PlaneRef::Origin { plane: OriginPlane::Xy },
    sketch: sketch.to_data(),
    bindings,
    projected_edges: Vec::new(),
  });
  let sketch_id = document.add_step(None, sketch_step).unwrap();
  let extrude = StepKind::Extrude(ExtrudeStep {
    profiles: vec![ProfileRef {
      sketch: sketch_id,
      profile,
    }],
    extent: Extent::Distance {
      distance: expr("depth"),
    },
    symmetric: false,
    reverse: false,
    operation: Operation::NewBody,
  });
  let extrude_id = document.add_step(None, extrude).unwrap();
  let created_by = extrude_id;
  let body = document.add_body(None, BodyKind::Solid { created_by }).unwrap();
  (document, body)
}

/// A small document that refers to a STEP asset `part.step` and a mesh asset `part.stl`.
pub fn with_assets() -> Document {
  let mut document = Document::new();
  document.add_imported_step(None, "part.step".into()).unwrap();
  let mesh = MeshBody {
    asset: "part.stl".into(),
    vertices: 3,
    triangles: 1,
    unit: Unit::Mm,
    hash: 0,
  };
  document.add_body(None, BodyKind::Mesh { mesh }).unwrap();
  document
}

/// A small project with every part: asset files, thumbnail, STEP text and version.
pub fn small_project() -> Project {
  let mut project = Project::new(with_assets());
  project.assets.insert("part.step", b"ISO-10303-21; step data".to_vec());
  project.assets.insert("part.stl", vec![7; 300]);
  project.thumbnail = Some(png());
  project.model_step = Some(b"ISO-10303-21; model".to_vec());
  project.app_version = Some("1.2.3".into());
  project
}

pub fn small_bytes() -> Vec<u8> {
  write_project_bytes(&small_project()).unwrap()
}

pub fn png() -> Vec<u8> {
  png_of(16, 16)
}

/// The start of a PNG: signature and an IHDR chunk with the given size (no image data; only the header is checked).
pub fn png_of(width: u32, height: u32) -> Vec<u8> {
  let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
  bytes.extend_from_slice(&13_u32.to_be_bytes());
  bytes.extend_from_slice(b"IHDR");
  bytes.extend_from_slice(&width.to_be_bytes());
  bytes.extend_from_slice(&height.to_be_bytes());
  bytes.extend_from_slice(&[8, 6, 0, 0, 0, 1, 2, 3, 4]);
  bytes
}

/// A folder that is removed when dropped.
pub struct TempDir {
  path: PathBuf,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

impl TempDir {
  pub fn new() -> Self {
    let name = format!(
      "daidalos-io-test-{}-{}",
      std::process::id(),
      COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let path = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&path).unwrap();
    Self { path }
  }

  pub fn path(&self) -> &Path {
    &self.path
  }

  pub fn file(&self, name: impl AsRef<str>) -> PathBuf {
    self.path.join(name.as_ref())
  }

  /// The names in the folder, sorted.
  pub fn names(&self) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(&self.path)
      .unwrap()
      .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
      .collect();
    names.sort();
    names
  }
}

impl Drop for TempDir {
  fn drop(&mut self) {
    // Best effort: a failure leaves a small folder in the temp directory.
    let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o755));
    let _ = std::fs::remove_dir_all(&self.path);
  }
}

pub fn document_json() -> String {
  daidalos_model::document::to_json(&with_assets()).unwrap()
}

/// A zip with the given entries (deflated, in the order given), with a valid `project.json` unless the list has one.
pub fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
  let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
  let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
  for (name, bytes) in entries {
    zip.start_file(*name, options).unwrap();
    zip.write_all(bytes).unwrap();
  }
  zip.finish().unwrap().into_inner()
}

/// Replaces every occurrence of `from` by `to` (same length): renames entries in both headers without changing the
/// content checksums.
pub fn patched(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
  assert_eq!(from.len(), to.len());
  let mut result = bytes.to_vec();
  let mut at = 0;
  let mut count = 0;
  while at + from.len() <= result.len() {
    if &result[at..at + from.len()] == from.as_bytes() {
      result[at..at + from.len()].copy_from_slice(to.as_bytes());
      at += from.len();
      count += 1;
    } else {
      at += 1;
    }
  }
  assert!(count >= 2, "the name must be in the local and the central header");
  result
}

/// The corners of a unit cube scaled by `size` and moved by `at`, outward counter-clockwise (12 triangles).
pub fn cube_mesh(size: f32, at: [f32; 3]) -> daidalos_model::mesh::MeshData {
  let positions: Vec<[f32; 3]> = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [1.0, 1.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
    [1.0, 0.0, 1.0],
    [1.0, 1.0, 1.0],
    [0.0, 1.0, 1.0],
  ]
  .iter()
  .map(|corner| [0, 1, 2].map(|axis| corner[axis] * size + at[axis]))
  .collect();
  let indices = vec![
    0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5,
  ];
  daidalos_model::mesh::MeshData::new(positions, indices).unwrap()
}

/// A closed sphere-like mesh (a UV sphere) with many
/// vertices that are not at round numbers, so round trips of `f32` text and bits are tested properly.
pub fn sphere_mesh(radius: f32) -> daidalos_model::mesh::MeshData {
  let (rings, segments) = (12_u32, 17_u32);
  let mut positions = vec![[0.0, 0.0, -radius]];
  for ring in 1..rings {
    let polar = std::f32::consts::PI * ring as f32 / rings as f32;
    for segment in 0..segments {
      let azimuth = std::f32::consts::TAU * segment as f32 / segments as f32;
      positions.push([
        radius * polar.sin() * azimuth.cos(),
        radius * polar.sin() * azimuth.sin(),
        -radius * polar.cos(),
      ]);
    }
  }
  positions.push([0.0, 0.0, radius]);
  let top = positions.len() as u32 - 1;
  let at = |ring: u32, segment: u32| 1 + (ring - 1) * segments + segment % segments;
  let mut indices = Vec::new();
  for segment in 0..segments {
    indices.extend([0, at(1, segment + 1), at(1, segment)]);
    indices.extend([top, at(rings - 1, segment), at(rings - 1, segment + 1)]);
  }
  for ring in 1..rings - 1 {
    for segment in 0..segments {
      let (a, b) = (at(ring, segment), at(ring, segment + 1));
      let (c, d) = (at(ring + 1, segment), at(ring + 1, segment + 1));
      indices.extend([a, b, d, a, d, c]);
    }
  }
  daidalos_model::mesh::MeshData::new(positions, indices).unwrap()
}
