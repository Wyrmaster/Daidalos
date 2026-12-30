//! The document: parameters, the timeline of steps and the bodies.
//!
//! A [`Document`] is plain data. Steps are shared (`Arc`), so cloning a document for undo or for a rebuild snapshot
//! costs one pointer per step; an edit replaces the one changed step. Everything that enters through serde or the
//! edit methods is validated, so a document in memory always satisfies the rules of [`Document::validate`].

mod body;
mod builder;
mod error;
mod expression;
mod feature;
mod format;
mod group;
mod groups;
mod ids;
mod imports;
mod names;
mod reference;
mod references;
mod step;
mod step_bodies;
mod timeline;
mod usage;
mod validate;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub use body::{Body, BodyKind, MeshBody};
pub use builder::DocumentBuilder;
pub use error::{DocumentError, DocumentResult};
pub use expression::Expression;
pub use feature::*;
pub use format::{FORMAT_VERSION, MAX_JSON_BYTES, from_json, from_json_with, peek_version, to_json};
pub use group::{Group, GroupEntry, GroupItem, GroupKind};
pub use groups::MAX_GROUPS;
pub use ids::{BodyId, GroupId, StepId};
pub use names::{MAX_ASSET_CHARS, MAX_NAME_CHARS, check_asset_name, check_name, unique_name};
pub use reference::{
  AxisRef, EdgeRef, FaceRef, GeometryHint, GeometryKind, OriginAxis, OriginPlane, PathRef, PlaneRef, ProfileRef,
};
pub use references::{Collector, References, StepNeed, StepPayload};
pub use step::{DELETED_BODY_DEPENDENCY, DELETED_DEPENDENCY, Step, StepKind, StepState, StepVisitor};
pub use step_bodies::unique_bodies;
pub use validate::MAX_ERROR_MESSAGE_CHARS;

use crate::parameters::{Parameter, ParameterTable};
use names::same_name;

/// The most steps a document holds.
pub const MAX_STEPS: usize = 10_000;
/// The most bodies a document holds.
pub const MAX_BODIES: usize = 10_000;
/// The most parameters a document holds.
pub const MAX_PARAMETERS: usize = 5_000;
/// The most references (and list entries) one step may hold.
pub const MAX_REFERENCES_PER_STEP: usize = 10_000;
/// The longest comment of a parameter in characters.
pub const MAX_COMMENT_CHARS: usize = 1_000;

/// The id after `current`; ids stay below `u64::MAX` so a loaded counter can never overflow.
fn next_id(current: u64, what: &'static str) -> DocumentResult<u64> {
  current
    .checked_add(1)
    .filter(|next| *next < u64::MAX)
    .ok_or(DocumentError::BadId { what, id: current })
}

/// The stored fields of a document; deserializing goes through here and then through validation.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDocument {
  parameters: Vec<Parameter>,
  timeline: Vec<Arc<Step>>,
  bodies: Vec<Body>,
  next_step_id: u64,
  next_body_id: u64,
  #[serde(default)]
  rollback: Option<StepId>,
  #[serde(default)]
  groups: Vec<Group>,
  #[serde(default = "first_group_id")]
  next_group_id: u64,
}

fn first_group_id() -> u64 {
  1
}

fn is_first_group_id(id: &u64) -> bool {
  *id == 1
}

impl TryFrom<RawDocument> for Document {
  type Error = DocumentError;

  fn try_from(raw: RawDocument) -> DocumentResult<Self> {
    let document = Document {
      parameters: raw.parameters,
      timeline: raw.timeline,
      bodies: raw.bodies,
      next_step_id: raw.next_step_id,
      next_body_id: raw.next_body_id,
      rollback: raw.rollback,
      groups: raw.groups,
      next_group_id: raw.next_group_id,
    };
    document.validate()?;
    Ok(document)
  }
}

