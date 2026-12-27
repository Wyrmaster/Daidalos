//! Support for the tests of crates that read STEP files through the sandbox.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use super::config::WORKER_PROGRAM;
use crate::error::{KernelError, KernelResult};

static BUILT: OnceLock<Result<PathBuf, String>> = OnceLock::new();

/// The worker built by [`ensure_test_worker`], if that ran in this process.
pub(super) fn test_worker() -> Option<PathBuf> {
  BUILT.get().and_then(|built| built.as_ref().ok().cloned())
}

/// Builds the worker program (`cargo build -p daidalos-stepworker`, same profile and target folder as the running
/// test) and makes the default [`WorkerConfig`](super::WorkerConfig) use it. `cargo test -p <crate>` builds only the
/// crate under test, and the test binary does not always sit next to the worker, so tests of crates that read STEP
/// files call this first. A no-op build when the worker is current. Only the `dev` and `release` profiles are
/// handled (`--release` is passed when debug assertions are off); a custom profile builds the wrong one. Not for
/// production code (cargo feature `test-support`).
pub fn ensure_test_worker() -> KernelResult<()> {
  BUILT
    .get_or_init(build_worker)
    .as_ref()
    .map(|_| ())
    .map_err(KernelError::new)
}

fn build_worker() -> Result<PathBuf, String> {
  let cargo = std::env::var_os("CARGO").map_or_else(|| PathBuf::from("cargo"), PathBuf::from);
  let mut command = Command::new(cargo);
  command
    .args([
      "build",
      "--package",
      WORKER_PROGRAM,
      "--message-format=json-render-diagnostics",
    ])
    .current_dir(env!("CARGO_MANIFEST_DIR"))
    .stderr(Stdio::inherit());
  if !cfg!(debug_assertions) {
    command.arg("--release");
  }
  let output = command
    .output()
    .map_err(|error| format!("cannot run cargo to build {WORKER_PROGRAM}: {error}"))?;
  if !output.status.success() {
    return Err(format!("building {WORKER_PROGRAM} failed ({})", output.status));
  }
  executable_in(&String::from_utf8_lossy(&output.stdout))
    .ok_or_else(|| format!("cargo did not report where it built {WORKER_PROGRAM}"))
}

/// The `executable` of the worker in cargo's JSON messages (a path without escape sequences).
fn executable_in(messages: &str) -> Option<PathBuf> {
  const KEY: &str = "\"executable\":\"";
  messages
    .lines()
    .filter(|line| line.contains(&format!("/{WORKER_PROGRAM}\"")))
    .find_map(|line| {
      let rest = &line[line.find(KEY)? + KEY.len()..];
      let path = &rest[..rest.find('"')?];
      (!path.contains('\\')).then(|| PathBuf::from(path))
    })
}
