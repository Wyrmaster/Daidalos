//! The edits of a session: what a rename or a delete is allowed to do and what it says when it refuses.

use daidalos_model::document::{BodyKind, Document, DocumentError, StepId, StepKind};
use daidalos_model::parameters::is_valid_parameter_name;

use super::view::RowKey;

/// Why an edit was refused, in words for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditError(pub String);

impl std::fmt::Display for EditError {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(&self.0)
  }
}

impl std::error::Error for EditError {}

impl From<DocumentError> for EditError {
  fn from(error: DocumentError) -> Self {
    Self(error.to_string())
  }
}

pub type EditResult<T> = Result<T, EditError>;

/// What deleting a row would do, for the confirmation dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletePlan {
  /// What goes: `Step 'Base'`, `Body 'Block'`, `Parameter 'width'`.
  pub what: String,
  /// Names of the steps (or parameters) that depend on it and will be flagged or fail.
  pub dependents: Vec<String>,
  /// Further consequences (`the body 'Bracket' goes with it`).
  pub notes: Vec<String>,
}

fn step_name(document: &Document, id: StepId) -> String {
  document
    .step(id)
    .map_or_else(|| format!("step {id}"), |step| step.name.clone())
}

fn step_names(document: &Document, ids: &[StepId]) -> Vec<String> {
  ids.iter().map(|id| step_name(document, *id)).collect()
}

/// The step that makes a body (none for a mesh body).
pub fn creator_of(document: &Document, key: &RowKey) -> Option<StepId> {
  match key {
    RowKey::Step(id) => Some(*id),
    RowKey::Body(id) => match document.body(*id)?.kind {
      BodyKind::Solid { created_by } => Some(created_by),
      BodyKind::Mesh { .. } => None,
    },
    _ => None,
  }
}

/// What deleting `key` does; `None` when it cannot be deleted.
pub fn delete_plan(document: &Document, key: &RowKey) -> Option<DeletePlan> {
  match key {
    RowKey::Group(_) => None,
    RowKey::UserGroup(id) => group_plan(document, *id),
    RowKey::Parameter(name) => {
      let dependents = document.parameter_table().dependents(name);
      Some(DeletePlan {
        what: format!("Parameter '{name}'"),
        dependents,
        notes: vec!["Expressions that use it fail until they are changed.".into()],
      })
    }
    RowKey::Step(id) => step_plan(document, *id, Vec::new()),
    RowKey::Body(id) => body_plan(document, *id),
  }
}

fn group_plan(document: &Document, id: daidalos_model::document::GroupId) -> Option<DeletePlan> {
  let group = document.group(id)?;
  Some(DeletePlan {
    what: format!("Group '{}'", group.name),
    dependents: Vec::new(),
    notes: vec!["Everything in it moves to the group above; nothing inside is deleted.".into()],
  })
}

fn step_plan(document: &Document, id: StepId, mut notes: Vec<String>) -> Option<DeletePlan> {
  let step = document.step(id)?;
  let made: Vec<&str> = document
    .bodies()
    .iter()
    .filter(|body| matches!(body.kind, BodyKind::Solid { created_by } if created_by == id))
    .map(|body| body.name.as_str())
    .collect();
  if !made.is_empty() {
    notes.push(format!("The body '{}' made by it goes with it.", made.join("', '")));
  }
  Some(DeletePlan {
    what: format!("Step '{}'", step.name),
    dependents: step_names(document, &document.dependents(id).ok()?),
    notes,
  })
}

fn body_plan(document: &Document, id: daidalos_model::document::BodyId) -> Option<DeletePlan> {
  let body = document.body(id)?;
  match body.kind {
    BodyKind::Solid { created_by } => {
      let note = format!(
        "A body is deleted with the step that made it, '{}'.",
        step_name(document, created_by)
      );
      step_plan(document, created_by, vec![note])
    }
    BodyKind::Mesh { .. } => Some(DeletePlan {
      what: format!("Body '{}'", body.name),
      dependents: step_names(document, &document.body_users(id)),
      notes: Vec::new(),
    }),
  }
}

/// Deletes what `key` stands for; returns the names of the steps that were flagged.
pub fn delete(document: &mut Document, key: &RowKey) -> EditResult<Vec<String>> {
  match key {
    RowKey::Group(_) => Err(EditError("A section cannot be deleted.".into())),
    RowKey::UserGroup(id) => {
      document.delete_group(*id)?;
      Ok(Vec::new())
    }
    RowKey::Parameter(name) => {
      let dependents = document.parameter_table().dependents(name);
      document.remove_parameter(name)?;
      Ok(dependents)
    }
    RowKey::Step(id) => {
      let flagged = document.delete_step(*id)?;
      Ok(step_names(document, &flagged))
    }
    RowKey::Body(id) => delete_body(document, *id),
  }
}

fn delete_body(document: &mut Document, id: daidalos_model::document::BodyId) -> EditResult<Vec<String>> {
  let creator = creator_of(document, &RowKey::Body(id));
  let flagged = match creator {
    Some(step) => document.delete_step(step)?,
    None => document.remove_body(id)?,
  };
  Ok(step_names(document, &flagged))
}

