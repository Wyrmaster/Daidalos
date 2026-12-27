//! Test hooks. The parent clears the worker's environment, so `DAIDALOS_STEPWORKER_TEST` is only ever set by the
//! tests of the sandbox (through `WorkerConfig::env`); it lets them provoke a timeout, a memory limit and a flood of
//! output quickly. Values: `sleep:<seconds>`, `alloc:<megabytes>`, `flood:<megabytes>`, `abort`, `garbage`.

use std::time::Duration;

const VARIABLE: &str = "DAIDALOS_STEPWORKER_TEST";

/// Runs the requested hook. `Ok(Some(reply))` replaces the real work with that reply.
pub fn replace_work() -> Result<Option<Vec<u8>>, String> {
  let Some(value) = std::env::var(VARIABLE).ok() else {
    return Ok(None);
  };
  let (name, argument) = value.split_once(':').unwrap_or((value.as_str(), ""));
  let amount: usize = argument.parse().unwrap_or(0);
  match name {
    "sleep" => {
      std::thread::sleep(Duration::from_secs(amount as u64));
      Ok(None)
    }
    "alloc" => allocate(amount).map(|()| None),
    "flood" => Ok(Some(vec![b'A'; amount * 1024 * 1024])),
    "garbage" => Ok(Some(b"ISO-10303-21;\nthis is not a model\n".to_vec())),
    "abort" => std::process::abort(),
    _ => Ok(None),
  }
}

/// Touches `megabytes` of memory; a memory limit makes this fail with an error message.
fn allocate(megabytes: usize) -> Result<(), String> {
  let mut block: Vec<u8> = Vec::new();
  block
    .try_reserve_exact(megabytes * 1024 * 1024)
    .map_err(|_| format!("out of memory ({megabytes} MB requested)"))?;
  block.resize(megabytes * 1024 * 1024, 1);
  Ok(())
}
