# daidalos-kernel

Safe Rust wrapper around OpenCascade (OCCT). A small C++ shim (`src/*.cpp`) is connected through a `cxx` bridge
(`src/bridge.rs`); the rest of the application only sees the safe types.

| File                  | Role                                                                                    |
|-----------------------|-----------------------------------------------------------------------------------------|
| `src/bridge.h`        | Declarations of the C++ shim functions, grouped by the `.cpp` file implementing them.   |
| `src/internal.h`      | Shared C++ helpers: `guarded` (OCCT exception translation), `finished`, validation.     |
| `src/*.cpp`           | The shim by area: `common`, `primitives`, `query`, `profile`, `features`, `transform`.  |
| `src/bridge.rs`       | The `cxx` bridge (private): shared structs and enums, fallible functions return `Result`. |
| `src/error.rs`        | `KernelError` (readable message) and `KernelResult`.                                    |
| `src/lock.rs`         | `Kernel`: the global lock guard. Operations are methods on it, one module per area.     |
| `src/primitives.rs`, `query.rs` | Box, cylinder; volume, area, bounding box.                                    |
| `src/profile.rs`      | `Plane`, `ProfileCurve`; wires and faces (with holes) from curves.                      |
| `src/features.rs`     | Extrude and revolve with join/cut/intersect/new body, `combine`.                        |
| `src/transform.rs`    | Move (rotate then translate), scale, mirror, rectangular and circular patterns, `fuse_all`. |
| `src/sweep.rs`        | Sweep along a path (`SweepFrame::Frenet`/`Corrected`) and loft (`LoftMode::Ruled`/`Smooth`).  |
| `src/dressup.rs`      | Fillet, chamfer, shell and draft on edges/faces given by index.                         |
| `src/hole.rs`         | Simple, counterbore and countersink holes (`HoleParams`).                               |
| `src/datum.rs`        | Construction planes (offset, turned about an axis, through three points) and axes.      |
| `src/topology.rs`     | Face/edge counts and info (plane, normal, centroid, area, length, midpoint), edge-adjacent faces. |
| `src/mesh.rs`         | `Mesh` (f32 positions, normals, indices, per-face ranges, per-edge polylines), presets coarse/normal/fine. |
| `src/step.rs`         | STEP read/write (file and in-memory), validity check, size limits, units mm.            |
| `src/shape.rs`        | `Shape` (opaque, `Send`) and plain result types such as `BoundingBox`.                  |
| `build.rs`            | Finds OCCT, compiles the shim files listed in `CPP_SOURCES`, links the TK libraries.    |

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

1. C++: declare the function in `src/bridge.h` and implement it in the `.cpp` file of its area (a new file goes into
   `CPP_SOURCES` in `build.rs`; helpers shared between files go into `internal.h`/`common.cpp`) inside
   `guarded([&] { ... })` so OCCT exceptions become `std::exception`. Validate arguments first and
   throw `std::invalid_argument`. Return
   `wrap(finished(maker, "name"))` for builders: `finished` fails with a clear error if OCCT reports the builder as
   not done. Primitive sizes are limited to `MIN_SIZE`..=`MAX_SIZE` (keep Rust and C++ constants in sync).
2. Bridge: add the signature to `src/bridge.rs` inside `unsafe extern "C++"`, with `Result<...>` as return type.
3. Rust: add a method to `Kernel` (type in `src/lock.rs`) in the module of its area (for example `profile.rs`,
   `features.rs`, or a new module with its own `impl Kernel` block), converting with `?`
   (`cxx::Exception` converts to `KernelError`). Put new public result types in `src/shape.rs` or their own module.
4. Test it in `src/tests.rs` or a module under `src/tests/`: the happy path (compare against a known volume) and a
   failing input that must return `Err`.
5. Keep functions small: cyclomatic complexity at most 11 (`./check-complexity.sh`).

## Tests of the exception mapping

`daidalos_test_hook` (C linkage in `test_hook.cpp`, declared only in `tests.rs`) raises an OCCT, a standard and a
non-standard exception through the same `guarded` translation, so the three paths are tested without production Rust
API for it.

