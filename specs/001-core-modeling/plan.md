[spec](spec.md) · [spec (readable)](spec-humanreadable.md) · [plan](plan.md) · [plan (readable)](plan-humanreadable.md) · [tasks](tasks.md) · [tasks (readable)](tasks-humanreadable.md)

# Plan: Core parametric modeling for 3D printing

Status: In progress

Covers all of [spec.md](spec.md) (FR-1 to FR-11). Task numbers link to [tasks.md](tasks.md).

## Decisions

| Topic | Decision |
|---|---|
| Language / UI | Rust (stable, edition 2024), GTK4 + libadwaita via `gtk4-rs` / `libadwaita-rs` |
| Geometry kernel | OpenCascade (OCCT 7.9), through an own thin `cxx` bridge, not `opencascade-rs` |
| Sketch solver | Own Rust solver (Levenberg-Marquardt over constraint residuals) |
| Rendering | `GtkGLArea` with OpenGL through `glow`; tessellation from OCCT |
| Layout | Cargo workspace, five crates, rustfmt with 2 spaces |
| Project file | zip: `project.json`, `model.step`, `thumbnail.png`, `imports/` |
| App id | `io.github.Wyrmaster.Daidalos` |
| GitHub | account `Wyrmaster`, repository `Wyrmaster/Daidalos` (private), all GitHub actions through `gh` |
| App icon | option 5, the drafting compass (`packaging/icon-options/5-compass.svg`) |
| Licence | MIT |

## Workspace layout (FR-9)

```
Cargo.toml                      workspace
rustfmt.toml  clippy.toml  .editorconfig
crates/
  daidalos-kernel/              C++ bridge + safe Rust wrapper around OCCT        (no GTK)
  daidalos-sketch/              2D geometry, constraints, solver, profile finder  (pure Rust)
  daidalos-model/               document, timeline, parameters, expressions, rebuild, undo
  daidalos-io/                  project file, STL/3MF read+write, STEP via kernel, import validation
  daidalos-app/                 GTK4/libadwaita UI, viewport, tools, binary `daidalos`
packaging/                      Flatpak manifest, desktop file, metainfo, icons
.github/workflows/              ci.yml, release.yml
```

Dependencies only point downward: `app -> io -> model -> {sketch, kernel}`. Everything except `app` builds and tests
headless, so model and rebuild logic is covered by tests without a display.

## Part 1: Kernel bridge (FR-4, FR-7, FR-10; tasks T-2 to T-6)
`daidalos-kernel` holds a small C++ shim (`bridge.cpp`) over OCCT and a `cxx` interface. Safe Rust types: `Shape`
(handle, `Send` through a global kernel mutex because OCCT handles are not thread-safe for the same shape), `Wire`, `Face`,
`Mesh`.
- Construction: prism, revolve, sweep (`BRepOffsetAPI_MakePipeShell`), loft (`BRepOffsetAPI_ThruSections`), fillet,
  chamfer, shell (`MakeThickSolid`), draft (`LocOpe_DPrism`/`BRepOffsetAPI_DraftAngle`), holes (cut of generated
  solids), booleans, mirror/pattern/move/scale (`gp_Trsf`), sketch wire building including B-splines.
- Output: `BRepMesh_IncrementalMesh` with deviation and angle tolerance; the Rust side receives positions, normals,
  triangle indices, and per-face and per-edge ranges for picking.
- Queries: volume, area, bounding box, face plane, edge/face topology ids, shortest distance.
- STEP read and write (`STEPControl_Reader/Writer`), with a checker for validity (`BRepCheck_Analyzer`).
- OCCT exceptions are caught in C++ and returned as `Result` with a message (never unwinds across FFI), see AC-4.10.
- Build: `build.rs` finds OCCT through `OCCT_DIR`, `OCCT_INCLUDE_DIR` and `OCCT_LIB_DIR`, with the Fedora system paths
  as default (OCCT ships no pkg-config file); on Fedora the development package is installed, in Flatpak OCCT is built
  as a module.
- Risk: sweep, loft and draft are fragile in OCCT. They get their own golden tests (volume of known shapes) and
  clear errors for failure.
- Deferred from T-4 (handled above the kernel): extrude "to an object" is computed at model level (distance from the
  profile to the target through the kernel distance query of T-6, then a plain distance extrude); "pattern along a
  path" is done at model level by sampling the path and calling `move_shape`; "keep tools" after a combine is the
  caller's concern, because the kernel never modifies its inputs.

