#![no_main]

//! STEP bytes through the import analysis (kernel `read_step_bytes` behind the size and header checks).
//! KNOWN: OpenCascade 7.9.3 crashes with SIGSEGV on some damaged files (see README.md); expect a finding quickly.

use daidalos_io::{ImportOptions, analyze_import};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
  drop(analyze_import(data, Some("part.step"), &ImportOptions::default()));
});
