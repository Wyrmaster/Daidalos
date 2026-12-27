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
| `read_step` | `analyze_import` on STEP bytes (read in the `daidalos-stepworker` child process; set `DAIDALOS_STEP_WORKER`) |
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

## STEP reader crash (fixed by the worker process, T-26b)

OpenCascade 7.9.3 crashes with SIGSEGV (`StepToGeom::MakeDirection`, null `DIRECTION` entity) on some damaged STEP files,
for example a `DIRECTION('',(1.,0.,0.))` whose quote is replaced by a non-ASCII byte. A C++ `catch` cannot intercept
that, so the STEP reader now runs in a child process (`crates/daidalos-stepworker`); a crash there is an error for the
caller and the fuzzed process lives on. The in-tree test `fuzz_step` is enabled again.

The `read_step` target needs the worker binary, which is not next to the fuzz binary: build it
(`cargo build -p daidalos-stepworker` in the repository root) and run
`DAIDALOS_STEP_WORKER=$PWD/target/debug/daidalos-stepworker cargo +nightly fuzz run read_step` from `fuzz/`
(an absolute path; the parent clears the worker's environment, but `LD_LIBRARY_PATH` is passed on). Every input costs a process start
(about 50 ms), so expect far fewer executions per second than for the other targets; libFuzzer cannot see crashes
inside the worker, only hangs and out-of-memory of the parent.
