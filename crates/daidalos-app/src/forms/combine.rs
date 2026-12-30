//! The Combine dialog (AC-4.6): the target body, the tool bodies (several), join, cut or intersect, and whether the tools
//! are kept as bodies.

use daidalos_model::document::{BooleanOp, CombineStep, Document, StepKind};

use super::candidates;
use super::editor::StepEditor;
use super::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues, RefKind, RefValue};

pub const TARGET: &str = "target";
pub const TOOLS: &str = "tools";
pub const OPERATION: &str = "operation";
pub const KEEP: &str = "keep";

const OPERATIONS: [&str; 3] = ["Join", "Cut", "Intersect"];
const BOOLEANS: [BooleanOp; 3] = [BooleanOp::Join, BooleanOp::Cut, BooleanOp::Intersect];

/// The dialog; `operation` is what the Operation field starts with (the Join, Cut and Intersect buttons).
#[derive(Clone, Copy, Debug)]
pub struct CombineEditor {
  pub operation: BooleanOp,
}

impl CombineEditor {
  pub fn new(operation: BooleanOp) -> Self {
    Self { operation }
  }
}

impl Default for CombineEditor {
  fn default() -> Self {
    Self::new(BooleanOp::Join)
  }
}

fn bodies_of(values: &FormValues, field: &str) -> Vec<daidalos_model::document::BodyId> {
  values
    .refs(field)
    .iter()
    .filter_map(|value| match value {
      RefValue::Body(id) => Some(*id),
      _ => None,
    })
    .collect()
}

impl StepEditor for CombineEditor {
  fn title(&self) -> &'static str {
    "Combine"
  }

  fn icon(&self) -> &'static str {
    "daidalos-combine-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    vec![
      FieldDesc {
        id: TARGET,
        label: "Target body",
        hint: "The body that is kept and changed",
        kind: FieldKind::Reference {
          kind: RefKind::Body,
          multiple: false,
        },
        range: None,
      },
      FieldDesc {
        id: TOOLS,
        label: "Tool bodies",
        hint: "The bodies that are joined, cut away or intersected",
        kind: FieldKind::Reference {
          kind: RefKind::Body,
          multiple: true,
        },
        range: None,
      },
      FieldDesc {
        id: OPERATION,
        label: "Operation",
        hint: "",
        kind: FieldKind::Choice(OPERATIONS.to_vec()),
        range: None,
      },
      FieldDesc {
        id: KEEP,
        label: "Keep tools",
        hint: "The tool bodies stay as bodies of their own",
        kind: FieldKind::Bool,
        range: None,
      },
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(TARGET, FieldValue::Refs(Vec::new()));
    values.set(TOOLS, FieldValue::Refs(Vec::new()));
    let preset = BOOLEANS.iter().position(|known| *known == self.operation).unwrap_or(0);
    values.set(OPERATION, FieldValue::Choice(preset));
    values.set(KEEP, FieldValue::Bool(false));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Combine(step) = kind else {
      return Err("This step is not a combine.".to_string());
    };
    let mut values = self.defaults(document);
    values.set(TARGET, FieldValue::Refs(vec![RefValue::Body(step.target)]));
    let tools = step.tools.iter().copied().map(RefValue::Body).collect();
    values.set(TOOLS, FieldValue::Refs(tools));
    let operation = BOOLEANS.iter().position(|known| *known == step.operation).unwrap_or(0);
    values.set(OPERATION, FieldValue::Choice(operation));
    values.set(KEEP, FieldValue::Bool(step.keep_tools));
    Ok(values)
  }

  fn hint(&self, field: &str, values: &FormValues, _: &Document) -> Option<String> {
    if field != KEEP {
      return None;
    }
    Some(
      if values.flag(KEEP) {
        "The tool bodies stay as bodies of their own"
      } else {
        "The tool bodies are used up and disappear"
      }
      .to_string(),
    )
  }

  /// The tools are the bodies that are not the target, and the target is not one of the tools.
  fn candidates(
    &self,
    field: &str,
    kind: RefKind,
    values: &FormValues,
    document: &Document,
  ) -> Vec<(String, RefValue)> {
    if kind != RefKind::Body {
      return Vec::new();
    }
    let other = if field == TOOLS { TARGET } else { TOOLS };
    let taken = bodies_of(values, other);
    candidates::bodies(document)
      .into_iter()
      .filter(|(_, value)| !matches!(value, RefValue::Body(id) if taken.contains(id)))
      .collect()
  }

  fn validate(&self, values: &FormValues, _: &Document) -> Vec<FormProblem> {
    let target = bodies_of(values, TARGET);
    let tools = bodies_of(values, TOOLS);
    match target.first() {
      Some(target) if tools.contains(target) => {
        vec![FormProblem::on(TOOLS, "The target body cannot also be a tool.")]
      }
      _ => Vec::new(),
    }
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let Some(&target) = bodies_of(values, TARGET).first() else {
      return Err(FormProblem::on(TARGET, "Select the target body."));
    };
    let tools = bodies_of(values, TOOLS);
    if tools.is_empty() {
      return Err(FormProblem::on(TOOLS, "Select at least one tool body."));
    }
    Ok(StepKind::Combine(CombineStep {
      target,
      tools,
      operation: BOOLEANS[values.choice(OPERATION).min(BOOLEANS.len() - 1)],
      keep_tools: values.flag(KEEP),
    }))
  }
}
