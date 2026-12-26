//! Why a step failed.

use std::fmt::Display;

/// The result of working on one step.
pub type StepResult<T> = Result<T, StepError>;

/// A step failed with a message for the user, or the rebuild was cancelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepError {
  /// The step cannot be built; the text is shown on the timeline item.
  Failed(String),
  /// The caller cancelled the rebuild; the step is not at fault.
  Cancelled,
}

impl StepError {
  /// A failure with this message.
  pub fn failed(message: impl Into<String>) -> Self {
    Self::Failed(message.into())
  }

  /// Puts `context` before the message (`distance: 'x': unknown name`).
  pub fn context(self, context: &str) -> Self {
    match self {
      Self::Failed(message) => Self::Failed(format!("{context}: {message}")),
      Self::Cancelled => Self::Cancelled,
    }
  }
}

impl<E: ErrorSource> From<E> for StepError {
  fn from(error: E) -> Self {
    Self::Failed(error.to_string())
  }
}

/// The errors that become a [`StepError::Failed`] by their text. A marker trait, so `?` works on them without a
/// blanket conversion that would also catch `StepError` itself.
pub trait ErrorSource: Display {}

impl ErrorSource for daidalos_kernel::KernelError {}
impl ErrorSource for daidalos_sketch::SketchError {}
impl ErrorSource for crate::naming::NamingError {}
impl ErrorSource for crate::expr::ExprError {}
impl ErrorSource for std::string::String {}
