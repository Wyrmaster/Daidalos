#![no_main]

use daidalos_io::read_stl;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
  if let Ok(mesh) = read_stl(data) {
    mesh.measure();
  }
});
