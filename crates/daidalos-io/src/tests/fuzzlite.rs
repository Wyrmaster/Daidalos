//! T-26: "fuzz-lite", a deterministic stand-in for the cargo-fuzz targets in `fuzz/` that runs in every `cargo test`.
//!
//! Small valid samples are mutated (bit flips, truncation, splicing, byte insertion and deletion, interesting values)
//! by a seeded generator and handed to the entry points that read files; none may panic or run for long. The seed is
//! fixed, so a failure repeats. `DAIDALOS_FUZZ_SCALE=<n>` multiplies the iterations (and the time budget),
//! `DAIDALOS_FUZZ_SEED=<n>` changes the seed. A failing input is written to the temp folder; its path is in the
//! message.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use daidalos_kernel::Kernel;
use daidalos_model::mesh::MeshData;
use serde_json::Value;

use super::support::{cube_mesh, document_json, small_bytes, sphere_mesh, zip_with};
use crate::import::{ImportOptions, analyze_import};
use crate::project::{Migrations, ProjectReader};
use crate::stl::{read_stl, stl_binary_bytes, write_stl_ascii};
use crate::threemf::{ThreeMfOptions, ThreeMfPart, read_3mf, write_3mf_bytes};

const INTERESTING: [u32; 10] = [
  0,
  1,
  0x7f,
  0x80,
  0xff,
  0xffff,
  0x7fff_ffff,
  0xffff_ffff,
  0x7fc0_0000,
  0x7f80_0000,
];
const SEED: u64 = 0x5EED_DA1D_A105;
const TIME_BUDGET: Duration = Duration::from_secs(6);
const SLOW_INPUT: Duration = Duration::from_secs(10);

/// splitmix64.
struct Rng(u64);

impl Rng {
  fn next(&mut self) -> u64 {
    self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = self.0;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
  }

  fn below(&mut self, limit: usize) -> usize {
    if limit == 0 {
      0
    } else {
      (self.next() % limit as u64) as usize
    }
  }
}

fn flip_bit(rng: &mut Rng, bytes: &mut [u8]) {
  if !bytes.is_empty() {
    let at = rng.below(bytes.len());
    bytes[at] ^= 1 << rng.below(8);
  }
}

fn set_interesting(rng: &mut Rng, bytes: &mut [u8]) {
  let value = INTERESTING[rng.below(INTERESTING.len())].to_le_bytes();
  let width = 1 + rng.below(4);
  if bytes.len() >= width {
    let at = rng.below(bytes.len() - width + 1);
    bytes[at..at + width].copy_from_slice(&value[..width]);
  }
}

fn truncate(rng: &mut Rng, bytes: &mut Vec<u8>) {
  let keep = rng.below(bytes.len() + 1);
  bytes.truncate(keep);
}

fn insert_bytes(rng: &mut Rng, bytes: &mut Vec<u8>) {
  let at = rng.below(bytes.len() + 1);
  let count = 1 + rng.below(16);
  let noise: Vec<u8> = (0..count).map(|_| rng.next() as u8).collect();
  bytes.splice(at..at, noise);
}

fn delete_range(rng: &mut Rng, bytes: &mut Vec<u8>) {
  let from = rng.below(bytes.len() + 1);
  let to = (from + 1 + rng.below(32)).min(bytes.len());
  bytes.drain(from..to);
}

fn duplicate_range(rng: &mut Rng, bytes: &mut Vec<u8>) {
  let from = rng.below(bytes.len() + 1);
  let to = (from + 1 + rng.below(64)).min(bytes.len());
  let piece = bytes[from..to].to_vec();
  let at = rng.below(bytes.len() + 1);
  bytes.splice(at..at, piece);
}

fn splice_donor(rng: &mut Rng, bytes: &mut Vec<u8>, donor: &[u8]) {
  let from = rng.below(donor.len() + 1);
  let to = (from + 1 + rng.below(128)).min(donor.len());
  let at = rng.below(bytes.len() + 1);
  bytes.splice(at..at, donor[from..to].iter().copied());
}

/// A mutated copy of `sample`: one to four changes, never longer than twice the sample plus 256 bytes.
fn mutate(rng: &mut Rng, sample: &[u8], donor: &[u8]) -> Vec<u8> {
  let mut bytes = sample.to_vec();
  for _ in 0..1 + rng.below(4) {
    match rng.below(7) {
      0 => flip_bit(rng, &mut bytes),
      1 => set_interesting(rng, &mut bytes),
      2 => truncate(rng, &mut bytes),
      3 => insert_bytes(rng, &mut bytes),
      4 => delete_range(rng, &mut bytes),
      5 => duplicate_range(rng, &mut bytes),
      _ => splice_donor(rng, &mut bytes, donor),
    }
  }
  bytes.truncate(sample.len() * 2 + 256);
  bytes
}

/// FNV-1a: a hash that never changes between Rust versions, so the seeds of the targets are stable.
fn fnv1a(bytes: &[u8]) -> u64 {
  bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
    (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
  })
}

fn env_number(name: &str) -> Option<u64> {
  std::env::var(name).ok()?.trim().parse().ok()
}

