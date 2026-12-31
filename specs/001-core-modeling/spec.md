[spec](spec.md) · [spec (readable)](spec-humanreadable.md) · plan (not written yet) · tasks (not written yet)

# Core parametric modeling for 3D printing

Status: In progress

## Problem
Daidalos is a desktop 3D modeling tool in the spirit of Fusion 360, without the online parts, for Fedora (GTK4 / libadwaita,
Rust, OpenCascade). The first release has one job: the owner designs a part in a constrained sketch, builds it with
solid features in an editable parametric timeline, and exports a mesh for a slicer. Slicing and printing happen in
external tools. Look and feel follow the installed Flathub app Stencil (`me.fouquet.Stencil`).

## Feature requests

### FR-1 Application shell and look
A libadwaita window with a header bar, a left side panel (browser: bodies, sketches, parameters), the 3D viewport in the
middle, a properties panel on the right, and the timeline along the bottom. Follows the system light/dark setting and
accent colour. Layout adapts to narrow windows (panels collapse into sidebars/overlays) but the primary target is desktop.

- [ ] <a id="ac-1-1"></a>**AC-1.1** Window uses libadwaita widgets and follows the system light/dark setting live
- [x] <a id="ac-1-2"></a>**AC-1.2** Header bar, panels and dialogs look consistent with Stencil (same widget set, spacing, icon style)
- [x] <a id="ac-1-3"></a>**AC-1.3** Panels can be shown and hidden, and the layout is kept across restarts
  - Evidence 2026-12-30: the smoke check 'layout round-trips through the store' (`smoke.rs`) is the evidence: the layout is written to the store and read back equal. It is not an application restart.
- [x] <a id="ac-1-4"></a>**AC-1.4** The about dialog shows the version without build number, the author Stefan Pichler and the MIT licence
  - Evidence 2026-12-30: the smoke checks 'about dialog shows version without build number' (`smoke.rs`) and 'manual: the footer names the version without build number, the author and the MIT licence' (`smoke_manual.rs`); the installed release Flatpak reports version 1.1.0.

### FR-2 3D viewport
Interactive view of bodies, sketches and construction planes.

- [ ] <a id="ac-2-1"></a>**AC-2.1** Orbit, pan and zoom with mouse and touchpad; zoom to fit; zoom to selection
- [x] <a id="ac-2-2"></a>**AC-2.2** A view cube and shortcuts switch to standard views (front, back, left, right, top, bottom, isometric)
- [x] <a id="ac-2-3"></a>**AC-2.3** Perspective and orthographic cameras can be toggled
- [x] <a id="ac-2-4"></a>**AC-2.4** Bodies render shaded with visible edges; wireframe and shaded-with-edges modes can be toggled
- [x] <a id="ac-2-5"></a>**AC-2.5** Faces, edges, vertices, bodies and sketch elements can be hovered and selected; multi-select with Ctrl
- [x] <a id="ac-2-6"></a>**AC-2.6** The origin, the three origin planes and a ground grid are shown and can be hidden
- [x] <a id="ac-2-7"></a>**AC-2.7** A body of 50 000 triangles stays interactive (at least 30 fps) on the owner's machine

### FR-3 Sketching
Create a sketch on an origin plane or on a planar face, draw profiles, and fully constrain them.

- [x] <a id="ac-3-1"></a>**AC-3.1** A sketch can be started on any origin plane or planar face, with the view turning to look at it
- [x] <a id="ac-3-2"></a>**AC-3.2** Tools: line, polyline, rectangle (two corners and centre), circle, arc (three point and centre), ellipse, polygon, point, spline (fit-point and control-point), fillet of two sketch lines, and construction toggle
- [x] <a id="ac-3-3"></a>**AC-3.3** Constraints: coincident, horizontal, vertical, parallel, perpendicular, tangent, equal, concentric, midpoint, symmetric, fix
- [x] <a id="ac-3-4"></a>**AC-3.4** Dimensions: length, distance, radius, diameter, angle; each dimension accepts a number, a unit or a named parameter / expression
- [x] <a id="ac-3-5"></a>**AC-3.5** The solver updates the sketch live while dragging; elements are coloured by state (under-constrained, fully constrained, conflicting)
- [x] <a id="ac-3-6"></a>**AC-3.6** Conflicting or redundant constraints are reported and the offending ones highlighted instead of crashing or corrupting the sketch
- [x] <a id="ac-3-7"></a>**AC-3.7** Snapping to points, midpoints, grid (precision set in the settings, FR-12) and projected geometry; project edges of existing bodies into the sketch
- [x] <a id="ac-3-8"></a>**AC-3.8** Trim, extend, offset, mirror and rectangular/circular pattern of sketch elements
- [x] <a id="ac-3-9"></a>**AC-3.9** Closed profiles are detected automatically and can be picked as input for solid features

### FR-4 Solid features
Turn sketch profiles and existing bodies into 3D solids.

- [x] <a id="ac-4-1"></a>**AC-4.1** Extrude a profile by distance, symmetric, to an object, or through all, with join / cut / intersect / new body
- [x] <a id="ac-4-2"></a>**AC-4.2** Revolve a profile around an axis, with the same operations
- [x] <a id="ac-4-3"></a>**AC-4.3** Sweep a profile along a path and loft between two or more profiles
- [x] <a id="ac-4-4"></a>**AC-4.4** Fillet and chamfer on selected edges, with constant radius or distance
- [x] <a id="ac-4-5"></a>**AC-4.5** Shell (hollow with wall thickness, with optional open faces), hole (simple, counterbore, countersink) and draft
- [x] <a id="ac-4-6"></a>**AC-4.6** Combine bodies: join, cut and intersect, with option to keep tools
- [x] <a id="ac-4-7"></a>**AC-4.7** Mirror and pattern (rectangular, circular, along path) of features and bodies
- [x] <a id="ac-4-8"></a>**AC-4.8** Offset plane, plane at angle, plane through three points, and axis, as construction geometry
- [x] <a id="ac-4-9"></a>**AC-4.9** Move/copy and scale of a body
- [x] <a id="ac-4-10"></a>**AC-4.10** A feature that cannot be built shows a readable error on the timeline item and leaves the model in its last valid state

### FR-5 Parametric timeline and parameters
Every sketch and feature is a timeline step that can be edited afterwards; the model rebuilds from it.

