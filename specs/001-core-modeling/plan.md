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

## Part 9: Sketch basics, extrude from a sketch and picking for every tool (FR-12 to FR-17; T-68 to T-83)

Status: Draft, waits for the owner's approval.

**FR-17 (every tool takes what is picked):** the owner reports that Fillet cannot take an edge either. The tutorial smoke run does a Fillet of four edges through the window and passes, so it most likely selects without a real pointer click. Both Extrude and Fillet use the same path (the pick field of `FormSession`, `forms/pickset.rs`, `capture::PickRules`, `viewport/expand.rs`, `ToolHost::pick_item`), so one cause is likely. T-68 therefore reproduces Fillet and Extrude together with real pointer events; T-82 fixes and covers every tool of AC-17.5, T-83 proves it in the window.

**What the code says today** (read on 2026-12-29; T-68 confirms each point in the running application before anything is fixed):
- Settings: there is no settings window. `data/*.gschema.xml` holds window layout, `mesh-preset` and `manual-page`; `settings.rs` wraps them. No key for the grid.
- Grid: `sketching/grid.rs` `grid_spacing(pixel_size)` picks a 1-2-5 spacing from the zoom, and `snap_to_grid` rounds to it. `Work::grid_snap` is the palette button; `SnapSettings::grid` carries the spacing into `sketching/snap.rs`.
- Finish Sketch: the button sends the action `finish` (`tools/ui.rs`), `SketchTool::action` sets `ToolState::Committed` (`sketching/tool.rs`). The tutorial smoke part goes through Finish and passes, so the failure depends on something the smoke part does not do (real pointer and button events, the installed build, or a state the part never reaches). The cause is not known yet.
- Measure: `measure/extract.rs` returns nothing for `SelectionItem::SketchElement` and `SelectionItem::Profile`. Measuring sketch geometry was never implemented.
- Selection: `SelectionItem` has sketch elements and profiles but no item for a whole sketch, so a click on a sketch cannot be the input of Extrude.
- Planes: `forms/profiles.rs::plane_frame` gives a frame only for origin planes and offset construction planes; for a sketch on a face (`PlaneRef::Face`) and other construction planes it returns none, so previews and anchors of the feature dialogs are missing there.

**Audit of the pick paths (2026-12-29, by reading code and tests; T-68 confirms each point with real clicks):**
- A click reaches a tool only through `Viewport::click_at`. Every existing check calls `click_at`, `selection().set([...])` or sends a `ToolEvent` directly; none goes through the GTK gesture (`viewport/controls.rs` `attach_drag`, which recognises a click from drag-begin and drag-end) or the real Finish button. The gesture layer, the event gate and the focus handling are therefore untested.
- The pick fields of the dialogs fill from the viewport only while their "select" toggle is on (`FormPanel::set_select`, `forms/widgets.rs`); a plain click with the toggle off changes only the viewport selection. A selection made before the dialog opened is not shown to be taken over (AC-17.2). This is a likely reason for "clicking does nothing" and is checked first.
- The pick fields by tool: Extrude (profile, plane, face, body); Revolve (profile, axis); Sweep (profile, path); Loft (profiles); Combine (bodies); Fillet and Chamfer (edges); Shell (faces, bodies); Hole (face, sketch); Draft (faces, axis, plane); Mirror (bodies, features, plane); Pattern (bodies, features, axis, path); Move and Scale (bodies, axis); construction planes and axes (edge, point, plane, axis). Measure picks from the viewport selection directly.
- Covered with a programmatic selection only: Fillet (`smoke_modify.rs`, `selection().set`), tutorial (`smoke_tutorial.rs`). Not covered at all: Chamfer, Shell, Draft, Hole, Mirror, Pattern, Move, Scale, Sweep, Loft, construction tools with a pick.

