[spec](spec.md) · [spec (readable)](spec-humanreadable.md) · [plan](plan.md) · [plan (readable)](plan-humanreadable.md) · [tasks](tasks.md) · [tasks (readable)](tasks-humanreadable.md)

# Tasks (readable)

Status: In progress. Progress: 42 / 51


## Step 1: Project setup  (1 / 1)

- [x] [T-1](tasks.md#t-1) Set up the Rust project with your style rules, MIT licence, README and tag-based version

## Step 2: Geometry kernel  (5 / 5)

- [x] [T-2](tasks.md#t-2) Connect Rust to OpenCascade safely
- [x] [T-3](tasks.md#t-3) Turn sketch outlines into faces OpenCascade understands
- [x] [T-4](tasks.md#t-4) Basic solid building and combining
- [x] [T-5](tasks.md#t-5) Advanced features, each tested against known volumes
- [x] [T-6](tasks.md#t-6) Meshing, measurements and STEP in/out at kernel level

## Step 3: Sketch engine  (5 / 5)

- [x] [T-7](tasks.md#t-7) Sketch shapes and the maths for constraints
- [x] [T-8](tasks.md#t-8) The solver that keeps sketches valid while you drag
- [x] [T-9](tasks.md#t-9) Know when a sketch is fully constrained or conflicting
- [x] [T-10](tasks.md#t-10) Sketch editing operations
- [x] [T-11](tasks.md#t-11) Find closed shapes to extrude

## Step 4: Document model and timeline  (8 / 8)

- [x] [T-12](tasks.md#t-12) The model data and its file structure
- [x] [T-13](tasks.md#t-13) Formulas and named parameters
- [x] [T-14](tasks.md#t-14) Rebuild only what changed, without freezing
- [x] [T-15](tasks.md#t-15) Keep later steps working after earlier edits
- [x] [T-16](tasks.md#t-16) Edit the history
- [x] [T-17](tasks.md#t-17) Undo and redo for everything
- [x] [T-18](tasks.md#t-18) Imported meshes inside the model
- [x] [T-19](tasks.md#t-19) Prove the speed target and the whole chain without UI

## Step 5: Files, export and import  (7 / 7)

- [x] [T-20](tasks.md#t-20) Save and load .daidalos files
- [x] [T-21](tasks.md#t-21) Make loading safe and upgradeable
- [x] [T-22](tasks.md#t-22) STL support
- [x] [T-23](tasks.md#t-23) 3MF support
- [x] [T-24](tasks.md#t-24) Export that is correct for the slicer
- [x] [T-25](tasks.md#t-25) Bring existing models in safely
- [x] [T-26](tasks.md#t-26) Crash recovery and fuzz tests
  - Note (T-26b): damaged STEP files that crash the reader are now read in a separate worker process and refused with an error.

## Step 6: Application shell and viewport  (6 / 7)

- [x] [T-27](tasks.md#t-27) The libadwaita window
- [ ] [T-28](tasks.md#t-28) Make it look like Stencil
- [x] [T-29](tasks.md#t-29) Draw the model
- [x] [T-30](tasks.md#t-30) Move around the model
- [x] [T-31](tasks.md#t-31) Select things in 3D
- [x] [T-32](tasks.md#t-32) List of bodies and measuring
- [x] [T-33](tasks.md#t-33) Keep the view smooth
  - Note: measured with `daidalos --bench`: a frame with 50 000 triangles costs about 0.3 ms here, far below the 33 ms budget; the GL function lookup cost about 5 % of the CPU time and is fixed. How to check by hand: `docs/performance.md`.

## Step 7: Tools in the UI  (8 / 8)

- [x] [T-34](tasks.md#t-34) Common base for all tools
  - Note: the Extrude dialog is the first one: pick the profile, type a distance (units and parameter names work), see the result live, press OK for one undo step or Escape to leave nothing behind. Try it with `daidalos --demo sketch` and the + (Create) button.
- [x] [T-35](tasks.md#t-35) Draw sketches
- [x] [T-36](tasks.md#t-36) Constrain and dimension sketches
- [x] [T-37](tasks.md#t-37) Sketch editing in the UI
  - Note: snapping to points, midpoints, centres, quadrants, intersections, body corners and edges with switches (hold Alt for none); the Project button takes edges and faces of bodies into the sketch and they follow the body; trim, extend, offset, mirror, patterns (with a panel), fillet and chamfer; click a shaded region to pick a profile for Extrude. Not yet: projecting corners, trimming against projected lines, moving or rotating selections.
- [x] [T-38](tasks.md#t-38) Create solids from the UI
- [x] [T-39](tasks.md#t-39) More features in the UI
  - Note: Create menu sections Modify (Fillet, Chamfer, Shell, Hole, Draft), Transform (Mirror, Pattern, Move / Copy, Scale) and Construct (Plane, Axis). Edges and faces are collected in the viewport with the Select button (plain clicks add and remove, a face brings all its edges, "Tangent chain" brings the edges that continue a picked one); hovering a chip lights the edge. Construction planes and axes are drawn in the viewport and are references in the other dialogs. Not possible with the file format as it is: a mirror or pattern that makes a new body, a per-axis scale, two distances for a chamfer, a plane midway between two planes. Try it with `daidalos --demo parts`.
- [x] [T-40](tasks.md#t-40) The timeline at the bottom
  - Note: every step is a chip along the bottom. Drag the blue bar between the chips to look at the model at an earlier step; drag a chip onto another to reorder (blocked where a step depends on another); right click for edit, rename, suppress, roll back, move and delete; double click edits. A step that cannot be built is red with its message and the model stays as it was before it.
- [x] [T-41](tasks.md#t-41) Named parameters in the UI
  - Note: the calculator button in the header (or Ctrl+Alt+R) opens the Parameters table: name, expression, value, unit, comment, checked while you type; Apply is one undo step. Every number field already accepts expressions and parameter names; Undo and Redo cover parameters and timeline changes.

## Step 8: Files in the UI  (0 / 2)

- [ ] [T-42](tasks.md#t-42) File handling in the app
- [ ] [T-43](tasks.md#t-43) Export and import dialogs

## Step 9: Packaging, CI and repository  (2 / 8)

- [ ] [T-44](tasks.md#t-44) Install files and the app icon
- [ ] [T-45](tasks.md#t-45) Flatpak package
- [ ] [T-46](tasks.md#t-46) Automatic checks on every push
- [ ] [T-47](tasks.md#t-47) Automatic releases from tags
- [x] [T-50](tasks.md#t-50) Make the app run on the older GTK of Debian 13 and Ubuntu 24.04
- [x] [T-51](tasks.md#t-51) Debian package that installs everything it needs
- [ ] [T-48](tasks.md#t-48) Put it on GitHub, private
- [ ] [T-49](tasks.md#t-49) Final check of everything
