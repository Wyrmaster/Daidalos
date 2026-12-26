//! The STEP of the rebuilt result stored in the project.

use daidalos_kernel::{Kernel, Shape};
use daidalos_model::document::Document;
use daidalos_model::rebuild::Model;

use super::error::ProjectError;

/// All solid bodies of the model, in document order, as one STEP file; `None` when the model has no body. Takes the
/// kernel lock, so do not call it while this thread holds a `Kernel` guard; use [`model_step_bytes_locked`] then.
pub fn model_step_bytes(document: &Document, model: &Model) -> Result<Option<Vec<u8>>, ProjectError> {
  model_step_bytes_locked(&Kernel::lock(), document, model)
}

/// Like [`model_step_bytes`] with a kernel guard the caller already holds.
pub fn model_step_bytes_locked(
  kernel: &Kernel,
  document: &Document,
  model: &Model,
) -> Result<Option<Vec<u8>>, ProjectError> {
  let shapes: Vec<&Shape> = document
    .bodies()
    .iter()
    .filter_map(|body| model.body(body.id))
    .map(|shape| &**shape)
    .collect();
  if shapes.is_empty() {
    return Ok(None);
  }
  kernel
    .write_step_bytes(&shapes)
    .map(Some)
    .map_err(|error| ProjectError::Step(error.to_string()))
}