/// A modelling document. Lists keep their order (the order of the timeline is the order of the model; parameters and
/// bodies keep the order the user made them in), so the stored form is stable and diffs stay small.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawDocument")]
pub struct Document {
  parameters: Vec<Parameter>,
  timeline: Vec<Arc<Step>>,
  bodies: Vec<Body>,
  next_step_id: u64,
  next_body_id: u64,
  rollback: Option<StepId>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  groups: Vec<Group>,
  #[serde(default = "first_group_id", skip_serializing_if = "is_first_group_id")]
  next_group_id: u64,
}

impl Default for Document {
  fn default() -> Self {
    Self::new()
  }
}

impl Document {
  /// An empty document.
  pub fn new() -> Self {
    Self {
      parameters: Vec::new(),
      timeline: Vec::new(),
      bodies: Vec::new(),
      next_step_id: 1,
      next_body_id: 1,
      rollback: None,
      groups: Vec::new(),
      next_group_id: 1,
    }
  }

  /// The parameters in the order they were defined.
  pub fn parameters(&self) -> &[Parameter] {
    &self.parameters
  }

  /// The timeline; the steps are shared with every clone of the document.
  pub fn timeline(&self) -> &[Arc<Step>] {
    &self.timeline
  }

  /// The bodies in the order they were created.
  pub fn bodies(&self) -> &[Body] {
    &self.bodies
  }

  /// The position of a step in the timeline.
  pub fn step_index(&self, id: StepId) -> Option<usize> {
    self.timeline.iter().position(|step| step.id == id)
  }

  /// A step by id.
  pub fn step(&self, id: StepId) -> Option<&Arc<Step>> {
    self.timeline.iter().find(|step| step.id == id)
  }

  /// A body by id.
  pub fn body(&self, id: BodyId) -> Option<&Body> {
    self.bodies.iter().find(|body| body.id == id)
  }

  /// The parameters with their values.
  pub fn parameter_table(&self) -> ParameterTable {
    ParameterTable::from_parameters(&self.parameters)
  }

  /// Adds a parameter or replaces the one with the same name. Refused for a bad name, an expression that is too
  /// long, a syntax error or a cycle; the document stays as it was.
  pub fn set_parameter(&mut self, parameter: Parameter) -> DocumentResult<()> {
    validate::check_parameter(&parameter)?;
    let existing = self.parameters.iter().position(|other| other.name == parameter.name);
    if existing.is_none() && self.parameters.len() >= MAX_PARAMETERS {
      return Err(DocumentError::TooMany {
        what: "parameters",
        limit: MAX_PARAMETERS,
      });
    }
    self
      .parameter_table()
      .set(parameter.clone())
      .map_err(|error| DocumentError::InvalidParameter {
        name: parameter.name.clone(),
        error,
      })?;
    match existing {
      Some(index) => self.parameters[index] = parameter,
      None => self.parameters.push(parameter),
    }
    Ok(())
  }

  /// Replaces all parameters at once, in the given order. Refused (the document stays as it was) for a bad name, a repeated
  /// name, an expression that is too long, too many parameters or a cycle; the final list is checked as a whole, so the
  /// order of the entries does not matter (a parameter may use one that comes later in the list).
  pub fn set_parameters(&mut self, parameters: Vec<Parameter>) -> DocumentResult<()> {
    if parameters.len() > MAX_PARAMETERS {
      return Err(DocumentError::TooMany {
        what: "parameters",
        limit: MAX_PARAMETERS,
      });
    }
    validate::check_parameters(&parameters)?;
    self.parameters = parameters;
    Ok(())
  }

  /// Removes a parameter. Expressions that use it fail when they are evaluated.
  pub fn remove_parameter(&mut self, name: &str) -> DocumentResult<Parameter> {
    let index = self
      .parameters
      .iter()
      .position(|parameter| parameter.name == name)
      .ok_or_else(|| DocumentError::UnknownParameter(name.to_string()))?;
    Ok(self.parameters.remove(index))
  }