**Decisions**
- Order: reproduce first (T-68), then fix Finish (T-69), then settings and snapping, then picking and measuring, then extrude. A regression test is written before each fix and must fail without it (AC-15.3).
- The grid precision is a GSettings key `grid-precision` (type `d`, default 1.0). Validation is a pure function (`settings::grid_precision::parse`), the window only shows its message. The window is an `adw::PreferencesWindow` with one group, opened by `win.settings` (main menu, Ctrl+,); the shortcut table of the manual is generated from the registered accelerators, so it follows.
- Snapping uses the precision at every zoom. The drawn lines come from `grid_spacing` and are multiples of the precision (the smallest multiple that keeps 14 px), so the lines never show a finer grid than the snap.
- A whole sketch gets its own selection item `SelectionItem::Sketch { sketch }`. A form field that takes profiles expands it to the sketch's closed profiles (`forms/profiles.rs`); the field keeps profile references, so the stored step format does not change.
- For sketches on faces the frame comes from the model (`Model::plane_of`, the same plane the rebuild uses) when `plane_frame` has none, so the dialogs do not need the rebuild to be done twice.
- Picking sketch geometry (T-73, T-74, implemented): `viewport/sketch_pick.rs` finds vertices (point entities) and edges (sampled curves) of the visible, finished sketches in screen space, so they work at any orbit angle and also behind a body; the profile comes from the ray (`profile_pick.rs`). `Viewport::item_at` ranks them with the body hits (`sketch_pick::combine`): Smart (only the user's own filter; a filter pushed by a tool field and the toolbar's Edges and Vertices take body geometry only) takes a body vertex, a body edge, a sketch vertex, a sketch edge, then a profile that no face hides (a sketch drawn on a face counts as on top), else the face. **Profiles are not picked through a body** (a face in front wins); sketch vertices and edges are, but never over a body vertex or edge under the pointer. The profile is looked for only when no vertex or edge was found, and sketches whose screen box is far from the pointer are skipped. This differs from the earlier risk note ("sketch only where no body is hit nearer") for vertices and edges, because AC-14.6 asks for picking also behind or inside a body.
- Measure and properties of sketch geometry (T-75, implemented): `measure/sketch.rs` turns a `SketchElement` or `Profile` into a `Shape3` from the sketch's own geometry (exact lengths, radii, area and perimeter, not a tessellation); a profile is `Shape3::Region` (no tessellation, so a distance to it is a bound). The properties panel shows Type, Length, Radius, Diameter, Area and Perimeter.
- Forms with a multi-value field make plain clicks additive (an empty click then changes nothing, AC-17.3), so the whole-body double click is not available inside them; body fields still take a body from a click on any of its faces.
- Proof in the real application (AC-15.1): a smoke part `flow` drives the window with real widget events and a pointer path through the viewport; it is added to `check-install.sh` and the `.deb` install test.

**Parts of the solution**
- `crates/daidalos-app/data` and `settings.rs`: the key and its pure validation (T-70).
- `crates/daidalos-app/src/settings_window` (new): the window, the menu entry and the action (T-71).
- `sketching/`: `grid.rs`, `snap.rs`, `work.rs`, `tool.rs`: precision, thinning, button state (T-72); Finish (T-69).
- `viewport/` and `sketching/layer.rs`: picking sketch edges, vertices and profiles after Finish, highlights (T-73, T-74).
- `measure/` and `properties/`: extraction and display for sketch geometry (T-75).
- `forms/`: the sketch pick and the frames (T-76, T-77, T-78).
- `smoke_*.rs`, `packaging/`: the smoke part and its use in the install checks (T-79).
- `docs/manual/`: pages and screenshots (T-80).

**Tests**
- Unit: parse of the precision (every refused value), snapping at several zoom levels, thinning, the measure values of a 40 x 20 rectangle (40, 20, 800, 120), expansion of a sketch to profiles, plane frames for a face sketch.
- Window-level: the smoke part `flow` (T-79); local before a release, like the other smoke parts.

**Risks**
- The Finish defect may be in the GTK event path (focus, gate, an observer that re-enters the tool), which unit tests do not reach. T-68 is a task of its own so that the fix is based on a reproduction.
- Picking sketch edges next to body edges can be ambiguous; the rule is the existing priority (vertex, edge, face, then sketch geometry only where no body is hit nearer than the sketch).
- Sketches on faces depend on the rebuild having run; the dialogs must show a clear state while it runs.

## Part 10: Stable viewport, Create/Edit bar, work-area scheme, shortcuts, groups and Scale (FR-18 to FR-25; T-84 to T-117)

