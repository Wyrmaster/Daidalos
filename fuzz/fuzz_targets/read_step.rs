#![no_main]

//! STEP bytes through the import analysis. The STEP reader runs in the `daidalos-stepworker` child process, so a
//! crash of OpenCascade on a damaged file is an error, not a finding; point `DAIDALOS_STEP_WORKER` at the built worker
//! (absolute path, see README.md).

use daidalos_io::{ImportOptions, analyze_import};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
  drop(analyze_import(data, Some("part.step"), &ImportOptions::default()));
});