## Part 2: Sketch engine (FR-3; T-7 to T-11)
`daidalos-sketch` is pure Rust and does not know OCCT.
- Entities: point, line, circle, arc, ellipse, B-spline (fit-point and control-point), with construction flag.
- Constraints as residual functions with analytic Jacobians: coincident, horizontal, vertical, parallel,
  perpendicular, tangent, equal, concentric, midpoint, symmetric, fix; dimensions length, distance, radius,
  diameter, angle.
- Solver: Levenberg-Marquardt with sparse (dense for small sketches) Jacobian, splitting the sketch into
  independent clusters. Dragging solves incrementally from the previous state.
- Analysis: degrees of freedom per entity and total (rank of the Jacobian), detection of redundant and conflicting
  constraints (rank test plus residual check), returned as sets of constraint ids for highlighting (AC-3.5, AC-3.6).
- Sketch operations: trim, extend, offset, mirror, patterns, sketch fillet; snapping candidates.
- Profile finder: planar graph of closed loops with nesting (outer + holes), producing `Profile` ids that stay
  stable across rebuilds when possible (matched by geometry centroid).
- Dimension values are expressions from `daidalos-model`; the sketch crate takes already evaluated numbers.

## Part 3: Document model, timeline, parameters (FR-5; T-12 to T-19)
`daidalos-model` owns the document.
- `Document { parameters, timeline: Vec<Step>, ... }` with serde. A `Step` is a sketch or a feature with its inputs
  (references to profiles, edges, faces, bodies, planes) and a state: ok, suppressed, error(message), stale.
- Topological naming: faces and edges are referenced by a stable key built from the creating step id plus a
  geometric fallback (centroid, area/length, normal) used when the key stops matching. If neither matches the
  step turns to error and the user is told which reference is missing. This is the main risk of any parametric CAD.
- Expressions: own small parser (numbers, units, `+ - * / ^`, parentheses, functions `sin cos tan sqrt min max`,
  parameter names), evaluated to SI-based values with a dimension (length or angle). Dependency graph of
  parameters with cycle detection.
- Rebuild engine: walks the timeline from the first dirty step; each step caches its result `BodySet` so a late edit
  only rebuilds from there. Runs on a worker thread, the UI gets progress and a cancel. The result is published as an
  immutable snapshot (`Arc<Model>`).
- Undo/redo: document snapshots (the document is cheap to clone because steps are `Arc`-shared); a command
  groups edits into one undo step.
- Mesh bodies (imported STL/3MF) are bodies without B-rep; they take part in view, measure, export and in a
  "combine" that groups them with other bodies for export (no mesh boolean in v1, see risks).
- Naming of bodies, features and parameters; unique-name rules.

## Part 4: Files, export, import (FR-6, FR-7, FR-10; T-20 to T-26, T-42, T-43)
`daidalos-io`.
- Project file: `zip` crate. `project.json` has `format_version`, document, and app version; `model.step` holds
  the rebuilt result for other tools and as a fallback; `thumbnail.png`; `imports/<id>.step|stl|3mf` holds
  embedded originals. Writing is atomic (temporary file, then rename). Migration functions keyed by version.
- Limits when reading: max entry count, max uncompressed size per entry and in total, compression ratio check,
  path traversal check, JSON depth limit (AC-6.6, AC-10.6).
- STL: own binary writer, reader for binary and ASCII with checks (triangle count versus length). 3MF: zip +
  XML (`quick-xml`), unit and build items; writer in mm.
- Export meshes use the kernel tessellation with presets (coarse, normal, fine); watertightness is checked by edge
  pairing before writing, and a warning is shown when a mesh is not closed (AC-7.3).
- STEP import: kernel reader, body split, unit conversion; imported solids are stored as an `Imported` step.
- Autosave to `$XDG_STATE_HOME/daidalos/recovery/` every 60 s when dirty, offered on start after a crash.

## Part 5: Application and viewport (FR-1, FR-2, FR-8; T-27 to T-33)
`daidalos-app`.
- `adw::Application`, `adw::ApplicationWindow` with `adw::ToolbarView`, header bar with menu, file buttons, undo/redo;
  `adw::OverlaySplitView` for browser (left) and properties (right) as the layout that adapts to narrow windows;
  timeline in a bottom bar. Visual reference is the installed app Stencil; the exact spacing and icon style are
  checked against it by running both side by side.
