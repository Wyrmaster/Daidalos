//! Finding the worker program.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::config::{WORKER_ENV, WORKER_PROGRAM};
use crate::error::{KernelError, KernelResult};

/// The places searched for the worker, in order, absolute paths only (an empty or relative entry, which would mean
/// the current folder, is dropped): the `DAIDALOS_STEP_WORKER` variable, the folder of the running executable, the
/// `libexec` folder next to that folder (`<prefix>/bin/app` finds `<prefix>/libexec/daidalos-stepworker`) and, only
/// with `dev`, the folder above the executable (a cargo test binary lives in `target/<profile>/deps`, the worker in
/// `target/<profile>`) and every `PATH` folder.
pub fn worker_candidates(
  exe: Option<&Path>,
  env_override: Option<&OsStr>,
  path_var: Option<&OsStr>,
  dev: bool,
) -> Vec<PathBuf> {
  let mut found = Vec::new();
  if let Some(value) = env_override {
    found.push(PathBuf::from(value));
  }
  let folder = exe.and_then(Path::parent);
  found.extend(folder.map(|dir| dir.join(WORKER_PROGRAM)));
  found.extend(
    folder
      .and_then(Path::parent)
      .map(|dir| dir.join("libexec").join(WORKER_PROGRAM)),
  );
  if dev {
    found.extend(folder.and_then(Path::parent).map(|dir| dir.join(WORKER_PROGRAM)));
    if let Some(path) = path_var {
      found.extend(std::env::split_paths(path).map(|dir| dir.join(WORKER_PROGRAM)));
    }
  }
  found.retain(|path| path.is_absolute());
  found
}

fn is_executable_file(path: &Path) -> bool {
  path
    .metadata()
    .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

pub(super) fn find_worker(dev: bool) -> KernelResult<PathBuf> {
  #[cfg(feature = "test-support")]
  if let Some(built) = super::testing::test_worker() {
    return Ok(built);
  }
  let exe = std::env::current_exe().ok();
  let candidates = worker_candidates(
    exe.as_deref(),
    std::env::var_os(WORKER_ENV).as_deref(),
    std::env::var_os("PATH").as_deref(),
    dev,
  );
  candidates
    .iter()
    .find(|path| is_executable_file(path))
    .cloned()
    .ok_or_else(|| KernelError::new(not_found_message(&candidates)))
}

fn not_found_message(candidates: &[PathBuf]) -> String {
  let places: Vec<String> = candidates
    .iter()
    .take(3)
    .map(|path| path.display().to_string())
    .collect();
  format!(
    "the STEP worker program '{WORKER_PROGRAM}' was not found (looked at {}). Install it next to the application or \
     set {WORKER_ENV} to its absolute path.",
    places.join(", ")
  )
}
