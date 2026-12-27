//! Reading the embedded STEP files of imported steps in the worker process, before the kernel lock is taken.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use daidalos_kernel::{StepReply, WorkerConfig, sandboxed_step_reply_cancellable};

use super::assets::AssetSource;
use super::error::{StepError, StepResult};
use crate::document::{Step, StepKind};

/// How long the STEP worker may run in total during one rebuild; later imports fail when it is used up.
pub const WORKER_TIME_BUDGET: Duration = Duration::from_secs(120);

/// The worker's reply for an imported step, read while the kernel lock is free; `None` for any other step. `spent` is
/// the worker time of this rebuild so far and grows by what this call took. A cancel kills the worker.
pub fn prefetch(
  step: &Step,
  assets: Option<&dyn AssetSource>,
  cancel: &AtomicBool,
  spent: &Cell<Duration>,
) -> Option<StepResult<StepReply>> {
  let StepKind::Imported(imported) = &step.kind else {
    return None;
  };
  Some(fetch(&imported.asset, assets, cancel, spent))
}

fn fetch(
  asset: &str,
  assets: Option<&dyn AssetSource>,
  cancel: &AtomicBool,
  spent: &Cell<Duration>,
) -> StepResult<StepReply> {
  let source = assets.ok_or_else(|| StepError::failed("this project has no embedded files to import from"))?;
  let bytes = source
    .read(asset)
    .map_err(|message| StepError::failed(format!("cannot read '{asset}': {message}")))?;
  let left = WORKER_TIME_BUDGET.saturating_sub(spent.get());
  if left.is_zero() {
    return Err(StepError::failed(
      "the STEP time budget of this rebuild is exhausted; the file was not read",
    ));
  }
  let config = WorkerConfig::default();
  let config = WorkerConfig {
    timeout: config.timeout.min(left),
    ..config
  };
  let started = Instant::now();
  let reply = sandboxed_step_reply_cancellable(&bytes, &config, cancel);
  spent.set(spent.get() + started.elapsed());
  if cancel.load(Ordering::Relaxed) {
    return Err(StepError::Cancelled);
  }
  Ok(reply?)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn an_exhausted_budget_refuses_the_import_without_starting_the_worker() {
    struct Bytes;
    impl AssetSource for Bytes {
      fn read(&self, _name: &str) -> Result<Vec<u8>, String> {
        Ok(b"ISO-10303-21;".to_vec())
      }
    }
    let spent = Cell::new(WORKER_TIME_BUDGET);
    let result = fetch("a.step", Some(&Bytes), &AtomicBool::new(false), &spent);
    assert!(matches!(result, Err(StepError::Failed(message)) if message.contains("budget")));
  }
}
