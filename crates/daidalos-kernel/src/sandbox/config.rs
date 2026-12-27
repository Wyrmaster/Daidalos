//! Settings of the STEP worker process.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use super::locate;
use crate::error::{KernelError, KernelResult};
use crate::step::MAX_STEP_FILE_BYTES;

/// Name of the worker program (looked up next to the application, see [`worker_candidates`](super::worker_candidates)).
pub const WORKER_PROGRAM: &str = "daidalos-stepworker";
/// Environment variable that names the worker program by absolute path (tests, Flatpak); an explicit
/// `WorkerConfig::program` wins.
pub const WORKER_ENV: &str = "DAIDALOS_STEP_WORKER";

/// How the STEP worker is found and limited. `WorkerConfig::default()` is what the packaged application uses.
#[derive(Debug, Clone)]
pub struct WorkerConfig {
  /// The worker program as an absolute path; `None` searches (see [`worker_candidates`](super::worker_candidates)).
  pub program: Option<PathBuf>,
  /// Development setup: also look one folder above the executable (cargo test binaries) and in `PATH`. Off in the
  /// packaged application, so that nothing a user can plant in `PATH` is ever started.
  pub dev: bool,
  /// Arguments for the program (the real worker takes none; tests use them with other programs).
  pub args: Vec<OsString>,
  /// Wall-clock limit; the worker is killed when it takes longer. Default 60 s.
  pub timeout: Duration,
  /// Address-space limit (`RLIMIT_AS`) of the worker in bytes. Default 4 GiB.
  pub memory_limit_bytes: u64,
  /// Processor-time limit (`RLIMIT_CPU`) of the worker in whole seconds. Default 60.
  pub cpu_limit_seconds: u64,
  /// Largest reply accepted in bytes; a bigger one kills the worker. Default [`MAX_STEP_FILE_BYTES`].
  pub max_output_bytes: u64,
  /// Folder in which the private per-run folder (mode 0700, the worker's `TMPDIR`, removed after every run) is made;
  /// `None` is the system temp folder.
  pub temp_root: Option<PathBuf>,
  /// Extra environment variables for the worker. The environment is otherwise cleared except for
  /// `LD_LIBRARY_PATH` (the loader and OpenCascade need it); `TMPDIR` is always the private run folder.
  pub env: Vec<(OsString, OsString)>,
}

impl Default for WorkerConfig {
  fn default() -> Self {
    Self {
      program: None,
      dev: false,
      args: Vec::new(),
      timeout: Duration::from_secs(60),
      memory_limit_bytes: 4 * 1024 * 1024 * 1024,
      cpu_limit_seconds: 60,
      max_output_bytes: MAX_STEP_FILE_BYTES,
      temp_root: None,
      env: Vec::new(),
    }
  }
}

impl WorkerConfig {
  /// The program to start: the configured one (absolute), else the first usable candidate.
  pub(super) fn resolve_program(&self) -> KernelResult<PathBuf> {
    match &self.program {
      Some(program) if program.is_absolute() => Ok(program.clone()),
      Some(program) => Err(KernelError::new(format!(
        "the STEP worker path {} is not absolute",
        program.display()
      ))),
      None => locate::find_worker(self.dev),
    }
  }
}
