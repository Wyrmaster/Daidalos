//! Importing into the document (T-25): STEP solids as `Imported` steps, STL and 3MF files as mesh bodies, removing
//! bodies again, and the list of embedded files the document needs.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::Document;
use super::body::{BodyKind, MeshBody};
use super::error::{DocumentError, DocumentResult};
use super::feature::ImportedStep;
use super::ids::{BodyId, StepId};
use super::names::{check_asset_name, check_name, unique_name};
use super::step::{DELETED_BODY_DEPENDENCY, StepKind, StepState};
use super::{MAX_NAME_CHARS, Step};
use crate::expr::Dimension;

/// The start of the name of the step an imported STEP file makes.
const IMPORT_PREFIX: &str = "Import ";

impl Document {
  /// Imports one STEP solid: an `Imported` step reading the embedded file `asset`, and the body it makes. The body is
  /// called `label` and the step `Import <label>`, both made unique (`Bracket 2`). Both or neither are added. The
  /// label must be a valid name of at most `MAX_NAME_CHARS - 7` characters.
  pub fn import_step_body(&mut self, label: &str, asset: String) -> DocumentResult<(StepId, BodyId)> {
    check_name(label)?;
    check_asset_name(&asset)?;
    let step_name = unique_name(
      &format!("{IMPORT_PREFIX}{label}"),
      self.timeline.iter().map(|step| step.name.as_str()),
    );
    if step_name.chars().count() > MAX_NAME_CHARS {
      return Err(DocumentError::InvalidName {
        name: step_name.chars().take(MAX_NAME_CHARS).collect(),
        reason: "it is too long",
      });
    }
    self.add_imported(Some(step_name), label, asset)
  }

  /// Imports an STL or 3MF mesh as a body (it has no step of its own). The record names the embedded file and its
  /// counts, unit and hash; the body is called `label`, made unique. The unit must be a length.
  pub fn import_mesh_body(&mut self, label: &str, mesh: MeshBody) -> DocumentResult<BodyId> {
    check_name(label)?;
    check_asset_name(&mesh.asset)?;
    if mesh.unit.dimension() != Dimension::LENGTH {
      return Err(DocumentError::Corrupt("a mesh body needs a unit of length".into()));
    }
    let name = unique_name(label, self.bodies.iter().map(|body| body.name.as_str()));
    self.add_body(Some(name), BodyKind::Mesh { mesh })
  }

  /// The steps that use a body (move, scale, combine, features...), in timeline order. A solid's creator is not a
  /// user of it.
  pub fn body_users(&self, id: BodyId) -> Vec<StepId> {
    self
      .timeline
      .iter()
      .filter(|step| step.kind.references().bodies.contains(&id))
      .map(|step| step.id)
      .collect()
  }

  /// Removes a body. An imported mesh is removed on its own; the steps that use it (move, scale) stay and are
  /// flagged like in [`Document::delete_step`] (`Error("depends on deleted body 'Name'")`; a suppressed or already
  /// flagged one keeps its state), and are all returned. The body of an `Imported` step goes together with its step
  /// (`delete_step`, which flags the dependents). A solid made by any other step is refused, because its step would
  /// be left without it: delete the step instead. Atomic.
  pub fn remove_body(&mut self, id: BodyId) -> DocumentResult<Vec<StepId>> {
    let body = self.body(id).ok_or(DocumentError::UnknownBody(id))?;
    match &body.kind {
      BodyKind::Solid { created_by } => {
        let creator = *created_by;
        match self.step(creator).map(|step| &step.kind) {
          Some(StepKind::Imported(_)) => self.delete_step(creator),
          _ => Err(DocumentError::BodyNotRemovable {
            body: id,
            step: creator,
          }),
        }
      }
      BodyKind::Mesh { .. } => {
        let users = self.body_users(id);
        let message = format!("{DELETED_BODY_DEPENDENCY} '{}'", body.name);
        self.bodies.retain(|body| body.id != id);
        self.prune_groups();
        flag(&mut self.timeline, &users, &message);
        Ok(users)
      }
    }
  }

  /// The names of the embedded files the document needs: those of `Imported` steps and of mesh bodies. Everything
  /// else in the project's asset store is an orphan that is dropped at save.
  pub fn referenced_assets(&self) -> BTreeSet<&str> {
    let steps = self.timeline.iter().filter_map(|step| match &step.kind {
      StepKind::Imported(ImportedStep { asset, .. }) => Some(asset.as_str()),
      _ => None,
    });
    let meshes = self.bodies.iter().filter_map(|body| match &body.kind {
      BodyKind::Mesh { mesh } => Some(mesh.asset.as_str()),
      BodyKind::Solid { .. } => None,
    });
    steps.chain(meshes).collect()
  }
}

/// Flags the steps in `users` unless they are suppressed or flagged already.
fn flag(timeline: &mut [Arc<Step>], users: &[StepId], message: &str) {
  for step in timeline.iter_mut().filter(|step| users.contains(&step.id)) {
    if !step.state.may_have_dangling_references() {
      Arc::make_mut(step).state = StepState::Error(message.to_string());
    }
  }
}
