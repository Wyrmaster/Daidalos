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
- [ ] <a id="ac-1-2"></a>**AC-1.2** Header bar, panels and dialogs look consistent with Stencil (same widget set, spacing, icon style)
- [ ] <a id="ac-1-3"></a>**AC-1.3** Panels can be shown and hidden, and the layout is kept across restarts
- [ ] <a id="ac-1-4"></a>**AC-1.4** The about dialog shows the version without build number, the author Stefan Pichler and the MIT licence

### FR-2 3D viewport
Interactive view of bodies, sketches and construction planes.

- [ ] <a id="ac-2-1"></a>**AC-2.1** Orbit, pan and zoom with mouse and touchpad; zoom to fit; zoom to selection
- [ ] <a id="ac-2-2"></a>**AC-2.2** A view cube and shortcuts switch to standard views (front, back, left, right, top, bottom, isometric)
- [ ] <a id="ac-2-3"></a>**AC-2.3** Perspective and orthographic cameras can be toggled
- [ ] <a id="ac-2-4"></a>**AC-2.4** Bodies render shaded with visible edges; wireframe and shaded-with-edges modes can be toggled
- [ ] <a id="ac-2-5"></a>**AC-2.5** Faces, edges, vertices, bodies and sketch elements can be hovered and selected; multi-select with Ctrl
- [ ] <a id="ac-2-6"></a>**AC-2.6** The origin, the three origin planes and a ground grid are shown and can be hidden
- [ ] <a id="ac-2-7"></a>**AC-2.7** A body of 50 000 triangles stays interactive (at least 30 fps) on the owner's machine

### FR-3 Sketching
Create a sketch on an origin plane or on a planar face, draw profiles, and fully constrain them.

- [ ] <a id="ac-3-1"></a>**AC-3.1** A sketch can be started on any origin plane or planar face, with the view turning to look at it
- [ ] <a id="ac-3-2"></a>**AC-3.2** Tools: line, polyline, rectangle (two corners and centre), circle, arc (three point and centre), ellipse, polygon, point, spline (fit-point and control-point), fillet of two sketch lines, and construction toggle
- [ ] <a id="ac-3-3"></a>**AC-3.3** Constraints: coincident, horizontal, vertical, parallel, perpendicular, tangent, equal, concentric, midpoint, symmetric, fix
- [ ] <a id="ac-3-4"></a>**AC-3.4** Dimensions: length, distance, radius, diameter, angle; each dimension accepts a number, a unit or a named parameter / expression
- [ ] <a id="ac-3-5"></a>**AC-3.5** The solver updates the sketch live while dragging; elements are coloured by state (under-constrained, fully constrained, conflicting)
- [ ] <a id="ac-3-6"></a>**AC-3.6** Conflicting or redundant constraints are reported and the offending ones highlighted instead of crashing or corrupting the sketch
- [ ] <a id="ac-3-7"></a>**AC-3.7** Snapping to points, midpoints, grid and projected geometry; project edges of existing bodies into the sketch
- [ ] <a id="ac-3-8"></a>**AC-3.8** Trim, extend, offset, mirror and rectangular/circular pattern of sketch elements
- [ ] <a id="ac-3-9"></a>**AC-3.9** Closed profiles are detected automatically and can be picked as input for solid features

### FR-4 Solid features
Turn sketch profiles and existing bodies into 3D solids.

