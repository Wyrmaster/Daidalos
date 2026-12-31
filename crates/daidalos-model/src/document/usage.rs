//! Which steps use a parameter, and the visibility of bodies.

use serde_json::Value;

use super::Document;
use super::error::{DocumentError, DocumentResult};
use super::ids::{BodyId, StepId};
use crate::expr::parse;

/// Keys whose string value is the tag of an enum, never an expression.
const TAGS: [&str; 2] = ["type", "kind"];

/// Collects every identifier of every string in `value` that parses as an expression.
fn collect_names(value: &Value, names: &mut std::collections::BTreeSet<String>) {
  match value {
    Value::String(text) => {
      if let Ok(tree) = parse(text) {
        names.extend(tree.names());
      }
    }
    Value::Array(items) => items.iter().for_each(|item| collect_names(item, names)),
    Value::Object(fields) => {
      for (key, field) in fields {
        if !TAGS.contains(&key.as_str()) {
          collect_names(field, names);
        }
      }
    }
    _ => {}
  }
}

impl Document {
  /// The steps whose expressions mention the parameter `name`, in timeline order. The expression strings of a step are
  /// found in its stored form and read with the expression parser, so field names (`diameter`, `depth`, `size`) never
  /// count, only identifiers in expressions. A string that is no expression (a key such as `f12`) can name a parameter
  /// of that name by chance; the answer errs towards "used".
  pub fn parameter_users(&self, name: &str) -> Vec<StepId> {
    self
      .timeline()
      .iter()
      .filter(|step| {
        let mut names = std::collections::BTreeSet::new();
        if let Ok(value) = serde_json::to_value(&step.kind) {
          collect_names(&value, &mut names);
        }
        names.contains(name)
      })
      .map(|step| step.id)
      .collect()
  }

  /// Shows or hides a body (stored in the document, so it is saved and exports follow it). Doing it twice changes
  /// nothing.
  pub fn set_body_visible(&mut self, id: BodyId, visible: bool) -> DocumentResult<()> {
    let body = self
      .bodies
      .iter_mut()
      .find(|body| body.id == id)
      .ok_or(DocumentError::UnknownBody(id))?;
    body.visible = visible;
    Ok(())
  }

  /// Whether `other` is this document except for which bodies are shown: a dialog made from this document is still
  /// valid for `other` (showing or hiding a body changes nothing a step refers to).
  pub fn same_except_visibility(&self, other: &Document) -> bool {
    let mut copy = other.clone();
    for body in self.bodies() {
      if copy.set_body_visible(body.id, body.visible).is_err() {
        return false;
      }
    }
    *self == copy
  }

  /// Renames a parameter and keeps its place in the list. Expressions that use the old name are not changed (see
  /// [`Document::parameter_users`]; the caller decides what to do about them). Atomic.
  pub fn rename_parameter(&mut self, old: &str, new: &str) -> DocumentResult<()> {
    let index = self
      .parameters
      .iter()
      .position(|parameter| parameter.name == old)
      .ok_or_else(|| DocumentError::UnknownParameter(old.to_string()))?;
    if old != new && self.parameters.iter().any(|parameter| parameter.name == new) {
      return Err(DocumentError::DuplicateName(new.to_string()));
    }
    let mut renamed = self.parameters[index].clone();
    renamed.name = new.to_string();
    let removed = self.parameters.remove(index);
    match self.set_parameter(renamed) {
      Ok(()) => {
        if let Some(moved) = self.parameters.pop() {
          self.parameters.insert(index, moved);
        }
        Ok(())
      }
      Err(error) => {
        self.parameters.insert(index, removed);
        Err(error)
      }
    }
  }
}
