//! Errors of the document model.

use super::ids::{BodyId, GroupId, StepId};
use crate::expr::ExprError;

/// Why a document or an edit of it was refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DocumentError {
  /// A name is empty, padded, too long or has control characters.
  #[error("invalid name '{name}': {reason}")]
  InvalidName {
    /// The name.
    name: String,
    /// What is wrong with it.
    reason: &'static str,
  },
  /// A name is already in use.
  #[error("the name '{0}' is already in use")]
  DuplicateName(String),
  /// A limit on counts was exceeded.
  #[error("a document holds at most {limit} {what}")]
  TooMany {
    /// What is limited.
    what: &'static str,
    /// The limit.
    limit: usize,
  },
  /// An id was used twice or is not below the counter.
  #[error("{what} id {id} is not valid")]
  BadId {
    /// What kind of id.
    what: &'static str,
    /// The id.
    id: u64,
  },
  /// A step is not in the document.
  #[error("there is no step {0}")]
  UnknownStep(StepId),
  /// A step cannot move there because of the steps it depends on or the steps that depend on it.
  #[error("step {step} cannot move there: {message}")]
  MoveBlocked {
    /// The step that was to move.
    step: StepId,
    /// Which step blocks it and why.
    message: String,
  },
  /// A position in the timeline does not exist.
  #[error("position {index} is outside the timeline of {len} steps")]
  BadPosition {
    /// The position asked for.
    index: usize,
    /// The number of steps.
    len: usize,
  },
  /// A body is not in the document.
  #[error("there is no body {0}")]
  UnknownBody(BodyId),
  /// A solid cannot be removed on its own because the step that made it would be left without it.
  #[error("body {body} was made by step {step}; delete that step instead")]
  BodyNotRemovable {
    /// The body.
    body: BodyId,
    /// The step that made it.
    step: StepId,
  },
  /// A body cannot be removed because a later step uses it.
  #[error("body {body} is used by step {user}")]
  BodyInUse {
    /// The body.
    body: BodyId,
    /// A step that uses it.
    user: StepId,
  },
  /// A group is not in the document.
  #[error("there is no group {0}")]
  UnknownGroup(GroupId),
  /// The groups break a rule (a cycle, the wrong kind, an item in two groups, a member that does not exist).
  #[error("the groups are not valid: {0}")]
  BadGroup(String),
  /// A parameter is not in the document.
  #[error("there is no parameter '{0}'")]
  UnknownParameter(String),
  /// A step refers to something that does not exist, comes later, or is of the wrong kind.
  #[error("step {step} has a bad reference: {message}")]
  BadReference {
    /// The step.
    step: StepId,
    /// What is wrong.
    message: String,
  },
  /// A sketch does not load.
  #[error("step {step} holds an invalid sketch: {message}")]
  InvalidSketch {
    /// The step.
    step: StepId,
    /// What is wrong.
    message: String,
  },
  /// A parameter has a bad name, expression or a cycle.
  #[error("parameter '{name}': {error}")]
  InvalidParameter {
    /// The parameter.
    name: String,
    /// What is wrong.
    error: ExprError,
  },
  /// The text is not a valid document.
  #[error("the document is damaged: {0}")]
  Corrupt(String),
  /// The text is larger than the reader accepts.
  #[error("the document is larger than {0} bytes")]
  TooLarge(usize),
  /// The file was written by a newer version of the program.
  #[error("the file has format version {found}, this program reads up to version {supported}; update the program")]
  TooNew {
    /// The version in the file.
    found: u64,
    /// The newest version this program reads.
    supported: u32,
  },
  /// The file is older and no migration is available.
  #[error("the file has format version {found}, which this program cannot migrate")]
  TooOld {
    /// The version in the file.
    found: u64,
  },
}

/// Result of document operations.
pub type DocumentResult<T> = Result<T, DocumentError>;
