[spec](spec.md) · [spec (readable)](spec-humanreadable.md) · [plan](plan.md) · [plan (readable)](plan-humanreadable.md) · [tasks](tasks.md) · [tasks (readable)](tasks-humanreadable.md)

# Tasks: Core parametric modeling for 3D printing

Status: In progress


## Step 1: Project setup

- [x] <a id="t-1"></a>**T-1** Workspace, rustfmt (2 spaces), clippy limits, .editorconfig, LICENSE (MIT), README, version from git tag in build.rs ([FR-9](spec.md#fr-9-build-packaging-and-repository), [AC-9.3](spec.md#ac-9-3), [AC-9.5](spec.md#ac-9-5), [AC-9.6](spec.md#ac-9-6))

## Step 2: Geometry kernel

- [x] <a id="t-2"></a>**T-2** Kernel crate: C++ shim and cxx bridge, build.rs finding OCCT, error mapping, kernel lock ([FR-4](spec.md#fr-4-solid-features), [FR-9](spec.md#fr-9-build-packaging-and-repository), [AC-4.10](spec.md#ac-4-10), [AC-9.1](spec.md#ac-9-1))
- [x] <a id="t-3"></a>**T-3** Sketch wire to face building (lines, arcs, circles, ellipses, B-splines) and profile to face ([FR-3](spec.md#fr-3-sketching), [FR-4](spec.md#fr-4-solid-features), [AC-3.9](spec.md#ac-3-9), [AC-4.1](spec.md#ac-4-1))
- [x] <a id="t-4"></a>**T-4** Extrude, revolve, combine (join/cut/intersect), move/copy/scale, mirror and patterns ([FR-4](spec.md#fr-4-solid-features), [AC-4.1](spec.md#ac-4-1), [AC-4.2](spec.md#ac-4-2), [AC-4.6](spec.md#ac-4-6), [AC-4.7](spec.md#ac-4-7), [AC-4.9](spec.md#ac-4-9))
- [x] <a id="t-5"></a>**T-5** Sweep, loft, fillet, chamfer, shell, hole, draft, construction planes and axes, with golden tests ([FR-4](spec.md#fr-4-solid-features), [AC-4.3](spec.md#ac-4-3), [AC-4.4](spec.md#ac-4-4), [AC-4.5](spec.md#ac-4-5), [AC-4.8](spec.md#ac-4-8), [AC-4.10](spec.md#ac-4-10))
- [x] <a id="t-6"></a>**T-6** Tessellation with quality presets and face/edge ranges, queries (volume, area, bounding box, distance), STEP read/write ([FR-2](spec.md#fr-2-3d-viewport), [FR-7](spec.md#fr-7-export-for-3d-printing), [FR-8](spec.md#fr-8-browser-and-measuring), [FR-10](spec.md#fr-10-import-existing-models), [AC-7.2](spec.md#ac-7-2), [AC-7.4](spec.md#ac-7-4), [AC-8.2](spec.md#ac-8-2), [AC-8.3](spec.md#ac-8-3), [AC-10.1](spec.md#ac-10-1))

## Step 3: Sketch engine

- [x] <a id="t-7"></a>**T-7** Sketch entities and constraint/dimension residuals with Jacobians, finite-difference tests ([FR-3](spec.md#fr-3-sketching), [AC-3.2](spec.md#ac-3-2), [AC-3.3](spec.md#ac-3-3), [AC-3.4](spec.md#ac-3-4))
- [x] <a id="t-8"></a>**T-8** Levenberg-Marquardt solver with clusters and incremental dragging ([FR-3](spec.md#fr-3-sketching), [AC-3.5](spec.md#ac-3-5))
- [x] <a id="t-9"></a>**T-9** Degrees of freedom analysis, redundant and conflicting constraint detection ([FR-3](spec.md#fr-3-sketching), [AC-3.5](spec.md#ac-3-5), [AC-3.6](spec.md#ac-3-6))
- [x] <a id="t-10"></a>**T-10** Sketch operations: trim, extend, offset, mirror, patterns, sketch fillet, snapping candidates ([FR-3](spec.md#fr-3-sketching), [AC-3.7](spec.md#ac-3-7), [AC-3.8](spec.md#ac-3-8))
- [x] <a id="t-11"></a>**T-11** Profile finder: closed loops with holes and stable profile ids ([FR-3](spec.md#fr-3-sketching), [AC-3.9](spec.md#ac-3-9))

## Step 4: Document model and timeline

- [x] <a id="t-12"></a>**T-12** Document, steps, bodies, serde types and format version ([FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [FR-6](spec.md#fr-6-projects-and-files), [AC-6.4](spec.md#ac-6-4))
- [x] <a id="t-13"></a>**T-13** Expression parser with units, parameters, dependency graph and cycle detection ([FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [AC-5.4](spec.md#ac-5-4), [AC-5.5](spec.md#ac-5-5))
- [x] <a id="t-14"></a>**T-14** Rebuild engine with per-step cache, worker thread, progress and cancel ([FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [AC-5.2](spec.md#ac-5-2), [AC-5.6](spec.md#ac-5-6))
- [x] <a id="t-15"></a>**T-15** Stable references to faces and edges with geometric fallback and error reporting ([FR-4](spec.md#fr-4-solid-features), [FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [AC-4.10](spec.md#ac-4-10), [AC-5.2](spec.md#ac-5-2))
- [x] <a id="t-16"></a>**T-16** Timeline operations: rollback, rename, suppress, reorder with dependency check, delete with flagging ([FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [AC-5.1](spec.md#ac-5-1), [AC-5.3](spec.md#ac-5-3))
- [x] <a id="t-17"></a>**T-17** Undo/redo through document snapshots and command grouping ([FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [AC-5.7](spec.md#ac-5-7))
- [x] <a id="t-18"></a>**T-18** Mesh bodies in the model (view, measure, group for export) ([FR-10](spec.md#fr-10-import-existing-models), [AC-10.3](spec.md#ac-10-3))
- [x] <a id="t-19"></a>**T-19** Benchmark of a 50-step model and model-level end-to-end test (bracket with holes and fillets) ([FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [AC-5.6](spec.md#ac-5-6))

## Step 5: Files, export and import

- [x] <a id="t-20"></a>**T-20** Project file writer/reader (zip, JSON, STEP, thumbnail, atomic write) ([FR-6](spec.md#fr-6-projects-and-files), [AC-6.2](spec.md#ac-6-2), [AC-6.3](spec.md#ac-6-3))
- [x] <a id="t-21"></a>**T-21** Reader limits and hostile-file protection, version refusal and migration framework ([FR-6](spec.md#fr-6-projects-and-files), [AC-6.4](spec.md#ac-6-4), [AC-6.6](spec.md#ac-6-6))
- [x] <a id="t-22"></a>**T-22** STL reader/writer (binary and ASCII) ([FR-7](spec.md#fr-7-export-for-3d-printing), [FR-10](spec.md#fr-10-import-existing-models), [AC-7.1](spec.md#ac-7-1), [AC-10.3](spec.md#ac-10-3))
- [x] <a id="t-23"></a>**T-23** 3MF reader/writer ([FR-7](spec.md#fr-7-export-for-3d-printing), [FR-10](spec.md#fr-10-import-existing-models), [AC-7.1](spec.md#ac-7-1), [AC-10.3](spec.md#ac-10-3))
- [x] <a id="t-24"></a>**T-24** Export pipeline with presets and watertight check; STEP export; size check test against measure ([FR-7](spec.md#fr-7-export-for-3d-printing), [AC-7.1](spec.md#ac-7-1), [AC-7.2](spec.md#ac-7-2), [AC-7.3](spec.md#ac-7-3), [AC-7.5](spec.md#ac-7-5))
- [x] <a id="t-25"></a>**T-25** Import pipeline: STEP bodies, STL/3MF mesh bodies, units, embedding in project, hostile-file handling ([FR-10](spec.md#fr-10-import-existing-models), [AC-10.1](spec.md#ac-10-1), [AC-10.2](spec.md#ac-10-2), [AC-10.3](spec.md#ac-10-3), [AC-10.4](spec.md#ac-10-4), [AC-10.5](spec.md#ac-10-5), [AC-10.6](spec.md#ac-10-6))
- [x] <a id="t-26"></a>**T-26** Autosave and recovery; fuzz targets for STL, 3MF, project and STEP entry points ([FR-6](spec.md#fr-6-projects-and-files), [FR-10](spec.md#fr-10-import-existing-models), [AC-6.5](spec.md#ac-6-5), [AC-6.6](spec.md#ac-6-6), [AC-10.6](spec.md#ac-10-6))
  - Note (T-26b): AC-10.6 for STEP is covered by the child-process worker `daidalos-stepworker` (damaged files that crash OpenCascade are refused with an error).

## Step 6: Application shell and viewport

- [x] <a id="t-27"></a>**T-27** Application, window, header bar, split views, light/dark, about dialog, GSettings layout memory ([FR-1](spec.md#fr-1-application-shell-and-look), [AC-1.1](spec.md#ac-1-1), [AC-1.3](spec.md#ac-1-3), [AC-1.4](spec.md#ac-1-4))
- [ ] <a id="t-28"></a>**T-28** Compare with Stencil side by side and adjust spacing, icons and styling ([FR-1](spec.md#fr-1-application-shell-and-look), [AC-1.2](spec.md#ac-1-2))
- [x] <a id="t-29"></a>**T-29** GL viewport: renderer, shaded mesh, edges, grid, origin planes, shading modes ([FR-2](spec.md#fr-2-3d-viewport), [AC-2.4](spec.md#ac-2-4), [AC-2.6](spec.md#ac-2-6))
- [x] <a id="t-30"></a>**T-30** Camera: orbit/pan/zoom with mouse and touchpad, fit, perspective/ortho, view cube, standard views ([FR-2](spec.md#fr-2-3d-viewport), [AC-2.1](spec.md#ac-2-1), [AC-2.2](spec.md#ac-2-2), [AC-2.3](spec.md#ac-2-3))
- [x] <a id="t-31"></a>**T-31** ID-pass picking, hover and selection of faces/edges/vertices/bodies, multi-select ([FR-2](spec.md#fr-2-3d-viewport), [AC-2.5](spec.md#ac-2-5))
- [x] <a id="t-32"></a>**T-32** Browser panel and properties panel; measure tool ([FR-8](spec.md#fr-8-browser-and-measuring), [AC-8.1](spec.md#ac-8-1), [AC-8.2](spec.md#ac-8-2), [AC-8.3](spec.md#ac-8-3))
  - Note (T-32): the browser, properties panel and measure tool are in `daidalos-app` (`browser/`, `properties/`, `measure/`, `session/`). The eye of a body is the document's `visible` flag (`Document::set_body_visible`, undoable, no rebuild, exports follow it); sketches and construction geometry keep their visibility as session view state until T-35 draws them. Rename of a parameter that a step uses is refused until references can be updated.
- [x] <a id="t-33"></a>**T-33** Performance pass for 50 000 triangles and manual frame-rate test notes ([FR-2](spec.md#fr-2-3d-viewport), [AC-2.7](spec.md#ac-2-7))
  - Note (from T-29 review): profile the libepoxy lazy-stub per-call overhead and consider resolving the GL function pointers once.
  - Note (T-33): `daidalos --bench` (release build) orbits the deterministic `heavy` demo (50 296 triangles) and prints frame cost, frame clock rate, tessellation, upload, pick, model update and memory; `docs/performance.md` has the numbers (0.34 ms per frame on the development machine), the manual procedure with the GTK inspector and what was optimised (705 of 708 GL pointers were libepoxy lazy stubs, now resolved once: about 5 % less CPU per frame). AC-2.7 is not ticked: the owner verifies it by hand.

## Step 7: Tools in the UI

- [x] <a id="t-34"></a>**T-34** Tool framework, command integration, properties-panel dialogs with live preview ([FR-3](spec.md#fr-3-sketching), [FR-4](spec.md#fr-4-solid-features), [AC-4.10](spec.md#ac-4-10))
  - Note (T-34 done): the framework is `crates/daidalos-app/src/tools/` and `forms/` (see the app README). Commands run through `Session::edit` (one undo step; a closure may change several things, so no separate history group). The Extrude dialog is the proof; T-38/T-39 add the other dialogs as `StepEditor`s. A profile is chosen from a list until T-35 draws sketches; "Edit Feature" is in the browser's context menu of a body (double click still renames; T-40's timeline rows get double click). The preview replaces the real model in the viewport (not translucent) and its first rebuild runs the whole document on an engine of its own.
- [x] <a id="t-35"></a>**T-35** Sketch creation on plane/face and drawing tools (lines, rectangles, circles, arcs, ellipse, polygon, point, splines) ([FR-3](spec.md#fr-3-sketching), [AC-3.1](spec.md#ac-3-1), [AC-3.2](spec.md#ac-3-2))
  - Requirement (from T-34): overlay primitives `Arc` and `Glyph(icon)` (the framework has Polyline, Point, Circle, Label); more `ToolHost::snap` sources (edge ends, midpoints, sketch points, grid); sketches must expose their profiles to the viewport so the Extrude profile picker can pick in the viewport; `ViewportMode::Tool` tools get `ToolEvent::Pointer` with `sketch` coordinates, `clicks` and `dragged`.
- [x] <a id="t-36"></a>**T-36** Constraint and dimension tools, glyph overlay, state colours, conflict highlighting ([FR-3](spec.md#fr-3-sketching), [AC-3.3](spec.md#ac-3-3), [AC-3.4](spec.md#ac-3-4), [AC-3.5](spec.md#ac-3-5), [AC-3.6](spec.md#ac-3-6))
  - Requirement (from T-34): glyph overlay (constraint icons) needs the `Glyph` primitive; cross-field checks go in `StepEditor::validate`.
  - Note (T-36 done): constraint tools, dimension tools with expressions (stored in `SketchStep::bindings`, which the model already had), glyphs, state colours, status line, dragging and the properties lines are in `crates/daidalos-app/src/sketching/` (`constrain/`, `dimension/`, `glyphs.rs`, `status.rs`, `drag.rs`, `modes.rs`; see the app README, "Constraints, dimensions and states"). The inline entry is the tool's own text next to the label (a `NumericInput` in the overlay) and not a GTK entry; label positions are not stored in the file; no reference dimensions; the smoke watchdog is 150 s now.
- [x] <a id="t-37"></a>**T-37** Snapping, projection of body edges, trim/extend/offset/mirror/pattern tools, profile picking ([FR-3](spec.md#fr-3-sketching), [AC-3.7](spec.md#ac-3-7), [AC-3.8](spec.md#ac-3-8), [AC-3.9](spec.md#ac-3-9))
  - Requirement (from T-36): dimension expressions are stored in `SketchStep::bindings` by constraint index. Operations that rebuild geometry (trim, corner, offset, ...) must keep the constraint indices of dimensions stable, or move the bindings with them (`commit::set_sketch` drops a binding whose index is no dimension any more).
  - Note (T-37 done): snapping with ranked sources and a popover, projection of body edges (model: `rebuild/exec/project.rs`, the curves are real geometry of the rebuilt sketch behind `PROJECTED_BASE`, never stored), the edit tools (`sketching/edit/`: trim, extend, offset, mirror, rectangular and circular pattern through a form in the properties panel, fillet, chamfer, project) and profile picking (`SelectionItem::Profile`, the `Profiles` pick filter, sketch-mode hover and click, the Extrude dialog takes picked profiles) are described in the app README ("Snapping, projection, edit tools and profile picking") and the model README ("Projected edges"). Operations keep constraint ids, so bindings by index stay; dropped constraints are named in a toast. Not done: vertex projection (no vertex reference in the file), projected curves as cutters of trim/extend, Delete/Move/Rotate/Scale of the selection as tools and Move/Copy by dragging. The smoke run takes about 75 s now.
- [ ] <a id="t-38"></a>**T-38** Feature dialogs: extrude, revolve, sweep, loft, combine ([FR-4](spec.md#fr-4-solid-features), [AC-4.1](spec.md#ac-4-1), [AC-4.2](spec.md#ac-4-2), [AC-4.3](spec.md#ac-4-3), [AC-4.6](spec.md#ac-4-6))
  - Requirement (from T-34): feature dialogs implement `StepEditor`; sweep and loft need an ordered list field (add, remove, reorder) and `RefKind`/`RefValue` for paths and sketches; extent dialogs need plane and face references; follow the preview rule in the app README (references picked while a preview is shown must resolve against the base model).
- [ ] <a id="t-39"></a>**T-39** Feature dialogs: fillet, chamfer, shell, hole, draft, mirror, pattern, move/scale, construction geometry ([FR-4](spec.md#fr-4-solid-features), [AC-4.4](spec.md#ac-4-4), [AC-4.5](spec.md#ac-4-5), [AC-4.7](spec.md#ac-4-7), [AC-4.8](spec.md#ac-4-8), [AC-4.9](spec.md#ac-4-9))
  - Requirement (from T-34): faces and edges picked in the viewport while a preview is shown: see the preview rule in the app README (`reference_for` refuses meanwhile); construction dialogs need `RefKind`/`RefValue` for planes and axes.
- [ ] <a id="t-40"></a>**T-40** Timeline widget with rollback marker, reorder, context menu and error display ([FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [AC-5.1](spec.md#ac-5-1), [AC-5.2](spec.md#ac-5-2), [AC-5.3](spec.md#ac-5-3), [AC-4.10](spec.md#ac-4-10))
- [ ] <a id="t-41"></a>**T-41** Parameters dialog and expression entry in all numeric fields; undo/redo buttons ([FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [AC-5.4](spec.md#ac-5-4), [AC-5.5](spec.md#ac-5-5), [AC-5.7](spec.md#ac-5-7))

## Step 8: Files in the UI

- [ ] <a id="t-42"></a>**T-42** New/open/save/save as, recent files, unsaved-changes prompt, recovery prompt ([FR-6](spec.md#fr-6-projects-and-files), [AC-6.1](spec.md#ac-6-1), [AC-6.5](spec.md#ac-6-5))
  - Note (from T-32): remove the `#[cfg(test)]` gate on `Session::load_document` (`crates/daidalos-app/src/session/mod.rs`); opening a project loads through it.
- [ ] <a id="t-43"></a>**T-43** Export dialog (STL, 3MF, STEP, presets) and import dialog (units, detected size) ([FR-7](spec.md#fr-7-export-for-3d-printing), [FR-10](spec.md#fr-10-import-existing-models), [AC-7.1](spec.md#ac-7-1), [AC-7.2](spec.md#ac-7-2), [AC-7.4](spec.md#ac-7-4), [AC-10.4](spec.md#ac-10-4))

## Step 9: Packaging, CI and repository

- [ ] <a id="t-44"></a>**T-44** Desktop file, metainfo, GSettings schema, icons (chosen from the options) ([FR-9](spec.md#fr-9-build-packaging-and-repository), [AC-9.2](spec.md#ac-9-2))
- [ ] <a id="t-45"></a>**T-45** Flatpak manifest with OCCT module and vendored crates; install test on the owner's system ([FR-9](spec.md#fr-9-build-packaging-and-repository), [AC-9.2](spec.md#ac-9-2))
  - Packaging checklist (T-26b): install the `daidalos-stepworker` binary next to the application binary (or in `../libexec/`), absolute path, executable; the application never searches `PATH`. `DAIDALOS_STEP_WORKER` (absolute path) is only for other layouts. Linux only.
- [ ] <a id="t-46"></a>**T-46** CI workflow: fmt, clippy, tests, complexity script, xvfb smoke tests ([FR-9](spec.md#fr-9-build-packaging-and-repository), [AC-9.4](spec.md#ac-9-4), [AC-9.5](spec.md#ac-9-5))
- [ ] <a id="t-47"></a>**T-47** Release workflow on v*.*.* tags with build number and Flatpak bundle ([FR-9](spec.md#fr-9-build-packaging-and-repository), [AC-9.3](spec.md#ac-9-3), [AC-9.4](spec.md#ac-9-4))
- [x] <a id="t-50"></a>**T-50** Lower the GTK/libadwaita baseline to GTK 4.14 / libadwaita 1.5 (Debian 13, Ubuntu 24.04): lower the gtk4-rs/libadwaita-rs feature levels, replace or guard newer widgets (for example the shortcuts dialog), keep the UI intact on newer systems ([FR-9](spec.md#fr-9-build-packaging-and-repository), [AC-9.9](spec.md#ac-9-9))
- [x] <a id="t-51"></a>**T-51** Debian package: bundled OpenCascade, `.deb` built in an Ubuntu 24.04 container, runtime-only dependencies, install test in clean Debian 13 and Ubuntu 24.04 containers with no development/CAD/Qt/CGNS packages pulled in ([FR-9](spec.md#fr-9-build-packaging-and-repository), [AC-9.8](spec.md#ac-9-8), [AC-9.9](spec.md#ac-9-9))
  - Done in T-51 (`packaging/debian/`, ACs stay open until the owner installs on a real Debian/Ubuntu machine): `build-deb.sh` / `container-build.sh`, `test-install.sh` / `container-test.sh`, `README.md`. Reusable: T-44 takes over `data/` (desktop file, placeholder icon: the final icon is still the owner's choice) and the schema install; T-45 can reuse the private layout (`$ORIGIN` rpath, worker beside the binary, selection of the needed `libTK*` libraries by `readelf` NEEDED).
- [ ] <a id="t-48"></a>**T-48** Create private GitHub repository Daidalos and push (after the owner approves the plan) ([FR-9](spec.md#fr-9-build-packaging-and-repository), [AC-9.7](spec.md#ac-9-7))
- [ ] <a id="t-49"></a>**T-49** Final acceptance run: every AC checked, tester pass, status Done ([FR-1](spec.md#fr-1-application-shell-and-look), [FR-2](spec.md#fr-2-3d-viewport), [FR-3](spec.md#fr-3-sketching), [FR-4](spec.md#fr-4-solid-features), [FR-5](spec.md#fr-5-parametric-timeline-and-parameters), [FR-6](spec.md#fr-6-projects-and-files), [FR-7](spec.md#fr-7-export-for-3d-printing), [FR-8](spec.md#fr-8-browser-and-measuring), [FR-9](spec.md#fr-9-build-packaging-and-repository), [FR-10](spec.md#fr-10-import-existing-models))
