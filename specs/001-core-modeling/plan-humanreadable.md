[spec](spec.md) · [spec (readable)](spec-humanreadable.md) · [plan](plan.md) · [plan (readable)](plan-humanreadable.md) · [tasks](tasks.md) · [tasks (readable)](tasks-humanreadable.md)

# Plan (readable)

Status: In progress. Details in [plan.md](plan.md).

## The big choices
- **Rust + GTK4/libadwaita** for the app, so it looks native and like Stencil.
- **OpenCascade** does the real 3D geometry. We write a small own bridge to it instead of using a ready-made crate, so
  we can reach shell, draft, loft and sweep.
- **Own sketch solver** in Rust, the part that keeps a sketch valid while you drag points and set dimensions.
- **OpenGL inside a GTK widget** draws the model.
- **Five crates**, so everything except the window can be tested without a screen.

## How it is built
1. **Kernel bridge** ([T-2 to T-6](tasks.md#t-2)): Rust calls OpenCascade for extrude, revolve, sweep, loft, fillet,
   shell and so on, and gets meshes and measurements back. Errors come back as messages, not crashes.
2. **Sketch engine** ([T-7 to T-11](tasks.md#t-7)): shapes, constraints, dimensions, a solver, a check for how
   constrained a sketch is, and the finder for closed shapes.
3. **Model and timeline** ([T-12 to T-19](tasks.md#t-12)): the document is a list of steps. Changing a step rebuilds only
   what follows, in the background. Parameters are formulas with units. Undo works on whole-document snapshots.
4. **Files** ([T-20 to T-26](tasks.md#t-20)): `.daidalos` is a zip with JSON, a STEP copy and a thumbnail. STL and 3MF are
   written and read by us. Every reader checks sizes and paths so broken files cannot hurt.
5. **App and viewport** ([T-27 to T-33](tasks.md#t-27)): window layout, light/dark, orbit/pan/zoom, view cube, selection
   by drawing IDs and reading the pixel under the cursor.
6. **Tools** ([T-34 to T-41](tasks.md#t-34)): sketch tools, feature dialogs with live preview, timeline (a row of step chips with a
   draggable rollback marker, drag and drop reordering, a context menu and errors shown on the chip), parameters dialog
   (a table with live checks, applied in one go).
7. **Packaging** ([T-44 to T-49](tasks.md#t-44)): version from the git tag, Flatpak with OpenCascade inside, automatic
   checks and releases, then the private GitHub repo (only after you approve this plan).
8. **User manual** ([T-54 to T-67](tasks.md#t-54), [FR-11](spec.md#fr-11-user-manual)): Markdown pages in `docs/manual/` are the
   only copy of the text. They are built into the program, so the manual works offline in the `.deb` and the Flatpak
   (plain Markdown copies are installed too). A small Rust Markdown parser (`pulldown-cmark`, version pinned, checked to
   build offline for the Flatpak) feeds normal GTK widgets, no web engine. Help in the menu and F1 open it in its own window
   with contents and search. Screenshots are made by the program itself: `daidalos --screenshots <folder>` draws its own
   windows offscreen at a fixed size and theme and saves PNGs; it never photographs your desktop or screen (hard rule).
   The images are saved in the repository (each at most 150 KB, 4 MB in all) and renewed by hand with that command. The command also writes the PNG files itself in a compact form (using a compression library that is already part of the build), so no extra tool is needed to stay within the size limit. Tests
   check that every tool has a manual entry, that the shortcut table matches the real shortcuts, that links and images
   exist, and that the images the pages use are exactly the ones the command makes. A smoke run follows the tutorial and
   checks the STL. The Developer writes the pages from how the program really behaves, and the Reviewer checks them
   against the code.

## Quality rules
Zero warnings, Clippy clean, complexity limits (10 and 11 per function) checked by script, 2-space formatting, unit
tests per crate, fuzz tests for all file readers, and an end-to-end test that builds a bracket, saves, reloads,
exports and checks the size.

## Main risks
- Manual: screenshots of the 3D view drawn offscreen can differ between graphics drivers, so they are made on the software path and stored, not made by CI. Pages can drift from the program; the tests above and the review limit that.
- Editing an early step can break references of later steps (the classic "topological naming" problem). We match by
  stable keys and geometry, and show a clear error when we cannot.
- OpenCascade sweep, loft and draft fail on odd input; each feature reports its own error and keeps the last good model.
- The solver is a lot of work; it is built and tested first.
- OpenGL in Flatpak on your Nvidia setup needs a check.

## Decided
- GitHub account `Wyrmaster`, private repo `Daidalos`, app id `io.github.Wyrmaster.Daidalos`, icon option 5 (compass).

## Questions for you
- "Combine" for imported STL/3MF meshes: I plan only to group them with other bodies for export, no union or cut on meshes in v1. OK?

## Part 9: Sketch basics, extrude from a sketch and picking for every tool (FR-12 to FR-17)

Draft, waits for your approval. What the code shows today: there is no settings window; the grid spacing follows the zoom; the measure tool has no code for sketch geometry; there is no "whole sketch" selection, so Extrude cannot take a sketch; sketches on faces have no plane frame for the dialogs. Why Finish Sketch does nothing is not known: the tutorial smoke run passes through it, so the cause is in something that run does not do.

How it is built:
- First find the Finish problem by driving the real window (T-68), then fix it with a test that fails without the fix.
- A new Settings window (main menu, Ctrl+,) with the grid precision field; the value is checked and kept after a restart.
- Snapping uses that precision at every zoom, the grid lines are multiples of it, and a palette button switches it.
- After Finish, sketch edges, vertices and profiles can be clicked; the measure tool gets the code for them.
- A click on a sketch selects it, and Extrude (and revolve, sweep, loft) turns it into its closed profiles. Sketches on faces and construction planes get a plane frame from the model.
- A smoke run clicks through all of it and is also run on the installed Flatpak and `.deb`.

Main risks: the Finish problem may be in the window event path that unit tests do not reach; sketch edges next to body edges can be ambiguous; sketches on faces need the rebuild to have run.

Picking for every tool (FR-17): you found that Fillet cannot take an edge either. Extrude and Fillet share the same pick path, so one cause is likely. The tutorial run does a Fillet and passes, so it probably selects without a real click. The first task therefore reproduces Fillet and Extrude with real pointer clicks, and later tasks fix the path, check each tool and add real-click checks to the smoke run.

## Part 10: Stable viewport, Create/Edit bar, work-area colours, shortcuts, groups and Scale (FR-18 to FR-25)

Waits for your approval. The work is done in this order, each part reviewed and committed on its own: stable viewport, Scale, bar and context menu, work-area colours, shortcuts, groups, manual.

- **Viewport (FR-18, FR-19):** the three plane squares show only while you choose a plane for a new sketch, and you can click them. The axis lines are always on. A new setting "Auto-fit view" (off) decides whether the view fits the model by itself; opening a file fits once. **One consequence to check:** with the switch off, starting a sketch will also no longer turn the view to the sketch plane (the "look at" button still does).
- **Scale (FR-25):** Scale gets a centre: the body's own centre (default), the origin, a face or a point. Old files give the same result as before.
- **Bar and context menu (FR-20, FR-21):** a second bar along the top with all Create/Edit tools, built like the sketch palette. Join, Cut and Intersect are separate buttons and context-menu entries that open the Combine dialog already set up. The viewport gets a context menu for the first time.
- **Work-area colours (FR-22):** a setting for light, dark or follow the app, which changes only the colours of the 3D view. Text over the view must stay readable in every combination.
- **Shortcuts (FR-23):** one list of all shortcuts replaces the seven places where they are defined today. Changes are stored, a clash is refused, and the timeline keys, Escape and Enter stay fixed.
- **Groups (FR-24):** groups are saved in the project file (an old file opens without groups) and do not change the build order. The browser becomes a tree; drag and drop is new here, so the menu entry "Move to group" is its backup. Selecting a group selects all its bodies, so every tool works on it without changes.

Main risks: the view no longer turns to the plane when a sketch starts, a missed shortcut place, groups touching file format and browser together, drag and drop in the browser, and the missing "point" reference for Scale.

## Part 11: Handles in the viewport (FR-26)

Waits for your approval. The first step is a design look at how overlays, picks and the dialog fields fit together; I will show you the result before the operations are built. Every handle changes one value along one line or axis, writes plain numbers into the dialog field (and never over a formula or parameter), snaps to the grid precision and never moves the camera. Risks: the handle competing with picking, handles behind the camera or inside a body, and dragging while the model is rebuilding.

## Part 12: Picking origin axes and planes, and Scale per axis (FR-27, FR-25)

Waits for your approval. Clicking an origin axis line or plane square will fill a dialog field exactly like the list does; the squares appear only while a field asks for a plane. Scale gets separate X, Y and Z factors: solids get approximated curved surfaces in that case (a circle becomes an ellipse), meshes do not. Risks: planes seen edge-on are hard to click (the list stays), and unusual shapes may fail when stretched (shown as a normal error).

## Part 13: Face-on view for sketches and plane hover feedback (FR-28, FR-29)

Approved. Starting a sketch holds the camera you had and turns it smoothly to look straight at the plane, keeping your zoom and centre; finishing, cancelling or undoing the sketch turns it back, unless you orbited, panned or zoomed while sketching. This is the only automatic camera change. While the plane is chosen, the plane square or flat face under the pointer lights up as a filled surface with a bold outline and the line at the bottom names it ("XY plane", "Face of Body"); only things that can carry a sketch light up, and moving away removes the light and the name at once. Risks: a smoke run that clicks by world point after a sketch now finds the camera back in the 3D view (the flow part was adjusted).
