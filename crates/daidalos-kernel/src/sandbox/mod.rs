//! Reading STEP files from untrusted bytes in a child process (T-26b).
//!
//! OpenCascade's STEP reader crashes with SIGSEGV on some damaged files (a null `DIRECTION` entity in
//! `StepToGeom::MakeDirection`), which no C++ `catch` can stop. The bytes therefore go to the `daidalos-stepworker`
//! program, which reads them, checks every solid and writes them back as a clean STEP file. The worker runs with
//! limits (memory, processor time, wall-clock time, output size, no core dump, own process group, cleared
//! environment). Whatever happens to it, the caller gets a [`KernelError`](crate::KernelError).

#[cfg(not(target_os = "linux"))]
compile_error!(
  "the STEP sandbox needs Linux (prlimit, process groups); port limits.rs and run.rs before building elsewhere"
);

mod config;
mod limits;
mod locate;
mod run;
mod status;
#[cfg(feature = "test-support")]
mod testing;

pub use config::{WORKER_ENV, WORKER_PROGRAM, WorkerConfig};
pub use locate::worker_candidates;
#[cfg(feature = "test-support")]
pub use testing::ensure_test_worker;

use std::sync::atomic::AtomicBool;

use crate::error::KernelResult;

/// The clean STEP file the worker wrote for an untrusted input. It can only be made by the sandbox, and
/// [`Kernel::shapes_from_reply`](crate::Kernel::shapes_from_reply) turns it into shapes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepReply {
  bytes: Vec<u8>,
}

impl StepReply {
  /// The STEP text written by the worker.
  pub fn as_bytes(&self) -> &[u8] {
    &self.bytes
  }
}

/// Runs the worker on `bytes` (a STEP file) and returns its reply. This does not take the kernel lock, so it can run
/// while another thread holds it; the reply is converted under the lock with
/// [`Kernel::shapes_from_reply`](crate::Kernel::shapes_from_reply), or in one call with
/// [`Kernel::read_step_sandboxed`](crate::Kernel::read_step_sandboxed).
///
/// The size and header of the input are checked first, so an obviously wrong file never starts a process.
pub fn sandboxed_step_reply(bytes: &[u8], config: &WorkerConfig) -> KernelResult<StepReply> {
  reply_with_cancel(bytes, config, None)
}

/// Like [`sandboxed_step_reply`]; when `cancel` becomes true the worker is killed within a few milliseconds and the
/// call returns an error.
pub fn sandboxed_step_reply_cancellable(
  bytes: &[u8],
  config: &WorkerConfig,
  cancel: &AtomicBool,
) -> KernelResult<StepReply> {
  reply_with_cancel(bytes, config, Some(cancel))
}

fn reply_with_cancel(bytes: &[u8], config: &WorkerConfig, cancel: Option<&AtomicBool>) -> KernelResult<StepReply> {
  crate::step::check_input(bytes)?;
  let program = config.resolve_program()?;
  let reply = run::run_worker(&program, config, bytes, cancel)?;
  Ok(StepReply { bytes: reply })
}
