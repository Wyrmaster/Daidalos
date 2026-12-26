//! Progress and cancel for long exports.

use std::sync::atomic::{AtomicBool, Ordering};

use super::error::ExportError;

/// What the export is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportStage {
  /// Making triangles of a solid.
  Tessellate,
  /// Writing the file.
  Write,
}

/// One progress message: `current` of `total` items of the stage, and the body concerned (empty when none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportProgress {
  /// The stage.
  pub stage: ExportStage,
  /// How many items are done before this one (0 at the first message).
  pub current: usize,
  /// How many items the stage has.
  pub total: usize,
  /// The name of the body being worked on.
  pub name: String,
}

/// Cancel flag and progress callback of an export, both optional. The kernel lock is never held while the callback
/// runs, and the flag is read between bodies, so a cancel takes effect after the body being tessellated.
#[derive(Default)]
pub struct ExportHooks<'a> {
  /// Set from another thread to stop the export.
  pub cancel: Option<&'a AtomicBool>,
  /// Called before every body and before writing.
  pub progress: Option<&'a mut dyn FnMut(&ExportProgress)>,
}

impl ExportHooks<'_> {
  /// No cancel, no progress.
  pub fn none() -> Self {
    Self::default()
  }

  pub(super) fn is_cancelled(&self) -> bool {
    self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
  }

  pub(super) fn check(&self) -> Result<(), ExportError> {
    if self.is_cancelled() {
      Err(ExportError::Cancelled)
    } else {
      Ok(())
    }
  }

  pub(super) fn report(&mut self, stage: ExportStage, current: usize, total: usize, name: &str) {
    if let Some(progress) = self.progress.as_mut() {
      progress(&ExportProgress {
        stage,
        current,
        total,
        name: name.to_string(),
      });
    }
  }
}