## Profiles, features and results

- Sketch curves are plain data (`ProfileCurve`) in plane coordinates on a `Plane`. `build_wire` chains them (gaps up
  to 1e-6 mm are closed, either direction), `build_face` makes a face from a closed outline plus hole wires, and
  `build_profile` does both. Open wires, gaps, self-intersecting or overlapping loops, holes outside the outline and
  wires off the plane return an error that names the problem (and the curve number for wires).
- `extrude` and `revolve` take a `BodyOperation` and an optional target: `NewBody` returns the tool alone, the others
  need a target. `Extent::ThroughAll` is a `THROUGH_ALL_DISTANCE` (1e6 mm) extrusion.
- Empty results: a cut with a tool that misses the target returns the target unchanged (not an error); an intersect
  without overlap, or a cut that removes everything, is an error ("no solid"). A join of separate bodies gives one
  compound with both solids.
- `extrude`, `revolve` and `combine` check their result (`BRepCheck_Analyzer`, at least one solid, volume of at least
  1e-18 mm3) and return an error instead of an invalid body.
- `revolve`: the axis must lie in the plane of the profile and the profile may touch but not cross it; otherwise the
  call fails with a message saying which rule is broken.
- Patterns return `Vec<Shape>` (copy 0 sits at the original position, at most `MAX_PATTERN_COUNT` = 1000);
  `fuse_all` unites any number of shapes in one boolean operation (1000 touching boxes take about 2 s).
- Splines are limited to `MAX_SPLINE_POINTS` points and wires to `MAX_WIRE_CURVES` curves (100000 each).
- `scale` limits only the factor (`MIN_SIZE`..=`MAX_SIZE`); coordinates of the scaled result are not checked.
- No OCCT history is exposed: the kernel does not report which faces or edges of a result were modified or generated
  (`Modified`/`Generated`). Persistent naming has to use geometric matching at model level.

## Advanced features, meshing and STEP

- Faces and edges are addressed by index in the order of `face_info` / `edge_info`; an index out of range is an error.
- `shell` without open faces returns the body minus the offset solid (a closed cavity); OCCT alone would return only
  the inner solid. A `hole` that removes no material (misses the body) is an error.
- `mesh` meshes a copy of the shape. `mesh_with` refuses a deviation below 1e-6 of the bounding box diagonal before
  meshing starts, and a result of more than 5 million triangles; both are errors, not crashes.
- `distance` and `point_distance` return the distance and the closest point on each shape (0 when touching).
- STEP I/O works in mm, checks results with `BRepCheck` and limits input size; in-memory variants use a temporary file.
- The bulk queries `face_infos`, `edge_infos` and `edge_face_map` describe all faces/edges in one pass; use them instead
  of looping over `face_info(i)` / `edge_info(i)`, which rebuild the index each call (a full scan would be O(n^2)).
  `EdgeInfo::degenerate` marks edges of (nearly) zero length such as sphere poles. A seam edge (a cylinder's
  side seam) lists its one face once in `edge_faces`.
- `Shape` is `Send` and `Sync` (reads need the `Kernel` lock, so shared references never race); the model's rebuild
  publishes `Arc<Shape>` to other threads. `Shape` implements `Debug` as an opaque name.
- Face and edge indices are stable for copies of a shape (move, mesh) but not guaranteed across a STEP round trip.
- A hole tool starts 0.1 mm in front of `HoleParams::position` (against the drilling direction), so that the cut does
  not end on the surface; a position more than 0.1 mm above the surface misses the body.
- Meshing cannot be cancelled once started. The deviation floor (1e-5 of the bounding box diagonal) and the 5 million
  triangle cap are checked before and after meshing, but a mesh just below the cap still takes time and memory.
- A hostile STEP file within the size limit can still expand a lot inside OCCT while it is read. Import should later run
  in a worker process with a memory limit (T-14/T-15). Paths containing a NUL character are rejected.