fn scale() -> u64 {
  env_number("DAIDALOS_FUZZ_SCALE").unwrap_or(1).clamp(1, 1000)
}

struct Failure<'a> {
  name: &'a str,
  seed: u64,
  iteration: u64,
  input: &'a [u8],
}

fn report(failure: &Failure<'_>, what: &str) -> ! {
  let path = std::env::temp_dir().join(format!("daidalos-fuzzlite-{}-{}.bin", failure.name, failure.iteration));
  let saved = std::fs::write(&path, failure.input).map(|()| path.display().to_string());
  panic!(
    "fuzz-lite '{}' {what} at iteration {} (seed {}), input of {} bytes in {saved:?}",
    failure.name,
    failure.iteration,
    failure.seed,
    failure.input.len()
  );
}

/// Runs `check` on the samples themselves and on `iterations` (times the scale) mutations of them, within a time
/// budget. A panic or an input that takes ten seconds fails the test.
fn run(name: &str, samples: &[Vec<u8>], iterations: u64, check: impl Fn(&[u8])) {
  run_with(name, samples, iterations, mutate, check);
}

type Mutator = fn(&mut Rng, &[u8], &[u8]) -> Vec<u8>;

/// [`run`] with another way to damage the samples.
fn run_with(name: &str, samples: &[Vec<u8>], iterations: u64, mutator: Mutator, check: impl Fn(&[u8])) {
  let seed = env_number("DAIDALOS_FUZZ_SEED").unwrap_or(SEED) ^ fnv1a(name.as_bytes());
  let mut rng = Rng(seed);
  let started = Instant::now();
  let budget = TIME_BUDGET * scale() as u32;
  let total = iterations * scale();
  for iteration in 0..samples.len() as u64 + total {
    let sample = &samples[iteration as usize % samples.len()];
    let input = if iteration < samples.len() as u64 {
      sample.clone()
    } else {
      let donor = rng.below(samples.len());
      mutator(&mut rng, sample, &samples[donor])
    };
    if std::env::var_os("DAIDALOS_FUZZ_TRACE").is_some() {
      drop(std::fs::write(
        std::env::temp_dir().join(format!("daidalos-fuzzlite-{name}-last.bin")),
        &input,
      ));
    }
    let before = Instant::now();
    let failure = Failure {
      name,
      seed,
      iteration,
      input: &input,
    };
    if catch_unwind(AssertUnwindSafe(|| check(&input))).is_err() {
      report(&failure, "panicked");
    }
    if before.elapsed() > SLOW_INPUT {
      report(&failure, "took too long");
    }
    if started.elapsed() > budget {
      eprintln!("fuzz-lite '{name}': time budget used up after {iteration} of {total} iterations");
      break;
    }
  }
}

fn cube() -> MeshData {
  cube_mesh(10.0, [0.0; 3])
}

fn measure(mesh: &MeshData) {
  let measure = mesh.measure();
  assert!(
    measure.area >= 0.0,
    "a surface area is never negative: {}",
    measure.area
  );
  if mesh.triangle_count() > 0 {
    assert!(
      measure
        .bounds
        .min
        .iter()
        .zip(&measure.bounds.max)
        .all(|(low, high)| low <= high)
    );
  }
  mesh.triangle_normals();
  mesh.vertex_normals();
}

#[test]
fn fuzz_stl() {
  let mut ascii = Vec::new();
  write_stl_ascii(&cube(), &mut ascii).unwrap();
  let samples = [
    stl_binary_bytes(&cube()).unwrap(),
    stl_binary_bytes(&sphere_mesh(5.0)).unwrap(),
    ascii,
  ];
  run("stl", &samples, 1500, |bytes| {
    if let Ok(mesh) = read_stl(bytes) {
      measure(&mesh);
    }
  });
}

#[test]
fn fuzz_3mf() {
  let cube = cube();
  let sphere = sphere_mesh(5.0);
  let parts = [
    ThreeMfPart {
      name: "cube",
      mesh: &cube,
    },
    ThreeMfPart {
      name: "sphere",
      mesh: &sphere,
    },
  ];
  let samples = [write_3mf_bytes(&parts[..1]).unwrap(), write_3mf_bytes(&parts).unwrap()];
  run("3mf", &samples, 800, |bytes| {
    if let Ok(meshes) = read_3mf(bytes, &ThreeMfOptions::default()) {
      meshes.parts.iter().for_each(|part| measure(&part.mesh));
    }
  });
}

#[test]
fn fuzz_project_file() {
  let samples = [small_bytes()];
  run("project", &samples, 800, |bytes| {
    // The zip layer: mostly checksums and headers are damaged.
    drop(ProjectReader::default().read_bytes(bytes));
  });
}

/// Version 0 called the parameters `params`.
fn rename_params(mut value: Value) -> Result<Value, String> {
  let fields = value["document"].as_object_mut().ok_or("no document")?;
  let params = fields.remove("params").ok_or("no params")?;
  fields.insert("parameters".into(), params);
  Ok(value)
}