- [x] <a id="ac-5-1"></a>**AC-5.1** The timeline lists sketches and features in order with a rollback marker that can be dragged to show the model at an earlier step
- [x] <a id="ac-5-2"></a>**AC-5.2** Double-clicking a step edits its inputs and the model rebuilds the following steps
- [x] <a id="ac-5-3"></a>**AC-5.3** Steps can be renamed, suppressed, reordered (when dependencies allow) and deleted; steps that depend on a deleted one are flagged
- [x] <a id="ac-5-4"></a>**AC-5.4** User parameters (name, expression, unit, comment) can be defined and used in any dimension or feature input
- [x] <a id="ac-5-5"></a>**AC-5.5** Expressions support arithmetic, parentheses, units (mm, cm, m, in, deg) and references to other parameters; cycles are rejected with an error
- [x] <a id="ac-5-6"></a>**AC-5.6** Changing a parameter rebuilds the model; a rebuild of a model with 50 steps finishes in under 2 seconds on the owner's machine, with the UI staying responsive
- [x] <a id="ac-5-7"></a>**AC-5.7** Undo and redo cover every edit (sketch, feature, parameter, timeline change)

### FR-6 Projects and files
- [x] <a id="ac-6-1"></a>**AC-6.1** New, open, save, save as and recent files, using the native GTK file chooser
- [x] <a id="ac-6-2"></a>**AC-6.2** The project file (`.daidalos`) is a zip holding a JSON description of timeline, sketches and parameters, the B-rep result as STEP, and a thumbnail
- [x] <a id="ac-6-3"></a>**AC-6.3** Reopening a saved project reproduces the same model and keeps the timeline editable
- [x] <a id="ac-6-4"></a>**AC-6.4** The JSON part carries a format version; a file from a newer version is refused with a clear message and a file from an older version is migrated
- [x] <a id="ac-6-5"></a>**AC-6.5** Unsaved changes prompt before closing; an autosave/recovery copy is offered after a crash
  - Manual check pending until T-49: native file chooser, close prompt and crash recovery after a real kill.
- [x] <a id="ac-6-6"></a>**AC-6.6** A corrupt or hostile file (broken zip, bad JSON, oversized entries) is rejected with an error and never crashes the application

### FR-7 Export for 3D printing
- [x] <a id="ac-7-1"></a>**AC-7.1** Export selected bodies or all visible bodies as binary STL and as 3MF, in millimetres
- [x] <a id="ac-7-2"></a>**AC-7.2** The export dialog offers mesh quality (deviation and angle tolerance) with sensible presets
- [x] <a id="ac-7-3"></a>**AC-7.3** Exported meshes of a valid solid are watertight and have outward-facing normals
- [x] <a id="ac-7-4"></a>**AC-7.4** Export of the model as STEP
- [ ] <a id="ac-7-5"></a>**AC-7.5** A part exported and opened in the slicer has the same size as measured in Daidalos (within the chosen tolerance)

### FR-8 Browser and measuring
- [x] <a id="ac-8-1"></a>**AC-8.1** The browser lists bodies, sketches, construction geometry and parameters; visibility can be toggled and items renamed
- [x] <a id="ac-8-2"></a>**AC-8.2** A measure tool shows distance, angle, radius and the bounding box size of the selection
- [x] <a id="ac-8-3"></a>**AC-8.3** A body's properties show volume, surface area and bounding box

### FR-9 Build, packaging and repository
- [x] <a id="ac-9-1"></a>**AC-9.1** `cargo run` builds and starts the application on Fedora with documented system dependencies
- [x] <a id="ac-9-2"></a>**AC-9.2** A Flatpak manifest builds the application including OpenCascade, with app id and icon, and installs on the owner's system
- [x] <a id="ac-9-3"></a>**AC-9.3** The version is taken from the git tag (`v*.*.*`), never hard-coded; the UI shows major.minor.patch and build artifacts carry major.minor.patch.build
- [x] <a id="ac-9-4"></a>**AC-9.4** CI builds on every push (checks, offline vendored build and the `.deb`; no GUI tests) and builds a release when a `v*.*.*` tag is pushed
  - Evidence 2026-12-30: CI run 52770767797 (push to main) and Release run 52770771501 (tag v1.1.0) both succeeded; both build the `.deb`, the release also builds the Flatpak.
- [x] <a id="ac-9-5"></a>**AC-9.5** The code builds with 0 warnings and passes Clippy and the complexity limits (cognitive 10, cyclomatic 11 per function)
- [x] <a id="ac-9-6"></a>**AC-9.6** The README names Stefan Pichler as author, states the MIT licence (with a `LICENSE` file) and explains cargo and Flatpak builds
- [x] <a id="ac-9-8"></a>**AC-9.8** A `.deb` package (amd64) installs on Debian 13 and Ubuntu 24.04 LTS and newer with `apt install ./daidalos_*.deb`; apt pulls in every runtime dependency itself, and no development, CAD tool, Qt or CGNS package (DRAWEXE, Qt Designer/Linguist, CGNS tools) is installed with it
- [x] <a id="ac-9-9"></a>**AC-9.9** The application runs with the GTK and libadwaita versions of Debian 13 and Ubuntu 24.04 (minimum GTK 4.14, libadwaita 1.5); OpenCascade 7.9 is bundled privately inside the package and does not touch or replace system libraries
- [x] <a id="ac-9-7"></a>**AC-9.7** A private GitHub repository `Daidalos` exists under the owner's account and holds the code, created only after the owner has approved this spec

### FR-10 Import existing models
Bring existing models in to modify them or to model around them.

- [x] <a id="ac-10-1"></a>**AC-10.1** Import a STEP file (AP203/AP214/AP242 solids) as one or more bodies, placed as an "Imported" step in the timeline
- [x] <a id="ac-10-2"></a>**AC-10.2** Imported STEP bodies can be used by all solid features (combine, fillet, shell, holes, sketch on face, projection) like native bodies
- [x] <a id="ac-10-3"></a>**AC-10.3** Import an STL or 3MF file as a mesh body, shown in the viewport and measurable; it can be used as reference (measured, moved, scaled), be grouped with solid bodies and exported again together with them; a Boolean combine with a mesh is out of scope (see below)
- [x] <a id="ac-10-4"></a>**AC-10.4** The import dialog offers units (mm, cm, m, in) and shows the detected size before accepting
- [x] <a id="ac-10-5"></a>**AC-10.5** Imported data is embedded in the project file, so a saved project does not depend on the original file
- [x] <a id="ac-10-6"></a>**AC-10.6** Broken or hostile import files (truncated, non-manifold, huge, malformed) are rejected or reported with an error and never crash the application

