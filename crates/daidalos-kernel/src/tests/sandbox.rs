//! The pure parts of the STEP sandbox (the process tests live in `daidalos-stepworker`, which owns the binary).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::failure;
use crate::sandbox::{WorkerConfig, sandboxed_step_reply, worker_candidates};

#[test]
fn packaged_candidates_are_next_to_the_executable_only() {
  let found = worker_candidates(
    Some(Path::new("/opt/app/bin/daidalos")),
    Some(OsStr::new("/opt/worker")),
    Some(OsStr::new("/usr/bin")),
    false,
  );
  let expected: Vec<PathBuf> = [
    "/opt/worker",
    "/opt/app/bin/daidalos-stepworker",
    "/opt/app/libexec/daidalos-stepworker",
  ]
  .iter()
  .map(PathBuf::from)
  .collect();
  assert_eq!(found, expected);
}

#[test]
fn the_dev_setup_adds_the_folder_above_and_path() {
  let found = worker_candidates(
    Some(Path::new("/app/target/debug/deps/test-abc")),
    None,
    Some(OsStr::new("/usr/bin:/usr/local/bin")),
    true,
  );
  assert!(found.contains(&PathBuf::from("/app/target/debug/daidalos-stepworker")));
  assert!(found.contains(&PathBuf::from("/usr/local/bin/daidalos-stepworker")));
}

#[test]
fn relative_and_empty_entries_are_never_candidates() {
  let found = worker_candidates(
    Some(Path::new("daidalos")),
    Some(OsStr::new("daidalos-stepworker")),
    Some(OsStr::new(":.:relative/dir:/usr/bin")),
    true,
  );
  assert_eq!(found, vec![PathBuf::from("/usr/bin/daidalos-stepworker")]);
  assert!(worker_candidates(None, Some(OsStr::new("")), None, true).is_empty());
}

#[test]
fn obviously_wrong_input_never_starts_a_process() {
  let config = WorkerConfig {
    program: Some("/nonexistent/worker".into()),
    ..WorkerConfig::default()
  };
  assert!(failure(sandboxed_step_reply(b"", &config)).contains("empty"));
  assert!(failure(sandboxed_step_reply(b"not a model", &config)).contains("not a STEP file"));
}

#[test]
fn defaults_are_sixty_seconds_and_four_gib() {
  let config = WorkerConfig::default();
  assert_eq!(config.timeout.as_secs(), 60);
  assert_eq!(config.memory_limit_bytes, 4 * 1024 * 1024 * 1024);
  assert_eq!(config.cpu_limit_seconds, 60);
  assert!(config.program.is_none());
  assert!(!config.dev);
}
