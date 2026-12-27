#![no_main]

use daidalos_io::read_project_bytes;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
  drop(read_project_bytes(data));
});
