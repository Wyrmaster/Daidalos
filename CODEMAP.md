# Code map

<!-- Navigation aid for Claude, maintained with the code-map skill. Keep it under ~150 lines.
     No line numbers and no lists of every class: those live in .codemap/symbols.tsv. -->

Updated: 2026-12-29, after `d0acc66` (T-54 to T-59 uncommitted; manual pages written T-60, T-62, T-63, tool reference text T-61: the pages in `docs/manual/` are real text, 14 tools still lack a screenshot)

## What this is

Daidalos is a parametric 3D modeling tool (Fusion-360-style, no online parts) for Fedora, for designing 3D-printable
parts. Rust workspace; OpenCascade 7.9.3 as geometry kernel through an own `cxx` bridge; GTK4/libadwaita UI on the GTK 4.14 / libadwaita 1.5 baseline (T-50; rule: no newer API without a run-time guard, see `crates/daidalos-app/README.md`; window, viewport, session, browser, properties, measure: T-27 to T-32). Specs drive the work: `specs/PRODUCT.MD`, then `specs/001-core-modeling/` (`spec.md`, `plan.md`,
`tasks.md` plus `*-humanreadable.md` twins). The task list in `tasks.md` is the source of truth for progress.

## Commands

| Task | Command |
|---|---|
| Build | `cargo build --workspace` (needs `opencascade-devel cmake gcc-c++`) |
| Test | `cargo test --workspace` |
| Baseline smoke (containers) | `podman build --target build -f packaging/debian/Containerfile.build -t daidalos-build-ubuntu2404:occt79 packaging/debian`, then `packaging/debian/smoke-baseline.sh ubuntu:24.04` or `debian:trixie` |
| Packaging data check | `packaging/common/validate.sh` (desktop file, metainfo, schema); shared data in `packaging/common/` |
| CI | `.github/workflows/ci.yml` (runs `packaging/ci/check.sh` in the build image), `.github/workflows/release.yml` (tag -> .deb -> draft release) |
| Flatpak bundle | `packaging/flatpak/build.sh` (-> `dist/`; `FLATPAK_BUILDER_ARGS=--disable-rofiles-fuse` on mounts without FUSE support) |
| Debian package | `packaging/debian/build-deb.sh` (-> `dist/`), `packaging/debian/test-install.sh` |
| Run (dev) | `cargo run -p daidalos-app`; smoke test: `timeout 170 target/debug/daidalos --smoke` |
| Lint / format | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` |
| Complexity | `./check-complexity.sh` (cyclomatic <= 11; Clippy enforces cognitive <= 10) |
| Symbol index | `python3 ~/.claude/skills/code-map/scripts/codemap.py build` |

## Areas

Dependencies point down only: `app -> io -> model -> {sketch, kernel}`; `daidalos-stepworker -> kernel` (separate binary started by the kernel's sandbox).

| Folder | Responsibility | Start here |
|---|---|---|
| `crates/daidalos-kernel/` | OCCT bridge: safe Rust API over C++ shim, global kernel lock | `README.md`, `src/lib.rs`, `src/lock.rs` (`Kernel`) |
| `crates/daidalos-stepworker/` | T-26b: binary `daidalos-stepworker`, reads one STEP file from stdin in a child process and writes a clean re-export (the parent: `crates/daidalos-kernel/src/sandbox/`); sandbox tests in `tests/` | `src/main.rs`, `src/hooks.rs`, `tests/sandbox.rs` |
| `crates/daidalos-sketch/` | 2D sketch entities, constraints with Jacobians, LM solver with clusters and drag (T-7, T-8), DOF analysis (T-9), sketch operations and snapping (T-10), profile finder (T-11), `SketchData` for files (`src/data.rs`), projected curves `ProjectedCurve`/`add_projected` and `trim_preview` (T-37, `src/projected.rs`, `src/edit/trim.rs`) | `README.md`, `src/sketch.rs`, `src/solve.rs`, `src/analysis/`, `src/edit/`, `src/profile/` |
| `crates/daidalos-model/` | Document, timeline of steps, bodies, JSON format (T-12); expression language, parameters, dependency graph (T-13); stable face/edge references (T-15, `src/naming/`); rebuild engine with per-step cache (`Model::sketch_output`, `plane_of`, `face_plane` for sketch mode; T-37: projected edges `rebuild/exec/project.rs`, `Model::{face_edges, step_before, sketch_outputs}`; T-39: `Model::axis_of`), worker thread, progress and cancel (T-14, `src/rebuild/`); timeline operations (T-16, `src/document/timeline.rs`; T-38: `src/document/step_bodies.rs` `bodies_created_by`/`remove_bodies_created_by`); undo/redo (T-17, `src/history.rs`); mesh bodies: `MeshData`, measuring, transforms, export grouping (T-18, `src/mesh/`, `src/rebuild/{meshes,bodies}.rs`); bulk `DocumentBuilder` (`src/document/builder.rs`); benchmark and bracket tests (T-19, `src/tests/{bench,bracket}.rs`); import operations on the document (T-25, `src/document/imports.rs`) | `README.md`, `src/document/`, `src/history.rs`, `src/expr/`, `src/parameters/`, `src/naming/`, `src/rebuild/`, `src/mesh/` |
| `crates/daidalos-io/` | Project file `.daidalos`: zip writer (atomic, deterministic) and limited reader with migrations (T-20, T-21, `src/project/`); STL reader/writer with welding (T-22, `src/stl/`); 3MF reader/writer with zip survey, safe XML, components and units (T-23, `src/threemf/`); export pipeline: presets, watertight check, skip-and-warn, units, atomic write (T-24, `src/export/`); import pipeline: STEP bodies, STL/3MF mesh bodies, `AssetStore`, `read_mesh` (T-25, `src/import/`); autosave and crash recovery: `Autosaver`, `find_recoverable`, `recover` (T-26, `src/recovery/`); fuzz-lite tests (`src/tests/fuzzlite.rs`) | `README.md`, `src/project/reader.rs`, `src/project/survey.rs`, `src/stl/mod.rs`, `src/threemf/mod.rs`, `src/export/mod.rs`, `src/import/mod.rs`, `src/recovery/mod.rs` |
| `fuzz/` | cargo-fuzz targets (own workspace, nightly): STL, 3MF, project, project migration, STEP, mesh measure (T-26) | `README.md`, `fuzz_targets/` |
| `crates/daidalos-app/` | GTK app, binary `daidalos`, version from git tag; T-27: window, header, split views, palette, about, GSettings layout memory (`data/*.gschema.xml`), smoke mode (`--smoke`, viewport part in `smoke_gl.rs`), normal launch keeps the `Shell` alive with `app.rs::keep_alive` (actions hold only weak refs to `ToolsUi`; checked by `--smoke-launch` in `smoke_launch.rs`, driven only through window actions), `--demo` bracket, block, heavy; T-29/T-30: 3D viewport in `src/viewport/` (GtkGLArea + glow ES 3.0 renderer in `gl/`, pure `camera.rs`, `scene.rs`, `geometry.rs`, `cube.rs`, `cache.rs`, tessellation `job.rs`, `controls.rs`, `actions.rs`); T-31: selection and picking: pure `selection.rs` (`SelectionStore`, items, filters), `picking.rs` (id encoding, rules, CPU picker), GL id pass `gl/pick.rs`, highlights `gl/highlight.rs`, smoke part `smoke_pick.rs`; T-32: `session/` (`Session`: History, Engine, Model, ViewState, rebuild polling, observers; edit rules), `browser/` (GtkListView rows, rename, menu), `properties/` (panel and pure descriptions), `measure/` (pure geom/shape/report/format, `extract`, card `tool.rs`), smoke part `smoke_panels.rs`; T-34: tool framework in `tools/` (pure `tool.rs` `Tool`/`ToolHost`/`ToolController`, `command.rs` `Command`, `overlay.rs`, `registry.rs` + `builtin.rs`, `feature.rs` `FeatureTool`, `failure.rs`; GTK `ui.rs` `ToolsUi`, `host.rs`, `paint.rs`) and feature dialogs in `forms/` (`expr.rs` expression check, `field.rs`, `editor.rs` `StepEditor`, `session.rs` `FormSession`, `preview.rs` debounced scratch-document preview, `profiles.rs`, `capture.rs`, `widgets.rs` `FormPanel`, `extrude.rs` first dialog), `--demo sketch`, smoke part `smoke_tools.rs`; T-38: feature dialogs `forms/{extrude,revolve,sweep,loft,combine}.rs` with `operation.rs` (new body/join/cut/intersect shared), `candidates.rs` (bodies, planes, axes, path chains), `overlays.rs`, `RefKind::{Plane,Axis,Path,Sketch}`, `FieldKind::List`, `FormSession::set_picking`, tests `tests_features.rs` + `testkit.rs`, `--demo solids`, smoke part `smoke_features.rs`; T-39: feature dialogs `forms/{dressup,shell,hole,draft,mirror,pattern,transform,construct}.rs` (+ `helpers.rs`), collecting edges and faces `forms/{pickset,chain}.rs` + `capture::PickRules` + `viewport/expand.rs` (`Viewport::{edges_of_face, tangent_chain_of, item_of_edge, set_additive_clicks}`), `RefKind::{Point,Feature}`, `FieldKind::OptionalRefs`, `StepEditor::{pick_rules,overlay_with}`, construction planes and axes drawn by `sketching/layer.rs::construction_layer`, tests `forms/tests_{modify,transform}.rs`, `--demo parts`, smoke part `smoke_modify.rs`; T-40: timeline in `timeline/` (pure `items.rs`, chips `chip.rs`, rollback marker `marker.rs`, menu and edits `actions.rs`, bottom bar built in `window.rs`), session edits `session/steps.rs` (`set_rollback`, `move_step`), shared delete dialog `browser::actions::confirm_delete`; T-41: Parameters dialog in `parameters/` (pure `draft.rs` rows, check and apply; `dialog.rs` widgets; `win.parameters`), smoke part `smoke_timeline.rs`; T-42: file handling in `files/` (`Files` installed by `window.rs`: new/open/recent/save/save as, unsaved-changes question, autosave and recovery offer; pure `decision.rs`, `project.rs` session to project, `prompts.rs` dialogs), `Session::{load_project, mark_saved, current_model}`, smoke part `smoke_files.rs`; T-43: export and import in `transfer/` (`Transfer`: `win.export`/`win.import`, Ctrl+E/Ctrl+I; pure `export_draft.rs` and `import_draft.rs`, dialogs `export_dialog.rs`/`import_dialog.rs`, `prompts.rs`), smoke part `smoke_transfer.rs`; T-53: `files/thumbnail.rs`; F-2: `files/project.rs` `SaveSnapshot`, saves and autosave on workers; T-52: clean shutdown `workers.rs` (`blocking`, `retire`, `shutdown`), `Session::{stop_workers, serial}`; T-35: sketch mode in `sketching/` (`tool.rs` `SketchTool`, `work.rs` working sketch and one-undo-step stores, `draw/` one `Drawing` per tool, `snap.rs`, `grid.rs`, `numeric.rs`, `geom.rs`, `pick.rs`, `render.rs`, `layer.rs` finished sketches, `commit.rs`), palette bar and layer in `tools/ui.rs`, overlay `Fill`/`Veil`/`Grid` in `tools/overlay.rs` + `paint.rs`, smoke part `smoke_sketch.rs`; T-36: constraint tools `sketching/constrain/` (`kind.rs`, `plan.rs` picks to constraints, `apply.rs` solve + analyse + refusal, `describe.rs`), dimension tool `sketching/dimension/` (`plan.rs`, `layout.rs`, `items.rs`, `flow.rs` `DimFlow`), `glyphs.rs`, `status.rs`, `drag.rs`, `modes.rs` (constraint/dimension/drag/selection parts of `Work`), expressions kept in `SketchStep::bindings` (`commit.rs`), overlay `Arc`/`Glyph`/`Tag` (`tools/overlay.rs`, `paint.rs`, `glyph.rs`), `Tool::status` and palette popovers (`tools/tool.rs`, `ui.rs`), smoke part `smoke_constraints.rs`; T-37: snap sources and ranks in `sketching/snap.rs` (`SnapSources`, `SnapEnv`), edit tools `sketching/edit/` (`trim.rs`, `extend.rs`, `offset.rs`, `mirror.rs`, `corner.rs` fillet/chamfer, `pattern.rs` pick tool + `PatternEditor` form + panel, `project.rs` Project tool and `Work` projection sync), `reference.rs` (projected curves, body lines), `profile.rs` (profile under a point), `SelectionItem::Profile` + `PickFilter::Profiles` (`viewport/selection.rs`, `viewport/profile_pick.rs`, `sketching/layer.rs` `ProfileMarks`), `ToolHost::{visible_geometry, pick_item, projection_edges}`, smoke part `smoke_edit.rs`; T-33: `--bench` (`bench.rs` driver, `bench_report.rs` table/JSON, hooks `viewport/probe.rs`, scene `viewport/demo_heavy.rs`), loader replaces libepoxy lazy stubs (`gl/loader.rs`), numbers and manual fps procedure in `docs/performance.md` (the repository's `docs/` folder); FR-11 manual (T-54 to T-59): `src/manual/` (embedded pages `data.rs` from `docs/manual/` by `build.rs`, pure `blocks.rs`/`inline.rs`/`links.rs`/`nav.rs`, GTK `view.rs`/`window.rs`, `app.help` F1 in `mod.rs`, page tests `tests.rs`), `src/screenshots/` (`daidalos --screenshots <dir>`: `SHOTS` table, `scenes.rs`, `tools.rs`, `render.rs`, `png.rs`, `guard.rs`), smoke part `smoke_manual.rs`, images in `docs/manual/images/`; FR-12 (T-70 to T-72): `settings/grid_precision.rs` (pure limits and `parse`, key `grid-precision`), `LayoutStore::{grid_precision, set_grid_precision, watch_grid_precision}`, `settings_window.rs` (`win.settings`, Ctrl+,, `SettingsDialog`, `follow_grid_precision`), `sketching/grid.rs` (`precision()` in force, `grid_spacing` as multiples of it), tests `sketching/tests_grid.rs`, smoke part `smoke_flow_settings.rs`; FR-14 (T-73 to T-75): `viewport/sketch_pick.rs` (sketch vertices and edges in screen space, `combine` ranks them with the body hits in `Viewport::item_at`), `measure/sketch.rs` (`sketch_thing`: sketch elements and profiles as `Shape3`, `Shape3::Region` for a profile), marks of hovered and selected sketch geometry in `sketching/layer.rs` `ProfileMarks`, real-input checks `smoke_flow.rs` (picks), `smoke_flow_measure.rs` (hover, measure, properties); FR-16/FR-17 (T-76 to T-82): `forms/route.rs` (pure `Router`: which dialog field a selected item goes to), `forms/picker.rs` (`Picker`: viewport selection to fields, pick filters, select toggles, retry of a click made on a preview), `SelectionItem::Sketch`, `FormSession::{take_profiles, sketch_profiles, set_note}`, `profiles::sketch_frame` (frames of sketches on faces and construction planes), tests `forms/tests_picks.rs`, real-input checks `smoke_flow_modify.rs` (Chamfer, Shell, face sketch Extrude, timeline and browser picks), `smoke_flow_picks.rs` (Hole, Combine, Mirror, Pattern, Move, Scale, construction plane, Measure on faces), `smoke_flow_sweeps.rs` (profile picks, Sweep, Loft, undo prunes the selection), `smoke_flow_sketches.rs` (sketches drawn with real clicks), `packaging/ci/real-input.sh` also runs an installed Flatpak or `.deb` (T-79, T-83) | `README.md` (session and viewport sections), `src/app.rs`, `src/window.rs`, `src/session/mod.rs`, `src/files/mod.rs`, `src/transfer/mod.rs`, `src/workers.rs`, `src/browser/mod.rs`, `src/measure/shape.rs`, `src/viewport/widget.rs`, `src/viewport/selection.rs`, `src/viewport/picking.rs`, `src/viewport/camera.rs`, `src/viewport/gl/renderer.rs`, `src/tools/tool.rs`, `src/tools/ui.rs`, `src/sketching/tool.rs`, `src/sketching/work.rs`, `src/timeline/mod.rs`, `src/parameters/draft.rs`, `src/forms/session.rs`, `src/forms/extrude.rs`, `src/forms/operation.rs`, `src/smoke_gl.rs`, `src/bench.rs`, `src/manual/mod.rs`, `src/screenshots/mod.rs`, `docs/manual/index.md`, `docs/performance.md`, `build.rs` |
| `packaging/` | Icon options (chosen: `5-compass.svg`); `debian/Containerfile.build` (Ubuntu 24.04 build image with private OCCT 7.9, T-50/T-51), `debian/smoke-baseline.sh`; T-51 `.deb`: `debian/build-deb.sh` (host: version, podman) -> `container-build.sh` (in the image: release build, `$ORIGIN` rpaths, needed `libTK*`, `dpkg-shlibdeps`, lintian, `dpkg-deb`), `debian/test-install.sh` -> `container-test.sh` (clean trixie and 24.04 install test), `debian/data/` (desktop file, placeholder icon), `debian/README.md`; T-45 Flatpak: `flatpak/` (`io.github.Wyrmaster.Daidalos.yml` manifest with OCCT 7.9.3 module, `build.sh` host script: stage, `cargo vendor`, flatpak-builder, bundle in `dist/`; `install.sh` runs in the build; `README.md`) | `packaging/debian/README.md`, `packaging/debian/`, `packaging/flatpak/README.md`, `packaging/icon-options/` |
| `specs/` | Product spec and per-feature spec/plan/tasks | `specs/001-core-modeling/tasks.md` |

### Kernel module layout (`crates/daidalos-kernel/src/`)

| Rust | C++ | Content |
|---|---|---|
| `bridge.rs` (cxx declarations), `bridge.h` | `common.cpp`, `internal.h` | shared helpers `guarded`, `finished`, validation, result checks |
| `primitives.rs` | `primitives.cpp` | box, cylinder |
| `profile.rs` | `profile.cpp` | `Plane`, `ProfileCurve`, wire and face building |
| `features.rs` | `features.cpp` | extrude, revolve, combine (`BodyOperation`, `BooleanOp`) |
| `transform.rs` | `transform.cpp` | move, scale, mirror, patterns, `fuse_all` |
| `query.rs` | `query.cpp` | volume, area, bounding box, distances |
| `sweep.rs` | `sweep.cpp` | sweep along a path, loft |
| `dressup.rs` | `dressup.cpp` | fillet, chamfer, shell, draft |
| `hole.rs` | `hole.cpp` | simple, counterbore, countersink holes |
| `topology.rs` | `topology.cpp` | face/edge counts and info, bulk queries, edge-face map (for T-15 references) |
| `datum.rs` | | construction planes and axes (pure Rust) |
| `mesh.rs` | `mesh.cpp` | tessellation presets, per-face ranges, edge polylines |
| `step.rs` | `step.cpp` | STEP read/write with size limits; readers named `*_unsandboxed` only for own files |
| `sandbox/` | | `read_step_sandboxed`, `sandboxed_step_reply`, `WorkerConfig`: untrusted STEP in the worker process (limits, timeout, kill, locate) |
| `lock.rs`, `shape.rs`, `error.rs` | | `Kernel` guard, `Shape` handle, `KernelError` |
| `tests.rs`, `tests/` | `test_hook.cpp` | unit tests with analytic golden values |

## Key flows

- **Kernel call**: `Kernel::lock()` (lock.rs) -> `Kernel::<operation>` (per-area .rs) -> `bridge::ffi::<fn>` -> C++
  function wrapped in `guarded` -> OCCT -> `Result<Shape, KernelError>`.
- **Version**: `build.rs` -> `build/version.rs` (`parse_describe`, `resolve`) -> env `DAIDALOS_VERSION` / `DAIDALOS_BUILD`.
- **Adding a kernel operation**: see "Adding an operation" in `crates/daidalos-kernel/README.md`.

## Conventions

- 2-space indentation in Rust and C++ (`rustfmt.toml`, `.editorconfig`); no lint suppressions; 0 warnings.
- Project workflow: Developer implements, Reviewer reviews, nothing committed before approval; tick tasks in both
  `tasks.md` and `tasks-humanreadable.md` and update progress counts.
- Sizes are validated with named constants (`MIN_SIZE`, `MAX_SIZE`, mirrored in C++); results are checked with
  `BRepCheck_Analyzer` and a minimum volume.
- Rust edition 2024; versions of crates are pinned exactly.

## Gotchas

- GTK list views do not bind an item again when `items_changed` reports the same `GObject` at that position: replace the object (`splice`) to refresh a row (`browser/mod.rs::apply`).
- Feature dialogs preview on a scratch copy of the document with a forked `Engine` of their own (`Session::fork_engine`, `forms/preview.rs`), never on the session's engine or history. A tool changes the document only with a `Command` through `Session::edit` (`tools/command.rs`). Everything the app does not use outside tests must be `#[cfg(test)]` or reached by the smoke run (dead code is denied).
- A body's eye is the document's `Body::visible` (`Session::set_visible`, undoable, no rebuild); sketch and construction visibility is `session::ViewState`.

- The viewport asks for an OpenGL ES 3.0 context: NVIDIA's EGL on Wayland refuses a desktop GL 3.3 one (GTK itself runs on GLES). GL function pointers come from libepoxy by `dlopen` (`viewport/gl/loader.rs`); libepoxy's variables hold lazy stubs until the function was called once, so the loader swaps stubs for the real pointers (libGLESv2, else `eglGetProcAddress`; OpenGL ES only).

- OCCT ships no pkg-config file; `build.rs` uses `OCCT_DIR` / `OCCT_INCLUDE_DIR` / `OCCT_LIB_DIR` and Fedora defaults.
  Custom OCCT locations need an rpath or `LD_LIBRARY_PATH` at run time.
- cxx 1.0.206 rejects `cfg(test)` on extern items, so the test hook is a plain C function (`test_hook.cpp`).
- OCCT is not thread-safe per shape: always go through the `Kernel` lock; operations never reenter it.
- OCCT history (`Modified`/`Generated`) is not exposed; references are step id + key (`f12`/`e3`) + geometric signature (`naming/`).
- The rebuild locks the kernel once per step and never across callbacks; step results are cached per position and a cached entry is valid only if every step before it was reused (`rebuild/cache.rs`).
- OCCT 7.9.3 segfaults (not an exception) on some damaged STEP files; `fuzz_step` is `#[ignore]`d for that, see `fuzz/README.md`.
- Imported/created `Shape` can never be null; empty results are errors.
