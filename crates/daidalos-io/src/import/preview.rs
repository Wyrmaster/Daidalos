//! Phase one of an import: read and check a file, show what is in it and how large it is (AC-10.4), change nothing.

use std::sync::Arc;

use daidalos_kernel::{BoundingBox, Kernel, Shape, WorkerConfig, sandboxed_step_reply};
use daidalos_model::expr::Unit;
use daidalos_model::mesh::{ExportSource, MeshData};

use super::detect::{ImportFormat, detect_import_format};
use super::error::ImportError;
use super::naming::{clean_label, extension_of, label_from_file_name};
use super::options::{ImportLimits, ImportOptions, check_unit};
use crate::export::MeshCheck;
use crate::stl::read_stl;
use crate::threemf::{ThreeMfOptions, ThreeMfUnit, read_3mf};

/// Sizes outside this range (mm) get a warning that the unit may be wrong.
const PLAUSIBLE_SIZE_MM: std::ops::RangeInclusive<f64> = 0.1..=5000.0;

/// What the file holds, per body, in mm (with the chosen unit applied).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemInfo {
  /// The name the body will get (made unique in the document).
  pub name: String,
  /// A solid (STEP) or a mesh (STL, 3MF).
  pub source: ExportSource,
  /// Vertices (0 for a solid).
  pub vertices: usize,
  /// Triangles (0 for a solid).
  pub triangles: usize,
  /// The bounding box in mm.
  pub bounds_mm: BoundingBox,
  /// The volume in mm^3; `None` for a mesh that is not closed and consistently wound.
  pub volume_mm3: Option<f64>,
  /// The edge check of a mesh; `None` for a solid.
  pub check: Option<MeshCheck>,
}

/// The detected size of the whole file, in mm and in the unit of the file: what the import dialog shows before the user
/// accepts (AC-10.4).
#[derive(Debug, Clone, PartialEq)]
pub struct DetectedSize {
  /// The bounding box of all bodies in mm.
  pub bounds_mm: BoundingBox,
  /// Its size along x, y, z in mm.
  pub size_mm: [f64; 3],
  /// The size in the unit of the file (the chosen unit for STL and STEP, the declared one for 3MF).
  pub size_in_unit: [f64; 3],
  /// The name of that unit (`mm`, `in`, `micron`, ...).
  pub unit_name: &'static str,
}

/// A body of the file as read: the numbers are those of the file, before the unit is applied.
pub(super) struct Item {
  pub name: String,
  pub source: ExportSource,
  pub vertices: usize,
  pub triangles: usize,
  pub bounds: BoundingBox,
  pub volume: Option<f64>,
  pub check: Option<MeshCheck>,
}

/// What was read.
pub(super) enum Payload {
  /// The solids of a STEP file (in mm as the file declares) and the bytes of the file.
  Step { solids: Vec<Arc<Shape>>, original: Vec<u8> },
  /// One mesh per item: the numbers of an STL file, or 3MF objects in mm.
  Meshes(Vec<MeshData>),
}

/// A file that was read and checked and can be imported into a document with [`ImportPreview::apply`]. Reading is
/// separate from changing the document, so the dialog can show the detected size and warnings first and the user can
/// still change the unit or cancel.
pub struct ImportPreview {
  pub(super) format: ImportFormat,
  pub(super) label: String,
  pub(super) unit: Unit,
  pub(super) file_unit: Option<ThreeMfUnit>,
  pub(super) items: Vec<Item>,
  pub(super) payload: Payload,
  pub(super) warnings: Vec<String>,
}

impl ImportPreview {
  /// The format found by content.
  pub fn format(&self) -> ImportFormat {
    self.format
  }

  /// The name the file gives its bodies (the file name without folder and extension).
  pub fn label(&self) -> &str {
    &self.label
  }

  /// The chosen unit.
  pub fn unit(&self) -> Unit {
    self.unit
  }

