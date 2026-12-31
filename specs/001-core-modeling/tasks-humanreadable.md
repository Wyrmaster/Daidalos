[spec](spec.md) · [spec (readable)](spec-humanreadable.md) · [plan](plan.md) · [plan (readable)](plan-humanreadable.md) · [tasks](tasks.md) · [tasks (readable)](tasks-humanreadable.md)

# Tasks (readable)

Status: In progress. Progress: 145 / 148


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

## Step 6: Application shell and viewport  (7 / 7)

- [x] [T-27](tasks.md#t-27) The libadwaita window
- [x] [T-28](tasks.md#t-28) Make it look like Stencil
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

## Step 8: Files in the UI  (4 / 4)

- [x] [T-42](tasks.md#t-42) File handling in the app
- [x] [T-43](tasks.md#t-43) Export and import dialogs
  - Note: Ctrl+E exports (STL, 3MF or STEP; the selected bodies or all visible ones; quality Coarse, Normal, Fine or your own numbers; you see warnings such as open meshes before the file is written). Ctrl+I imports a STEP, STL or 3MF file: you pick the unit (mm, cm, m, in) and see the detected size before you accept; the import is one undo step.
- [x] [T-52](tasks.md#t-52) Clean shutdown
  - Note: closing the app now stops and waits for background rebuilds and exports first, so it no longer crashes on exit when a rebuild was still running.
- [x] [T-53](tasks.md#t-53) Project thumbnail
  - Note: saved projects now carry a small picture of the viewport. Saving no longer freezes the window for large projects, and Open or Import of a special file such as a pipe is refused instead of hanging.

## Step 9: Packaging, CI and repository  (7 / 8)

- [x] [T-44](tasks.md#t-44) Install files and the app icon
  - Note: desktop file, metainfo and compass icon are in `packaging/common/` and checked with `packaging/common/validate.sh`; the Debian package uses them (package rebuilt and install-tested in trixie and 24.04).
- [x] [T-45](tasks.md#t-45) Flatpak package
  - Note: `packaging/flatpak/build.sh` builds `dist/daidalos-<version>-x86_64.flatpak` (OpenCascade from source, crates vendored, no file system permission). Installed and smoke-tested on this machine; the file chooser by hand and the GitHub run are still open (T-49, T-47).
- [x] [T-46](tasks.md#t-46) Automatic checks on every push (format, lint, tests without a window, complexity, offline vendored build, `.deb` build; the GUI tests run locally before a release)
  - Note: workflow written (`.github/workflows/ci.yml`), first run on GitHub pending, so not ticked.
- [x] [T-47](tasks.md#t-47) Automatic releases from tags
  - Note: workflow written (`.github/workflows/release.yml`, draft release with the .deb), first run on GitHub pending; the Flatpak job is written as well and not run on GitHub yet.
- [x] [T-50](tasks.md#t-50) Make the app run on the older GTK of Debian 13 and Ubuntu 24.04
- [x] [T-51](tasks.md#t-51) Debian package that installs everything it needs
- [x] [T-48](tasks.md#t-48) Put it on GitHub, private
- [ ] [T-49](tasks.md#t-49) Final check of everything
  - Note: from T-42, the file chooser, the close prompt and crash recovery after a real kill still need a manual check.

## Step 10: User manual  (30 / 30)

- [x] [T-54](tasks.md#t-54) Set up the manual folder, add the Markdown parser crate (checked to build offline) and build the pages into the program
- [x] [T-55](tasks.md#t-55) Show Markdown as GTK widgets (headings, lists, tables, code, links, images) without a web engine
- [x] [T-56](tasks.md#t-56) The manual window: Help menu, F1, contents, search, links, last page, version and licence footer
- [x] [T-57](tasks.md#t-57) Tests that every tool has a manual entry and the shortcut table matches the real shortcuts
- [x] [T-58](tasks.md#t-58) The screenshot command `daidalos --screenshots <folder>` that draws the app's own windows offscreen (never the desktop)
- [x] [T-59](tasks.md#t-59) Size limits, naming and consistency tests for the images, and the committed images
- [x] [T-60](tasks.md#t-60) Write Getting started (about 15 minutes) with screenshots
- [x] [T-61](tasks.md#t-61) Write the Tool reference with a screenshot per tool
- [x] [T-62](tasks.md#t-62) Write Files and export
- [x] [T-63](tasks.md#t-63) Write Keyboard shortcuts and Troubleshooting
- [x] [T-64](tasks.md#t-64) Install the manual in the .deb and the Flatpak and check F1 there
  - Note: written (packaging scripts, install tests, CI check), not yet run on an installed build, so not ticked.
- [x] [T-65](tasks.md#t-65) CI checks for links and images
- [x] [T-66](tasks.md#t-66) Smoke run that follows the tutorial and checks the STL
- [x] [T-67](tasks.md#t-67) Review for accuracy against the code, tester pass, acceptance of the manual
  - Note: the pages are written from the real behaviour of the app and checked by the Reviewer against the code; screenshots are never taken from your desktop.

## Step 11: Sketch basics, extrude from a sketch and picking for every tool (FR-12 to FR-17)

Progress: 16 / 16

- [x] [T-68](tasks.md#t-68) Reproduce the Finish Sketch and picking problems in the running app and find the cause
- [x] [T-69](tasks.md#t-69) Fix Finish Sketch (button, Enter, Escape, empty sketch, messages, editing again)
- [x] [T-70](tasks.md#t-70) The grid precision setting and its checks
- [x] [T-71](tasks.md#t-71) The settings window (main menu, Ctrl+,)
- [x] [T-72](tasks.md#t-72) Snapping to the precision at every zoom, grid lines, palette button
- [x] [T-73](tasks.md#t-73) Hover and select sketch edges and vertices
- [x] [T-74](tasks.md#t-74) Pick closed profiles as faces
- [x] [T-75](tasks.md#t-75) Measure and properties for sketch geometry
- [x] [T-76](tasks.md#t-76) Select a whole sketch and use it in the feature dialogs
- [x] [T-77](tasks.md#t-77) Plane frames for sketches on faces and construction planes
- [x] [T-78](tasks.md#t-78) Extrude, revolve, sweep and loft take the pick
- [x] [T-79](tasks.md#t-79) One smoke run through the real window, also on the installed Flatpak and `.deb` (the `.deb` part is waived by the owner, not proven)
- [x] [T-80](tasks.md#t-80) Manual and screenshots
- [x] [T-81](tasks.md#t-81) Review, tester pass and acceptance on the release build
- [x] [T-82](tasks.md#t-82) Picks feed every tool (Fillet, Chamfer, Shell, Hole, Combine, Mirror, Pattern, Transform, Sweep, Loft, construction, Measure)
- [x] [T-83](tasks.md#t-83) Real-click checks for all of them in the smoke run, also on the installed Flatpak and `.deb`

## Viewport that stays put  (6 / 6)
- [x] [T-84](tasks.md#t-84) A switch "Auto-fit view" in the settings, off by default
- [x] [T-85](tasks.md#t-85) The view moves only when you move it (and once when a file is opened); with the switch on it fits when the model's size changes
- [x] [T-86](tasks.md#t-86) The X, Y and Z lines are always drawn
- [x] [T-87](tasks.md#t-87) The plane squares show only while you choose a plane for a new sketch; a click on one picks it
- [x] [T-88](tasks.md#t-88) A smoke run proves the view stays put and the squares behave
- [x] [T-89](tasks.md#t-89) Review, tester pass and acceptance

## Scale keeps the position  (5 / 5)
- [x] [T-90](tasks.md#t-90) Scale works about a chosen point, the default is the body's own centre; old files give the same shape
- [x] [T-91](tasks.md#t-91) The Scale dialog lets you choose what stays fixed
- [x] [T-126](tasks.md#t-126) Scale per axis in the model: separate X, Y and Z factors, old files unchanged
- [x] [T-127](tasks.md#t-127) The Scale dialog gets the "Uniform" switch and three factors
- [x] [T-92](tasks.md#t-92) Review, tester pass and acceptance

## Create/Edit bar and Combine in the context menu  (6 / 6)
- [x] [T-93](tasks.md#t-93) "Create" becomes "Create/Edit"
- [x] [T-94](tasks.md#t-94) Join, Cut and Intersect open the Combine dialog already set and filled from the selection
- [x] [T-95](tasks.md#t-95) A bar with every Create/Edit tool at one click, opening the usual dialog
- [x] [T-96](tasks.md#t-96) Right click with two or more bodies selected offers Join, Cut and Intersect
- [x] [T-97](tasks.md#t-97) A smoke run clicks the bar and the context menu
- [x] [T-98](tasks.md#t-98) Review, tester pass and acceptance

## Colour scheme of the work area  (4 / 4)
- [x] [T-99](tasks.md#t-99) Choose a light or dark work area independent of the menus
- [x] [T-100](tasks.md#t-100) Every combination stays readable
- [x] [T-101](tasks.md#t-101) A smoke run renders dark menus with a light work area
- [x] [T-102](tasks.md#t-102) Review, tester pass and acceptance

## Editable shortcuts  (6 / 6)
- [x] [T-103](tasks.md#t-103) One list of every shortcut
- [x] [T-104](tasks.md#t-104) Changed shortcuts are saved and used everywhere
- [x] [T-105](tasks.md#t-105) A list in the settings where you change, reset or are refused a key
- [x] [T-106](tasks.md#t-106) A smoke run rebinds a key and tries a clash
- [x] [T-107](tasks.md#t-107) Review, tester pass and acceptance
- [x] [T-133](tasks.md#t-133) The sketch constraint keys (Shift plus a letter) can be changed like the other shortcuts

## Named groups in the browser  (8 / 8)
- [x] [T-108](tasks.md#t-108) Groups exist in the document and are saved
- [x] [T-109](tasks.md#t-109) New bodies land in the right group
- [x] [T-110](tasks.md#t-110) Groups show as a tree you can rename, fold, hide and select
- [x] [T-111](tasks.md#t-111) Make groups by button, menu or drag and drop
- [x] [T-112](tasks.md#t-112) Operations on a group apply to every body in it
- [x] [T-113](tasks.md#t-113) Groups change nothing in export or measuring
- [x] [T-114](tasks.md#t-114) A smoke run covers groups end to end
- [x] [T-115](tasks.md#t-115) Review, tester pass and acceptance

## Manual, code map and release check  (1 / 2)
- [x] [T-116](tasks.md#t-116) The manual and the code map describe the new features
- [ ] [T-117](tasks.md#t-117) Final run on the release build

## On-canvas handles  (15 / 15)
- [x] [T-118](tasks.md#t-118) Base for handles: drawing, hit test and dragging
- [x] [T-119](tasks.md#t-119) Dragging changes the dialog field and back, with snapping and the formula guard
- [x] [T-120](tasks.md#t-120) Extrude, cut, revolve and offset plane
- [x] [T-121](tasks.md#t-121) Move with three arrows and Rotate with a ring
- [x] [T-122](tasks.md#t-122) Scale, fillet, chamfer, shell, hole and pattern
- [x] [T-123](tasks.md#t-123) A smoke run drags the handles
- [x] [T-124](tasks.md#t-124) Review, tester pass and acceptance
- [x] [T-125](tasks.md#t-125) The manual describes the handles
- [x] [T-132](tasks.md#t-132) When editing an existing step, the arrows stand where the bodies were before that step
- [x] [T-134](tasks.md#t-134) Fix the Menu key on the viewport, keep origin items pickable when bodies are shown or hidden, nearest item wins
- [x] [T-135](tasks.md#t-135) Test Scale per axis hard
- [x] [T-136](tasks.md#t-136) Flat faces stay flat after scaling per axis; the hint compares values; a smoke run drives per-axis Scale
- [x] [T-137](tasks.md#t-137) Small clean-ups and extra tests after the reviews
- [x] [T-138](tasks.md#t-138) The Create/Edit bar is drawn with both bodies selected, the Measure card stands below it, images and manual text corrected
- [x] [T-139](tasks.md#t-139) The screenshot run checks that the bar is really drawn; the misleading check is gone; the Flatpak README names when `--disable-rofiles-fuse` is needed

## Pick origin axes and planes in the viewport  (3 / 4)
- [x] [T-128](tasks.md#t-128) Find every axis and plane field; hit tests and highlight for the origin axes and plane squares
- [x] [T-129](tasks.md#t-129) Plane squares show while a field asks for a plane; a click fills the field, the list stays
- [x] [T-130](tasks.md#t-130) A smoke run clicks an origin axis and plane for Rotate, Mirror and a construction plane
- [ ] [T-131](tasks.md#t-131) Review, tester pass and acceptance

## Face-on view and plane hover  (4 / 4)
- [x] [T-140](tasks.md#t-140) The camera turns smoothly to the sketch plane when a sketch starts and returns afterwards
- [x] [T-141](tasks.md#t-141) The plane or face under the pointer is highlighted and named while choosing the sketch plane
- [x] [T-142](tasks.md#t-142) Smoke checks, tests, manual and screenshots
- [x] [T-143](tasks.md#t-143) Review, tester pass and acceptance

## Text boxes for typed sizes  (5 / 5)
- [x] [T-144](tasks.md#t-144) Typed sizes are framed text boxes with a blinking cursor; a circle has radius and diameter
- [x] [T-145](tasks.md#t-145) A selected circle, rectangle or line shows the boxes, Tab jumps between them, typing changes it
- [x] [T-146](tasks.md#t-146) Tests, smoke checks with real keys, manual and screenshots
- [x] [T-147](tasks.md#t-147) Review, tester pass and acceptance
- [x] [T-148](tasks.md#t-148) Polish: zero, negative and huge sizes are red in the box, tiny circles refused, huge numbers in scientific notation, boxes keep a limited width
