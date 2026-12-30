//! Validation of whole documents and of single steps.

use std::collections::{BTreeMap, BTreeSet};

use daidalos_sketch::Sketch;

use super::body::{Body, BodyKind};
use super::error::{DocumentError, DocumentResult};
use super::feature::SketchStep;
use super::ids::{BodyId, StepId};
use super::names::{check_asset_name, check_name, name_key};
use super::references::{References, StepNeed};
use super::step::{Step, StepKind, StepState};
use super::{Document, MAX_BODIES, MAX_COMMENT_CHARS, MAX_PARAMETERS, MAX_REFERENCES_PER_STEP, MAX_STEPS};
use crate::expr::{Dimension, ExprError, ExprErrorKind, MAX_EXPR_CHARS};
use crate::parameters::{Parameter, ParameterTable, is_valid_parameter_name};

/// The steps before the one being checked, by id.
pub(super) type Earlier<'a> = BTreeMap<StepId, &'a StepKind>;

/// The bodies of a document: id to the step that created it (`None` for imported meshes).
pub(super) type BodyCreators = BTreeMap<BodyId, Option<StepId>>;

/// The longest error message a step state may hold, in characters.
pub const MAX_ERROR_MESSAGE_CHARS: usize = 2_000;

pub(super) fn body_creators(bodies: &[Body]) -> BodyCreators {
  bodies
    .iter()
    .map(|body| {
      let creator = match &body.kind {
        BodyKind::Solid { created_by } => Some(*created_by),
        BodyKind::Mesh { .. } => None,
      };
      (body.id, creator)
    })
    .collect()
}

fn too_many(what: &'static str, limit: usize) -> DocumentError {
  DocumentError::TooMany { what, limit }
}

impl Document {
  /// Checks every rule of a document: limits, ids, names, parameters (no cycles), references and sketches.
  pub fn validate(&self) -> DocumentResult<()> {
    self.check_counts()?;
    if self.next_step_id == u64::MAX || self.next_body_id == u64::MAX {
      return Err(DocumentError::BadId {
        what: "id counter",
        id: u64::MAX,
      });
    }
    check_parameters(&self.parameters)?;
    self.check_bodies()?;
    self.check_steps()?;
    self.check_links()?;
    match self.rollback {
      Some(marker) if self.step_index(marker).is_none() => Err(DocumentError::UnknownStep(marker)),
      _ => Ok(()),
    }
  }

  fn check_counts(&self) -> DocumentResult<()> {
    if self.timeline.len() > MAX_STEPS {
      return Err(too_many("steps", MAX_STEPS));
    }
    if self.bodies.len() > MAX_BODIES {
      return Err(too_many("bodies", MAX_BODIES));
    }
    if self.parameters.len() > MAX_PARAMETERS {
      return Err(too_many("parameters", MAX_PARAMETERS));
    }
    Ok(())
  }

  fn check_bodies(&self) -> DocumentResult<()> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for body in &self.bodies {
      if body.id.0 >= self.next_body_id || !ids.insert(body.id) {
        return Err(DocumentError::BadId {
          what: "body",
          id: body.id.0,
        });
      }
      check_name(&body.name)?;
      check_body_kind(&body.kind)?;
      if !names.insert(name_key(&body.name)) {
        return Err(DocumentError::DuplicateName(body.name.clone()));
      }
    }
    Ok(())
  }

  fn check_steps(&self) -> DocumentResult<()> {
    let bodies = body_creators(&self.bodies);
    let mut earlier = Earlier::new();
    let mut names = BTreeSet::new();
    for step in &self.timeline {
      if step.id.0 >= self.next_step_id || earlier.contains_key(&step.id) {
        return Err(DocumentError::BadId {
          what: "step",
          id: step.id.0,
        });
      }
      check_name(&step.name)?;
      if !names.insert(name_key(&step.name)) {
        return Err(DocumentError::DuplicateName(step.name.clone()));
      }
      check_step(step, &earlier, &bodies, true)?;
      earlier.insert(step.id, &step.kind);
    }
    Ok(())
  }

  fn check_links(&self) -> DocumentResult<()> {
    self.check_body_creators()?;
    self.check_groups()
  }

  fn check_body_creators(&self) -> DocumentResult<()> {
    for Body { kind, .. } in &self.bodies {
      if let BodyKind::Solid { created_by } = kind
        && self.step_index(*created_by).is_none()
      {
        return Err(DocumentError::UnknownStep(*created_by));
      }
    }
    Ok(())
  }
}

/// Checks the parameters as a list: names, lengths, unique names and no cycles.
pub(super) fn check_parameters(parameters: &[Parameter]) -> DocumentResult<()> {
  let mut seen = BTreeSet::new();
  for parameter in parameters {
    check_parameter(parameter)?;
    if !seen.insert(parameter.name.as_str()) {
      return Err(DocumentError::DuplicateName(parameter.name.clone()));
    }
  }
  let table = ParameterTable::from_parameters(parameters);
  for parameter in parameters {
    if let Some(Err(ExprError {
      kind: kind @ ExprErrorKind::Cycle(_),
      start,
      end,
    })) = table.value(&parameter.name).map(|value| value.map_err(Clone::clone))
    {
      return Err(DocumentError::InvalidParameter {
        name: parameter.name.clone(),
        error: ExprError { kind, start, end },
      });
    }
  }
  Ok(())
}