- Light/dark and accent colour follow `adw::StyleManager`; viewport background and edge colours are derived from it.
- Viewport: `GtkGLArea` with `glow`, forward renderer: shaded mesh (Blinn-Phong, one headlight plus fill), edge lines
  as thick lines in a second pass, grid, origin planes, view cube, selection and hover highlight.
  Picking by an ID pass (faces, edges, vertices encoded in colour) read back at the cursor.
- Camera: orbit/pan/zoom with mouse and touchpad gestures (`GtkGestureDrag`, scroll, pinch), perspective and
  orthographic, fit and zoom to selection, animated transitions to standard views.
- Performance target of AC-2.7: meshes uploaded as one vertex buffer per body, re-uploaded only for changed
  bodies; picking only when the pointer rests.
- Browser (`GtkListView`/tree): bodies, sketches, construction geometry, parameters with visibility and rename.
- Measure tool and body properties from kernel queries (AC-8.2, AC-8.3).
- Settings (panel visibility, window size, mesh preset) through `gio::Settings` with a GSettings schema.

## Part 6: Tools in the UI (FR-3, FR-4, FR-5; T-34 to T-41)
- A `Tool` trait with state machine per tool (input events, preview, commit as a command on the document). Sketch
  tools and feature dialogs (properties panel, live preview from a rebuild on the worker, cancel and OK).
- Constraint and dimension display: glyphs and dimension labels drawn in an overlay (cairo on a `GtkDrawingArea`
  over the GL area, simplest for text and symbols).
- Timeline (as built, T-40): a row of focusable chips (`gtk::Box` per step, in a scrolled strip) instead of a custom
  `GtkWidget`, which gives focus, tooltips and accessibility for free. The rollback marker is a bar widget between the
  chips, dragged with a gesture on the strip (rollback on release, one undo step). Drag and drop on the chips reorders
  (only where dependencies allow, checked with `Document::move_step`). Context menu: edit, rename (a dialog), suppress,
  roll back / forward, move, delete. A failed step shows its error on the chip.
- Parameters dialog (T-41): a table of name, expression, value, unit, comment with live validation; Apply replaces the
  whole list at once (`Document::set_parameters`, checked as a whole) as one undo step.

## Part 7: Build, packaging, CI, repository (FR-9; T-1, T-44 to T-49)
- Version: `build.rs` reads `git describe --tags --match 'v*'` and exports `DAIDALOS_VERSION` and
  `DAIDALOS_BUILD`; fallback `0.0.0-dev`. In CI the build number is the run number. Nothing is hard-coded; `Cargo.toml`
  holds a placeholder `0.0.0`.
- Debian package (AC-9.8, AC-9.9): built inside a `ubuntu:24.04` container (oldest glibc/libstdc++ of the targets, so
  the binary also runs on Debian 13). OpenCascade 7.9 is built from a release tarball with only the toolkits the
  kernel uses (foundation, modeling data/algorithms, STEP exchange; no visualisation, DRAW or Qt) and installed
  privately in `/usr/lib/daidalos/` with an rpath, so no system library is replaced and no OCCT tool package is
  needed. The app lowers its GTK/libadwaita requirement to 4.14/1.5 (T-50): newer widgets are replaced or guarded at
  run time. `Depends:` lists only runtime libraries (`libgtk-4-1 (>= 4.14)`, `libadwaita-1-0 (>= 1.5)`,
  `libepoxy0`, `libstdc++6`, `libc6`, `libfreetype6`, ...). It is verified in clean `debian:trixie` and `ubuntu:24.04`
  containers with `apt-get install ./daidalos.deb` and a check that no `-dev`, `occt-draw`, `qt6-*` or `cgnslib`
  package appears (T-51).
- Flatpak: `org.gnome.Platform//50` runtime with the Rust SDK extension; OCCT built as a module from a release
  tarball with only the modules we need (`FoundationClasses`, `ModelingData`, `ModelingAlgorithms`, `DataExchange`);
  vendored crates through `cargo-sources`. Dev loop stays `cargo run`.