fn version_zero_json() -> String {
  let mut value: Value = serde_json::from_str(&document_json()).unwrap();
  value["format_version"] = 0.into();
  let fields = value["document"].as_object_mut().unwrap();
  let parameters = fields.remove("parameters").unwrap();
  fields.insert("params".into(), parameters);
  value.to_string()
}

#[test]
fn fuzz_project_json_with_migration() {
  let samples = [document_json().into_bytes(), version_zero_json().into_bytes()];
  let reader = ProjectReader {
    migrations: Migrations::new().with(0, rename_params),
    ..ProjectReader::default()
  };
  run("project-json", &samples, 1500, |json| {
    // The JSON layer inside a well-formed zip: parsing, migration, validation.
    let archive = zip_with(&[
      ("project.json", json),
      ("imports/part.step", b"x"),
      ("imports/part.stl", b"x"),
    ]);
    drop(reader.read_bytes(&archive));
  });
}

fn step_sample() -> Vec<u8> {
  let kernel = Kernel::lock();
  let shape = kernel.make_box(10.0, 20.0, 30.0).unwrap();
  kernel.write_step_bytes(&[&shape]).unwrap()
}

fn analyze_step(bytes: &[u8]) {
  drop(analyze_import(bytes, Some("part.step"), &ImportOptions::default()));
}

/// Cuts the file somewhere and may append noise: the damage of an interrupted download.
fn cut_and_append(rng: &mut Rng, sample: &[u8], _donor: &[u8]) -> Vec<u8> {
  let mut bytes = sample.to_vec();
  truncate(rng, &mut bytes);
  if rng.below(2) == 0 {
    insert_bytes(rng, &mut bytes);
  }
  bytes
}

#[test]
fn fuzz_step_truncated() {
  run_with("step-cut", &[step_sample()], 150, cut_and_append, analyze_step);
}

/// KNOWN FINDING (OpenCascade 7.9.3, `StepToGeom::MakeDirection`): a damaged `DIRECTION` entity (for example a quote
/// replaced by a non-ASCII byte) is read as a null handle and the kernel's STEP reader crashes with SIGSEGV instead of
/// reporting an error, so a hostile STEP file can kill the application (AC-10.6). A C++ `catch` cannot stop it. Run
/// with `cargo test -p daidalos-io fuzz_step -- --ignored` (a crash ends the test process); see the README.
#[test]
#[ignore = "known OpenCascade crash on damaged STEP entities; see the doc comment"]
fn fuzz_step() {
  run("step", &[step_sample()], 60, analyze_step);
}

/// A mesh from bytes: the first byte is the vertex count (1 to 32), three bytes per vertex follow (small numbers),
/// the rest are corner numbers taken modulo the count, so every index is valid and the edge code gets odd meshes.
fn mesh_from(bytes: &[u8]) -> Option<MeshData> {
  let (&count, rest) = bytes.split_first()?;
  let count = usize::from(count % 32) + 1;
  let (coordinates, corners) = rest.split_at(rest.len().min(count * 3));
  let positions: Vec<[f32; 3]> = coordinates
    .as_chunks::<3>()
    .0
    .iter()
    .map(|c| c.map(|b| f32::from(b) / 8.0 - 16.0))
    .collect();
  let usable = positions.len();
  if usable == 0 {
    return None;
  }
  let indices: Vec<u32> = corners
    .as_chunks::<3>()
    .0
    .iter()
    .flatten()
    .map(|&b| u32::from(b) % usable as u32)
    .collect();
  MeshData::new(positions, indices).ok()
}

fn encode_mesh(mesh: &MeshData) -> Vec<u8> {
  let mut bytes = vec![(mesh.vertex_count() - 1) as u8];
  for position in mesh.positions() {
    bytes.extend(position.map(|c| ((c + 16.0) * 8.0) as u8));
  }
  bytes.extend(mesh.indices().iter().map(|&i| i as u8));
  bytes
}

#[test]
fn fuzz_mesh_edges_and_measure() {
  let samples = [encode_mesh(&cube()), encode_mesh(&cube_mesh(2.0, [1.0, 1.0, 1.0]))];
  run("mesh", &samples, 3000, |bytes| {
    if let Some(mesh) = mesh_from(bytes) {
      measure(&mesh);
      drop(mesh.scaled(2.0));
      drop(mesh.translated([1.0, 2.0, 3.0]));
      drop(mesh.rotated([0.0; 3], [0.0, 0.0, 1.0], 0.5));
      drop(stl_binary_bytes(&mesh));
    }
  });
}

#[test]
fn the_mesh_decoder_reads_its_own_samples() {
  assert_eq!(mesh_from(&encode_mesh(&cube())), Some(cube()));
}

#[test]
fn mutation_is_deterministic_and_bounded() {
  let sample = vec![7_u8; 100];
  let first = mutate(&mut Rng(1), &sample, &sample);
  let second = mutate(&mut Rng(1), &sample, &sample);
  assert_eq!(first, second);
  let mut rng = Rng(2);
  for _ in 0..1000 {
    assert!(mutate(&mut rng, &sample, &sample).len() <= 456);
  }
}