  /// Whether the chosen unit matters: not for 3MF, which declares its unit.
  pub fn unit_applies(&self) -> bool {
    self.format != ImportFormat::ThreeMf
  }

  /// Changes the unit of the numbers of the file (a length); sizes and warnings follow. Nothing is read again.
  pub fn set_unit(&mut self, unit: Unit) -> Result<(), ImportError> {
    check_unit(unit)?;
    self.unit = unit;
    Ok(())
  }

  /// How many mm one number of the file is.
  pub(super) fn mm_per_number(&self) -> f64 {
    if self.unit_applies() { self.unit.factor() } else { 1.0 }
  }

  /// The bodies the import will make, in mm.
  pub fn items(&self) -> Vec<ItemInfo> {
    let scale = self.mm_per_number();
    self
      .items
      .iter()
      .map(|item| ItemInfo {
        name: item.name.clone(),
        source: item.source,
        vertices: item.vertices,
        triangles: item.triangles,
        bounds_mm: scaled_bounds(&item.bounds, scale),
        volume_mm3: item.volume.map(|volume| volume * scale.powi(3)),
        check: item.check,
      })
      .collect()
  }

  /// The size of everything the file holds, in mm and in the unit of the file.
  pub fn detected(&self) -> DetectedSize {
    let scale = self.mm_per_number();
    let raw = self
      .items
      .iter()
      .map(|item| item.bounds)
      .reduce(|a, b| union(&a, &b))
      .unwrap_or(BoundingBox {
        min: [0.0; 3],
        max: [0.0; 3],
      });
    let bounds_mm = scaled_bounds(&raw, scale);
    let (unit_name, unit_mm) = match self.file_unit {
      Some(unit) => (unit.name(), unit.millimeters()),
      None => (self.unit.name(), self.unit.factor()),
    };
    DetectedSize {
      bounds_mm,
      size_mm: bounds_mm.size(),
      size_in_unit: bounds_mm.size().map(|value| value / unit_mm),
      unit_name,
    }
  }

  /// Everything the user should know: extension that disagrees with the content, what the 3MF reader ignored, open or
  /// flipped meshes, triangles without area, a size that makes the unit doubtful.
  pub fn warnings(&self) -> Vec<String> {
    let mut warnings = self.warnings.clone();
    for item in &self.items {
      if let Some(check) = item.check {
        warnings.extend(check.warnings(&item.name));
      }
    }
    let size = self.detected().size_mm.into_iter().fold(0.0_f64, f64::max);
    if !PLAUSIBLE_SIZE_MM.contains(&size) {
      warnings.push(format!(
        "the largest dimension is {size:.4} mm; check that the unit ({}) is right",
        self.detected().unit_name
      ));
    }
    warnings
  }
}

fn scaled_bounds(bounds: &BoundingBox, scale: f64) -> BoundingBox {
  BoundingBox {
    min: bounds.min.map(|value| value * scale),
    max: bounds.max.map(|value| value * scale),
  }
}

fn union(a: &BoundingBox, b: &BoundingBox) -> BoundingBox {
  BoundingBox {
    min: [0, 1, 2].map(|axis| a.min[axis].min(b.min[axis])),
    max: [0, 1, 2].map(|axis| a.max[axis].max(b.max[axis])),
  }
}

fn mesh_item(name: String, mesh: &MeshData) -> Item {
  let measure = mesh.measure();
  Item {
    name,
    source: ExportSource::Mesh,
    vertices: mesh.vertex_count(),
    triangles: mesh.triangle_count(),
    bounds: measure.bounds,
    volume: measure.volume(),
    check: Some(MeshCheck::of(mesh)),
  }
}

fn step_error(error: impl std::fmt::Display) -> ImportError {
  ImportError::Step(error.to_string())
}