  /// Adds a step at the current position: at the end of the timeline, or right after the rollback marker while the
  /// model is rolled back (the marker then moves to the new step, so it counts). Without a name it is called after
  /// its kind (`Extrude`, `Extrude 2`, ...). The references of the step must point to earlier steps and existing
  /// bodies. On an error nothing changes.
  pub fn add_step(&mut self, name: Option<String>, kind: StepKind) -> DocumentResult<StepId> {
    let marker = self.rollback.and_then(|marker| self.step_index(marker));
    match marker {
      Some(index) => {
        let id = self.insert_step(index + 1, name, kind)?;
        self.rollback = Some(id);
        Ok(id)
      }
      None => self.insert_step(self.timeline.len(), name, kind),
    }
  }

  /// Inserts a step before position `index` (at most the length of the timeline). The rollback marker stays on its
  /// step.
  pub fn insert_step(&mut self, index: usize, name: Option<String>, kind: StepKind) -> DocumentResult<StepId> {
    if self.timeline.len() >= MAX_STEPS {
      return Err(DocumentError::TooMany {
        what: "steps",
        limit: MAX_STEPS,
      });
    }
    let name = match name {
      Some(name) => self.checked_step_name(name, None)?,
      None => unique_name(kind.default_name(), self.timeline.iter().map(|step| step.name.as_str())),
    };
    let step = Step {
      id: StepId(self.next_step_id),
      name,
      state: StepState::Ok,
      kind,
    };
    let next = next_id(self.next_step_id, "step")?;
    let index = index.min(self.timeline.len());
    let earlier: BTreeMap<StepId, &StepKind> = self.timeline[..index].iter().map(|s| (s.id, &s.kind)).collect();
    validate::check_step(&step, &earlier, &validate::body_creators(&self.bodies), true)?;
    self.next_step_id = next;
    let id = step.id;
    self.timeline.insert(index, Arc::new(step));
    Ok(id)
  }

  /// Appends an imported STEP solid together with the body it makes; both or neither.
  pub fn add_imported_step(&mut self, name: Option<String>, asset: String) -> DocumentResult<(StepId, BodyId)> {
    self.add_imported(name, "Body", asset)
  }

  /// The shared part of [`Document::add_imported_step`] and [`Document::import_step_body`]: the body is named
  /// `body_label` (made unique), the step `name` or `Imported`.
  fn add_imported(
    &mut self,
    name: Option<String>,
    body_label: &str,
    asset: String,
  ) -> DocumentResult<(StepId, BodyId)> {
    if self.bodies.len() >= MAX_BODIES {
      return Err(DocumentError::TooMany {
        what: "bodies",
        limit: MAX_BODIES,
      });
    }
    check_name(body_label)?;
    let next = next_id(self.next_body_id, "body")?;
    let body = BodyId(self.next_body_id);
    let step = StepId(self.next_step_id);
    let body_name = unique_name(body_label, self.bodies.iter().map(|body| body.name.as_str()));
    self.bodies.push(Body {
      id: body,
      name: body_name,
      kind: BodyKind::Solid { created_by: step },
      visible: true,
    });
    let kind = StepKind::Imported(ImportedStep { asset, body });
    match self.add_step(name, kind) {
      Ok(id) => {
        self.next_body_id = next;
        Ok((id, body))
      }
      Err(error) => {
        self.bodies.pop();
        Err(error)
      }
    }
  }

  /// Sets or clears the rollback marker: the last step that counts.
  pub fn set_rollback(&mut self, marker: Option<StepId>) -> DocumentResult<()> {
    if let Some(step) = marker
      && self.step_index(step).is_none()
    {
      return Err(DocumentError::UnknownStep(step));
    }
    self.rollback = marker;
    Ok(())
  }

  /// The rollback marker: the last step that counts, or `None` for the end of the timeline.
  pub fn rollback(&self) -> Option<StepId> {
    self.rollback
  }

  /// Renames a step; the name must be valid and unused.
  pub fn rename_step(&mut self, id: StepId, name: String) -> DocumentResult<()> {
    let name = self.checked_step_name(name, Some(id))?;
    self.edit_step(id, |step| step.name = name)
  }

