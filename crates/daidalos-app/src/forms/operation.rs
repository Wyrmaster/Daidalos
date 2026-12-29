//! What extrude, revolve, sweep and loft share (pure): the operation (new body, join, cut, intersect) with its target
//! body, and adding or replacing the step together with the body record it makes.

use daidalos_model::document::{BodyKind, Document, DocumentError, Operation, StepId, StepKind};

use super::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use crate::session::{EditError, EditResult};

pub const OPERATION: &str = "operation";
pub const TARGET: &str = "target";

/// The entries of the operation choice, in the order of `Operation`'s variants.
pub const OPERATIONS: [&str; 4] = ["New body", "Join", "Cut", "Intersect"];
pub const NEW_BODY: usize = 0;

/// The two fields: the operation and the body it works on.
pub fn fields() -> [FieldDesc; 2] {
  [
    FieldDesc {
      id: OPERATION,
      label: "Operation",
      hint: "",
      kind: FieldKind::Choice(OPERATIONS.to_vec()),
      range: None,
    },
    FieldDesc {
      id: TARGET,
      label: "Target body",
      hint: "The body to join, cut or intersect",
      kind: FieldKind::Reference {
        kind: RefKind::Body,
        multiple: false,
      },
      range: None,
    },
  ]
}

/// The values of a new step: a new body.
pub fn set_defaults(values: &mut FormValues) {
  values.set(OPERATION, FieldValue::Choice(NEW_BODY));
  values.set(TARGET, FieldValue::Refs(Vec::new()));
}

pub fn operation_index(operation: &Operation) -> usize {
  match operation {
    Operation::NewBody => 0,
    Operation::Join { .. } => 1,
    Operation::Cut { .. } => 2,
    Operation::Intersect { .. } => 3,
  }
}

fn target_of(operation: &Operation) -> Option<daidalos_model::document::BodyId> {
  match operation {
    Operation::NewBody => None,
    Operation::Join { target } | Operation::Cut { target } | Operation::Intersect { target } => Some(*target),
  }
}

/// The values of an existing step's operation.
pub fn load(values: &mut FormValues, operation: &Operation) {
  values.set(OPERATION, FieldValue::Choice(operation_index(operation)));
  let target = target_of(operation).map(RefValue::Body).into_iter().collect();
  values.set(TARGET, FieldValue::Refs(target));
}

/// Whether a field is shown: the target body only when the operation needs one.
pub fn is_visible(field: &str, values: &FormValues) -> bool {
  field != TARGET || values.choice(OPERATION) != NEW_BODY
}

/// The operation the form's values describe.
pub fn from_values(values: &FormValues) -> Result<Operation, FormProblem> {
  let index = values.choice(OPERATION);
  if index == NEW_BODY {
    return Ok(Operation::NewBody);
  }
  let Some(RefValue::Body(target)) = values.refs(TARGET).first() else {
    return Err(FormProblem::on(TARGET, "Select the body to work on."));
  };
  let target = *target;
  Ok(match index {
    1 => Operation::Join { target },
    2 => Operation::Cut { target },
    _ => Operation::Intersect { target },
  })
}

/// The operation of a feature step that has one (extrude, revolve, sweep, loft).
fn operation_in(kind: &StepKind) -> Option<&Operation> {
  match kind {
    StepKind::Extrude(step) => Some(&step.operation),
    StepKind::Revolve(step) => Some(&step.operation),
    StepKind::Sweep(step) => Some(&step.operation),
    StepKind::Loft(step) => Some(&step.operation),
    _ => None,
  }
}

fn makes_body(kind: &StepKind) -> bool {
  operation_in(kind) == Some(&Operation::NewBody)
}

/// Adds the step and, for a new body, the record of the body it makes.
pub fn add(document: &mut Document, kind: StepKind) -> EditResult<StepId> {
  let new_body = makes_body(&kind);
  let id = document.add_step(None, kind).map_err(EditError::from)?;
  if new_body {
    document
      .add_body(None, BodyKind::Solid { created_by: id })
      .map_err(EditError::from)?;
  }
  Ok(id)
}

/// Replaces the step's inputs. Changing between "New body" and Join, Cut or Intersect adds or removes the body record,
/// all in this one edit (a body that a later step uses cannot be given up).
pub fn replace(document: &mut Document, id: StepId, kind: StepKind) -> EditResult<()> {
  let was_new_body = document.step(id).is_some_and(|step| makes_body(&step.kind));
  let is_new_body = makes_body(&kind);
  document
    .edit_step(id, |step| step.kind = kind)
    .map_err(|error: DocumentError| EditError::from(error))?;
  match (was_new_body, is_new_body) {
    (true, false) => document
      .remove_bodies_created_by(id)
      .map(|_| ())
      .map_err(|error| in_use(document, &error)),
    (false, true) => document
      .add_body(None, BodyKind::Solid { created_by: id })
      .map(|_| ())
      .map_err(EditError::from),
    _ => Ok(()),
  }
}

/// The message when the body of a feature cannot be given up.
pub(super) fn in_use(document: &Document, error: &DocumentError) -> EditError {
  let DocumentError::BodyInUse { body, user } = error else {
    return EditError::from(error.clone());
  };
  let body = document
    .body(*body)
    .map_or_else(|| body.to_string(), |found| found.name.clone());
  let user = document
    .step(*user)
    .map_or_else(|| user.to_string(), |found| found.name.clone());
  EditError(format!(
    "The body '{body}' is used by '{user}'. Join, Cut or Intersect would remove it: delete or change '{user}' first."
  ))
}
