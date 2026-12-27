//! Phase two of an import: put the bodies into the document and their files into the asset store.

use daidalos_kernel::Kernel;
use daidalos_model::document::{BodyId, Document, MeshBody, StepId};
use daidalos_model::expr::Unit;

use super::detect::ImportFormat;
use super::error::ImportError;
use super::naming::{asset_name, content_hash};
use super::preview::{DetectedSize, ImportPreview, ItemInfo, Payload};
use super::store::AssetStore;
use crate::stl::{read_stl, stl_binary_bytes};

/// What goes into the document for one body.
enum Record {
  /// An `Imported` step reading the asset.
  Step,
  /// A mesh body.
  Mesh(MeshBody),
}

/// One embedded file and the record that refers to it.
struct Pending {
  label: String,
  asset: String,
  bytes: Vec<u8>,
  record: Record,
}

/// A body the import made.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedBody {
  /// The body in the document.
  pub body: BodyId,
  /// The `Imported` step of a solid (a mesh body has none).
  pub step: Option<StepId>,
  /// The name the body got (made unique).
  pub name: String,
  /// The embedded file (`imports/<asset>` in the project).
  pub asset: String,
  /// Counts, size and checks, in mm.
  pub info: ItemInfo,
}

/// What an import did.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportReport {
  /// The format.
  pub format: ImportFormat,
  /// The bodies in file order.
  pub bodies: Vec<ImportedBody>,
  /// Warnings (3MF extensions ignored, open meshes, unit doubts, ...).
  pub warnings: Vec<String>,
  /// The size of everything imported.
  pub detected: DetectedSize,
}

fn kernel_error(error: impl std::fmt::Display) -> ImportError {
  ImportError::Kernel(error.to_string())
}

impl ImportPreview {
  fn step_pending(&self) -> Result<Vec<Pending>, ImportError> {
    let Payload::Step { solids, original } = &self.payload else {
      return Ok(Vec::new());
    };
    let factor = self.unit.factor();
    let many = solids.len() > 1;
    let datas: Vec<Vec<u8>> = if !many && factor == 1.0 {
      vec![original.clone()]
    } else {
      // The file made of each solid alone, scaled when the unit asks for it: the `Imported` step reads the asset as it
      // is. The lock is held for the kernel calls only.
      let kernel = Kernel::lock();
      let mut written = Vec::with_capacity(solids.len());
      for solid in solids {
        let shape = if factor == 1.0 {
          None
        } else {
          Some(kernel.scale(solid, [0.0; 3], factor).map_err(kernel_error)?)
        };
        let bytes = kernel
          .write_step_bytes(&[shape.as_ref().unwrap_or(solid)])
          .map_err(kernel_error)?;
        written.push(bytes);
      }
      written
    };
    Ok(
      datas
        .into_iter()
        .zip(&self.items)
        .map(|(bytes, item)| Pending {
          asset: asset_name(&self.label, content_hash(&bytes), "step"),
          label: item.name.clone(),
          bytes,
          record: Record::Step,
        })
        .collect(),
    )
  }

  fn mesh_pending(&self) -> Result<Vec<Pending>, ImportError> {
    let Payload::Meshes(meshes) = &self.payload else {
      return Ok(Vec::new());
    };
    // 3MF objects are already in mm; STL numbers are in the chosen unit.
    let unit = if self.unit_applies() { self.unit } else { Unit::Mm };
    let mut pending = Vec::with_capacity(meshes.len());
    for (mesh, item) in meshes.iter().zip(&self.items) {
      let bytes = stl_binary_bytes(mesh)?;
      // The record describes what the rebuild will read back from the embedded file.
      let stored = read_stl(&bytes)?;
      let hash = stored.content_hash();
      let asset = asset_name(&self.label, hash, "stl");
      let record = MeshBody {
        asset: asset.clone(),
        vertices: stored.vertex_count() as u64,
        triangles: stored.triangle_count() as u64,
        unit,
        hash,
      };
      pending.push(Pending {
        label: item.name.clone(),
        asset,
        bytes,
        record: Record::Mesh(record),
      });
    }
    Ok(pending)
  }

  fn pending(&self) -> Result<Vec<Pending>, ImportError> {
    let mut pending = self.step_pending()?;
    pending.extend(self.mesh_pending()?);
    Ok(pending)
  }

  /// Imports the file: one `Imported` step and body per STEP solid, one mesh body per STL file or 3MF object, each with
  /// its own embedded file in `store` (a name made of the file name and a hash of the content, so the same content
  /// never makes two files). STL and 3MF files are stored as binary STL (3MF objects in mm), STEP files as they
  /// are when they hold one solid and need no scaling, otherwise one STEP file per solid.
  ///
  /// Atomic for the document: on an error it is unchanged (it is replaced last, after the files are stored). The
  /// files are put into the store only after the document accepted every body; when one of them collides with a
  /// different file of the same name, the files stored before it stay as unused orphans, which is harmless. A document
  /// that is not committed (a refused or undone edit) leaves unused
  /// files behind, which saving drops (`AssetStore::for_document`). Use it inside `History::edit` so the import is one
  /// undo step.
  pub fn apply(&self, document: &mut Document, store: &AssetStore) -> Result<ImportReport, ImportError> {
    let pending = self.pending()?;
    for item in &pending {
      if store.holds(&item.asset, &item.bytes) == Some(false) {
        return Err(ImportError::AssetCollision(item.asset.clone()));
      }
    }
    let mut work = document.clone();
    let mut bodies = Vec::with_capacity(pending.len());
    for (item, info) in pending.iter().zip(self.items()) {
      bodies.push(add_to(&mut work, item, info)?);
    }
    // Files first, document last: a collision then leaves the document as it was.
    for item in pending {
      if !store.insert_if_absent_or_equal(&item.asset, item.bytes) {
        return Err(ImportError::AssetCollision(item.asset));
      }
    }
    *document = work;
    Ok(ImportReport {
      format: self.format,
      bodies,
      warnings: self.warnings(),
      detected: self.detected(),
    })
  }
}

fn add_to(document: &mut Document, item: &Pending, info: ItemInfo) -> Result<ImportedBody, ImportError> {
  let (step, body) = match &item.record {
    Record::Step => {
      let (step, body) = document.import_step_body(&item.label, item.asset.clone())?;
      (Some(step), body)
    }
    Record::Mesh(record) => (None, document.import_mesh_body(&item.label, record.clone())?),
  };
  let name = document.body(body).map(|body| body.name.clone()).unwrap_or_default();
  Ok(ImportedBody {
    body,
    step,
    name,
    asset: item.asset.clone(),
    info,
  })
}