  /// Sets the state of a step.
  pub fn set_step_state(&mut self, id: StepId, state: StepState) -> DocumentResult<()> {
    self.edit_step(id, |step| step.state = state)
  }

  /// Changes one step; the other steps stay shared with earlier clones (copy on write for just this one). The
  /// result is checked like a new step (id unchanged, valid unique name, references, sketch) and so are the references
  /// of the steps after it; when a check fails the step is put back and the error returned.
  pub fn edit_step(&mut self, id: StepId, change: impl FnOnce(&mut Step)) -> DocumentResult<()> {
    let index = self.step_index(id).ok_or(DocumentError::UnknownStep(id))?;
    let old = Arc::clone(&self.timeline[index]);
    change(Arc::make_mut(&mut self.timeline[index]));
    if let Err(error) = self.recheck_from(index, id) {
      self.timeline[index] = old;
      return Err(error);
    }
    Ok(())
  }

  fn recheck_from(&self, index: usize, id: StepId) -> DocumentResult<()> {
    let step = &self.timeline[index];
    if step.id != id {
      return Err(DocumentError::BadId {
        what: "step",
        id: step.id.0,
      });
    }
    check_name(&step.name)?;
    if self
      .timeline
      .iter()
      .enumerate()
      .any(|(i, other)| i != index && same_name(&other.name, &step.name))
    {
      return Err(DocumentError::DuplicateName(step.name.clone()));
    }
    let bodies = validate::body_creators(&self.bodies);
    let mut earlier = BTreeMap::new();
    for (position, other) in self.timeline.iter().enumerate() {
      if position >= index {
        validate::check_step(other, &earlier, &bodies, position == index)?;
      }
      earlier.insert(other.id, &other.kind);
    }
    Ok(())
  }

  fn checked_step_name(&self, name: String, own: Option<StepId>) -> DocumentResult<String> {
    check_name(&name)?;
    let taken = self
      .timeline
      .iter()
      .any(|step| Some(step.id) != own && same_name(&step.name, &name));
    if taken {
      Err(DocumentError::DuplicateName(name))
    } else {
      Ok(name)
    }
  }

  /// Adds a body record. Without a name it is called `Body`, `Body 2`, ...
  pub fn add_body(&mut self, name: Option<String>, kind: BodyKind) -> DocumentResult<BodyId> {
    if self.bodies.len() >= MAX_BODIES {
      return Err(DocumentError::TooMany {
        what: "bodies",
        limit: MAX_BODIES,
      });
    }
    if let BodyKind::Solid { created_by } = &kind
      && self.step_index(*created_by).is_none()
    {
      return Err(DocumentError::UnknownStep(*created_by));
    }
    let name = match name {
      Some(name) => self.checked_body_name(name, None)?,
      None => unique_name("Body", self.bodies.iter().map(|body| body.name.as_str())),
    };
    let next = next_id(self.next_body_id, "body")?;
    let id = BodyId(self.next_body_id);
    self.next_body_id = next;
    self.bodies.push(Body {
      id,
      name,
      kind,
      visible: true,
    });
    Ok(id)
  }

  /// Renames a body; the name must be valid and unused.
  pub fn rename_body(&mut self, id: BodyId, name: String) -> DocumentResult<()> {
    let name = self.checked_body_name(name, Some(id))?;
    let body = self
      .bodies
      .iter_mut()
      .find(|body| body.id == id)
      .ok_or(DocumentError::UnknownBody(id))?;
    body.name = name;
    Ok(())
  }

  fn checked_body_name(&self, name: String, own: Option<BodyId>) -> DocumentResult<String> {
    check_name(&name)?;
    let taken = self
      .bodies
      .iter()
      .any(|body| Some(body.id) != own && same_name(&body.name, &name));
    if taken {
      Err(DocumentError::DuplicateName(name))
    } else {
      Ok(name)
    }
  }
}