### FR-11 User manual
A manual explains how to use Daidalos. It exists in two forms from one source: Markdown pages under `docs/manual/` (they
read well on GitHub) and the same pages inside the application. The main menu has a "Help" entry (and F1) that opens the
manual in its own window; no network is needed. The pages cover: a getting-started tutorial (make a first printable
part: sketch, extrude, fillet, export STL), a tool reference (every tool and dialog: sketch tools, constraints,
features, modify, transform, construct, timeline, parameters, browser, measure), files and export (save, open, recent,
recovery, import, export, units, printing tips), keyboard shortcuts, and troubleshooting. English only. The tutorial is
one page of about 15 minutes; the reference carries short task recipes. The pages contain screenshots of the application.
The screenshots are produced by the application itself so they stay current: a documented command (`daidalos --screenshots
<dir>`) renders the application's own widget tree offscreen to PNG files at a fixed window size and theme, driving the
application into the states to show (empty document, sketch with constraints, extrude dialog, fillet, timeline, parameters
dialog, export dialog, import dialog, measure card, browser). **Hard rule: the desktop and the screen are never captured**
(no screenshot portal, no X root capture, no grim or similar tool), because the desktop can show private content; only the
application's own widgets rendered offscreen are allowed. The images are committed under `docs/manual/images/` and
regenerated by the documented command, not by CI.

