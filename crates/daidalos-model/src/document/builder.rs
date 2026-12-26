//! Bulk construction: many steps added in O(1) each and validated once.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::names::name_key;
use super::{
  Body, BodyId, BodyKind, Document, DocumentError, DocumentResult, MAX_BODIES, MAX_STEPS, Step, StepId, StepKind,
  StepState, next_id,
};
use crate::parameters::Parameter;

/// Names are made unique with a counter per base name, so the n-th unnamed step costs O(1), not O(n) like
/// [`Document::add_step`].
#[derive(Default)]
struct Names {
  taken: HashSet<String>,
  next: HashMap<String, usize>,
}

impl Names {
  fn of_existing<'a>(names: impl Iterator<Item = &'a str>) -> Self {
    Self {
      taken: names.map(name_key).collect(),
      next: HashMap::new(),
    }
  }

  /// `base`, else `base 2`, `base 3`, ...
  fn unique(&mut self, base: &str) -> String {
    let counter = self.next.entry(base.to_string()).or_insert(1);
    loop {
      let candidate = if *counter == 1 {
        base.to_string()
      } else {
        format!("{base} {counter}")
      };
      *counter += 1;
      if self.taken.insert(name_key(&candidate)) {
        return candidate;
      }
    }
  }

  /// A name the caller chose; duplicates are found when the document is validated.
  fn claim(&mut self, name: String) -> String {
    self.taken.insert(name_key(&name));
    name
  }
}

/// Builds a document from many parts without checking each one: ids are handed out at once (so later steps can
/// refer to earlier ones), and [`DocumentBuilder::build`] validates everything a single time. Use it to create or
/// extend a large document (import, benchmarks, tests); interactive edits go through the `Document` methods.
pub struct DocumentBuilder {
  document: Document,
  steps: Names,
  bodies: Names,
}

impl Document {
  /// A builder for a new document.
  pub fn builder() -> DocumentBuilder {
    Document::new().into_builder()
  }

  /// A builder that appends to this document.
  pub fn into_builder(self) -> DocumentBuilder {
    DocumentBuilder {
      steps: Names::of_existing(self.timeline.iter().map(|step| step.name.as_str())),
      bodies: Names::of_existing(self.bodies.iter().map(|body| body.name.as_str())),
      document: self,
    }
  }

  /// A document made of the given parameters, steps (name and kind) and bodies in one go, validated once. Steps
  /// get the ids 1, 2, ... in order, so `created_by` of a solid body and the references of a step can name them.
  pub fn from_steps(
    parameters: Vec<Parameter>,
    steps: Vec<(Option<String>, StepKind)>,
    bodies: Vec<(Option<String>, BodyKind)>,
  ) -> DocumentResult<Document> {
    let mut builder = Document::builder();
    parameters
      .into_iter()
      .for_each(|parameter| builder.parameter(parameter));
    for (name, kind) in steps {
      builder.step(name, kind)?;
    }
    for (name, kind) in bodies {
      builder.body(name, kind)?;
    }
    builder.build()
  }
}

impl DocumentBuilder {
  /// Adds a parameter, or replaces the one with the same name (O(parameters) per call).
  pub fn parameter(&mut self, parameter: Parameter) {
    match self
      .document
      .parameters
      .iter_mut()
      .find(|other| other.name == parameter.name)
    {
      Some(existing) => *existing = parameter,
      None => self.document.parameters.push(parameter),
    }
  }

  /// Appends a step and returns its id (refused above [`MAX_STEPS`]); a missing name becomes the default name of the kind, made unique.
  pub fn step(&mut self, name: Option<String>, kind: StepKind) -> DocumentResult<StepId> {
    if self.document.timeline.len() >= MAX_STEPS {
      return Err(DocumentError::TooMany {
        what: "steps",
        limit: MAX_STEPS,
      });
    }
    let next = next_id(self.document.next_step_id, "step")?;
    let name = match name {
      Some(name) => self.steps.claim(name),
      None => self.steps.unique(kind.default_name()),
    };
    let id = StepId(self.document.next_step_id);
    self.document.next_step_id = next;
    self.document.timeline.push(Arc::new(Step {
      id,
      name,
      state: StepState::Ok,
      kind,
    }));
    Ok(id)
  }

  /// Appends a body record and returns its id; a missing name becomes `Body`, `Body 2`, ...
  pub fn body(&mut self, name: Option<String>, kind: BodyKind) -> DocumentResult<BodyId> {
    if self.document.bodies.len() >= MAX_BODIES {
      return Err(DocumentError::TooMany {
        what: "bodies",
        limit: MAX_BODIES,
      });
    }
    let next = next_id(self.document.next_body_id, "body")?;
    let name = match name {
      Some(name) => self.bodies.claim(name),
      None => self.bodies.unique("Body"),
    };
    let id = BodyId(self.document.next_body_id);
    self.document.next_body_id = next;
    self.document.bodies.push(Body {
      id,
      name,
      kind,
      visible: true,
    });
    Ok(id)
  }

  /// The document so far, validated (O(n) per call: do not call it in a loop); the builder stays usable. Needed when later steps refer to faces that only a
  /// rebuild of the earlier steps can name.
  pub fn snapshot(&self) -> DocumentResult<Document> {
    self.document.validate()?;
    Ok(self.document.clone())
  }

  /// Validates everything once (limits, names, references, sketches) and returns the document.
  pub fn build(self) -> DocumentResult<Document> {
    self.document.validate()?;
    Ok(self.document)
  }
}