/// Reads the solids of a STEP file. OpenCascade reads in the STEP worker process (a damaged file cannot crash the
/// application, AC-10.6) without the kernel lock; the lock is taken only to convert the worker's reply. Every solid is
/// checked by the kernel and measured.
fn step_preview(bytes: &[u8], label: &str, limits: &ImportLimits) -> Result<(Vec<Item>, Payload), ImportError> {
  let reply = sandboxed_step_reply(bytes, &WorkerConfig::default()).map_err(step_error)?;
  let kernel = Kernel::lock();
  let solids = kernel.shapes_from_reply(&reply).map_err(step_error)?;
  if solids.len() > limits.max_bodies {
    return Err(ImportError::TooManyBodies {
      count: solids.len(),
      limit: limits.max_bodies,
    });
  }
  let many = solids.len() > 1;
  let mut items = Vec::with_capacity(solids.len());
  for (at, solid) in solids.iter().enumerate() {
    let name = if many {
      format!("{label} {}", at + 1)
    } else {
      label.to_string()
    };
    items.push(Item {
      name,
      source: ExportSource::Solid,
      vertices: 0,
      triangles: 0,
      bounds: kernel.bounding_box(solid).map_err(step_error)?,
      volume: Some(kernel.volume(solid).map_err(step_error)?),
      check: None,
    });
  }
  let solids = solids.into_iter().map(Arc::new).collect();
  let payload = Payload::Step {
    solids,
    original: Vec::new(),
  };
  Ok((items, payload))
}

fn extension_warning(format: ImportFormat, file_name: Option<&str>) -> Option<String> {
  let extension = extension_of(file_name)?;
  let suggested = ImportFormat::from_extension(extension)?;
  (suggested != format).then(|| {
    format!(
      "the file name says {} but the content is {}; the content was used",
      suggested.label(),
      format.label()
    )
  })
}

/// The STL reader's verdict, unless the file is probably not an STL file at all (the content looked like one only
/// because nothing else did): then the error says that, instead of "announces 3 billion triangles".
fn read_stl_file(bytes: &[u8], file_name: Option<&str>) -> Result<MeshData, ImportError> {
  read_stl(bytes).map_err(|error| {
    let named_stl = extension_of(file_name).is_some_and(|extension| extension.eq_ignore_ascii_case("stl"));
    let text_stl = bytes.trim_ascii_start().len() >= 5 && bytes.trim_ascii_start()[..5].eq_ignore_ascii_case(b"solid");
    if named_stl || text_stl {
      ImportError::Stl(error)
    } else {
      ImportError::UnknownFormat(format!("it is not STEP, 3MF or a readable STL file ({error})"))
    }
  })
}

fn three_mf_items(
  bytes: &[u8],
  label: &str,
  limits: &ImportLimits,
) -> Result<(Vec<Item>, Payload, ThreeMfUnit, Vec<String>), ImportError> {
  let imported = read_3mf(bytes, &ThreeMfOptions::default())?;
  if imported.parts.is_empty() {
    return Err(ImportError::UnknownFormat(
      "the 3MF file holds no object with triangles".into(),
    ));
  }
  if imported.parts.len() > limits.max_bodies {
    return Err(ImportError::TooManyBodies {
      count: imported.parts.len(),
      limit: limits.max_bodies,
    });
  }
  let many = imported.parts.len() > 1;
  let mut items = Vec::new();
  let mut meshes = Vec::new();
  for (at, part) in imported.parts.into_iter().enumerate() {
    let fallback = format!("{label} {}", at + 1);
    let name = if many {
      clean_label(&part.name, &fallback)
    } else {
      label.to_string()
    };
    items.push(mesh_item(name, &part.mesh));
    meshes.push(part.mesh);
  }
  Ok((items, Payload::Meshes(meshes), imported.unit, imported.warnings))
}