/// Renames what `key` stands for.
pub fn rename(document: &mut Document, key: &RowKey, name: &str) -> EditResult<()> {
  match key {
    RowKey::Group(_) => Err(EditError("A section cannot be renamed.".into())),
    RowKey::UserGroup(id) => Ok(document.rename_group(*id, name.to_string())?),
    RowKey::Body(id) => Ok(document.rename_body(*id, name.to_string())?),
    RowKey::Step(id) => Ok(document.rename_step(*id, name.to_string())?),
    RowKey::Parameter(old) => rename_parameter(document, old, name),
  }
}

/// Names of the steps whose expressions use the parameter (read with the expression parser by the model).
fn parameter_users(document: &Document, name: &str) -> Vec<String> {
  document
    .parameter_users(name)
    .into_iter()
    .map(|id| step_name(document, id))
    .collect()
}

pub fn check_parameter_rename(document: &Document, old: &str, new: &str) -> EditResult<()> {
  if !is_valid_parameter_name(new) {
    return Err(EditError(format!(
      "'{new}' is not a valid parameter name: letters, digits and '_', not starting with a digit, not a unit or function"
    )));
  }
  if new != old && document.parameters().iter().any(|parameter| parameter.name == new) {
    return Err(EditError(format!("the name '{new}' is already in use")));
  }
  let dependents = document.parameter_table().dependents(old);
  if !dependents.is_empty() {
    return Err(EditError(format!("'{old}' is used by {}", dependents.join(", "))));
  }
  let users = parameter_users(document, old);
  if users.is_empty() {
    return Ok(());
  }
  Err(EditError(format!(
    "'{old}' is used by {}; renaming a parameter that is in use needs the references updated",
    users.join(", ")
  )))
}

fn rename_parameter(document: &mut Document, old: &str, new: &str) -> EditResult<()> {
  if old == new {
    return Ok(());
  }
  check_parameter_rename(document, old, new)?;
  Ok(document.rename_parameter(old, new)?)
}

/// Whether two documents give the same rebuild: the timeline, the parameters, the rollback marker and the bodies (but not
/// whether a body is shown) are equal; groups never matter. An undo or redo between such documents needs no rebuild.
pub fn same_build_input(a: &Document, b: &Document) -> bool {
  let same_bodies = a.bodies().len() == b.bodies().len()
    && a
      .bodies()
      .iter()
      .zip(b.bodies())
      .all(|(x, y)| x.id == y.id && x.name == y.name && x.kind == y.kind);
  same_bodies && a.timeline() == b.timeline() && a.parameters() == b.parameters() && a.rollback() == b.rollback()
}

/// The kinds of step the browser lists besides bodies and parameters.
pub fn is_sketch(kind: &StepKind) -> bool {
  matches!(kind, StepKind::Sketch(_))
}

pub fn is_construction(kind: &StepKind) -> bool {
  matches!(kind, StepKind::ConstructionPlane(_) | StepKind::ConstructionAxis(_))
}

#[cfg(test)]
mod tests {
  use daidalos_model::parameters::Parameter;

  use super::*;

  #[test]
  fn a_parameter_without_users_is_renamed() {
    let mut document = Document::new();
    let parameter = |name: &str, expression: &str| Parameter {
      name: name.into(),
      expression: expression.into(),
      unit: daidalos_model::expr::Unit::Mm,
      comment: String::new(),
    };
    document.set_parameter(parameter("width", "10 mm")).unwrap();
    document.set_parameter(parameter("depth", "width * 2")).unwrap();
    let error = rename(&mut document, &RowKey::Parameter("width".into()), "w").unwrap_err();
    assert!(error.0.contains("used by depth"), "{error}");
    let names = |document: &Document| -> Vec<String> { document.parameters().iter().map(|p| p.name.clone()).collect() };
    assert_eq!(names(&document), ["width", "depth"]);
    rename(&mut document, &RowKey::Parameter("depth".into()), "d").unwrap();
    assert_eq!(names(&document), ["width", "d"], "the place in the list is kept");
    assert!(rename(&mut document, &RowKey::Parameter("d".into()), "1x").is_err());
    assert!(rename(&mut document, &RowKey::Parameter("d".into()), "width").is_err());
  }

  #[test]
  fn groups_and_visibility_do_not_change_the_rebuild_but_names_and_steps_do() {
    let model = crate::viewport::demo::build_demo("block").unwrap();
    let base = Document::clone(model.document());
    let body = base.bodies()[0].id;
    let mut grouped = base.clone();
    let group = grouped
      .create_group("g".into(), daidalos_model::document::GroupKind::Bodies, None)
      .unwrap();
    grouped
      .move_item(daidalos_model::document::GroupItem::Body(body), Some(group), None)
      .unwrap();
    grouped.set_body_visible(body, false).unwrap();
    assert!(same_build_input(&base, &grouped));
    let mut renamed = base.clone();
    renamed.rename_body(body, "Other".into()).unwrap();
    assert!(!same_build_input(&base, &renamed));
    let mut suppressed = base.clone();
    let step = suppressed.timeline()[1].id;
    suppressed.set_suppressed(step, true).unwrap();
    assert!(!same_build_input(&base, &suppressed));
  }
}
