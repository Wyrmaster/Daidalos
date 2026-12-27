#![no_main]

use daidalos_io::{ThreeMfOptions, read_3mf};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
  if let Ok(meshes) = read_3mf(data, &ThreeMfOptions::default()) {
    for part in &meshes.parts {
      part.mesh.measure();
    }
  }
});