/// Reads and checks a file given as bytes. The format comes from the content; `file_name` only names the bodies and
/// words a warning when its extension disagrees. Nothing is changed. Hostile or damaged files are refused with an
/// [`ImportError`] (the readers have their own limits; the size and the number of bodies are limited here).
pub fn analyze_import(
  bytes: &[u8],
  file_name: Option<&str>,
  options: &ImportOptions,
) -> Result<ImportPreview, ImportError> {
  let mut preview = analyze_core(bytes, file_name, options)?;
  preview.keep_original(|| bytes.to_vec());
  Ok(preview)
}

/// Like [`analyze_import`] for a buffer the caller no longer needs: a STEP file is kept without a second copy.
pub fn analyze_import_owned(
  bytes: Vec<u8>,
  file_name: Option<&str>,
  options: &ImportOptions,
) -> Result<ImportPreview, ImportError> {
  let mut preview = analyze_core(&bytes, file_name, options)?;
  preview.keep_original(move || bytes);
  Ok(preview)
}

impl ImportPreview {
  /// STEP only: stores the bytes of the file (the original is embedded when the file has one solid).
  fn keep_original(&mut self, bytes: impl FnOnce() -> Vec<u8>) {
    if let Payload::Step { original, .. } = &mut self.payload {
      *original = bytes();
    }
  }
}

fn analyze_core(bytes: &[u8], file_name: Option<&str>, options: &ImportOptions) -> Result<ImportPreview, ImportError> {
  options.check()?;
  if bytes.len() as u64 > options.limits.max_file_bytes {
    return Err(ImportError::TooLarge {
      size: bytes.len() as u64,
      limit: options.limits.max_file_bytes,
    });
  }
  let format = detect_import_format(bytes)?;
  let label = label_from_file_name(file_name);
  let mut warnings: Vec<String> = extension_warning(format, file_name).into_iter().collect();
  let (items, payload, file_unit) = match format {
    ImportFormat::Step => {
      let (items, payload) = step_preview(bytes, &label, &options.limits)?;
      (items, payload, None)
    }
    ImportFormat::Stl => {
      let mesh = read_stl_file(bytes, file_name)?;
      (vec![mesh_item(label.clone(), &mesh)], Payload::Meshes(vec![mesh]), None)
    }
    ImportFormat::ThreeMf => {
      let (items, payload, unit, found) = three_mf_items(bytes, &label, &options.limits)?;
      warnings.extend(found);
      (items, payload, Some(unit))
    }
  };
  if items.len() > 1 {
    warnings.push(format!(
      "the file holds {} bodies; each becomes its own body",
      items.len()
    ));
  }
  Ok(ImportPreview {
    format,
    label,
    unit: options.unit,
    file_unit,
    items,
    payload,
    warnings,
  })
}

/// Reads a file from disk (never more than the size limit, checked before reading) and analyses it.
pub fn analyze_import_file(path: &std::path::Path, options: &ImportOptions) -> Result<ImportPreview, ImportError> {
  use std::io::Read;
  let io_error = |error: std::io::Error| ImportError::Io {
    path: path.display().to_string(),
    message: error.to_string(),
  };
  let file = std::fs::File::open(path).map_err(io_error)?;
  let metadata = file.metadata().map_err(io_error)?;
  if !metadata.is_file() {
    return Err(ImportError::Io {
      path: path.display().to_string(),
      message: "it is not a regular file".into(),
    });
  }
  let limit = options.limits.max_file_bytes;
  if metadata.len() > limit {
    return Err(ImportError::TooLarge {
      size: metadata.len(),
      limit,
    });
  }
  let mut bytes = Vec::new();
  bytes
    .try_reserve_exact(usize::try_from(metadata.len()).unwrap_or(usize::MAX))
    .map_err(|_| ImportError::TooLarge {
      size: metadata.len(),
      limit,
    })?;
  file.take(limit + 1).read_to_end(&mut bytes).map_err(io_error)?;
  let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
  analyze_import_owned(bytes, name.as_deref(), options)
}
