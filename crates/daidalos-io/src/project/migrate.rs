//! Migration of older files: a registry of steps from version n to n + 1, applied to the JSON of the whole file
//! before it is turned into a document.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use daidalos_model::document::{DocumentError, DocumentResult, MAX_JSON_BYTES};
use serde_json::Value;

/// One migration: the JSON of a file of version n in, the JSON of version n + 1 out. The framework sets
/// `format_version` afterwards; the step changes only what the new version needs. A message is shown as the reason.
pub type MigrationStep = fn(Value) -> Result<Value, String>;

/// The migrations this program knows, keyed by the version they start from.
#[derive(Debug, Clone, Default)]
pub struct Migrations {
  steps: BTreeMap<u64, MigrationStep>,
}

impl Migrations {
  /// The migrations of this program. Format version 1 is the first one, so there are none yet; add each with
  /// [`Migrations::with`] when `FORMAT_VERSION` is raised.
  pub fn standard() -> Self {
    Self::default()
  }

  /// A registry without steps (for tests and tools).
  pub fn new() -> Self {
    Self::default()
  }

  /// Registers the step that turns version `from` into `from + 1`.
  #[must_use]
  pub fn with(mut self, from: u64, step: MigrationStep) -> Self {
    self.steps.insert(from, step);
    self
  }

  /// Applies the steps `found`, `found + 1`, ... up to `target`. A gap in the chain is [`DocumentError::TooOld`].
  pub fn apply(&self, found: u64, target: u64, mut value: Value) -> DocumentResult<Value> {
    for version in found..target {
      let step = self.steps.get(&version).ok_or(DocumentError::TooOld { found })?;
      value = run(step, value).map_err(|message| {
        DocumentError::Corrupt(format!(
          "migration from version {version} to {} failed: {message}",
          version + 1
        ))
      })?;
      set_version(&mut value, version + 1);
    }
    Ok(value)
  }
}

fn set_version(value: &mut Value, version: u64) {
  if let Value::Object(fields) = value {
    fields.insert("format_version".into(), Value::from(version));
  }
}

/// The deepest nesting a step may leave behind (serde_json's own limit for reading).
const MAX_DEPTH: usize = 128;

/// Runs a step; a panic and a result that is too big or too deep are errors, so a step cannot be used to get around
/// the limits of the reader.
fn run(step: &MigrationStep, value: Value) -> Result<Value, String> {
  let out =
    catch_unwind(AssertUnwindSafe(|| step(value))).map_err(|_| "the step failed unexpectedly".to_string())??;
  check_shape(&out)?;
  Ok(out)
}

/// Checks depth and size without recursion.
fn check_shape(value: &Value) -> Result<(), String> {
  let mut stack = vec![(value, 1_usize)];
  let mut weight = 0_usize;
  while let Some((current, depth)) = stack.pop() {
    if depth > MAX_DEPTH {
      return Err("the result is nested too deeply".into());
    }
    weight += 8;
    match current {
      Value::String(text) => weight += text.len(),
      Value::Array(items) => stack.extend(items.iter().map(|item| (item, depth + 1))),
      Value::Object(fields) => {
        weight += fields.keys().map(String::len).sum::<usize>();
        stack.extend(fields.values().map(|item| (item, depth + 1)));
      }
      _ => {}
    }
    if weight > MAX_JSON_BYTES {
      return Err("the result is too large".into());
    }
  }
  Ok(())
}