- CI: GitHub Actions on Fedora container: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` (no display), complexity
  check, the offline vendor build proof (`packaging/ci/vendor-offline.sh`) and a `.deb` build job without install test (GUI tests run locally before a release, not in CI), `flatpak-builder` on tags. Release workflow on `v*.*.*` builds and attaches the Flatpak bundle.
- Complexity: `clippy.toml` with `cognitive-complexity-threshold = 10` and `clippy::cognitive_complexity = "deny"`;
  cyclomatic limit 11 enforced with `rust-code-analysis-cli` in `check-complexity.sh` (CI and local), since Clippy
  has no cyclomatic lint.
- `.editorconfig` and `rustfmt.toml` (`tab_spaces = 2`, `max_width = 120`), `README.md` (author Stefan Pichler, MIT,
  both builds), `LICENSE`, `<authors>` in the workspace `Cargo.toml`.
- Repository: `gh repo create Wyrmaster/Daidalos --private`, push of `main`. Done in T-48 only after the owner approves this
  plan, never earlier (AC-9.7).

## Part 8: User manual (FR-11; T-54 to T-67)
- Source: Markdown pages under `docs/manual/` (`index.md`, `getting-started.md`, `tool-reference.md`, `files-and-export.md`,
  `shortcuts.md`, `troubleshooting.md`) and `docs/manual/images/*.png`. They are the only copy of the text (AC-11.3).
  The pages are written by the Developer from the real behaviour of the application (specs, README sections, the tool
  registry, the dialogs, and smoke-style drivers where the behaviour is unclear) and the Reviewer checks them for accuracy
  against the code (T-67). No page describes something that was not seen working.
- Viewer (AC-11.8): the pure-Rust crate `pulldown-cmark` (pinned exactly, `=0.13.6` at the time of writing, `default-features
  = false`; its own dependencies are `bitflags`, `memchr`, `unicase`) turns a page into events; our code maps them to GTK
  widgets (labels with Pango markup for inline text, boxes for lists and quotes, `GtkGrid` for tables, `GtkPicture` for
  images, a monospace label for code, link handling through `activate-link`). No WebKit. Logic that maps events to a
  neutral block tree is kept apart from the widget code so it is unit tested without a display. The crate is added to the
  dependency notes below and must build offline: T-54 proves it with `cargo vendor --locked --versioned-dirs` and a
  `cargo build --locked --offline` of the Flatpak path and in the Debian build container; if the vendored build fails the
  task stops and the Technical Lead decides.
- Embedding (AC-11.2, AC-11.3): decision, the pages and images are embedded into the binary at build time (`build.rs`
  writes a table of `include_str!`/`include_bytes!` entries from `docs/manual/`, no new crate). No installed path is read at
  run time, so the manual works the same from `cargo run`, the `.deb` and the Flatpak. The Markdown files are also installed
  as plain files (`/usr/share/doc/daidalos/manual/`, Flatpak `/app/share/doc/...`) for reading outside the application.
  The binary grows by the image budget (at most 4 MB).
- Window (AC-11.1, AC-11.10): `ManualWindow`, its own `adw::Window` with a sidebar of contents (page and heading list) and a
  search entry that filters pages and headings by name, plus the page view; internal links navigate and are followed by
  back/forward; the last page is kept (GSettings key) and reopened. F1 and the main menu entry "Help" open (or present)
  the one window. Footer or index page shows version without build number (as `about.rs`), author and MIT notice
  (AC-11.11).
- Tests without a display: link and image-reference check of every page (AC-11.9, run in `cargo test`, therefore in CI);
  tool registry against the manual's index (AC-11.5); shortcut table against the registered accelerators in
  `shortcuts.rs` (AC-11.6); image names referenced against the names the generator declares, and the image size budget
  (AC-11.15, AC-11.16). Render-every-page test runs under xvfb (smoke part, AC-11.8), locally before a release, not in CI.
- Screenshots (AC-11.12 to AC-11.16): `daidalos --screenshots <dir>` runs a headless-style driver in the smoke family
  (shares the drivers of `smoke_*.rs`): it opens the window at a fixed size (for example 1280x800, scale 1) with the
  light style forced (dark optional behind a flag), drives the application into each state (empty document, sketch with
  constraints, extrude dialog, fillet, timeline, parameters dialog, export dialog, import dialog, measure card, browser),
  and for each state renders the widget tree through `WidgetPaintable` and the window's `GskRenderer` into a PNG, as
  `files/thumbnail.rs` does. The list of states is one table (`name`, driver, file name) that is also what the consistency
  test reads. Files are written with deterministic names and are optimised; if one is over 150 KB the generator reduces the
  captured area (crop to the dialog or panel) before the budget is relaxed. Images are committed and regenerated by the
  documented command by hand, never by CI.
- Hard rule (AC-11.13): the desktop and the screen are never captured. No screenshot portal, no `magick x:root`, grim,
  `import -window root`, `gnome-screenshot` or the like, not in code, scripts, tests or CI, because the owner's desktop
  shows private content. Only the application's own widget tree rendered offscreen. A test greps the generator and the
  scripts for those tool names; the README states the rule next to the command. A GL area may need a GL context; the
  generator uses the same software-GL (xvfb or Mesa) path as `smoke_gl.rs` and never falls back to a screen grab.
- Packaging (AC-11.2, AC-11.15): the embedding makes the application self-contained; T-64 adds the plain Markdown files and
  images to `packaging/debian/` (`container-build.sh`, `test-install.sh` checks the files) and to the Flatpak manifest
  (and `packaging/common/validate.sh` keeps working). `build.rs` re-runs when `docs/manual/` changes.
- Dependency notes: `pulldown-cmark` is the only new crate for FR-11 (pinned exactly in `crates/daidalos-app/Cargo.toml`,
  like gtk4, glow and glam; `Cargo.lock` is committed; it adds `unicase` to the lock, `bitflags` and `memchr` were there).
  Decision made in T-58 (a change to the first plan): the generator encodes its PNG files itself (`screenshots/png.rs`,
  8-bit RGB, adaptive row filters, `flate2` at the best level) instead of an external optimiser step, so the images are
  deterministic and within budget without a developer tool. `flate2 =1.1.11` (feature `zlib-rs`) was already in
  `Cargo.lock` through the `zip` crate of `daidalos-io`, so nothing new is vendored. T-54 proved offline vendoring with
  `cargo vendor --locked --versioned-dirs` and `cargo build --locked --offline` in the CI image without network.

## Icons
The owner chose option 5 (drafting compass) from `packaging/icon-options/`. It becomes the app icon (SVG scalable plus symbolic variant) in packaging (T-44).

## Tests
- `daidalos-sketch`: unit and property tests for each constraint (residual zero at a solution, Jacobian by finite
  difference), solver convergence on standard sketches, DOF and conflict detection cases.
- `daidalos-kernel`: golden tests (volume, area, bounding box of known shapes for every feature), failure cases
  (self-intersection, zero thickness) return errors.
- `daidalos-model`: rebuild, rollback, reorder, suppress, parameter change, cycle rejection, undo/redo, reference
  recovery after edits; 50-step benchmark for AC-5.6.
- `daidalos-io`: round trip of project files, migration from older version fixtures, hostile files (zip bomb, path
  traversal, bad JSON, truncated STL), fuzz targets with `cargo-fuzz` for STL, 3MF, project and STEP entry points.
- `daidalos-app`: logic is kept out of widgets; widget smoke tests under `xvfb`, run locally before a release (opt-in `DAIDALOS_GUI_TESTS=1`, `check.sh --gui`), not in CI; the viewport frame-rate
  check (AC-2.7) is a manual test written down in the test notes.
- Acceptance: a scripted end-to-end test builds a model through the model API (bracket with holes and fillets),
  saves, reopens, exports STL/3MF and checks size and watertightness (AC-7.3, AC-7.5).

## Risks
- Manual (FR-11): screenshots of GL content rendered offscreen can come out black or differ between Mesa and the Nvidia driver; the generator runs on the software path and the images are committed, not regenerated by CI. Pages can drift from the behaviour; the registry, shortcut, link and image tests plus the tutorial smoke run (T-66) and the Reviewer's accuracy check (T-67) limit this. The images add up to 4 MB to the repository and the binary. A Markdown crate that does not vendor offline would force the owner's decision (T-54).
- Topological naming makes edits to early steps break later references. Mitigation above; the failure is always
  visible and never silent.
- OCCT sweep, loft, draft and fillet failures on odd input. Errors are shown per step (AC-4.10).
- Own constraint solver is a large piece of work and its quality decides how good the sketcher feels. It is built
  and tested first, before the UI depends on it (tasks T-7 to T-11).
- `GtkGLArea` inside Flatpak needs GL; tested on the owner's Nvidia setup, the Mesa runtime stays the fallback.
- The thread model: OCCT is accessed through one lock, rebuilds cannot run in parallel. Cancel is cooperative.
- Mesh "combine" is only grouping for export, not a boolean (see open questions).
- The first full build of OCCT in Flatpak takes long; CI caches it.

## Open questions
- Spec AC-10.3 says mesh bodies can be "combined". The plan reads that as grouping for export, with no mesh
  boolean (union/cut) in v1. Is that right?
