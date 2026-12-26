//! 3MF files (T-23): reading with hostile-file protection, writing deterministically.
//!
//! A 3MF file is a zip (Open Packaging Conventions) with `[Content_Types].xml`, `_rels/.rels` and the model part
//! `3D/3dmodel.model` (XML). The reader locates the model through the relationships, checks the zip like the project
//! file reader does, parses the core specification with [`quick_xml`] under limits and returns one mesh per build item
//! in millimetres, with component references and the 3x4 transforms applied. See the crate README for the details.

mod assemble;
mod error;
mod limits;
mod model;
mod opc;
mod package;
mod transform;
mod unit;
mod writer;
mod xml;

pub use error::ThreeMfError;
pub use limits::ThreeMfLimits;
pub use unit::ThreeMfUnit;
pub use writer::{ThreeMfPart, write_3mf, write_3mf_bytes, write_3mf_in_unit, write_3mf_with};

use daidalos_model::mesh::MeshData;

/// How to read a 3MF file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreeMfOptions {
  /// What is accepted.
  pub limits: ThreeMfLimits,
}

/// One mesh of a 3MF file: a build item with its components and transforms applied.
#[derive(Debug, Clone)]
pub struct ImportedPart {
  /// The name of the object (cleaned of control characters, at most 100 characters), or `Object n`.
  pub name: String,
  /// The id of the object in the file.
  pub object_id: u32,
  /// The triangles, always in millimetres.
  pub mesh: MeshData,
}

/// What a 3MF file holds.
#[derive(Debug, Clone)]
pub struct ImportedMeshes {
  /// One part per build item that has triangles, in the order of the build.
  pub parts: Vec<ImportedPart>,
  /// What was ignored or unusual (extensions, colors, missing package parts, skipped objects), without duplicates.
  pub warnings: Vec<String>,
  /// The unit the file declared; the meshes are already converted to millimetres.
  pub unit: ThreeMfUnit,
}

/// Reads a 3MF file from memory. Never panics on a bad file; every problem is a [`ThreeMfError`].
pub fn read_3mf(bytes: &[u8], options: &ThreeMfOptions) -> Result<ImportedMeshes, ThreeMfError> {
  let limits = &options.limits;
  let mut package = package::Package::open(bytes, limits)?;
  let (part, warnings) = opc::locate(&mut package, limits)?;
  let doc = {
    let model = package.read(part, limits.max_model_bytes, "model part")?;
    model::parse_model(xml::utf8(&model)?, limits)?
  };
  assemble::assemble(&doc, limits, warnings)
}
