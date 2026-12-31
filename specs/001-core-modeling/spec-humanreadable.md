[spec](spec.md) · [spec (readable)](spec-humanreadable.md) · plan (not written yet) · tasks (not written yet)

# Core parametric modeling for 3D printing (readable)

Status: In progress

**What this is:** the first version of Daidalos, a Fusion-360-style modeling app for your Fedora desktop. You draw a
sketch, build a 3D part from it, change numbers later and the part updates, then export a file for your slicer. It looks
like Stencil (GTK4 / libadwaita). Written in Rust with OpenCascade as the geometry engine.

## What changes for you

### [FR-1](spec.md#fr-1-application-shell-and-look) The window
A normal GNOME-style window: header bar, side panels, 3D view, timeline at the bottom. It follows light/dark mode.
- [ ] [AC-1.1](spec.md#ac-1-1) libadwaita widgets, follows light/dark live
- [x] [AC-1.2](spec.md#ac-1-2) looks consistent with Stencil
- [x] [AC-1.3](spec.md#ac-1-3) panels can be hidden, layout is remembered
- [x] [AC-1.4](spec.md#ac-1-4) about dialog shows version, author and MIT licence

### [FR-2](spec.md#fr-2-3d-viewport) The 3D view
- [ ] [AC-2.1](spec.md#ac-2-1) orbit, pan, zoom, fit
- [x] [AC-2.2](spec.md#ac-2-2) view cube and standard views
- [x] [AC-2.3](spec.md#ac-2-3) perspective / orthographic
- [x] [AC-2.4](spec.md#ac-2-4) shaded, edges, wireframe
- [x] [AC-2.5](spec.md#ac-2-5) hover and select faces, edges, bodies
- [x] [AC-2.6](spec.md#ac-2-6) origin, planes and grid, can be hidden
- [x] [AC-2.7](spec.md#ac-2-7) stays smooth with a 50 000-triangle body

### [FR-3](spec.md#fr-3-sketching) Sketching
Draw on a plane or a flat face, then pin the shape down with constraints and dimensions.
- [x] [AC-3.1](spec.md#ac-3-1) start a sketch on a plane or face
- [x] [AC-3.2](spec.md#ac-3-2) line, polyline, rectangle, circle, arc, ellipse, polygon, point, splines, sketch fillet
- [x] [AC-3.3](spec.md#ac-3-3) constraints (coincident, parallel, tangent, equal, symmetric and so on)
- [x] [AC-3.4](spec.md#ac-3-4) dimensions that accept numbers, units and parameter names
- [x] [AC-3.5](spec.md#ac-3-5) live solving and colours showing how constrained a shape is
- [x] [AC-3.6](spec.md#ac-3-6) conflicting constraints are reported, not fatal
- [x] [AC-3.7](spec.md#ac-3-7) snapping and projecting edges of existing bodies
- [x] [AC-3.8](spec.md#ac-3-8) trim, extend, offset, mirror, pattern
- [x] [AC-3.9](spec.md#ac-3-9) closed shapes are found automatically

### [FR-4](spec.md#fr-4-solid-features) Building solids
- [x] [AC-4.1](spec.md#ac-4-1) extrude (join, cut, intersect, new body)
- [x] [AC-4.2](spec.md#ac-4-2) revolve
- [x] [AC-4.3](spec.md#ac-4-3) sweep and loft
- [x] [AC-4.4](spec.md#ac-4-4) fillet and chamfer
- [x] [AC-4.5](spec.md#ac-4-5) shell, hole, draft
- [x] [AC-4.6](spec.md#ac-4-6) combine bodies
- [x] [AC-4.7](spec.md#ac-4-7) mirror and patterns
- [x] [AC-4.8](spec.md#ac-4-8) construction planes and axes
- [x] [AC-4.9](spec.md#ac-4-9) move, copy, scale
- [x] [AC-4.10](spec.md#ac-4-10) failed features show an error and keep the last good model

### [FR-5](spec.md#fr-5-parametric-timeline-and-parameters) Timeline and parameters
Everything you did is a step you can go back to and change; the rest of the model follows.
- [x] [AC-5.1](spec.md#ac-5-1) timeline with a rollback marker
- [x] [AC-5.2](spec.md#ac-5-2) edit an old step, the model rebuilds
- [x] [AC-5.3](spec.md#ac-5-3) rename, suppress, reorder, delete steps
- [x] [AC-5.4](spec.md#ac-5-4) named parameters usable everywhere
- [x] [AC-5.5](spec.md#ac-5-5) formulas with units; loops are rejected
- [x] [AC-5.6](spec.md#ac-5-6) 50-step model rebuilds in under 2 seconds
- [x] [AC-5.7](spec.md#ac-5-7) undo and redo for everything

### [FR-6](spec.md#fr-6-projects-and-files) Saving and opening
Your own `.daidalos` file (a zip with JSON and a STEP copy), so the timeline survives.
- [x] [AC-6.1](spec.md#ac-6-1) new, open, save, recent files
- [x] [AC-6.2](spec.md#ac-6-2) file layout: JSON, STEP, thumbnail
- [x] [AC-6.3](spec.md#ac-6-3) reopening gives the same, still editable model
- [x] [AC-6.4](spec.md#ac-6-4) format versions: old files migrate, newer ones are refused politely
- [x] [AC-6.5](spec.md#ac-6-5) unsaved-changes prompt and crash recovery
  - Manual check pending until T-49: file chooser, close prompt and crash recovery after a real kill.
- [x] [AC-6.6](spec.md#ac-6-6) broken or hostile files never crash the app

### [FR-7](spec.md#fr-7-export-for-3d-printing) Export for your slicer
- [x] [AC-7.1](spec.md#ac-7-1) STL and 3MF in millimetres
- [x] [AC-7.2](spec.md#ac-7-2) mesh quality presets
- [x] [AC-7.3](spec.md#ac-7-3) watertight, correct normals
- [x] [AC-7.4](spec.md#ac-7-4) STEP export
- [ ] [AC-7.5](spec.md#ac-7-5) size in the slicer equals size in Daidalos

### [FR-8](spec.md#fr-8-browser-and-measuring) Browser and measuring
- [x] [AC-8.1](spec.md#ac-8-1) list of bodies, sketches, parameters with visibility and rename
- [x] [AC-8.2](spec.md#ac-8-2) measure tool
- [x] [AC-8.3](spec.md#ac-8-3) volume, area, bounding box

### [FR-9](spec.md#fr-9-build-packaging-and-repository) Build, packaging, repository
- [x] [AC-9.1](spec.md#ac-9-1) `cargo run` works
- [x] [AC-9.2](spec.md#ac-9-2) Flatpak build with OpenCascade
- [x] [AC-9.3](spec.md#ac-9-3) version comes from the git tag
- [x] [AC-9.4](spec.md#ac-9-4) CI on push (checks, offline build, `.deb`) and on version tags
- [x] [AC-9.5](spec.md#ac-9-5) 0 warnings, Clippy and complexity limits
- [x] [AC-9.6](spec.md#ac-9-6) README names you as author, MIT licence, explains both builds
- [x] [AC-9.7](spec.md#ac-9-7) private GitHub repo `Daidalos`, created after you approve this spec
- [x] [AC-9.8](spec.md#ac-9-8) a `.deb` installs on Debian 13 and Ubuntu 24.04 with `apt install ./daidalos_*.deb` and pulls in its own runtime dependencies, nothing for development, CAD tools, Qt or CGNS
- [x] [AC-9.9](spec.md#ac-9-9) it runs with the GTK and libadwaita of Debian 13 and Ubuntu 24.04; OpenCascade is bundled inside the package and does not touch system libraries

### [FR-10](spec.md#fr-10-import-existing-models) Importing models
- [x] [AC-10.1](spec.md#ac-10-1) import STEP files as bodies
- [x] [AC-10.2](spec.md#ac-10-2) imported STEP bodies work with all features like your own
- [x] [AC-10.3](spec.md#ac-10-3) import STL/3MF as mesh bodies (reference, measure, move, scale, export together with solids; no Boolean combine with a mesh)
- [x] [AC-10.4](spec.md#ac-10-4) choose units and see the size before accepting
- [x] [AC-10.5](spec.md#ac-10-5) imported data is stored inside the project
- [x] [AC-10.6](spec.md#ac-10-6) broken files are rejected, never crash the app

### [FR-11](spec.md#fr-11-user-manual) User manual
Help in the main menu (or F1) opens a manual inside Daidalos. It works offline, also in the Flatpak and the `.deb`. The same pages are Markdown files in `docs/manual/` and read well on GitHub; there is only one copy of the text. It has a getting-started tutorial (first printable part: sketch, extrude, fillet, export STL), a tool reference, files and export, keyboard shortcuts and troubleshooting. English only. The tutorial is one page of about 15 minutes. The pages have screenshots; the application makes them itself with `daidalos --screenshots <folder>`, drawing its own windows offscreen. It never takes a picture of your desktop or screen, so nothing private can end up in the manual. The pictures are kept in `docs/manual/images/` and are renewed by running that command.
- [x] [AC-11.1](spec.md#ac-11-1) Help menu entry and F1 open the manual with a table of contents and working links
- [x] [AC-11.2](spec.md#ac-11-2) works offline and is installed in the Flatpak and the `.deb`
- [x] [AC-11.3](spec.md#ac-11-3) the Markdown files under `docs/manual/` are the single source
- [x] [AC-11.4](spec.md#ac-11-4) the five pages exist and are linked from an index
- [x] [AC-11.5](spec.md#ac-11-5) every tool has a manual entry; a test fails when a new tool has none (the entries are real text now)
- [x] [AC-11.6](spec.md#ac-11-6) the shortcut table is generated from, or tested against, the real shortcuts
- [x] [AC-11.7](spec.md#ac-11-7) an automated run follows the tutorial and checks the STL it produces (run locally before a release, not in CI)
- [x] [AC-11.8](spec.md#ac-11-8) the viewer shows headings, lists, tables, bold/italic, code and links without a web engine (a small Rust Markdown parser feeds normal GTK widgets); images are shown too
- [x] [AC-11.9](spec.md#ac-11-9) a test finds broken links, and CI runs it
- [x] [AC-11.10](spec.md#ac-11-10) a tool can be found by name within two interactions
- [x] [AC-11.11](spec.md#ac-11-11) the manual shows the version, author and licence
- [x] [AC-11.12](spec.md#ac-11-12) `daidalos --screenshots <folder>` renders the app's own widgets offscreen to PNG files at a fixed size and theme; run locally, never by CI
- [x] [AC-11.13](spec.md#ac-11-13) the desktop or screen is never captured, only the app's own widgets
- [x] [AC-11.14](spec.md#ac-11-14) every tool page and every tutorial step has a screenshot with alt text
- [x] [AC-11.15](spec.md#ac-11-15) images are in `docs/manual/images/`, at most 150 KB each and 4 MB in total, and are installed with the app
- [x] [AC-11.16](spec.md#ac-11-16) a test fails when a screenshot is missing, unused or stale (the generator run itself is done locally before a release, not in CI)

### Grid snap precision, Finish Sketch and picking sketch geometry (FR-12 to FR-15)
You tried the sketching and found three basics that do not work. These requirements fix them and require that they are
proved in the running application, because the old tests passed while the real window did not do what you expected.

**Grid snap precision** ([FR-12](spec.md#fr-12-grid-snap-precision-settings))
There is no settings window yet, so one is added (main menu, Settings, or Ctrl+,). It has a field "Grid snap precision" in mm.
While you sketch, points snap to that precision from the sketch origin, whatever the zoom. A button in the sketch palette
turns grid snapping on and off. Corners and midpoints of existing lines still win over the grid, and numbers you type are never rounded.
- [x] [AC-12.1](spec.md#ac-12-1) Settings window with the field, default 1 mm, kept after a restart
- [x] [AC-12.2](spec.md#ac-12-2) Wrong values (text, zero, negative, outside 0.001 to 1000 mm) are refused with a message
- [x] [AC-12.3](spec.md#ac-12-3) Points snap to multiples of the precision at any zoom
- [x] [AC-12.4](spec.md#ac-12-4) Drawn grid lines follow the precision and are thinned when too dense
- [x] [AC-12.5](spec.md#ac-12-5) Snapping is on when a sketch starts; a palette button switches it
- [x] [AC-12.6](spec.md#ac-12-6) A new precision works at once in an open sketch
- [x] [AC-12.7](spec.md#ac-12-7) Endpoint and midpoint snaps win; typed values are not rounded
- [x] [AC-12.8](spec.md#ac-12-8) The manual describes the setting and the button

**Finish Sketch** ([FR-13](spec.md#fr-13-finish-sketch))
Finish Sketch (or Enter or Escape when nothing is being drawn) leaves sketch mode and shows the sketch in the timeline. It must never do nothing.
- [x] [AC-13.1](spec.md#ac-13-1) The button ends sketch mode within a second and adds the sketch step
- [x] [AC-13.2](spec.md#ac-13-2) Enter does the same when nothing is being drawn; Escape asks first, and a second Escape ends the sketch
- [x] [AC-13.3](spec.md#ac-13-3) The sketch is drawn and the next feature can start from it
- [x] [AC-13.4](spec.md#ac-13-4) If it cannot finish, a message says why; a click is never ignored
- [x] [AC-13.5](spec.md#ac-13-5) An empty sketch ends sketch mode without a step and a short note
- [x] [AC-13.6](spec.md#ac-13-6) A finished sketch can be edited again and keeps its place

**Pick and measure sketch geometry** ([FR-14](spec.md#fr-14-select-and-measure-the-geometry-of-a-finished-sketch))
After Finish, the edges, vertices and closed profiles of the sketch can be hovered and clicked like those of a body, and the measure tool works on them.
- [x] [AC-14.1](spec.md#ac-14-1) Edges and vertices highlight and select; Ctrl adds
- [x] [AC-14.2](spec.md#ac-14-2) Closed profiles are picked as faces
- [x] [AC-14.3](spec.md#ac-14-3) Measure: edge length, radius, diameter, vertex distances, angle, area and perimeter of a profile
- [x] [AC-14.4](spec.md#ac-14-4) A 40 x 20 rectangle measures 40, 20 and 800 mm2
- [x] [AC-14.5](spec.md#ac-14-5) The properties panel shows the selected sketch geometry
- [x] [AC-14.6](spec.md#ac-14-6) Picking works at any angle and only for visible sketches

**Proved in the running application** ([FR-15](spec.md#fr-15-the-basics-are-proved-in-the-running-application))
- [x] [AC-15.1](spec.md#ac-15-1) A smoke run clicks the real buttons and pointer events and checks all of the above; run locally before a release
- [x] [AC-15.2](spec.md#ac-15-2) The Flatpak from the release workflow and the `.deb` run the same check (the `.deb` part is waived by the owner, not proven)
- [x] [AC-15.3](spec.md#ac-15-3) The cause of the Finish and picking defects is reproduced, and a test fails without the fix

**Extrude from a selected sketch** ([FR-16](spec.md#fr-16-extrude-from-a-selected-sketch))
Today you cannot pick the sketch for Extrude. After this, you click a finished sketch (in the viewport, the browser or the timeline) and Extrude takes all its closed profiles; clicking one profile takes only that one. It works for a sketch on an origin plane, a flat face of a body or a construction plane. Sketching on curved faces is not part of this.
- [x] [AC-16.1](spec.md#ac-16-1) Clicking a sketch selects its profiles for Extrude; clicking one profile selects only it
- [x] [AC-16.2](spec.md#ac-16-2) A selection made before Extrude is taken over; picks while the dialog is open replace or add (Ctrl adds)
- [x] [AC-16.3](spec.md#ac-16-3) Same result for a sketch on an origin plane, a flat face and a construction plane
- [x] [AC-16.4](spec.md#ac-16-4) A sketch without a closed profile says why it cannot be extruded
- [x] [AC-16.5](spec.md#ac-16-5) Revolve, sweep and loft take the pick as well
- [x] [AC-16.6](spec.md#ac-16-6) The smoke run covers a sketch on a plane and one on a face of the extruded solid

**Every tool takes what you pick** ([FR-17](spec.md#fr-17-every-tool-takes-what-the-owner-picks))
You found that it is not only Extrude: you cannot select an edge for Fillet either. After this, every tool with a pick field takes a click in the viewport: Fillet and Chamfer (edges), Shell and Draft (faces), Hole, Combine, Mirror, Pattern, Transform, Sweep, Loft, the construction tools and Measure.
- [x] [AC-17.1](spec.md#ac-17-1) A click on a matching item fills the field, highlights it and updates the preview; a planar face stands for a plane and a straight edge for an axis, and origin planes and axes are chosen from the list
- [x] [AC-17.2](spec.md#ac-17-2) A selection made before the tool starts is taken over; items that do not fit are named, not dropped silently
- [x] [AC-17.3](spec.md#ac-17-3) Ctrl+click adds or removes; clicking empty space does not clear the field
- [x] [AC-17.4](spec.md#ac-17-4) The viewport says what to pick and highlights only matching items
- [x] [AC-17.5](spec.md#ac-17-5) Each tool in the list works in the running application
- [x] [AC-17.6](spec.md#ac-17-6) The smoke run clicks the picks of every tool with real pointer events

## FR-18 to FR-23 (new)
- **Plane quads (FR-18):** the three plane squares show only when you start a new sketch with no face selected; you click one to choose the plane. Never at other times. The X, Y and Z lines are always visible. [AC-18.1](spec.md#ac-18-1) to [AC-18.5](spec.md#ac-18-5)
- **No view jumps (FR-19):** the view moves only when you move it. A new switch "Auto-fit view" in the settings, off by default, fits the view to the model when its size changes. [AC-19.1](spec.md#ac-19-1) to [AC-19.5](spec.md#ac-19-5)
- **Create/Edit bar (FR-20):** the Create menu is renamed Create/Edit. A bar like the sketch palette gives all its tools at one click, with Join, Cut and Intersect for Combine. A click opens the usual dialog on the right. [AC-20.1](spec.md#ac-20-1) to [AC-20.5](spec.md#ac-20-5)
- **Combine in the context menu (FR-21):** with two or more bodies selected, a right click offers Join, Cut and Intersect, which open the Combine dialog. [AC-21.1](spec.md#ac-21-1) to [AC-21.3](spec.md#ac-21-3)
- **Work-area colours (FR-22):** the settings get "Work area: follow the app, light, dark", so you can have dark menus and a light work area. [AC-22.1](spec.md#ac-22-1) to [AC-22.4](spec.md#ac-22-4)
- **Editable shortcuts (FR-23):** all shortcuts are listed in the settings and can be changed; a key already in use is refused and names its owner; reset is possible. [AC-23.1](spec.md#ac-23-1) to [AC-23.5](spec.md#ac-23-5)

## FR-24 and FR-25 (new)
- **Groups (FR-24):** in the browser you can make groups with free names and nest them as deep as you like. A group holds only sketches or only bodies. Make them with a button, the context menu or drag and drop. Show/hide, select and collapse work on the whole group. Selecting a group of bodies and running an operation (move, rotate, scale, mirror and so on) applies it to every body in it. Dissolving or deleting a group keeps its contents. Groups are saved in the file; the timeline is unchanged. [AC-24.1](spec.md#ac-24-1) to [AC-24.10](spec.md#ac-24-10)
- **Scale keeps the position (FR-25):** Today Scale always works from the coordinate origin, so a body away from the origin also moves, and the dialog gives no choice. Scale only changes the size. By default it scales about the body's own centre; the dialog lets you choose the coordinate origin, a selected face or a point instead. [AC-25.1](spec.md#ac-25-1) to [AC-25.5](spec.md#ac-25-5)

## FR-26 (new)
- **Handles in the viewport (FR-26):** with a dialog open you drag a thick arrow instead of typing: extrude and cut along the normal (through zero reverses), Move with three independent arrows X, Y and Z, Rotate with a ring about the axis, and the same idea for revolve, offset plane, scale, fillet, chamfer, shell, hole depth and pattern spacing. Each handle changes one value only. Dragging snaps to the grid precision, Ctrl gives fine steps, and a field with a parameter or formula is never overwritten (its handle is shown but locked). [AC-26.1](spec.md#ac-26-1) to [AC-26.9](spec.md#ac-26-9)

- **Scale per axis (FR-25, extended):** the Scale dialog gets a switch "Uniform"; switched off, you set the X, Y and Z factors separately. Solids get approximated curved surfaces when the factors differ (the dialog says so); meshes are fine. [AC-25.6](spec.md#ac-25-6) to [AC-25.9](spec.md#ac-25-9)
- **Pick origin axes and planes (FR-27):** wherever a dialog asks for an axis or a plane you can click the origin X/Y/Z line or the origin plane square in the viewport (the squares appear only then); the list stays. [AC-27.1](spec.md#ac-27-1) to [AC-27.6](spec.md#ac-27-6)

## FR-28 and FR-29 (new)
- Starting a sketch turns the view smoothly to look straight at the sketch plane; finishing or cancelling returns to the 3D view you had. This is the only automatic view change ([FR-28](spec.md#fr-28-face-on-view-when-a-sketch-starts)).
  - [ ] [AC-28.1](spec.md#ac-28-1) the view turns to the plane, [AC-28.2](spec.md#ac-28-2) it returns afterwards, [AC-28.3](spec.md#ac-28-3) nothing else moves it
- While you choose the sketch plane, the plane or face under the pointer lights up and is named ([FR-29](spec.md#fr-29-hover-feedback-while-choosing-the-sketch-plane)).
  - [ ] [AC-29.1](spec.md#ac-29-1) filled highlight, [AC-29.2](spec.md#ac-29-2) name in the hint, [AC-29.3](spec.md#ac-29-3) checked by a smoke run

## FR-30 (new)
- Typed sizes while drawing (radius, diameter, width, height, length, angle) are text boxes with a blinking cursor, so it is clear you can type. Tab jumps to the next box. A selected circle, rectangle or line shows the same boxes and typing changes it ([FR-30](spec.md#fr-30-text-boxes-for-typed-sizes-in-the-sketch)).
  - [ ] [AC-30.1](spec.md#ac-30-1) boxes with a cursor, [AC-30.2](spec.md#ac-30-2) Tab and Enter, [AC-30.3](spec.md#ac-30-3) live value and errors, [AC-30.4](spec.md#ac-30-4) selected elements, [AC-30.5](spec.md#ac-30-5) checked by a smoke run

## Not part of this version
Translations of the manual, video tutorials, online docs and a docs website, assemblies, 2D drawings, CAM/G-code, simulation, rendering, other CAD formats, turning meshes into editable solids, mesh sculpting, print checks and
slicer hand-off, anything online, scripting, Windows/macOS.

Also not handled in v1 (found in testing, accepted):
- If two Daidalos windows save the same project file, the last save wins; there is no lock or merge.
- A project saved while the model is still rebuilding is stored without its STEP copy; it is rebuilt when opened.
- If the project file is a shortcut (symbolic link), saving replaces the shortcut with a normal file and leaves the original untouched.

## Your answers, applied
Sweep and loft stay, splines are in, licence is MIT, import is in (new FR-10), STL/3MF export is in.

## Still open
- Nothing open for FR-12 to FR-15: you approved them and took my draft answers (range 0.001 to 1000 mm, snapping on at every sketch start, an empty sketch ends sketch mode with a note, area and perimeter for a profile, a settings window with only the grid precision).
- FR-16 (extrude from selected sketches) is drafted and waits for your approval.
- Nothing open for the manual: viewer (Rust Markdown parser, no web engine), separate window, one-page tutorial and screenshots are decided.
- STL/3MF imports are meshes, so they cannot take fillets or shell. Is "reference, measure, combine, re-export" enough for v1?
