//! No zombie children after the sandbox ran. Alone in its test binary, so no other test has children of its own.

use std::fs;
use std::time::Duration;

use daidalos_kernel::{Kernel, WorkerConfig};

fn zombie_children() -> Vec<String> {
  let me = std::process::id().to_string();
  fs::read_dir("/proc")
    .unwrap()
    .filter_map(|entry| fs::read_to_string(entry.ok()?.path().join("stat")).ok())
    .filter(|stat| {
      // "pid (name) state ppid ...": the name may contain spaces, so split after the last parenthesis.
      let rest = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
      let mut fields = rest.split_whitespace();
      fields.next() == Some("Z") && fields.next() == Some(me.as_str())
    })
    .collect()
}

#[test]
fn finished_killed_and_timed_out_workers_are_all_reaped() {
  let worker = env!("CARGO_BIN_EXE_daidalos-stepworker");
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(1.0, 1.0, 1.0).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let hook = |value: &str, timeout: u64| WorkerConfig {
    program: Some(worker.into()),
    timeout: Duration::from_millis(timeout),
    env: vec![("DAIDALOS_STEPWORKER_TEST".into(), value.into())],
    ..WorkerConfig::default()
  };
  let kernel = Kernel::lock();
  assert!(kernel.read_step_sandboxed(&bytes, &hook("none", 30_000)).is_ok());
  assert!(kernel.read_step_sandboxed(&bytes, &hook("abort", 30_000)).is_err());
  assert!(kernel.read_step_sandboxed(&bytes, &hook("sleep:30", 300)).is_err());
  assert!(kernel.read_step_sandboxed(&bytes, &hook("flood:20", 30_000)).is_err());
  assert_eq!(zombie_children(), Vec::<String>::new());
}