pub(super) fn check_parameter(parameter: &Parameter) -> DocumentResult<()> {
  let invalid = |kind: ExprErrorKind| DocumentError::InvalidParameter {
    name: parameter.name.chars().take(64).collect(),
    error: ExprError::new(kind, 0, 0),
  };
  if !is_valid_parameter_name(&parameter.name) {
    return Err(invalid(ExprErrorKind::UnknownName(parameter.name.clone())));
  }
  if parameter.expression.chars().take(MAX_EXPR_CHARS + 1).count() > MAX_EXPR_CHARS {
    return Err(invalid(ExprErrorKind::TooLong(MAX_EXPR_CHARS)));
  }
  if parameter.comment.chars().take(MAX_COMMENT_CHARS + 1).count() > MAX_COMMENT_CHARS {
    return Err(invalid(ExprErrorKind::TooLong(MAX_COMMENT_CHARS)));
  }
  Ok(())
}

fn check_body_kind(kind: &BodyKind) -> DocumentResult<()> {
  match kind {
    BodyKind::Solid { .. } => Ok(()),
    BodyKind::Mesh { mesh } => {
      check_asset_name(&mesh.asset)?;
      if mesh.unit.dimension() == Dimension::LENGTH {
        Ok(())
      } else {
        Err(DocumentError::Corrupt("a mesh body needs a unit of length".into()))
      }
    }
  }
}

/// Checks a step against the steps before it and the bodies that exist. `with_sketch` also loads the sketch (skipped
/// when only the references of a step that did not change are re-checked).
pub(super) fn check_step(
  step: &Step,
  earlier: &Earlier<'_>,
  bodies: &BodyCreators,
  with_sketch: bool,
) -> DocumentResult<()> {
  let references = step.kind.references();
  if references.count() > MAX_REFERENCES_PER_STEP {
    return Err(too_many("references in one step", MAX_REFERENCES_PER_STEP));
  }
  check_state(&step.state)?;
  if !step.state.may_have_dangling_references() {
    check_step_references(step, &references, earlier)?;
    check_body_references(step, &references, earlier, bodies)?;
  }
  check_produced_bodies(step, &references, bodies)?;
  match &step.kind {
    StepKind::Sketch(sketch) if with_sketch => check_sketch(step.id, sketch),
    StepKind::Imported(imported) => check_asset_name(&imported.asset),
    _ => Ok(()),
  }
}

/// Checks that the references of a step resolve, also for a step that is allowed to have dangling ones.
pub(super) fn check_references(step: &Step, earlier: &Earlier<'_>, bodies: &BodyCreators) -> DocumentResult<()> {
  let references = step.kind.references();
  check_step_references(step, &references, earlier)?;
  check_body_references(step, &references, earlier, bodies)?;
  check_produced_bodies(step, &references, bodies)
}

pub(super) fn check_state(state: &StepState) -> DocumentResult<()> {
  match state {
    StepState::Error(message)
      if message.chars().take(MAX_ERROR_MESSAGE_CHARS + 1).count() > MAX_ERROR_MESSAGE_CHARS =>
    {
      Err(too_many("characters in an error message", MAX_ERROR_MESSAGE_CHARS))
    }
    _ => Ok(()),
  }
}

fn bad_reference(step: &Step, message: String) -> DocumentError {
  DocumentError::BadReference { step: step.id, message }
}

fn check_step_references(step: &Step, references: &References, earlier: &Earlier<'_>) -> DocumentResult<()> {
  for (id, need) in &references.steps {
    let Some(kind) = earlier.get(id) else {
      return Err(bad_reference(
        step,
        format!("step {id} does not exist or does not come before this step"),
      ));
    };
    if !provides(kind, *need) {
      return Err(bad_reference(step, format!("step {id} is not a {need:?} step")));
    }
  }
  Ok(())
}

fn check_body_references(
  step: &Step,
  references: &References,
  earlier: &Earlier<'_>,
  bodies: &BodyCreators,
) -> DocumentResult<()> {
  for body in &references.bodies {
    match bodies.get(body) {
      None => return Err(bad_reference(step, format!("body {body} does not exist"))),
      Some(Some(creator)) if !earlier.contains_key(creator) => {
        return Err(bad_reference(
          step,
          format!("body {body} is created by step {creator}, which does not come before"),
        ));
      }
      Some(_) => {}
    }
  }
  Ok(())
}

/// A body a step makes itself must exist and name the step as its creator; no step is exempt from this.
fn check_produced_bodies(step: &Step, references: &References, bodies: &BodyCreators) -> DocumentResult<()> {
  match references
    .produces
    .iter()
    .find(|body| bodies.get(body) != Some(&Some(step.id)))
  {
    Some(body) => Err(bad_reference(
      step,
      format!("body {body} does not exist or was not created by this step"),
    )),
    None => Ok(()),
  }
}

fn provides(kind: &StepKind, need: StepNeed) -> bool {
  match need {
    StepNeed::Any => true,
    StepNeed::Feature => !matches!(
      kind,
      StepKind::Sketch(_) | StepKind::ConstructionPlane(_) | StepKind::ConstructionAxis(_)
    ),
    StepNeed::Sketch => matches!(kind, StepKind::Sketch(_)),
    StepNeed::Plane => matches!(kind, StepKind::ConstructionPlane(_)),
    StepNeed::Axis => matches!(kind, StepKind::ConstructionAxis(_)),
  }
}

fn check_sketch(step: StepId, sketch: &SketchStep) -> DocumentResult<()> {
  let invalid = |message: String| DocumentError::InvalidSketch { step, message };
  Sketch::from_data(&sketch.sketch).map_err(|error| invalid(error.to_string()))?;
  let mut seen = BTreeSet::new();
  for binding in &sketch.bindings {
    let is_constraint = sketch
      .sketch
      .constraints
      .get(binding.constraint)
      .is_some_and(Option::is_some);
    if !is_constraint || !seen.insert(binding.constraint) {
      return Err(invalid(format!(
        "binding of constraint {} is not valid",
        binding.constraint
      )));
    }
  }
  Ok(())
}