Status: Draft, waits for the owner's approval. Facts below were read from the code on 2026-12-30 (all paths in `crates/daidalos-app/src` unless stated).

**Order:** viewport (T-84 to T-89), Scale (T-90 to T-92), bar and context menu (T-93 to T-98), work-area scheme (T-99 to T-102), shortcuts (T-103 to T-107), groups (T-108 to T-115), handles (T-118 to T-125, Part 11), then manual and release check (T-116, T-117). The steps are independent enough to be reviewed and committed one by one; groups come last because they touch the document format and the browser, and shortcuts before them because both touch the settings window.

**FR-18 and FR-19 (T-84 to T-89), tasks [T-84](tasks.md#t-84) to [T-89](tasks.md#t-89)**
- The origin quads are GL passes (`viewport/gl/passes.rs` `draw_planes`, `draw_overlay`), gated by `DisplayOptions.planes` (default true, View menu `show-planes`). They become tool-driven: on only while `SketchTool` is in `Start::Pick` and no face is selected. The View-menu toggle goes. The construction-plane preview quad (`forms/overlays.rs` `plane_quad`, 80 mm) is a different thing and stays.
- Clicking a quad does not exist today (the palette buttons `plane-xy/xz/yz` choose the plane). Add a ray-versus-plane test in `viewport/picking.rs` for the three planes, active only in that state; the palette buttons stay as the second way.
- Axes: `draw_overlay` draws them when `options.axes` is set (View menu, `<Alt>a`). The option, toggle, accelerator, shortcuts-window entry and tests are removed; the half-axes are always drawn.
- Automatic camera moves found: `Viewport::auto_fit` (`viewport/widget.rs:582`, from `update_scene` and `show_model` when the first body arrives), and `look_at_plane` (`tools/host.rs:190`, from `SketchTool::enter` on every sketch start or edit). All other fit and look calls are user actions. With "Auto-fit view" off, `auto_fit` only runs for a just-opened file (once) and `look_at_plane` is not called from `enter` (the palette's look-at button stays). This reads AC-19.1 strictly: **entering a sketch no longer turns the view to the plane.** The owner can veto this in the review of the plan.
- The setting follows the grid-precision pattern: gschema key, `LayoutStore` field with memory fallback, `adw::SwitchRow` in `settings_window.rs`.

**FR-25 (T-90 to T-92)**
- Today `rebuild/exec/transform.rs:154` calls `cx.kernel.scale(&shape, [0.0; 3], factor)` and `MeshData::scaled(factor)`, both about the origin. The kernel already takes a centre.
- `ScaleStep` gets `centre: ScaleCentre { Origin, BodyCentre, Face(FaceRef), Point(PointRef) }` with `#[serde(default, skip_serializing_if = "is_origin")]`, so a saved step loads as `Origin` and writes unchanged (AC-25.4); files with the new field are refused by older versions (`deny_unknown_fields`), which is accepted. New dialogs default to `BodyCentre`.
- Body centre is the centre of the union bounding box of all bodies of the step (`kernel.bounding_box`, `MeshData::bounds`), which is one body's own centre for one body and the common centre for several or a group (AC-25.3). Meshes get `scaled_about(centre, factor)`.
- Dialog: a choice field plus a pick field with `is_visible`, as `MoveEditor` does; the fixed point is shown as an overlay in the preview. The pick field needs which refs exist for "point or vertex"; the Developer reports to the Technical Lead if no point reference type fits (the plan then adds one).

**FR-20 and FR-21 (T-93 to T-98)**
- The Create menu comes from `tools/ui.rs` `create_menu(registry)`; each `ToolDef` has `enabled(&Snapshot)` and action `win.tool-<id>`. The new bar is a second `GtkOverlay` child along the top, built from `registry.defs()` with the palette's button code (`fill_bar`, `bar_button`) and hidden while a sketch is open. It is refreshed with the same stale check as `BarState`.
- Combine presets: `CombineEditor` becomes `CombineEditor { operation }` and three tool ids (`combine-join`, `-cut`, `-intersect`) are registered; the menu keeps one Combine. `FeatureTool::activate` only takes profiles from the selection today; **no `take_bodies` is added (decision after review): the form picker (`forms/picker.rs`, `Router`) already routes the existing selection when the panel opens, so two or more selected bodies fill target and tools; a second take duplicated the target into the tools field.**
- The viewport has no context menu: add a secondary-click gesture (ignored when the press moved, since right-drag may be pan) with a `PopoverMenu`. The browser already has `menu_for`; the same entries are added there for two or more selected bodies.

**FR-22 (T-99 to T-102)**
- `style::current_palette` takes the dark flag from libadwaita; `palette(dark, accent)` is pure. The setting overrides the flag at the three call sites (`window.rs` two, `panels.rs` one) and re-applies on change. The OSD classes are fixed dark and `.sidebar` uses libadwaita colours, so the menus stay as they are. Risk: widgets drawn over the viewport with libadwaita colours (view cube labels, dimension entries) must stay readable in every combination (T-100).

**FR-23 (T-103 to T-107)**
- There is no central table: shortcuts are defined in `app.rs` (16), `viewport/actions.rs` (13 accelerators, 11 plain keys), `tools/builtin.rs` (per tool), `tools/ui.rs:668`, `sketching/tool.rs` (14 sketch letters plus constraint keys), and literals (browser F2/Delete, timeline Return/Alt+arrows, F1, Escape/Enter). One table module takes the editable ones (application, view, tools, sketch letters, F1, F2, Delete); the timeline keys, Escape and Enter stay fixed (AC-23.5). Overrides are stored as an `a{ss}` key (only changed actions). Display places (tooltips via `accels_for_action`, shortcuts window, `sketching/tool.rs` `tool_tip`, manual tables) read the table.
- Clash rule: global accelerators clash with any key; sketch letters clash with the viewport keys of the sketch. The settings page shows the owner of the key it refuses.

**FR-24 (T-108 to T-115)**
- Today the browser sections are a fixed enum `Group` and rows are a flat list with depth 0 or 1; nothing but the hidden set is saved, there is no drag and drop, and the document holds `bodies: Vec<Body>` and sketches as steps in the timeline.
- Groups are stored in the document: `Group { id, name, kind, parent, members }`, with `#[serde(default, skip_serializing_if)]` on `Document` and `RawDocument`. The format version stays 1 (an old file loads without groups; an old program refuses a file that has groups). `validate.rs` checks ids, parent, cycles, kind and single membership. Groups are not timeline steps and do not influence the rebuild; membership of new bodies is set after the rebuild (T-109).
- Browser: `RowKey::UserGroup(id)`, `build_rows` builds a tree to any depth inside the Sketches and Bodies sections. New group button, "Group" in the context menu and drag and drop (GTK `DragSource` and `DropTarget` on the rows, plus "Move to group" for the keyboard).
- A selected group of bodies is expanded to its bodies in `selection_changed` (`browser/mod.rs`) so every tool takes them as an ordinary selection; no tool code changes.

**Tests**
- Unit: gate of the camera moves, the three plane choices, `ScaleCentre` for solids and meshes and old-file loading, bar states, the Combine presets and the body take-over, palettes in all six combinations, the shortcut table (unique, parse, clashes, overrides), group validation and file round trip, `build_rows` with nesting.
- Smoke parts with real input (like T-79): camera, plane quads, bar and context menu, work-area scheme, rebinding, groups.

**Risks**
- Strict AC-19.1 removes the view turning to the plane when a sketch starts; the owner may want it back (a second switch).
- The shortcut table touches seven places and the manual tests that compare them; a missed place leaves a key that cannot be changed.
- Groups touch the file format and the browser at once; the old-file and broken-file tests (T-108, T-115) are the guard.
- Drag and drop in a `GtkListView` is new to this code base and may need the keyboard path as the main one.
- Scale on a face or point needs reference types that may not exist for a vertex (T-91).
- Release: the next release is likely 1.2.0 (new features); tagging and pushing wait for the owner.

## Part 11: On-canvas handles (FR-26; T-118 to T-125)

Status: Draft, waits for the owner's approval.

- Not researched in the code yet: the first task ([T-118](tasks.md#t-118)) is a design step. It starts from facts found for Part 10: overlays are drawn by `tools/paint.rs` with `ViewportColors`; picks run through `viewport/picking.rs` and `viewport/controls.rs`; dialogs are `forms/` sessions whose fields are `FieldValue::Text` expressions; the preview comes from the form on every change; the grid precision is in `LayoutStore`. The Developer reports the design (handle model, where the drag gesture is captured, how a drag reaches `FormSession`) and the Technical Lead approves it before the operations are built.
- Every handle is one-dimensional: a signed distance along a line or an angle about an axis. The same abstraction serves all operations, and each editor says which fields its handles drive and where they sit (profile centre and normal, body or group centre, picked edge or face).
- A drag only writes plain numbers with the field's unit; a field whose text is not a plain number (a parameter or a formula) keeps its text and the handle is locked.
- Handles are thick solid arrows (and a thick ring), drawn at constant screen size and take the click only within a few pixels, so the pick of FR-17 keeps working; they never move the camera (FR-19).
- Tests: unit tests of the binding (sync both ways, snapping, formula guard, reversal through zero) and a smoke part with real drags (T-123).
- Editing an existing step (T-132): the dialog's base model is the model as built just before that step (`forms/before.rs`: the form's document with the rollback marker set on the nearest earlier step that is not suppressed, rebuilt once on an engine fork when the dialog opens), so the arrows of Move, Scale and the pattern stand at the bodies as they were before the step. The arrows appear when that rebuild is done; with no step before it or a failing one there is no arrow.
- Risks: the hit test competing with picks, handles behind the camera or inside a body, and a drag during a running rebuild (the preview must not queue up; the existing preview debounce is reused).

## Part 12: Pick origin axes and planes in the viewport, and Scale per axis (FR-27, FR-25 extended; T-126 to T-131)

Status: Draft, waits for the owner's approval.

- **Picking (T-128 to T-131):** **Decision after review: origin axes and planes are not selection items; the viewport has its own click channel for origin picks (`viewport/origin_pick.rs`, `viewport/origin.rs`) and the asked field's `RefKind` decides what is wanted (`capture::origin_wanted`, `origin_value`), instead of new `PickFilter` variants.** axis fields already take straight edges by click (`forms/capture.rs` maps `ItemReference::Edge` to `AxisRef::Edge`); the origin axes and planes are only in the dialog lists (`candidates::axes`, `candidates::planes`). The field's `RefKind` tells which filter is active. Origin axes: a screen-space distance test to the three half-axes drawn by `draw_overlay`; origin planes: the ray-plane test added for the sketch plane choice (T-87), with the quads switched on by the active field instead of by the sketch tool alone. A click produces the same `RefValue` as the list choice. T-128 lists every axis and plane field of the dialogs found in the code before the work starts.
- **Scale per axis (T-126, T-127):** `ScaleStep` gets `factors: Option<[Expression; 3]>` (`#[serde(default, skip_serializing_if)]`; `None` is the old uniform step and keeps using `factor`). Solids need a general (non-uniform) transformation of the kernel bridge (`bridge.rs`, next to `scale_shape`), which converts curved surfaces into B-spline approximations; meshes scale their vertices about the centre. The dialog says so when the factors differ. **Flat faces stay planes (T-136, S-1):** `BRepBuilderAPI_GTransform` approximates every face as a B-spline surface, flat ones included. An affine map keeps planes planar, so `scale_axes_shape` afterwards finds each B-spline face that lies in a plane (`GeomLib_IsPlanarSurface`, 1e-6), gives it back a `Geom_Plane` (normal on the side of the surface normal, so the face orientation holds) and rebuilds the pcurves of its edges with `BRepLib::BuildPCurveForEdgeOnPlane`; the result is then checked like a new solid. Only truly curved faces stay approximations. Cheaper than rebuilding the topology by hand and exact for planes, so face identities (plane normal and centroid) map across the step. The dialog hint compares the evaluated factors (S-2).
- Risks: a plane or axis seen edge-on is hard to hit (the hit test uses a tolerance and the list stays as the fallback); the non-uniform transformation can produce invalid solids for unusual shapes (reported as a normal step error); both interact with FR-26 (three Scale arrows) and FR-18 (quad display), so they run after those.

## Part 13: Face-on view for sketches and plane hover feedback (FR-28, FR-29; T-140 to T-143)

Status: Approved by the owner's answers on 2026-12-31 (smooth turn keeping zoom, return to the held camera afterwards, hover on origin planes and planar faces).

- FR-28: where sketch mode starts (the sketch tool in `sketching/`), hold the current camera, animate the camera to look along the plane normal at the current look-at centre and distance, and restore the held camera when the sketch ends (finish, cancel, undo), unless the owner moved the camera meanwhile. This is the one exception to FR-19; Auto-fit stays as it is. Use the existing camera animation if there is one; otherwise a short (about 300 ms) ease on the frame clock.
- FR-29: reuse the hover and highlight machinery of FR-17/FR-27 for the plane choice: filled surface, visible outline, hint naming the item.
- The Developer records the facts it finds (files, functions) here before changing code, and tests: unit tests for the camera maths and the held/restore logic, smoke checks with real input.

### Facts found by the Developer (before the change)

All paths under `crates/daidalos-app/src/`.

- Camera: `viewport/camera.rs` `Camera::{pose, animate_to, jump_to, tick}` with `viewport/pose.rs` `Pose`, `Transition` (0.35 s ease, geometric zoom, shortest-arc turn); the frame clock is `Viewport::ensure_tick`. `Viewport::look_at_frame(&SketchFrame, animate)` (`viewport/widget.rs`) already turns the camera face-on (`SketchFrame::view_orientation`, target moved onto the plane, distance kept); `ToolHost::look_at_plane` calls it. Today `SketchTool::enter` (`sketching/tool.rs`) calls it only `if host.auto_fit()`; the palette button `look-at` calls it too.
- Every owner camera change (drag, scroll, pinch, view cube, view buttons, Fit, `zoom_by`) goes through `Viewport::user_moved` (`viewport/controls.rs`, `viewport/widget.rs`); that is the one place to learn that the owner moved the camera.
- A tool ends in `ToolController::finish` (`tools/tool.rs`) for every way out: Finish (`leave`), Escape, another tool (`cancel`), and an undo that removes the sketch step (`SketchTool::sync` returns `ToolState::Cancelled`). There is no end hook on `Tool` yet.
- Plane choice: `SketchTool` with `work == None` and `Start::Pick` (`Tool::origin_planes` shows the quads, `pick_filter` is `Faces`, mode `Select`). A click on a quad is `Viewport::click_at` -> `plane_observers` -> `ToolEvent::Action("plane-xy")`; a click on a face is the selection -> `take_selected_face`. The quads are drawn in `viewport/gl/passes.rs` `draw_planes` (hover fill via `DisplayOptions::origin_hover`) and `draw_overlay` (outlines). The hover of a face is `SelectionStore::hover`, drawn by `viewport/gl/highlight.rs` (tint only). `Viewport::hover_at` only looks at origin items while a dialog field has an origin handler (`origin_pick.rs`), so the sketch plane choice had no plane hover.
- The hint line is `Tool::hint`, written by `ToolController::sync` to `ToolHost::set_hint` at every event and clock tick (30 ms).
- Planar faces: `Model::face_plane(body, face)` (`None` for curved faces); the edges of a face: `Viewport::edges_of_face`.

### Design (as built)

- FR-28: `ToolHost::enter_sketch_view(&SketchFrame)` holds the camera's goal pose (the end of a running turn, else the pose) in `Viewport` state and turns to the plane (the `look-at` button keeps using `look_at_plane` and does not touch the held pose); `Tool::finished` is a new end hook that `ToolController::finish` calls, `SketchTool` answers with `ToolHost::leave_sketch_view`, which animates back to the held pose unless `user_moved` ran since. `ToolHost::auto_fit` is removed (Auto-fit is only the model fit now).
- FR-29: `Tool::plane_choice` / `ToolHost::set_plane_choice` switch `Viewport::hover_at` to the plane choice rule that the click uses (a planar face under the pointer, else the quad under it); the quad is lit with a bold outline, the face is tinted with an outline of its edges (`Frame::outline`); `ToolHost::hover_name` gives 'XY plane' / 'Face of <body>' to `SketchTool::tick`, which shows it in `hint`.

## Part 14: Text boxes for typed sizes in the sketch (FR-30; T-144 to T-147)

Status: Draft by the Technical Lead from the owner's request of 2026-12-31; starts after Part 13 is merged (same files).

- Today `sketching/numeric.rs` (`NumericInput`, `Field`) holds the typed text and the tools draw it as labels. Draw each field as a framed box (a Cairo/GSK overlay in the viewport next to the pointer, like the other sketch overlays) with a blinking cursor on the active one (frame-clock blink, no timers left behind), and the rest of the box states: live value (dimmed until typed), typed text, error with reason.
- Circle gets a second field, diameter, kept in step with the radius; Tab and Shift+Tab already move between fields and wrap.
- A selected circle, rectangle or line opens the same boxes with the element's size as the start values; Enter applies one `Session::edit` (one undo step) through the same path as a dimension edit.
- The Developer records the facts (files, functions) here first.

Facts (Developer, T-144 to T-146, recorded before the code):
- Today's readout: every drawing (`sketching/draw/*.rs`, `sketching/edit/{offset,corner}.rs`) answers `Drawing::readout` with the string of `NumericInput::display`; `Work::drawing_items` (`sketching/work.rs`) turns it into one `OverlayItem::Label` at the pointer plus (14, 34) px; `tools/paint.rs` `label`/`boxed` draw it. The dimension entry (`dimension/flow.rs` `entry_text`) shows its value in a `Tag`.
- New overlay item `OverlayItem::Fields { at, boxes: Vec<FieldBox>, cursor }` (`tools/overlay.rs`; `FieldBox { label, text, state: FieldState::{Live, Typed, Error(reason)}, active }`), painted by `tools/paint.rs::fields` as one row of framed boxes (label, frame, text, a vertical cursor line in the active box while `cursor` is on, the reason of an error under the row). `Drawing::readout` now returns `Option<Vec<FieldBox>>`; `NumericInput::boxes(live, document)` builds them and `NumericInput::display` stays as the text form for the tests.
- Blink: `Work::blink` is set from the clock tick (`SketchTool::tick(now)`: on for 530 ms, off for 530 ms), so the overlay changes twice a second and `ToolsUi::refresh` redraws it; no timer of its own.
- `NumericInput` (`sketching/numeric.rs`): `Tab` and the new `ToolKey::BackTab` (Shift+Tab, `tools/ui.rs::tool_key`, GTK `ISO_Left_Tab`) move between boxes with wrap-around even before anything is typed; `NumericInput::linked(fields, ratio)` makes box 1 follow box 0 (circle: radius and diameter x 2): typing in one clears the other, the other shows the derived value, `value(0)` is always the radius, `source()` tells which box was typed.
- Circle (`draw/circle.rs`): fields Radius and Diameter; a typed diameter becomes `Dimension::Diameter`, a typed radius `Dimension::Radius`.
- T-145: `sketching/element.rs` (new) holds `ElementEntry` (which element, its `NumericInput`, the sketch revision it was made for) and the pure part: `element_of(sketch, profiles, selected, profile_selected)` finds a selected circle (Radius, Diameter), a line (Length, Angle) or a rectangle (Width, Height: a selected profile or four selected lines whose outer loop is four axis-aligned lines) and the live values. `Work::element` follows the selection in `Work::sync_element` (called after every event and tick); `SketchTool::key` routes Tab, BackTab, digits, Backspace and Enter to it when no drawing, constraint or dimension tool is active. Enter applies it through `Work::commit_element` as one `store_as` undo step (the same path as `commit_dimension`): an existing dimension of that size is changed with `revalue`, else a `Dimension::{Radius, Diameter, Length}` is added with `apply`; a line angle sets the end point on the new angle and solves, and the angle that comes out must be the typed one, else the constraints are blamed and the sketch stays. A conflict is reported by the toast of `refuse` and the sketch stays as it was.
- Escape with typed text clears the text first (as `clear_typing`); letters stay with the tool shortcuts while a box is empty (`numeric::accepts`, AC-23).
