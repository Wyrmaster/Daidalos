# Fuzz targets

cargo-fuzz (libFuzzer) targets for every entry point that reads a file. This folder is its own cargo workspace, so
`cargo build/test --workspace` in the repository root never builds it. The same entry points are also covered by the
deterministic "fuzz-lite" tests in `crates/daidalos-io/src/tests/fuzzlite.rs`, which run in every `cargo test`.

| Target | Entry point |
|---|---|
| `read_stl` | `read_stl` (binary and ASCII) and measuring the result |
| `read_3mf` | `read_3mf` (zip, XML, components, units) and measuring the parts |
| `read_project` | `read_project_bytes` (the zip layer of a `.daidalos` file) |
| `read_project_migration` | `project.json` inside a valid zip, read with a migration from a fake version 0 |
| `read_step` | `analyze_import` on STEP bytes (the kernel's `read_step_bytes`) |
| `mesh_measure` | odd meshes through the edge pairing, `measure`, normals and transforms |

## Run

Needs a nightly toolchain, `cargo-fuzz` (`cargo install cargo-fuzz`, version 0.12 or newer) and the OpenCascade
development packages of the main build.

```sh
cd fuzz
cargo +nightly fuzz list
cargo +nightly fuzz run read_stl -- -max_total_time=60
cargo +nightly fuzz run read_project_migration -- -max_len=65536
```

A finding is saved under `fuzz/artifacts/<target>/`; reproduce it with
`cargo +nightly fuzz run <target> fuzz/artifacts/<target>/<file>`. Seed corpora go into `fuzz/corpus/<target>/` (the
folders are not committed): a few real `.stl`, `.3mf`, `.daidalos` and `.step` files are enough to start.
Dependency versions are pinned in `Cargo.toml` like in the main workspace; `cargo +nightly fuzz` needs no other setup.

Without nightly or cargo-fuzz, `cargo check --bins` in this folder (stable) still checks that the targets compile, and
`DAIDALOS_FUZZ_SCALE=50 cargo test -p daidalos-io fuzz` runs the in-tree harness for longer
(`DAIDALOS_FUZZ_SEED=<n>` changes the seed). The in-tree harness has no hang watchdog: it checks the time an input
took only after it returned, so an endless loop would hang the test (the CI job timeout is the backstop); libFuzzer's
`-timeout` finds hangs in the cargo-fuzz targets.

## Known finding: STEP reader crash

OpenCascade 7.9.3 crashes with SIGSEGV (`StepToGeom::MakeDirection`, null `DIRECTION` entity) on some damaged STEP
files, for example a `DIRECTION('',(1.,0.,0.))` whose quote is replaced by a non-ASCII byte. The kernel's C++ `catch`
cannot intercept a segmentation fault, so `read_step` will report this within seconds. The in-tree test
`fuzz_step` is `#[ignore]`d for the same reason (`cargo test -p daidalos-io fuzz_step -- --ignored` reproduces it);
`fuzz_step_truncated` (cut and extended files) runs normally. A fix needs the STEP reader to run in a child process or
a validation pass over the entities before OpenCascade sees them; that is a decision for the plan (AC-10.6).