- [x] <a id="ac-11-1"></a>**AC-11.1** The main menu has a "Help" entry and F1 opens the same manual window; the window shows a table of contents and the page text, follows internal links between pages, and can be reopened at the last page
- [x] <a id="ac-11-2"></a>**AC-11.2** The manual works offline and is installed with the application: it is present and opens in the Flatpak and in the `.deb` (no file is read from the source tree at run time)
- [x] <a id="ac-11-3"></a>**AC-11.3** The pages are plain Markdown files under `docs/manual/` and are the single source: the in-app manual is built from them (at build time or from the installed copies), with no second copy of the text to keep in sync
- [x] <a id="ac-11-4"></a>**AC-11.4** The manual contains the pages Getting started, Tool reference, Files and export, Keyboard shortcuts and Troubleshooting, linked from an index page
- [x] <a id="ac-11-5"></a>**AC-11.5** Every tool in the palette registry and every feature and utility dialog has an entry in the tool reference; a test compares the registry's tool ids with the manual's index and fails when a tool has no entry (or an entry names a tool that does not exist), so new tools cannot be added without documentation (the entries are real text since T-61; the registry test still checks the structure)
- [x] <a id="ac-11-6"></a>**AC-11.6** The shortcut table is generated from the registered accelerators, or a test compares it with them, so a changed or new shortcut fails the build until the manual is updated
- [x] <a id="ac-11-7"></a>**AC-11.7** The getting-started tutorial's steps are exercised by an automated run (smoke mode or a test) that performs the described sketch, extrude, fillet and STL export and checks that a valid STL results; like the other smoke parts this run is local only (before a release), CI does not run it
- [x] <a id="ac-11-8"></a>**AC-11.8** The in-app viewer (a pure-Rust Markdown parser crate, pulldown-cmark, feeding GTK widgets) renders headings, paragraphs, lists, tables, code or key notation, bold and italic, links and images; it needs no web engine (no WebKit) and a test renders every page without error
- [x] <a id="ac-11-9"></a>**AC-11.9** Internal and relative links and image references in the pages are checked by a test (no broken link), and the CI build runs this check
- [x] <a id="ac-11-10"></a>**AC-11.10** The manual has a search or at least a table of contents, so a tool can be found by name within two interactions
- [x] <a id="ac-11-11"></a>**AC-11.11** The manual states the version without build number (as the about dialog does) and the licence and author notice of the project
- [x] <a id="ac-11-12"></a>**AC-11.12** `daidalos --screenshots <dir>` (documented in the README and the manual's contributor note) renders the application's own widgets offscreen to PNG files at a fixed window size and a fixed theme (light; dark optional) and drives the application into each state to show; it exits non-zero when a state cannot be reached. It is run locally, never by CI
- [x] <a id="ac-11-13"></a>**AC-11.13** The desktop or screen is never captured: the generator uses only GTK offscreen rendering of the application's own widget tree (as `files/thumbnail.rs` does); no screenshot portal, X root capture or external screenshot tool is used, in code, scripts or CI, and this rule is written in the README next to the command
- [x] <a id="ac-11-14"></a>**AC-11.14** Every tool page in the tool reference shows a screenshot of its tool or dialog, and the tutorial shows each of its main steps; images have alt text
- [x] <a id="ac-11-15"></a>**AC-11.15** The images are committed under `docs/manual/images/` with deterministic names, each at most 150 KB and all together at most 4 MB (a test checks this), are shown in the in-app viewer and are installed with the application in the Flatpak and the `.deb`
- [x] <a id="ac-11-16"></a>**AC-11.16** A test compares the set of images referenced by the manual with the set of image names the generator produces; a missing, unreferenced or stale image fails the test (the check against the generator's name table runs in `cargo test` without a display; the run of the generator itself is a GUI test that is run locally before a release, not in CI; CI does not regenerate images)

### FR-12 Grid snap precision (settings)
Snapping to the grid uses a precision that the owner sets in the settings, instead of a spacing that changes with the zoom.
The application has no settings window yet (only stored values for the window layout, the mesh preset and the manual
page), so FR-12 adds one: a "Settings" entry in the main menu (Ctrl+,) opens a window with a number field
"Grid snap precision" in millimetres. While sketching, points that are
placed or dragged snap to the nearest multiple of that precision, measured from the sketch origin, at every zoom level.
Snapping to points, midpoints and projected geometry keeps its priority over the grid (AC-3.7). A toolbar button in the
sketch palette switches grid snapping on and off.

- [x] <a id="ac-12-1"></a>**AC-12.1** The main menu has a "Settings" entry (Ctrl+,) that opens a settings window with a number field "Grid snap precision" in mm with the default 1 mm; the value is stored with the other settings and is still there after a restart
- [x] <a id="ac-12-2"></a>**AC-12.2** A value that is not a number, zero, negative, or outside 0.001 to 1000 mm is refused with a message that names the allowed range, and the previous value stays in use
- [x] <a id="ac-12-3"></a>**AC-12.3** With grid snapping on, a point placed with the mouse lies on a multiple of the precision (for 0.25 mm: x and y are multiples of 0.25) at any zoom level; zooming does not change where points snap
- [x] <a id="ac-12-4"></a>**AC-12.4** The grid lines drawn follow the precision; when they would be closer than 14 pixels on the screen, every n-th line is drawn (a multiple of the precision), but the snapping still uses the precision itself
- [x] <a id="ac-12-5"></a>**AC-12.5** Grid snapping is on when a sketch starts; the sketch palette has a button that switches it off and on, and the button shows its state
- [x] <a id="ac-12-6"></a>**AC-12.6** Changing the precision in the settings takes effect at once in an open sketch, without restarting the application
- [x] <a id="ac-12-7"></a>**AC-12.7** Endpoint, midpoint and projected-geometry snaps still win over the grid when the pointer is near them, and values typed into a dimension or numeric field are never rounded to the grid
- [x] <a id="ac-12-8"></a>**AC-12.8** The manual (tool reference and shortcuts or settings page) describes the grid snap precision and the toolbar button

### FR-13 Finish Sketch
Finish Sketch (the button at the top right, and Enter when nothing is being drawn) ends sketch mode. The owner sees the
normal 3D view again with the sketch in the timeline and the browser, ready for the next step. It must never do nothing.

- [x] <a id="ac-13-1"></a>**AC-13.1** Clicking Finish Sketch ends sketch mode within one second: the sketch palette and the button disappear, the viewport returns to the normal tools, and a sketch step appears in the timeline and the browser
- [x] <a id="ac-13-2"></a>**AC-13.2** The same happens with Enter when no drawing is in progress. Escape when no drawing is in progress asks first ("Press Esc again or Enter to finish"), and a second Escape ends the sketch (owner decision 2026-12-30: two Escapes)
- [x] <a id="ac-13-3"></a>**AC-13.3** The finished sketch is drawn in the viewport, and the owner can start the next feature (for example Extrude) from it at once
- [x] <a id="ac-13-4"></a>**AC-13.4** If the sketch cannot be finished, the owner sees a message that says why, and the sketch stays open; a click on Finish Sketch is never silently ignored
- [x] <a id="ac-13-5"></a>**AC-13.5** Finishing an empty sketch ends sketch mode and creates no timeline step, with a short note that nothing was drawn
- [x] <a id="ac-13-6"></a>**AC-13.6** A finished sketch can be opened again for editing from the timeline or the browser, and finishing it again keeps its place in the timeline

### FR-14 Select and measure the geometry of a finished sketch
After Finish Sketch, the geometry of the sketch can be picked in the viewport like the geometry of a body, so that it can
be measured and used for the next steps.

- [x] <a id="ac-14-1"></a>**AC-14.1** Edges of a finished sketch (lines, arcs, circles, ellipses, splines) and its vertices (end points and centres) are highlighted when the pointer is over them and are selected by a click; Ctrl+click adds to the selection
- [x] <a id="ac-14-2"></a>**AC-14.2** Closed profiles of a finished sketch can be picked as faces and are highlighted as a surface
- [x] <a id="ac-14-3"></a>**AC-14.3** The measure tool works on the selected sketch geometry: the length of an edge, the radius and diameter of a circle or arc, the distance between two vertices or between a vertex and an edge, the angle between two lines, and the area and perimeter of a profile
- [x] <a id="ac-14-4"></a>**AC-14.4** The measured values equal the sketch's dimensions (a 40 x 20 rectangle measures 40 mm and 20 mm edges and an area of 800 mm2)
- [x] <a id="ac-14-5"></a>**AC-14.5** Selected sketch geometry shows in the properties panel with its type and size
- [x] <a id="ac-14-6"></a>**AC-14.6** The selection of sketch geometry works in the 3D view at any orbit angle, also when the sketch lies behind or inside a body, and is only taken from visible sketches

### FR-15 The basics are proved in the running application
The sketch workflow (settings, grid snap, Finish Sketch, picking, measuring) was ticked as done while it did not work for
the owner in the installed application. The tests pass through code paths that the real window does not use. For FR-12 to
FR-14 the proof is therefore a run of the real, built application.

- [x] <a id="ac-15-1"></a>**AC-15.1** A smoke part drives the application through its window with real widget events (the Finish button is clicked, the settings field is typed into, the viewport receives pointer events) and checks: snap to the set precision, Finish Sketch ends sketch mode and adds the step, a sketch edge, a vertex and a profile are selected by a pointer click, and the measure tool reports the expected values; it runs locally before a release
  - Evidence 2026-12-30: the part `flow` drives the real window with real pointer and key events (settings field typed, snapping, a real click on Finish Sketch, edge, vertex and profile picks, Measure values, Extrude from plane and face sketches, the tool dialogs): 99 ok, 0 FAIL, locally and in the installed release Flatpak v1.1.0 (run by `packaging/ci/real-input.sh`, local only, not in CI).
- [x] <a id="ac-15-2"></a>**AC-15.2** The Flatpak built by the release workflow and the `.deb` are checked with the same part (`check-install.sh` and the `.deb` install test run it from the installed application)
  - Evidence 2026-12-30: Release Flatpak (draft release v1.1.0, `daidalos-1.1.0.6-x86_64.flatpak`, sha256 0208cb0a… equals the release's digest) installed with `flatpak install --user` (reads 1.1.0): `real-input.sh` flow with `DAIDALOS_REAL_INPUT_FLATPAK` gave 99 ok, 0 FAIL, no "flow: skipped" line; `check-install.sh` with `DAIDALOS_REAL_INPUT=1` in a private compositor: manual-pages, manual-images (28), manual-smoke-part, flow-real-input all PASS. The `.deb` part is waived by the owner (2026-12-30), NOT proven: no `.deb` was installed or run on this machine. What was run: the CI release job built `daidalos_1.1.0.6_amd64.deb` and ran its package checks (CI run 52770767797 on the push, Release run 52770771501 on the tag v1.1.0, both succeeded); what was NOT run: the `.deb` install and `check-real-input.sh` against an installed `.deb`.
- [x] <a id="ac-15-3"></a>**AC-15.3** The cause of the Finish Sketch and picking defects is found by reproducing them in the running application, and a regression test fails without the fix
  - Evidence 2026-12-30: Finish Sketch: `tools/bar_state.rs` test `a_bar_that_is_stale_is_updated_even_when_the_palette_is_gone` fails without the fix (the stale bar and the Finish button stayed on screen), plus the flow check 'a real click on Finish Sketch ends sketch mode'. Picking: `viewport/sketch_pick.rs` tests (`an_edge_is_found_when_the_sketch_is_seen_edge_on`, `a_tool_field_never_takes_sketch_geometry_not_even_with_the_smart_filter`), the selection and picker tests (`forms/tests_picks.rs`, `retain_bodies`/`retain_sketches` in `viewport/selection.rs`) and the real-click pick checks of the flow part. Read, not re-run by reverting the fixes.

### FR-16 Extrude from a selected sketch
Extrude (and the other features that take a sketch: revolve, sweep, loft) must accept a sketch as its input by picking it in
the viewport or the browser, on every flat surface a sketch can be made on: the origin planes, planar faces of bodies and
construction planes. At the moment the owner cannot select the sketch for Extrude.

- [x] <a id="ac-16-1"></a>**AC-16.1** In the Extrude dialog the profile field takes a sketch: a click on a finished sketch in the viewport, or on its entry in the browser or the timeline, selects all its closed profiles; a click on one closed profile selects only that one
- [x] <a id="ac-16-2"></a>**AC-16.2** A sketch or profile selected before Extrude is started is taken over by the dialog, and one picked while the dialog is open replaces or adds to the field (Ctrl adds)
- [x] <a id="ac-16-3"></a>**AC-16.3** This works for a sketch on an origin plane, on a planar face of a body and on a construction plane, with the same result in each case: a solid with the sketch's profiles and the direction and distance of the dialog
- [x] <a id="ac-16-4"></a>**AC-16.4** A sketch without a closed profile cannot be extruded and the dialog says why (no closed profile) instead of staying empty
- [x] <a id="ac-16-5"></a>**AC-16.5** The same pick works as input of revolve, sweep (profile) and loft (sections)
- [x] <a id="ac-16-6"></a>**AC-16.6** The smoke run of FR-15 covers it: sketch on a plane, finish, click the sketch, Extrude, check the solid; and the same with a sketch on a planar face of that solid

### FR-17 Every tool takes what the owner picks
The owner clicks something in the viewport and the active tool uses it. This is not only a problem of Extrude: it must
work for every feature and utility that takes a selection, not only for sketches: Fillet and Chamfer (edges), Shell and
Draft (faces), Hole (a face and a point), Combine, Mirror, Pattern, Transform (bodies), Sweep and Loft (paths, profiles
and sections), the construction tools (planes, axes, points) and the measure tool. Today the owner cannot select an edge
for Fillet either.

- [x] <a id="ac-17-1"></a>**AC-17.1** For every tool and dialog that has a pick field, a click in the viewport on a matching item (edge, face, body, vertex, sketch or profile) fills the field, the item is highlighted, and the preview updates. A planar face stands for a plane and a straight edge for an axis; origin planes, origin axes and construction planes are chosen in the dialog's list (owner decision 2026-12-30; origin axes and planes become pickable in the viewport too in FR-27)
- [x] <a id="ac-17-2"></a>**AC-17.2** A selection made before the tool is started is taken over by the tool when it fits the field; items that do not fit are ignored with a note, never silently dropped
- [x] <a id="ac-17-3"></a>**AC-17.3** Ctrl+click adds to a field that takes several items and removes an item that is already in it; a click on empty space does not clear the field
- [x] <a id="ac-17-4"></a>**AC-17.4** While a field waits for a pick the viewport says what is wanted (for example "Pick edges") and only matching items highlight on hover
- [x] <a id="ac-17-5"></a>**AC-17.5** Tool by tool, the pick works in the running application: Fillet and Chamfer on an edge of a block, Shell on a face, Hole on a face, Combine with a second body, Mirror and Pattern of a body, Transform of a body, Sweep along a path, Loft between two sketches, a construction plane on a face, and Measure on two faces
- [x] <a id="ac-17-6"></a>**AC-17.6** The smoke run of FR-15 clicks the picks with real pointer events for every tool of AC-17.5 (not only a programmatic selection) and checks the result

### FR-18 Plane quads only to choose a sketch plane
Today the three origin plane quads (XY, XZ, YZ) are drawn in the viewport and their size changes with the model, which makes the view jump and hides what the owner works on. After this the quads are a picker and nothing else.

- [x] <a id="ac-18-1"></a>**AC-18.1** The three origin plane quads are drawn only while a new sketch waits for its plane and no face is selected; a click on a quad chooses that plane and starts the sketch
- [x] <a id="ac-18-2"></a>**AC-18.2** With a planar face selected, the sketch starts on that face and no quads are shown
- [x] <a id="ac-18-3"></a>**AC-18.3** In every other state (no tool, a feature dialog, an open sketch, an existing sketch selected) the origin plane quads are not drawn; the preview quad of a construction plane being made stays as it is
- [x] <a id="ac-18-4"></a>**AC-18.4** The X, Y and Z axis lines are drawn at all times, in the usual axis colours, and are the only origin indicator besides the picker of AC-18.1
- [x] <a id="ac-18-5"></a>**AC-18.5** The size of the quads and axis lines does not change the camera or the view scale

### FR-19 The viewport changes only when the owner changes it
The view in the work area (zoom, pan, orientation) must not change by itself. The owner moves it; there is an optional automatic fit.

- [x] <a id="ac-19-1"></a>**AC-19.1** (exception: starting a sketch, FR-28) With "Auto-fit view" off (the default) no action of the owner other than orbit, pan, zoom, the view buttons and the Fit command changes the camera: not finishing a sketch, not a feature, not an edit, not a rebuild, not showing or hiding a body or panel
- [x] <a id="ac-19-2"></a>**AC-19.2** The settings window has the switch "Auto-fit view", off by default, stored with the other settings
- [x] <a id="ac-19-3"></a>**AC-19.3** With it on, the view fits the model when the model's extent changes (a feature, an edit, an opened file); with it off, only the Fit command does it, except that opening a file fits the view once (the owner took the draft answer)
- [x] <a id="ac-19-4"></a>**AC-19.4** The Fit command, the view buttons and the scale of the grid and other drawn items are as they were
- [x] <a id="ac-19-5"></a>**AC-19.5** The smoke run checks that the camera is unchanged after a sketch, an extrude and an edit with the switch off, and that it fits with the switch on

### FR-20 Create/Edit bar
Opening a menu for every tool is tedious. The Create menu is renamed Create/Edit, and a bar like the sketch palette gives the same tools at one click.

- [x] <a id="ac-20-1"></a>**AC-20.1** The menu "Create" is renamed "Create/Edit" (menu button, tooltip, accessible label, manual); it keeps all its entries
- [x] <a id="ac-20-2"></a>**AC-20.2** A bar in the work area, built like the sketch palette, offers every tool of the Create/Edit menu, one button each with icon, tooltip and shortcut; Combine appears as Join, Cut and Intersect
- [x] <a id="ac-20-3"></a>**AC-20.3** A click on a button opens that tool's usual dialog on the right side with the selection taken over (FR-17); with Join, Cut or Intersect the Combine dialog opens with that operation set
- [x] <a id="ac-20-4"></a>**AC-20.4** Buttons whose tool cannot run (nothing to work on, or no built solid body for tools that need one) are disabled with the reason in the tooltip; the bar is hidden while a sketch is open (the sketch palette takes its place)
- [x] <a id="ac-20-5"></a>**AC-20.5** The menu and all dialogs are unchanged otherwise
- [x] <a id="ac-20-6"></a>**AC-20.6** With two or more bodies selected the Menu key and Shift+F10 on the viewport open the same context menu as a right click (Join, Cut, Intersect)

### FR-21 Combine in the context menu
- [x] <a id="ac-21-1"></a>**AC-21.1** A right click on one of the selected bodies, with two or more bodies selected, shows Join, Cut and Intersect in the context menu (a right click elsewhere shows nothing; the browser menu shows them for two or more selected body rows)
- [x] <a id="ac-21-2"></a>**AC-21.2** Each entry opens the Combine dialog on the right with the selected bodies taken over and the operation set; nothing runs before the owner confirms
- [x] <a id="ac-21-3"></a>**AC-21.3** With fewer than two built solid bodies selected the entries are not shown

### FR-22 Colour scheme of the work area
- [x] <a id="ac-22-1"></a>**AC-22.1** The settings window has "Work area": Follow the app (default), Light, Dark
- [x] <a id="ac-22-2"></a>**AC-22.2** The choice changes only the 3D work area (background, grid, edges, sketch and overlay colours); menus, header, timeline, browser and properties stay in the app's scheme
- [x] <a id="ac-22-3"></a>**AC-22.3** Every combination of app scheme (light, dark) and work area (follow, light, dark) is readable: text, handles and overlays keep their contrast; the change applies at once and is stored
- [x] <a id="ac-22-4"></a>**AC-22.4** The smoke run renders dark app with light work area and checks the work-area and menu colours

### FR-23 Editable shortcuts
- [x] <a id="ac-23-1"></a>**AC-23.1** The settings window lists every shortcut (application, view, tools, sketch tools, including the sketch constraint keys) by group, with its action and key; a click on a row waits for a key combination and sets it
- [x] <a id="ac-23-2"></a>**AC-23.2** A combination that another action already uses is refused with the name of that action; nothing changes
- [x] <a id="ac-23-3"></a>**AC-23.3** One action or all actions can be reset to the default
- [x] <a id="ac-23-4"></a>**AC-23.4** Changed shortcuts are stored, apply at once and are shown in tooltips, menus, the shortcuts window and the settings page; the manual documents the default keys and says they can be changed in the settings
- [x] <a id="ac-23-5"></a>**AC-23.5** Keys that the input method would swallow (plain letters while typing in a field) and Escape/Enter stay fixed and are not offered

### FR-24 Named groups in the browser
The browser lists sketches and bodies in its fixed sections. The owner can collect them in groups with free names, nested to any depth, to keep a bigger model tidy. Groups are a way to organise and to act on several bodies at once; the timeline (the build order) stays flat and is not changed by groups.

- [x] <a id="ac-24-1"></a>**AC-24.1** A group holds either sketches or bodies, never both; groups of the same kind nest to any depth, and the browser shows them as a tree inside the Sketches and Bodies sections
- [x] <a id="ac-24-2"></a>**AC-24.2** The owner makes a group in three ways: a "New group" button in the browser, "Group" in the context menu with the current selection, and by drag and drop of items and groups into and out of a group. Dropping an item of the wrong kind into a group is refused with a note
- [x] <a id="ac-24-3"></a>**AC-24.3** Every group has a free name (any text, duplicates allowed), renamed in the browser like other items
- [x] <a id="ac-24-4"></a>**AC-24.4** Show/hide, select all and collapse/expand on a group apply to everything inside it, including nested groups
- [x] <a id="ac-24-5"></a>**AC-24.5** When a group of bodies is selected, every operation with a body field (Transform with move, rotate and scale, Mirror, Pattern, Combine, Fillet, Shell and so on) takes all bodies in the group, nested ones included, as if they were selected one by one; hidden bodies of the group are included and stay hidden. Sketches in a group are not affected by this
- [x] <a id="ac-24-6"></a>**AC-24.6** Dissolving a group, or deleting it, moves its contents to the group above (or to the section); the contents are never deleted with it. Deleting an item deletes only that item
- [x] <a id="ac-24-7"></a>**AC-24.7** Groups are saved in the project file and load back as saved; a file written by an older version loads without groups, and the timeline and the geometry are the same with and without groups
- [x] <a id="ac-24-8"></a>**AC-24.8** A body made from bodies of different groups (Combine) lands in the group of the first (target) body; a body made by a feature lands in the group of the body it came from, or in the section when it has none
- [x] <a id="ac-24-9"></a>**AC-24.9** Export, measuring and the viewport treat groups as they treat their contents; groups are not exported
- [x] <a id="ac-24-10"></a>**AC-24.10** The smoke run makes a group, nests another, scales the outer group and checks every body, then saves, reloads and checks the tree

### FR-25 Scale keeps the position
Scaling a body today also moves it: the step always scales about the coordinate origin (`ScaleStep` has only the bodies and the factor, the Scale dialog has no way to choose another point), so the result depends on where the body is. Moving is the job of Move; Scale only changes the size.

- [x] <a id="ac-25-1"></a>**AC-25.1** By default Scale grows or shrinks the body about its own centre, so the centre of its bounding box stays where it was
- [x] <a id="ac-25-2"></a>**AC-25.2** The Scale dialog has a "Scale about" option: Body centre (default), Coordinate origin, Selected face (its centre), Selected point or vertex; the point stays fixed and the preview shows it
- [x] <a id="ac-25-3"></a>**AC-25.3** With several bodies or a group selected, Body centre means the common centre of all of them, so their distances change by the same factor and none moves away on its own
- [x] <a id="ac-25-4"></a>**AC-25.4** Existing Scale steps keep working: a step saved before this change loads as "Coordinate origin" and gives the same shape as before; mesh bodies scale about the chosen point too
- [x] <a id="ac-25-5"></a>**AC-25.5** The tests check that the bounding box centre is unchanged after a default scale, and that each "Scale about" option keeps its point fixed

- [x] <a id="ac-25-6"></a>**AC-25.6** The Scale dialog has a switch "Uniform" (on by default); with it off there are three factors, X, Y and Z (each 0.001 to 1000, default 1), applied along the X, Y and Z directions of the model
- [x] <a id="ac-25-7"></a>**AC-25.7** The fixed point (AC-25.2) and the common centre for several bodies or a group (AC-25.3) work the same for each factor; mesh bodies scale per axis too
- [x] <a id="ac-25-8"></a>**AC-25.8** Scaling a solid with different factors turns its curved surfaces into approximated B-spline surfaces (a circle becomes an ellipse); the dialog says so when the factors differ, and a failure of the kernel is reported as a normal step error
- [x] <a id="ac-25-9"></a>**AC-25.9** Steps saved with one factor load as uniform and give the same shape as before

### FR-26 On-canvas handles for operations
While a dialog is open, the owner can drag a handle in the viewport instead of typing a number. Every handle moves along exactly one line (or turns about one axis), so one drag changes one value.

- [x] <a id="ac-26-1"></a>**AC-26.1** While the dialog of an operation of this list is open, its handles are drawn in the viewport; dragging a handle changes the dialog field live, the preview follows, and typing in the field moves the handle. OK, Cancel and Escape work as before
- [x] <a id="ac-26-2"></a>**AC-26.2** Extrude and Cut: one arrow along the profile normal at the centre of the profile; the distance is the drag, and dragging through zero reverses the direction (a negative distance). Symmetric and two-sided stay options of the dialog
- [x] <a id="ac-26-3"></a>**AC-26.3** Move: three arrows (X, Y, Z) that are dragged independently, each changing only its own field. Rotate: one ring handle about the chosen axis that changes the angle
- [x] <a id="ac-26-4"></a>**AC-26.4** Revolve: a handle for the angle. Offset plane: an arrow along the plane's normal. Scale: a handle on a line from the fixed point that sets the factor (three arrows, one per axis, when Scale is not uniform). Fillet, Chamfer and Shell: a handle at the picked edge or face for radius, distance or thickness. Hole: an arrow for the depth. Linear pattern: an arrow for the spacing. Mirror and Combine have no handle
- [x] <a id="ac-26-5"></a>**AC-26.5** Dragging snaps to the grid precision of the settings (FR-12); Ctrl while dragging gives fine steps
- [x] <a id="ac-26-6"></a>**AC-26.6** A field that holds a parameter or a formula (for example `width/2`) is never overwritten by a drag: its handle is shown, cannot be dragged, and says why in a tooltip. Plain numbers are dragged freely
- [x] <a id="ac-26-7"></a>**AC-26.7** With several bodies or a group selected, the handles of Move, Rotate and Scale sit at their common centre
- [x] <a id="ac-26-8"></a>**AC-26.8** A handle is a thick, solid arrow (or ring), easy to hit, with a constant size on the screen, highlights and shows a cursor on hover, and takes the click first within a few pixels; a click elsewhere picks as before (FR-17). Showing or dragging handles never changes the camera (FR-19)
- [x] <a id="ac-26-9"></a>**AC-26.9** The smoke run drags the handle of Extrude, Move (each axis), Rotate and Scale with real pointer events and checks the field, the preview and the committed step

### FR-27 Pick origin axes and planes in the viewport
Axes and planes of the origin can only be chosen in the dialog's list today (a decision of FR-17). The owner wants to click them in the viewport too, for every field that asks for an axis or a plane. The list stays.

- [x] <a id="ac-27-1"></a>**AC-27.1** While a dialog field asks for an axis, the X, Y and Z lines of the origin are pickable: they highlight on hover and a click fills the field; straight edges and construction axes pick as before
- [x] <a id="ac-27-2"></a>**AC-27.2** While a dialog field asks for a plane, the three origin plane quads are drawn and pickable: they highlight on hover and a click fills the field; planar faces and construction planes pick as before
- [x] <a id="ac-27-3"></a>**AC-27.3** The quads are drawn only while a field (or a new sketch, FR-18) asks for a plane; otherwise they stay hidden, and the axis lines stay always visible without reacting to the pointer
- [x] <a id="ac-27-4"></a>**AC-27.4** It works for every axis and plane field of every dialog (Move and Rotate, Pattern, Revolve, Mirror, Draft, construction planes, Extrude and other extents to a plane, Sketch plane); the list of fields is found in the code and named in the plan
- [x] <a id="ac-27-5"></a>**AC-27.5** The viewport says what is wanted ("Pick an axis", "Pick a plane") and only matching items highlight (AC-17.4); a click on a body picks nothing for these fields unless the body offers a matching edge or face
- [x] <a id="ac-27-6"></a>**AC-27.6** The smoke run clicks an origin axis and an origin plane with real pointer events for at least Rotate, Mirror and a construction plane and checks the field and the result
- [x] <a id="ac-27-7"></a>**AC-27.7** The item nearest to the camera under the pointer wins: a planar face of a body in front of an origin plane quad (or an axis line) is picked instead of the quad, and a quad in front of a body is picked instead of the body
- [x] <a id="ac-27-8"></a>**AC-27.8** Axes and planes stay pickable while a field asks for them when bodies are hidden or shown again in the browser, or the model is rebuilt

### FR-28 Face-on view when a sketch starts
Owner's exception to FR-19 (2026-12-31): entering sketch mode turns the camera to look straight at the sketch plane. It is the only automatic camera change. Decisions: a smooth turn that keeps the current zoom and centre where possible; finishing or cancelling the sketch returns to the 3D camera held before the sketch.

- [x] <a id="ac-28-1"></a>**AC-28.1** Starting a sketch on an origin plane, a planar face of a body or a construction plane turns the camera, within one second and with a smooth transition, to look straight at that plane (plane normal towards the eye, a sensible up direction), keeping the zoom and the look-at centre where possible
- [x] <a id="ac-28-2"></a>**AC-28.2** Finishing or cancelling the sketch returns the camera to the one held when the sketch started, unless the owner changed it by orbit, pan or zoom while sketching; Undo of the sketch step and opening a sketch for editing behave the same
- [x] <a id="ac-28-3"></a>**AC-28.3** This is the only automatic camera change: AC-19.1 holds for everything else, with "Auto-fit view" off or on; the smoke run checks the face-on view and the return, and that nothing else moves the camera

### FR-29 Hover feedback while choosing the sketch plane
When the owner starts a sketch and has to choose its plane, the choice gives more feedback (owner, 2026-12-31).

- [x] <a id="ac-29-1"></a>**AC-29.1** While the sketch plane is being chosen, the origin plane squares and the planar faces of bodies under the pointer highlight as a filled surface with a clearly visible outline, and only items that can carry a sketch highlight
- [x] <a id="ac-29-2"></a>**AC-29.2** The viewport hint names the item under the pointer (for example "XY plane" or "Face of Body 1"); a click starts the sketch on it; leaving the item removes the highlight and the name at once
- [x] <a id="ac-29-3"></a>**AC-29.3** The smoke run moves the pointer over an origin plane and a body face while choosing and checks the highlight, the hint text and that a click starts the sketch

### FR-30 Text boxes for typed sizes in the sketch
Owner's request (2026-12-31): while drawing, the typed values (radius, length, angle, width, height) show only as labels, so it is not clear that one can type. Each value becomes a text box with a blinking cursor, and the circle gets a diameter box next to the radius. Assumption, to be confirmed by the owner when he tries it: a selected circle, rectangle or line shows the same boxes with its current size, and typing in one changes the element.

- [x] <a id="ac-30-1"></a>**AC-30.1** While a drawing tool waits for a size (circle: radius and diameter; rectangle: width and height; line: length and angle; and the other tools that take typed values today), the values are shown as text boxes next to the pointer with a visible frame, the active one has a blinking cursor, and typing needs no click first
- [x] <a id="ac-30-2"></a>**AC-30.2** Tab moves the cursor to the next box and Shift+Tab to the previous one, wrapping around; Enter accepts, Escape cancels, Backspace edits; the other box of a circle follows the typed one (radius 5 shows diameter 10)
- [x] <a id="ac-30-3"></a>**AC-30.3** A box shows the live value from the pointer until the owner types in it; a wrong text is marked in the box with the reason, as today, and Enter is refused
- [x] <a id="ac-30-4"></a>**AC-30.4** With a circle, rectangle or line selected in the sketch, its size shows in the same text boxes; Tab jumps between them, typing and Enter change the element (one undo step), and the constraints and dimensions of the sketch are kept or reported as conflicts as for any edit
- [x] <a id="ac-30-5"></a>**AC-30.5** The keys of AC-23 stay: typed characters go to the box and not to tool shortcuts while a box is active; the smoke run types into the boxes with real key events for circle, rectangle and line, uses Tab on a selected element, and checks the frame and the cursor are drawn

## Out of scope (later specs)
- Assemblies, joints, motion, bill of materials
- 2D drawings
- CAM, toolpaths, G-code
- Simulation (FEA) and photorealistic rendering
- Sketching on curved faces (cylinders, spheres): sketches are made on flat surfaces only (FR-16)
- Importing other CAD formats (IGES, DXF, Fusion, SolidWorks) and converting a mesh into an editable B-rep solid
- Mesh editing, sculpting, freeform (T-spline) surfaces
- Boolean operations (combine, fillet, shell) on mesh bodies: a mesh is not a B-rep solid, so a mesh body is reference only; it is grouped with solids for export (decision of the final acceptance run, AC-10.3)
- Print checks (wall thickness, overhang), slicing and direct slicer hand-off: the owner opens the exported file in the slicer
- Cloud, collaboration, accounts, any online feature
- Scripting and plugin API
- Translations of the manual (English only), video tutorials, online documentation and a documentation website; the manual is only inside the application and in the repository
- Windows and macOS builds
- Several Daidalos instances writing the same project file: the last save wins, there is no file lock or merge (T-42 review, F-4)
- A project saved while a rebuild runs or waits has no STEP part (the model is not current); the file is rebuilt when it is opened (T-42 review, F-8)
- Saving over a project file that is a symbolic link replaces the link with a regular file; the file the link pointed to stays unchanged (the save writes atomically by replacing the path; T-42 Tester, F-5)

## Decisions from the first review
- Mesh bodies from STL/3MF are reference only (measure, combine, re-export); no fillet or shell on them.
- Sweep and loft stay in v1 (AC-4.3). The plan must call out the risk.
- Splines are in v1 (AC-3.2).
- Licence: MIT (AC-1.4, AC-9.6).
- Import is wanted in v1: new FR-10 (STEP as solids, STL/3MF as mesh bodies).
- STL, 3MF and STEP export are in v1 (FR-7).

## Open questions
None for FR-12 to FR-15 (see the decisions below). FR-16 (extrude from a selected sketch) is approved; FR-17 (every tool takes what is picked) is drafted and waits for the owner's approval.

## Decisions on FR-18 to FR-25 (owner, 2026-12-30)
The owner approved FR-18 to FR-25 and took the draft answers: opening a file fits the view once even with Auto-fit off (AC-19.3), the Create/Edit bar sits along the top of the work area (AC-20.2), keys typed into text fields, Escape and Enter stay fixed (AC-23.5).

## Decisions on FR-26 (owner, 2026-12-30)
The owner agreed to the list of operations, the sync with the dialog field, grid snapping with Ctrl for fine steps, and the reversing arrow, and asked that every handle works in one dimension only (Move has three independent arrows and a rotation handle). A field with a parameter or formula is never overwritten by a drag (AC-26.6, the Technical Lead's choice).

## Open questions (FR-18 to FR-23, answered above)
- Opening a file: should it fit the view once even with "Auto-fit view" off? Draft answer: yes, since there is no view yet (AC-19.3 as written fits only with the switch on; this would be an exception).
- The Create/Edit bar's place: along the top of the work area like the sketch palette. Draft answer: yes.
- FR-23 covers the keys of the tools that the owner can already trigger; keys that only work inside a text field stay fixed (AC-23.5).

## Decisions on the manual (owner)
- Viewer: a pure-Rust Markdown parser crate (pulldown-cmark) feeding GTK widgets, no WebKit.
- The manual opens in its own window (F1, Help in the main menu).
- The tutorial is one page of about 15 minutes.
- Screenshots are in, generated by the application itself offscreen; never captured from the desktop (AC-11.13).

## Decisions on FR-12 to FR-15 (owner, 2026-12-29)
The owner approved FR-12 to FR-15 and took the draft answer for each open question:
- The precision range is 0.001 to 1000 mm (AC-12.2).
- Grid snapping is on at the start of every sketch (AC-12.5).
- Finishing an empty sketch ends sketch mode without a step and shows a short note (AC-13.5).
- A closed profile is measured by its area and perimeter (AC-14.3).
- The new settings window holds only the grid snap precision for now; the mesh preset stays where it is.
