# daidalos-kernel

Safe Rust wrapper around OpenCascade (OCCT). A small C++ shim (`src/bridge.cpp`) is connected through a `cxx` bridge
(`src/bridge.rs`); the rest of the application only sees the safe types.

| File               | Role                                                                                       |
|--------------------|--------------------------------------------------------------------------------------------|
| `src/bridge.h/.cpp`| C++ shim. Catches OCCT `Standard_Failure` and rethrows it as `std::runtime_error`.         |
| `src/bridge.rs`    | The `cxx` bridge (private). Fallible functions return `Result`.                            |
| `src/error.rs`     | `KernelError` (readable message) and `KernelResult`.                                       |
| `src/lock.rs`      | `Kernel`: the global lock guard. Operations are methods on it, in `primitives.rs`, `query.rs`. |
| `src/shape.rs`     | `Shape` (opaque, `Send`) and plain result types such as `BoundingBox`.                     |
| `build.rs`         | Finds OCCT, compiles the shim (OCCT headers as system includes), links the TK libraries.   |

## Building against OCCT

Fedora: `sudo dnf install opencascade-devel` (headers in `/usr/include/opencascade`, libraries in `/usr/lib64`).
Overrides: `OCCT_DIR` (prefix with `include/opencascade` and `lib64`/`lib`), `OCCT_INCLUDE_DIR`, `OCCT_LIB_DIR`.
A missing header directory or TK library stops the build with a message saying so.

With an override, the kernel crate's own tests get an rpath so they find the libraries. A binary in another crate does
not inherit it from this crate's build script, so `daidalos-app/build.rs` repeats the rpath logic; any new crate with a
binary or tests that links the kernel needs the same, or `LD_LIBRARY_PATH` set to the OCCT library directory.

## Using it

```rust
let kernel = daidalos_kernel::Kernel::lock(); // held until dropped, not reentrant
let shape = kernel.make_box(1.0, 2.0, 3.0)?;
let volume = kernel.volume(&shape)?;
```

## Adding an operation

1. C++: declare the function in `src/bridge.h` and implement it in `src/bridge.cpp` inside `guarded([&] { ... })`
   so OCCT exceptions become `std::exception`. Validate arguments first and throw `std::invalid_argument`. Return
   `wrap(finished(maker, "name"))` for builders: `finished` fails with a clear error if OCCT reports the builder as
   not done. Primitive sizes are limited to `MIN_SIZE`..=`MAX_SIZE` (keep Rust and C++ constants in sync).
2. Bridge: add the signature to `src/bridge.rs` inside `unsafe extern "C++"`, with `Result<...>` as return type.
3. Rust: add a method to `Kernel` in `src/lock.rs` in the module of its area (`primitives.rs`, `query.rs`, or a new module with its own `impl Kernel` block), converting with `?`
   (`cxx::Exception` converts to `KernelError`). Put new public result types in `src/shape.rs` or their own module.
4. Test it in `src/tests.rs`: the happy path (compare against a known volume) and a failing input that must return `Err`.
5. Keep functions small: cyclomatic complexity at most 11 (`./check-complexity.sh`).

## Tests of the exception mapping

`daidalos_test_hook` (C linkage in `bridge.cpp`, declared only in `tests.rs`) raises an OCCT, a standard and a
non-standard exception through the same `guarded` translation, so the three paths are tested without production Rust
API for it.
