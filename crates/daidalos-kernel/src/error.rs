//! Error type of the kernel.

use std::fmt;

/// An operation of the geometry kernel failed. Carries the readable message from OpenCascade or the shim.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct KernelError {
  message: String,
}

impl KernelError {
  pub(crate) fn new(message: impl fmt::Display) -> Self {
    Self {
      message: message.to_string(),
    }
  }

  /// The readable message, suitable for showing on a timeline item.
  pub fn message(&self) -> &str {
    &self.message
  }
}

impl From<cxx::Exception> for KernelError {
  fn from(exception: cxx::Exception) -> Self {
    Self::new(exception.what())
  }
}

/// Result of a kernel operation.
pub type KernelResult<T> = Result<T, KernelError>;