- [ ] <a id="ac-4-1"></a>**AC-4.1** Extrude a profile by distance, symmetric, to an object, or through all, with join / cut / intersect / new body
- [ ] <a id="ac-4-2"></a>**AC-4.2** Revolve a profile around an axis, with the same operations
- [ ] <a id="ac-4-3"></a>**AC-4.3** Sweep a profile along a path and loft between two or more profiles
- [ ] <a id="ac-4-4"></a>**AC-4.4** Fillet and chamfer on selected edges, with constant radius or distance
- [ ] <a id="ac-4-5"></a>**AC-4.5** Shell (hollow with wall thickness, with optional open faces), hole (simple, counterbore, countersink) and draft
- [ ] <a id="ac-4-6"></a>**AC-4.6** Combine bodies: join, cut and intersect, with option to keep tools
- [ ] <a id="ac-4-7"></a>**AC-4.7** Mirror and pattern (rectangular, circular, along path) of features and bodies
- [ ] <a id="ac-4-8"></a>**AC-4.8** Offset plane, plane at angle, plane through three points, and axis, as construction geometry
- [ ] <a id="ac-4-9"></a>**AC-4.9** Move/copy and scale of a body
- [ ] <a id="ac-4-10"></a>**AC-4.10** A feature that cannot be built shows a readable error on the timeline item and leaves the model in its last valid state

### FR-5 Parametric timeline and parameters
Every sketch and feature is a timeline step that can be edited afterwards; the model rebuilds from it.

- [ ] <a id="ac-5-1"></a>**AC-5.1** The timeline lists sketches and features in order with a rollback marker that can be dragged to show the model at an earlier step
- [ ] <a id="ac-5-2"></a>**AC-5.2** Double-clicking a step edits its inputs and the model rebuilds the following steps
- [ ] <a id="ac-5-3"></a>**AC-5.3** Steps can be renamed, suppressed, reordered (when dependencies allow) and deleted; steps that depend on a deleted one are flagged
- [ ] <a id="ac-5-4"></a>**AC-5.4** User parameters (name, expression, unit, comment) can be defined and used in any dimension or feature input
- [ ] <a id="ac-5-5"></a>**AC-5.5** Expressions support arithmetic, parentheses, units (mm, cm, m, in, deg) and references to other parameters; cycles are rejected with an error
- [ ] <a id="ac-5-6"></a>**AC-5.6** Changing a parameter rebuilds the model; a rebuild of a model with 50 steps finishes in under 2 seconds on the owner's machine, with the UI staying responsive
- [ ] <a id="ac-5-7"></a>**AC-5.7** Undo and redo cover every edit (sketch, feature, parameter, timeline change)

### FR-6 Projects and files
- [x] <a id="ac-6-1"></a>**AC-6.1** New, open, save, save as and recent files, using the native GTK file chooser
- [x] <a id="ac-6-2"></a>**AC-6.2** The project file (`.daidalos`) is a zip holding a JSON description of timeline, sketches and parameters, the B-rep result as STEP, and a thumbnail
- [ ] <a id="ac-6-3"></a>**AC-6.3** Reopening a saved project reproduces the same model and keeps the timeline editable
- [ ] <a id="ac-6-4"></a>**AC-6.4** The JSON part carries a format version; a file from a newer version is refused with a clear message and a file from an older version is migrated
- [x] <a id="ac-6-5"></a>**AC-6.5** Unsaved changes prompt before closing; an autosave/recovery copy is offered after a crash
  - Manual check pending until T-49: native file chooser, close prompt and crash recovery after a real kill.
- [ ] <a id="ac-6-6"></a>**AC-6.6** A corrupt or hostile file (broken zip, bad JSON, oversized entries) is rejected with an error and never crashes the application

### FR-7 Export for 3D printing
- [x] <a id="ac-7-1"></a>**AC-7.1** Export selected bodies or all visible bodies as binary STL and as 3MF, in millimetres
- [x] <a id="ac-7-2"></a>**AC-7.2** The export dialog offers mesh quality (deviation and angle tolerance) with sensible presets
- [ ] <a id="ac-7-3"></a>**AC-7.3** Exported meshes of a valid solid are watertight and have outward-facing normals
- [x] <a id="ac-7-4"></a>**AC-7.4** Export of the model as STEP
- [ ] <a id="ac-7-5"></a>**AC-7.5** A part exported and opened in the slicer has the same size as measured in Daidalos (within the chosen tolerance)

### FR-8 Browser and measuring
- [ ] <a id="ac-8-1"></a>**AC-8.1** The browser lists bodies, sketches, construction geometry and parameters; visibility can be toggled and items renamed
- [ ] <a id="ac-8-2"></a>**AC-8.2** A measure tool shows distance, angle, radius and the bounding box size of the selection
- [ ] <a id="ac-8-3"></a>**AC-8.3** A body's properties show volume, surface area and bounding box

### FR-9 Build, packaging and repository
- [ ] <a id="ac-9-1"></a>**AC-9.1** `cargo run` builds and starts the application on Fedora with documented system dependencies
- [x] <a id="ac-9-2"></a>**AC-9.2** A Flatpak manifest builds the application including OpenCascade, with app id and icon, and installs on the owner's system
- [ ] <a id="ac-9-3"></a>**AC-9.3** The version is taken from the git tag (`v*.*.*`), never hard-coded; the UI shows major.minor.patch and build artifacts carry major.minor.patch.build
- [ ] <a id="ac-9-4"></a>**AC-9.4** CI builds on every push and builds a release when a `v*.*.*` tag is pushed
- [ ] <a id="ac-9-5"></a>**AC-9.5** The code builds with 0 warnings and passes Clippy and the complexity limits (cognitive 10, cyclomatic 11 per function)
- [ ] <a id="ac-9-6"></a>**AC-9.6** The README names Stefan Pichler as author, states the MIT licence (with a `LICENSE` file) and explains cargo and Flatpak builds
- [ ] <a id="ac-9-8"></a>**AC-9.8** A `.deb` package (amd64) installs on Debian 13 and Ubuntu 24.04 LTS and newer with `apt install ./daidalos_*.deb`; apt pulls in every runtime dependency itself, and no development, CAD tool, Qt or CGNS package (DRAWEXE, Qt Designer/Linguist, CGNS tools) is installed with it
- [ ] <a id="ac-9-9"></a>**AC-9.9** The application runs with the GTK and libadwaita versions of Debian 13 and Ubuntu 24.04 (minimum GTK 4.14, libadwaita 1.5); OpenCascade 7.9 is bundled privately inside the package and does not touch or replace system libraries
- [ ] <a id="ac-9-7"></a>**AC-9.7** A private GitHub repository `Daidalos` exists under the owner's account and holds the code, created only after the owner has approved this spec

### FR-10 Import existing models
Bring existing models in to modify them or to model around them.

- [ ] <a id="ac-10-1"></a>**AC-10.1** Import a STEP file (AP203/AP214/AP242 solids) as one or more bodies, placed as an "Imported" step in the timeline
- [ ] <a id="ac-10-2"></a>**AC-10.2** Imported STEP bodies can be used by all solid features (combine, fillet, shell, holes, sketch on face, projection) like native bodies
- [ ] <a id="ac-10-3"></a>**AC-10.3** Import an STL or 3MF file as a mesh body, shown in the viewport and measurable; it can be used as reference and be combined and exported again
- [x] <a id="ac-10-4"></a>**AC-10.4** The import dialog offers units (mm, cm, m, in) and shows the detected size before accepting
- [ ] <a id="ac-10-5"></a>**AC-10.5** Imported data is embedded in the project file, so a saved project does not depend on the original file
- [ ] <a id="ac-10-6"></a>**AC-10.6** Broken or hostile import files (truncated, non-manifold, huge, malformed) are rejected or reported with an error and never crash the application

## Out of scope (later specs)
- Assemblies, joints, motion, bill of materials
- 2D drawings
- CAM, toolpaths, G-code
- Simulation (FEA) and photorealistic rendering
- Importing other CAD formats (IGES, DXF, Fusion, SolidWorks) and converting a mesh into an editable B-rep solid
- Mesh editing, sculpting, freeform (T-spline) surfaces
- Print checks (wall thickness, overhang), slicing and direct slicer hand-off: the owner opens the exported file in the slicer
- Cloud, collaboration, accounts, any online feature
- Scripting and plugin API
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
- None.
