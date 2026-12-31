# daidalos-app

The GTK4 / libadwaita application, binary `daidalos`. Author: Stefan Pichler, licence MIT.

## Modules (`src/`)

| File | Content |
|---|---|
| `main.rs` | Module list and `main`, nothing else |
| `app.rs` | `adw::Application` (id `io.github.Wyrmaster.Daidalos`), command line (`parse_options`: `--smoke`, `--demo <name>`), `app.quit/about/preferences`, accelerators |
| `window.rs` | Main window: `adw::ToolbarView`, two nested `adw::OverlaySplitView`, breakpoints, `win.*` actions (incl. undo/redo, `win.measure`), `LayoutKeeper` (debounced layout saving); builds the `Session` and wires browser, properties panel, measure tool and viewport to it |
| `header.rs` | Header bar: panel toggles, New/Open/Recent/Save (the actions of `files/`), Undo/Redo (the session's history), Measure toggle, View menu, main menu |
| `panels.rs` | `PanelStyle` (palette CSS for the viewport area, the sidebars, the measure card, the timeline chips), the rebuild status (progress, Cancel, Retry) shown at the right end of the timeline |
| `style.rs` | `Palette` and the pure function `palette(dark, accent)`; `current_palette` reads the `adw::StyleManager` |
| `settings.rs` | `WindowLayout` (pure, clamped), `MeshPreset`, `LayoutStore` (GSettings with memory fallback) |
| `about.rs` | `adw::AboutDialog`, shows the build-time `DAIDALOS_VERSION` (major.minor.patch) |
| `toasts.rs` | Toasts with a record of the live ones (`dismiss_all` for the smoke run) |
| `shortcuts.rs` | Keyboard shortcuts window (`gtk::ShortcutsWindow`; `adw::ShortcutsDialog` needs libadwaita 1.8), keys read from the keymap (`keymap/`) |
| `keymap/` | Editable shortcuts (FR-23): table, chords, clash rules, keys in force, GTK glue (see "Editable shortcuts") |
| `settings_shortcuts.rs` | The shortcut page of the settings window (FR-23) |
| `smoke.rs` | Smoke mode: drives the window and prints a report (async sequence on the main loop) |
| `smoke_gl.rs` | The viewport part of the smoke run: demo bracket, frame read-back and checks, screenshots (T-29, T-30) |
| `sketching/` | T-35 sketch mode: `SketchTool`, drawing tools `draw/`, snapping, numeric entry, rendering (see Sketch mode below); T-36: `constrain/` (constraint tools), `dimension/` (dimension tool, layout, flow), `glyphs.rs`, `status.rs` (colours, status line), `drag.rs`, `modes.rs` (the parts of `Work` for them), see Constraints below; T-37: `edit/` (trim, extend, offset, mirror, patterns, fillet, chamfer, project), `reference.rs` (projected curves and body lines), `profile.rs` (profile under a point), snap sources in `snap.rs`, see Snapping and edit tools below |
| `session/` | The document being edited (T-32), see below: `mod.rs` (`Session`, `Change`), `edit.rs` (rename/delete rules), `view.rs` (`ViewState`, `RowKey`, `Group`), `drive.rs` (GTK glue) |
| `browser/` | The browser panel (T-32): `rows.rs` (pure rows and badges), `tree.rs` (pure tree of the groups of the owner), `picks.rs` (rows to viewport selection, groups expanded), `drops.rs` (pure drag and drop rules), `groups.rs` (New group, Group, Move to group, drag and drop widgets), `mod.rs` (list view, selection sync, renaming), `row_widget.rs`, `actions.rs` (context menu, F2/Delete, delete dialog) |
| `properties/` | The properties panel (T-32): `data.rs` (pure descriptions), `mod.rs` (widgets, kernel numbers off the UI thread, cache per shape) |
| `measure/` | The measure tool (T-32): pure `geom.rs`, `shape.rs`, `report.rs`, `format.rs`; `extract.rs` (selection to shapes, kernel distance of two bodies); `tool.rs` (card and overlay line) |
| `smoke_panels.rs` | The panels part of the smoke run (T-32): browser, properties, measure, session checks and screenshots of the whole window |
| `tools/` | The tool framework (T-34): `Tool`, `ToolHost`, `ToolController` (`tool.rs`), events, overlay primitives, `Command`, registry and the built-in tools, `FeatureTool`; GTK side `ui.rs`, `host.rs`, `paint.rs` |
| `forms/` | Feature dialogs (T-34, T-38): expression check, field descriptors, `StepEditor`, `FormSession` (checks, preview schedule, command), preview backend, profile list, selection capture, `widgets.rs` (libadwaita rows, ordered lists), `candidates.rs` (lists for the pickers), `overlays.rs`, `operation.rs` (new body / join / cut / intersect shared by four dialogs), the dialogs `extrude.rs`, `revolve.rs`, `sweep.rs`, `loft.rs`, `combine.rs`; T-39: `dressup.rs` (fillet, chamfer), `shell.rs`, `hole.rs`, `draft.rs`, `mirror.rs`, `pattern.rs`, `transform.rs` (move, scale), `construct.rs` (plane, axis), `helpers.rs`, `pickset.rs`, `chain.rs` |
| `smoke_modify.rs` | The modify part of the smoke run (T-39): the eleven dialogs of Modify, Transform and Construct on the `parts` demo, the select mode with a picked face, failure paths, Edit Feature, screenshots |
| `timeline/` | The timeline (T-40), see below: pure `items.rs`, widgets `mod.rs`, `chip.rs`, `marker.rs`, `actions.rs` |
| `parameters/` | The Parameters dialog (T-41), see below: pure `draft.rs`, widgets `dialog.rs` |
| `files/` | File handling of the window (T-42), see Files below: `mod.rs` (`Files`), pure `decision.rs`, `project.rs`, `prompts.rs` |
| `transfer/` | Export and import of 3D files (T-43), see Export and import below: `mod.rs` (`Transfer`, `win.export`, `win.import`), pure `export_draft.rs`, `import_draft.rs`, `text.rs`; dialogs `export_dialog.rs`, `import_dialog.rs`; `prompts.rs` (file choosers, questions) |
| `workers.rs` | Clean shutdown (T-52): `blocking` (counted background work, used instead of `gio::spawn_blocking`), `retire`, `register`, `shutdown` (joins the rebuilds of every session and waits for the counted work; `app::run` calls it); `Session::stop_workers` and its `Drop` do the same for one session |
| `smoke_transfer.rs` | The transfer part of the smoke run (T-43): export dialog rules, export to STL/3MF/STEP, import through the dialog, undo |
| `smoke_files.rs` | The files part of the smoke run (T-42): New, Save As to a temporary path, reopen |
| `smoke_timeline.rs` | The timeline part of the smoke run (T-40, T-41): chips, Parameters dialog, rollback, error chip, menu, double click, reorder, screenshots |
| `smoke_tools.rs` | The tools part of the smoke run (T-34): the Extrude dialog end to end with screenshots |
| `smoke.rs` parts | `Part` (window, viewport, panels, tools, features, sketch, constraints, edit, modify, timeline, files, transfer, manual, tutorial): `--smoke-part <name>`, `--smoke` runs all |
| `smoke_features.rs` | The feature dialogs part of the smoke run (T-38): Revolve, Sweep, Loft, Combine, Extrude to a plane and the New body to Join switch on the `solids` demo, screenshots |
| `smoke_constraints.rs` | The constraints part of the smoke run (T-36): tools by events, status, glyphs, refusal, drag, conflict, parameter change |
| `smoke_edit.rs` | The edit tools part of the smoke run (T-37): trim, offset, mirror, pattern panel, fillet, extend, profile picking into the Extrude dialog, projection of a face, screenshots |
| `manual/` | The user manual (FR-11, T-54 to T-57), see Manual below: `data.rs` (pages and images of `docs/manual/` embedded by `build.rs`), pure `blocks.rs` (Markdown to a block tree) and `inline.rs`, `links.rs`, `nav.rs` (history, contents, search, footer text), GTK `view.rs` (page widgets) and `window.rs` (`ManualWindow`), `mod.rs` (`Manual`, `app.help`), `tests.rs` (pages against the application) |
| `screenshots/` | The generator `daidalos --screenshots <dir>` (T-58, T-59), see Screenshots below: the table `SHOTS`, `scenes.rs` and `tools.rs` (drivers), `render.rs`, `png.rs`, `guard.rs` (test) |
| `smoke_manual.rs` | The manual part of the smoke run (T-56): F1, every page drawn with its images, search by name, links, back and forward, reopen at the last page, footer |
| `smoke_tutorial.rs` | The tutorial part (T-66): the getting-started steps through the window, the exported STL read back (closed, 40 x 20 x 5 mm); its test twin without a window is `forms/tests_tutorial.rs` |
| `viewport/` | The 3D viewport, see below (T-29, T-30) |
| `build.rs` | Version from the git tag (`DAIDALOS_VERSION`, `DAIDALOS_BUILD`), compiles the GSettings schema, embeds `docs/manual/` (`manual_data.rs`) |

Layout: the browser (left) and the properties panel (right) are `OverlaySplitView`s around the viewport; the timeline
is the bottom bar of the toolbar view. Below 1000 sp the properties panel becomes an overlay, below 760 sp both do
(the main window cannot get smaller than 720x240, the header bar sets the width; the manual window's minimum is
560x200; only the last matching `Breakpoint` is active, so the narrower one lists both splits). Keys: F9 browser, Shift+F9
properties, Ctrl+Q quit, Ctrl+Z / Ctrl+Shift+Z undo and redo, Ctrl+M measure (`M` in the viewport), F2 rename and Delete in the browser (all in the shortcuts dialog), Ctrl+N/O/S and Ctrl+Shift+S new, open, save, save as.

## Session, browser, properties and measure (T-32)

**Session** (`session/`, `Rc<Session>`, UI thread). Owns the `History` (every edit goes through `History::edit`, so each is
one undo step; undo/redo are `win.undo`/`win.redo`), the rebuild `Engine` (with the `AssetStore` as asset source), the
newest `Arc<Model>` and the `ViewState`. Any edit, undo or redo bumps a counter and asks for a rebuild: the engine builds
on its worker thread, a timer (`drive::follow_rebuilds`, 30 ms, only while a rebuild runs or waits) polls `Session::poll`
for progress and the finished model; an edit during a rebuild cancels it and the next one starts when it ends; a model
made for an older edit is dropped. A finished model's step states are stored with `History::amend` (no undo entry, not
dirty) when they differ (`Change::States`), then `Change::Model` tells everyone. Observers (`connect(|session, change|)`)
run after the change with no borrow held, so they may read the session and edit again. `Change`: `Document` (edit, undo,
redo, load), `States`, `Model`, `View`, `Rebuild` (started, progress, ended). The progress and a Cancel button are in the
bottom bar; the window subtitle says "Unsaved changes" while the history is dirty. `drive::feed_viewport` shows each model
in the viewport; `--demo bracket|block|heavy|sketch|solids|parts` loads a built demo (with its engine, so the first edit rebuilds from where
something changed). `Session::load_document` (opening a project, T-42) exists for tests until then. The GTK-free core has
unit tests (`session/tests.rs`) that run rebuilds with `poll`.

Edits: `rename(key, name)` (`check_rename` validates on a copy and gives the model's message: empty, padded, too long,
duplicate; for parameters also a valid identifier; a parameter that another parameter or a step uses is refused
(`Document::parameter_users` reads the expression strings of the steps with the expression parser, so field names such as
`diameter` or `depth` do not count) until references can be updated by the parameters dialog; a renamed parameter keeps its
place, `Document::rename_parameter`), `set_suppressed` (a body suppresses the step that made it), `delete_plan` / `delete` (steps
through `delete_step`: dependents are named and flagged by the document; a body deletes the step that made it, a mesh body
goes through `remove_body`; a parameter through `remove_parameter`).

**Visibility.** A body's eye is the document's `Body::visible` (`Document::set_body_visible`): an undoable edit
("Hide 'Block'", "Show all", "Show only") that is saved and that `ExportGroup::visible` follows, done with
`Session::edit_no_rebuild` (an undo entry, no serial bump, no rebuild: the rebuild does not read the flag). Sketches and
construction steps have no flag in the document (T-35 draws them), so their eye is `ViewState` of the session: no undo
entry, not saved; the state of deleted items is kept so that an undo of a delete brings them back as they were. The viewport
scene keeps a hidden set (`Scene::set_hidden`, `Viewport::set_hidden_bodies`, fed from the document's flags on every
`Change::Document`/`Model`; hidden bodies stay on the GPU, leave the selection and are not drawn or picked).

**Cancel.** `Session::cancel_rebuild` keeps the rebuild wanted but paused: the bottom bar says "Rebuild cancelled: the model
is out of date" with a Retry button (`Session::retry`); the next edit starts a rebuild again.

**Browser** (`browser/`). A `GtkListView` over a `GListStore` of `BoxedAnyObject`s holding an `Entry` (row plus the
rename in progress); only visible rows have widgets (`build_rows` is linear). Groups Bodies, Sketches, Construction,
Parameters (empty groups are left out; a header collapses by click or Enter); each row has an icon, name, detail
(parameters: `expression = value` in the parameter's unit, just the value when they are equal), a state badge (error with
the message, stale, suppressed; a body takes its step's state or "not built") and an eye. Only the rows between the common start and end of the old and the new list are replaced (scroll
position and selection stay), each by a new list object (the list view does not bind an object again that stays the same
one). Rows are built with id lookups made once, and a change of just the focused row only moves the highlight. Selection both ways through a guard
counter: picking body rows sets the viewport selection (`SelectionStore`), picking a sketch or parameter row sets the focus
(`ViewState::focus`) that the properties panel shows while the viewport selection is empty; a selection in the viewport (any
item of a body) highlights the body's row and scrolls to it. Rename: double click, F2, Enter on a row or the menu; the entry
validates on every keystroke with `Session::check_rename` and shows the message under it, Enter commits (or keeps the field
with the message), Escape cancels; losing the focus keeps a name that passes the checks and drops an invalid one (not when the whole window
lost the focus); the rules are in `browser/rename.rs` with tests. Context menu (right click): Rename, Show Only / Show All, Suppress /
Unsuppress, Delete (an `AdwAlertDialog` that names the steps that depend on it and what goes with it). The Delete key asks
for the selected row. The empty state is the `AdwStatusPage` "No Bodies Yet".

**Groups** (FR-24, T-110 to T-112, T-114). The Bodies and Sketches sections list the groups of the document
(`Document::groups`, model README "Groups") as a tree to any depth: `RowKey::UserGroup(GroupId)`, `build_rows(snapshot,
&Collapsed)` with `tree::list` (linear, with id maps made once: a test lists 2000 nested groups and 1000 bodies well under a second in a debug build (the test allows 1 s); the depth of a row stops at 255 and the indentation at 12 levels), sub-groups
before items, a folder row with the number of items inside (nested ones included), an eye that shows when anything inside
shows (a click hides or shows everything inside, bodies as one undo entry "Hide 'Name'", sketches in the view state) and an
arrow (click on it, or Enter) that collapses it (not saved). Rename like other rows (`Session::rename`, undoable). Picking
a group row picks what is inside: `picks::picked` expands a group of bodies with `Document::expand_bodies` (nested ones
included) into the viewport selection, so every tool takes them like bodies picked one by one; a group of sketches picks its
sketches; a group whose whole content is picked shows as picked (`picks::fully_selected`). The list selects the rows inside a selected group too, so `picks::picked_with_history` compares the new list selection with the previous one (`Browser::last_keys`): a group that stays picked brings only the rows still picked (Ctrl+click on one body deselects it, on the group row deselects all it brought; a collapsed group has no rows and brings all; a plain click on one member row of a picked group picks just that row; when a picked group row disappears from the list selection its rows go with it only if the group has at least two rows in the list and all are still selected (a Ctrl+click on the group row), otherwise it is read as a plain click and keeps the row clicked, so a one-member group or a collapsed one may leave members picked after a Ctrl+click on its row, never an empty selection after a click; Ctrl+click on the LAST remaining member row re-expands the group, as the list cannot tell it from a plain click on the group row); moving or grouping prunes what already travels with a picked group (`drops::prune_descendants`). Making groups: the "New group"
button above the list (a group of the kind of the picked rows, holding them, in their common parent; the rename field opens),
"Group" and "Move to Group" (a submenu of the groups of that kind, at most 40, and "Top level") in the context menu, "Ungroup"
on a group (Delete asks first, the same edit: the contents move up, nothing inside is deleted), "New Group" on the section
headers, and drag and drop: every row is a `GtkDragSource` (the picked rows travel when the dragged row is one of them) and a
`GtkDropTarget` (text `daidalos-rows:b1,s2,g3`); `drops::plan` decides: onto a group means into it at the end, onto a section
header the top of the section, onto an item next to it (before it in its group); the wrong kind, a group into itself or
below itself and nothing to move are refused with a note (a dialog). All edits go through `Session::{group_things,
move_things}` (one undo entry each, no rebuild, `session/groups.rs`). After a rebuild that became the newest model
`Session::store_groups` calls `apply_model_groups` (new bodies join the group of the body they came from, a body a Combine
tool used up leaves its group); the body ids from before the edit (`known_bodies`) are kept by `Session::edit` and dropped
by undo, redo and load. Undo and redo keep the membership because the redo entry is the amended document. Group edits, renaming and ungrouping start no rebuild, and neither do their undo and redo: `Session::travel` compares the documents with `edit::same_build_input` (timeline, parameters, rollback, bodies without their visibility) and then only counts a change; a move that changes nothing makes no undo entry. Keys: Ctrl+G groups, Menu and Shift+F10 open the menu of the selected row.

**Properties panel** (`properties/`). Describes the viewport selection, else the focused browser row, else shows
"Nothing Selected". Body: kind (solid B-rep or imported mesh), volume, surface area, size and minimum/maximum corner in mm,
mesh edge check, the step that made it with its state, visibility. The numbers come from `Model::measure` on a worker
(`gio::spawn_blocking`, kernel lock inside), cached per `(body, address of the shape or mesh)` with the shape kept alive
(64 entries), so a body that did not change is not measured again; "Calculating" shows until they arrive. Face: surface
kind, area, centre and normal (flat faces) from the signature marks, radius and diameter of a cylinder from a fit to the
tessellation (vertex normals). Edge: kind, length,
centre, radius and diameter of a circle or arc. Vertex: position. Several items: counts per kind. Step: type, state with
message, position in the timeline, warnings of the rebuild and read-only key parameters (sketch dimensions, extrude
distance and operation, fillet/chamfer size, hole diameter, count and depth; editing is T-38/T-39). Parameter: expression,
value, unit, who uses it, comment. The panel redraws on session changes, on selection changes and when the viewport got new
geometry (`Viewport::connect_scene_changed`).

**Measure tool** (`measure/`), toggled by the header button (a ruler icon compiled into the binary as a GResource (`data/daidalos.gresource.xml`, built by `build.rs`, registered with `IconTheme::add_resource_path`)), the View menu, Ctrl+M or `M` while the viewport has the focus
(`win.measure`); it only reads the selection (picking works as always) and ends with Esc (captured before the viewport's own
Esc, which would clear the selection), the close button or the toggle. A card over the viewport (top left, copyable with its
button or Ctrl+C) shows, for the current selection, updated live (also after a rebuild or new tessellation) and calculated off
the UI thread:

| Selection | Card |
|---|---|
| one point, edge, face | position; length (kernel's, exact); area (kernel's, exact); radius and diameter of a circle, arc, cylinder; bounding box |
| two things | distance with the offsets along X, Y and Z, angle, radii, bounding box of both |
| more | radii and the bounding box of all |

The distance is the minimum distance between the tessellations of the two things (point, segment and triangle pieces, boxes
used to skip far pairs, 20 million pairs at most). It is exact (plain `5 mm`) between flat faces, straight edges and points,
`≈ 5 mm` when a curved thing is involved (off by at most the mesh deviation), `at least 5 mm` when only bounding boxes could
be compared (a body without tessellation, too large a pair), and the kernel's exact value between two solid bodies
(`Model::distance` decides, the closest points come from `Kernel::distance`; a mesh body gives the box gap and `exact = false`,
shown as "at least"). Angles: between two flat faces the *angle of the material*, the dihedral angle from the outward normals (90 for the
sides of a box, 135 for the faces either side of a 45 degree chamfer, 0 for parallel faces that look away from each other,
180 for a flat continuation; the tooltip on the card line says so) and, as a second line, the plain angle between the
normals; between two straight edges 0 to 90; between a straight edge and a flat face 0 to 90. A flat face whose mesh area is
smaller than the kernel's area (a curved boundary) counts as approximate. What is fitted follows the kernel's kind of the
face or edge (a plane takes its normal, a cylinder or circle is fitted, other kinds are not). A circle is found by fitting the edge's polyline (three points, all others must lie
on it), a cylinder from the vertex normals of the face (bore or boss); cones, spheres and tori have no radius line yet. The
line between the closest points is drawn by a `GtkDrawingArea` over the viewport (projected with `Viewport::project`, redrawn
only when the closest points moved on screen) with the distance on a pill next to it. A newer selection stops a running
comparison (`measure_selection` asks a cancel callback between pieces). The pure parts (`geom`, `shape`, `report`, `format`) have unit
tests against analytic values; `extract` tests run on the kernel's demo bodies.

## Tools and feature dialogs (T-34)

**Tool framework** (`tools/`, the core has no GTK and is unit tested). A `Tool` is a state machine (`ToolState`: Idle, Active,
Previewing, Committed, Cancelled) that gets events (`ToolEvent`: pointer press/move/release in viewport pixels and, when the
tool has a `SketchFrame`, in sketch coordinates; keys; selection changes) and the clock (`tick(now_ms)`), and answers with
a hint text, a cursor name (a CSS cursor name), a `ViewportMode` (a sketch tool returns `Tool`, which takes the left button
from the camera; the default of a feature dialog is `Select`), a pick filter, a sketch plane and overlay items. It talks to
the application only through `ToolHost` (document, `execute(Command)`, `report_error`, hint, viewport mode and filter,
`present_form`, `show_preview`, the preview backend). `ToolController` keeps one tool active: `start` cancels the old one
first, `event` gives the tool the event first and applies Escape (cancel) and Enter (confirm) to what it did not take, a tool
that is over (Committed or Cancelled) is dropped and the viewport mode, filter and hint are restored. `tools/tool.rs::fake`
has a `FakeHost` for tests.

**Commands** (`command.rs`). A tool changes the document with `Command::new(label, |document| ..)` (the closure may change
as much as it likes and returns the step it made). `execute` runs it through `Session::edit`: one undo entry, atomic (the
history edits a copy), a rebuild follows. This is the "group" of a multi-edit command: several changes in one closure are
one undo step, so no separate history group is needed. A failing command shows an error toast (`adw::ToastOverlay`,
`AppHost::report_error`) and leaves the document and history unchanged. After a command the rebuild runs; AC-4.10:
`FailureWatcher` (`failure.rs`) waits for the first model that includes the step and, when the kernel refused it, shows a
toast with the step's name and the kernel's message; the step stays in the timeline with its error and the model before it
stays usable.

**Overlay** (`overlay.rs`, `paint.rs`). `OverlayItem`: `Polyline`, `Point`, `Label`, `Tag`, `Arc`, `Glyph` (T-36, below), anchored by `Anchor::World`,
`Anchor::Sketch { frame, u, v }` or `Anchor::Screen`; painted with cairo on a `GtkDrawingArea` over the viewport, projected
with `Viewport::project`, redrawn every frame while there is something to draw. The Extrude dialog draws an arrow along the
sketch normal with the distance on a label (a text for the other extents), Revolve its axis, Sweep its path and Loft the numbers of its profiles.

**Registry** (`registry.rs`, `builtin.rs`). A `ToolDef` has an id, label, symbolic icon, an accelerator (every one carries a
modifier because plain keys belong to text fields; Extrude is Ctrl+Shift+X: Ctrl+Shift+E is IBus's emoji entry), a menu section, an `enabled(&Snapshot)`
predicate (Extrude needs a sketch with a closed profile), `create` and an optional `edit(kind, step)` for tools that own
steps. `ToolsUi::install` makes one `win.tool-<id>` action per def (enabled as the predicate says, refreshed on every
document change), the accelerators, the **Create** menu in the header (a `list-add` button with one section per
`section`) and `win.edit-step` (u64 step id; the browser's context menu offers "Edit Feature..." on a body made by a step
that has a dialog). The hint line is a label at the bottom of the viewport; pointer, key and selection controllers feed the
active tool (Escape and Enter are captured before the viewport's own handling).

**Adding a tool**: implement `Tool`, add a `ToolDef` in `builtin::registry()`, add a symbolic icon to `data/icons` and
`data/daidalos.gresource.xml`. **Adding a feature dialog**: implement `StepEditor` (`forms/editor.rs`: the field list,
`defaults`, `load` for editing, `build` to a `StepKind`, `add`/`replace` when the default `add_step`/`edit_step` is not
enough, optional `candidates` and `overlay`), then register `FeatureTool::create(id, Rc::new(MyEditor))` and
`FeatureTool::edit(..)`. `forms/extrude.rs` is the template.

**Forms** (`forms/`). A form shows in the properties panel (`PropertiesPanel::show_form`) as an `AdwPreferencesGroup`
(`widgets.rs`): `FieldKind::Expression` (an `AdwEntryRow` that shows the evaluated value with its unit at the end and an
inline error under it; `expr.rs::check_expression` uses the model's parser and evaluator, so `10 mm`, `width / 2` and
parameter names work and a syntax error, an unknown name or a dimension error is shown with its position), `Bool`
(`AdwSwitchRow`), `Choice` (`AdwComboRow`) and `Reference` (an `AdwActionRow` with a list button for candidates, a "Select"
toggle that takes face, edge or body picks from the viewport selection through `Viewport::reference_for` and sets the pick
filter meanwhile, and removable chips). A profile can only be chosen from the list until sketches are drawn in the viewport
(T-35). Escape and Enter work in the fields. `FormSession` is the pure state: values, per-field status, `can_confirm`,
dirty state, observers, `confirm()` (the `Command`: "Extrude", or "Edit Extrude").

**Live preview** (`forms/preview.rs`). After every edit a rebuild of a scratch copy of the document (the step added or
replaced exactly as the command would) is scheduled 150 ms later (`DEBOUNCE_MS`); a newer edit cancels the running rebuild
and moves the due time, so a burst of edits makes one rebuild. The rebuild runs on an `Engine` of its own (a new one per
dialog, with the session's asset store), never on the session's engine, so the committed model's cache, the history and the
document are untouched until OK; cancel leaves no trace. The engine is `Session::fork_engine()` (`Engine::fork`): it starts with the session engine's cache entries
(shared `Arc`s, not copied; the asset store is an `Arc` share too), so the first preview runs only the steps from the edited
one on (tested). If a rebuild holds the cache at that moment the fork starts empty instead of making the UI wait. The result is shown by `Viewport::show_model(preview)` in place of the real model (not translucent);
a kernel error (self-intersection, zero distance, an earlier failing step) is shown in the dialog and disables OK; closing
shows the real model again (after OK the viewport keeps the preview until the committed model arrives).

**Framework additions of T-38.** `RefKind` and `RefValue` have `Plane` (an origin plane, a construction plane or a planar
face), `Axis` (an origin axis, a construction axis, a straight edge or a line of a sketch), `Path` (a chain of curves of one
sketch) and `Sketch`; the origin planes and axes are references without a step (`PlaneRef::Origin`, `AxisRef::Origin` of
the model). `FieldKind::List { kind, min }` is an ordered list: picks are added at the end, every entry has move up, move
down and remove buttons (`field::moved`), fewer than `min` entries is a problem on the field. Cross-field checks
(`StepEditor::validate`) and the failure of making the step in the copy of the document are shown on the field they name
(`FormProblem::on`), else on the form; `StepEditor::hint(field, values)` gives a line under the field that depends on the
values (`FieldView::hint`); `candidates(field, kind, values, document)` can depend on the other fields (the tools of a
combine leave the target out) and the popover is made again when the list changes; the candidates of an edited step are
cut to what comes before it (`RefValue::made_by`); the widgets follow values that were set in code. A range message names
an angle in degrees. `forms/candidates.rs` lists bodies, planes (origin and construction), axes (origin, construction,
every line of every sketch) and paths (the curves of a sketch grouped into chains that touch end to end, in walking order;
a circle is a chain of its own; construction curves are left out); `forms/overlays.rs` draws the axis of a revolve, the path
of a sweep and the numbers of the loft's profiles for sketches on origin planes and offsets of them (`profiles::plane_frame`).
Faces and edges are only picked in the viewport: select mode of a Face, Edge, Plane or Axis field sets
`FormSession::set_picking`, which makes `FeatureTool` show the real model instead of the preview (so a pick resolves
against it, see the rule below) and ends again after one pick.

**Feature dialogs (T-38).** All are `StepEditor`s in the Create/Edit menu (section Solid), with accelerators that carry
modifiers (Ctrl+Shift+X for Extrude, R, W, L, B; none is a key that IBus or a GTK entry takes; a registry test keeps them unique), a symbolic icon each (`data/icons`), an enabled predicate (a profile; Sweep also a
path; Loft two profiles; Combine two bodies) and "Edit Feature..." through `win.edit-step` (the browser's body menu; a
feature that makes no body of its own, such as a join or a combine, has no row until T-40's timeline).

- **Extrude** (AC-4.1): profiles (several), extent Distance / Through all / To face / To plane / To body (the target fields
  show per extent), flip (also for through all, where the model reaches the other way; a symmetric through-all ignores it), symmetric, operation
  with the target body. Editing can switch between New body and Join, Cut, Intersect: the body record is added or removed in
  the same command, so New body -> Join -> New body gives the body a new id and name (a rename and the eye are lost) (`operation.rs`, model `Document::remove_bodies_created_by`; refused with a message when a later step uses
  the body). To face and To body use the kernel's shortest distance (a curved face counts as its whole body, and an object behind the sketch makes the extrusion go backwards); the dialog says so in the Extent hint. Not in the payload, so not in the dialog: a taper angle and two different distances to the two sides.
- **Revolve** (AC-4.2): profiles, axis (list: origin axes, construction axes, sketch lines; viewport: a straight edge),
  "Full revolution" (writes `360 deg`) or an angle expression (0 to 360 degrees), operation.
- **Sweep** (AC-4.3): profile, path (a list of the chains of the sketches), orientation Corrected Frenet / Frenet / Fixed,
  operation. The path payload (`PathRef`) holds sketch curves only: body edges are not a path.
- **Loft** (AC-4.3): the ordered profile list (at least two), Smooth or Ruled, operation. "Closed" is not in the payload.
- **Combine** (AC-4.6): target body, tool bodies (several), Join / Cut / Intersect, keep tools; the target cannot be a tool.

**Guards.** A dialog is made from one document: when the document changes under it (undo, a rename, another edit;
`FormSession::is_based_on`) the tool is cancelled and a toast says "The document changed; the dialog was closed." The
dialog's own commit is exempt (the host is borrowed then). Starting another tool (by menu or accelerator, both are the same `win.tool-<id>` action; `smoke_features.rs` checks it) or "Edit Feature" over a dialog with
changes asks "Discard changes?" (`adw::AlertDialog`); starting a tool switches the measure tool off and switching measure on
cancels the tool. Re-entrancy: `ToolsUi::with` drops an event that arrives while a tool is being driven; Escape and Enter go
through `EventGate` and run right after the current event, the buttons only set a request on the form that the next
clock tick takes, so Cancel and Confirm are not lost; observers toast through the overlay kept in `ToolsUi`, never
through the borrowed host. Escape in a popover (combo list, candidate list) is left to the popover (`focus_in_popover`).

**Decisions.** OK stays disabled while the preview shows a kernel error: a step that fails in the kernel can only be made
through a race (OK pressed before the preview finished; `FailureWatcher` then toasts, and the step keeps its error). Editing
an existing step keeps its error visible the same way. "Create anyway" is not offered. The pick filter is a stack in the
viewport (`push_pick_filter` / `pop_pick_filter`) used by the host and the dialogs' select mode.

**Rule for references picked while a preview is shown (T-38/T-39).** `Viewport::reference_for` refuses while a preview
model is on screen (`set_previewing`), because a face reference made now would point into the preview model. A dialog that
needs faces or edges (fillet, hole, shell) must either resolve picks against the *base* document's model (keep the real
model pickable and draw the preview as an extra overlay body) or not show a preview model while its select mode is on. T-38 does the second: a select toggle of a Face, Edge, Plane or Axis field sets `FormSession::set_picking(true)`, `FeatureTool` then shows the real model (`show_preview(None)`), the pick is resolved against it and the toggle ends after one pick, which brings the preview back.

**Framework hooks (T-34).** There from the start: `StepEditor::candidates(kind, values, document)` (lists that depend
on other fields), `locked`, `validate` (cross-field checks), `FieldDesc::range`, `ToolHost::snap(at)` (hovered vertex now;
the snap marker is an `OverlayItem::Circle`), pointer events with the click count and `dragged` (`DRAG_THRESHOLD`).
The requirements recorded for T-35 to T-38 are done (`Arc` and `Glyph` in T-36, the reference kinds, the list field and the
snap sources in T-37 and T-38); T-39 reuses `RefKind::Plane` and `Axis` (construction geometry, mirror, pattern) and `Sketch`.

**Demo and smoke.** `--demo solids` has the sketches of the solid dialogs and no body: a 40 x 20 base rectangle, a 10 x 10 ring profile, a circle of radius 5, a vertical 40 mm line on XZ, a plane 30 mm above XY with a 10 x 10 rectangle (Revolve, Sweep, Loft, Combine, Extrude to a plane), `smoke_features.rs` runs those dialogs on it and writes `features-{revolve,loft,combine}-{light,dark}.png`. `--demo sketch` is one sketch with a 40 x 20 mm rectangle and the parameter `height`, no body: start the
Extrude dialog with the Create/Edit menu or Ctrl+Shift+X. `smoke_tools.rs` runs the dialog through the window's actions on that
demo (open, edit with a burst of edits, preview body in the scene with the session untouched, inline expression error,
OK with the analytic volume, undo, Escape, a step the kernel refuses) and writes `tools-extrude-{preview,error}-{dark,light}.png`.

## Create/Edit bar and Combine in the context menus (FR-20, FR-21; T-93 to T-97)

The header button is "Create/Edit". `ToolDef` has `show: Show::{Both, Menu, Bar}` and `needs` (the reason a disabled
button says in its tooltip); `registry.menu_defs()` feeds the menu, `registry.bar_defs()` the bar. Combine is `Show::Menu`;
the bar has the presets `combine-join`, `combine-cut`, `combine-intersect` (`Show::Bar`, no accelerator, the Combine dialog
through `CombineEditor::new(operation)`; they also have `win.tool-<id>` actions, which the context menus use).
The selection made before a dialog opens is taken over by the form's picker (`forms/picker.rs`, `Router`: with two bodies
selected the first fills the empty Combine target, the second the tools); `FeatureTool::activate` itself only takes profiles.

The bar is a second overlay along the top of the work area (`ToolsUi::edit`, class `daidalos-edit-bar`, same look as the sketch
palette), built from the pure `tools/edit_bar.rs` (`buttons`, `tooltip`, `EditBarState`: rebuilt only when buttons or visibility
change) and hidden while the tool has a palette (a sketch is open). `ToolsUi::refresh_enabled` and `refresh` keep it current.
`tools/context_menu.rs`: a secondary click without drag on a selected body, with two or more bodies selected, pops up Join, Cut
and Intersect (`combine_section`, also appended by the browser's `menu_for`). Real-input checks: `smoke_flow_edit.rs`
(after the plate and block of `smoke_flow_picks.rs`).

## Modify, transform and construct dialogs (T-39, `src/forms/`)

Eleven more `StepEditor`s in the Create/Edit menu (sections **Modify**, **Transform**, **Construct**), each with a symbolic icon, an
accelerator with modifiers (a registry test keeps them unique and free of IBus keys), an enabled predicate (the modify, mirror
and pattern dialogs need a solid body, move and scale any body, the construction dialogs nothing), "Edit Feature..." through
`win.edit-step` (a fillet, a hole and the like have no browser row until T-40's timeline; plane and axis steps are rows of the
Construction group) and the same preview, failure and undo behaviour as the dialogs of T-38. `--demo parts` is a 40 x 20 x 10 mm block
to try them on (`smoke_modify.rs` does).

| Dialog | Keys | Fields and rules |
|---|---|---|
| Fillet, Chamfer (`dressup.rs`, AC-4.4) | Ctrl+Shift+F, Ctrl+Shift+H | edges (several), "Tangent chain", radius or distance (equal on both faces: the payload has one size). The body comes from the edges. A radius that is too large is the kernel's message in the dialog |
| Shell (`shell.rs`, AC-4.5) | Ctrl+Shift+T | body (preselected when there is only one), faces to remove (at least one), thickness; the walls grow inwards (the kernel has no other direction) |
| Hole (`hole.rs`, AC-4.5) | Ctrl+Alt+H | position: a face with an offset X/Y from its middle, or a sketch on a face (one hole per point that belongs to no curve and per circle centre; the sketch's coordinates are the centres because a sketch on a face has the face's frame); type Simple, Counterbore (head diameter, head depth) or Countersink (head diameter, angle); depth a distance (counting the head) or through all. The fields of a type show only for it |
| Draft (`draft.rs`, AC-4.5) | Ctrl+Shift+D | faces, neutral plane (plane or flat face), pull direction (axis or straight edge, Z by default), angle (a positive one narrows the body along the pull direction) |
| Mirror (`mirror.rs`, AC-4.7) | Ctrl+Shift+M | bodies and/or earlier join or cut features (`RefKind::Feature`, listed by `candidates::features`), plane (origin, construction or a flat face). The image is always joined (no operation in the payload) |
| Pattern (`pattern.rs`, AC-4.7) | Ctrl+Shift+P | bodies and/or features; Rectangular (direction, count, spacing, optional second direction), Circular (axis, count, full circle, or a total angle, or the angle between copies written as `angle x (count - 1)`), Along a path (path of a sketch, count, whole path or a length). A count above `MAX_PATTERN_COUNT` is named under the field and limited by the rebuild with a warning on the step. Copies are always joined |
| Move / Copy, Scale (`transform.rs`, AC-4.9) | Ctrl+Alt+M, Ctrl+Alt+C | Move: bodies (meshes too), X, Y, Z, optional rotation about an axis (first), Copy: one new body record per copied body, added and removed with the step in one edit (like the operation of an extrusion). Scale: bodies and one factor about the origin (0.001 to 1000) |
| Construction Plane (`construct.rs`, AC-4.8) | Ctrl+Alt+P | Offset from a plane or flat face, Angle to a plane about an axis, Through three points |
| Construction Axis (`construct.rs`, AC-4.8) | Ctrl+Alt+A | Through two points, Along a straight edge |

**Collecting edges and faces.** The select toggle of a multiple face or edge field (`widgets.rs`) makes plain clicks toggle the item
(`Viewport::set_additive_clicks`, `controls::additive_plan`; a double click is just two clicks) and keeps a `PickSet`
(`pickset.rs`, pure): which selected item made which references, so selecting adds them, deselecting takes them away, and removing
a chip deselects its item. `StepEditor::pick_rules` says what a pick stands for besides itself (`capture::PickRules`): with
`face_edges` (fillet, chamfer) the filter is Smart and a picked face adds all its edges (`Viewport::edges_of_face`, from the
kernel's edge-face map), with `tangent_chain` an edge brings its chain (`Viewport::tangent_chain_of`). The chain is the pure
`chain::tangent_chain`: edges that meet at a point (0.1 micron), leave it in opposite directions within 3 degrees and border a
common face; the directions come from the edge polylines, corrected for the lean of the first chord of an arc
(`chain::ends_of_polyline`, tested on a real rounded plate: the top outline is 4 lines and 4 arcs). Hovering a chip lights its edge or face
(`Viewport::item_of_edge/_face`, only while the real model is shown, i.e. in select mode, because the key is an index into
that model). While a face or edge field is in select mode the real model is shown (the T-38 rule), so the preview of a fillet
appears when the Select toggle is switched off.

**Corners.** `ItemReference::Point` (a vertex of a body, rounded to 1 micron) is `RefKind::Point` / `RefValue::Point`; the plane
through three points and the axis through two points keep the coordinates as numbers (`helpers::length_expression`), so they do
not follow the body when it changes. The origin is offered in the list. Loading such a step into the dialog evaluates the
expressions to points.

**Other framework additions.** `FieldKind::OptionalRefs(kind)` (several references, none needed: a mirror takes bodies or
features), `RefKind::Feature`, `StepEditor::overlay_with(values, document, preview)` (the model of the last good preview and the id
of the step: where a construction plane or axis ended up, a mirror plane, the directions of a pattern), the missing text says
"Select an edge" (`a`/`an`). `Model::axis_of` (model README).

**Construction geometry in the viewport.** `sketching/layer.rs::construction_layer` adds every built construction plane (a 80 mm
square, translucent, dashed outline, its name) and axis (a 120 mm dashed line, its name) whose eye is on to the layer of
finished sketches; while a plane or axis dialog is open its preview is drawn the same way. The size does not follow the model.

**Tests.** `tests_modify.rs` and `tests_transform.rs` run the forms on the real kernel with analytic values: fillet (1 - pi/4) r2 L,
chamfer d2/2 L, the four chamfered edges of a face (with the d3/3 corner overlap), shell of a box with one open face, simple /
counterbore / countersink hole volumes, a hole per sketch point, a frustum by draft, mirror = 2 x volume with symmetric bounds, a
3 x 2 rectangular pattern = 6 x volume, circular and along-a-path patterns, move / rotate / copy bounds, scale = f3 V, an offset plane
with a block extruded on it (bounds z 12 to 22), angled and three-point planes, axes along an edge and through points; each
dialog's load / build round trip, one undo step, Edit, and a failing step (fillet radius, shell thickness, hole outside the
body, draft angle 0, collinear points, equal points) that keeps its error while the model before it stays usable.

**Limits of T-39.** Not in the payloads, so not in the dialogs: a mirror or pattern operation (new body), a per-axis or off-origin
scale, two distances or distance and angle for a chamfer, a shell direction, a midplane, an axis from two planes or normal to a
face, a pattern extent instead of a spacing, picking a hole centre by clicking a point on the face (use the offsets or a sketch on the
face; the sketch has to lie on a face, not on a plane that happens to coincide with it). A hole step with several positions is not
edited by the dialog. A pattern or mirror of a feature only repeats extrusions, revolves, sweeps and lofts that join, cut or
intersect. The chain of a tangent edge needs the real model on screen. The select toggle of a multiple field stays on until it is
switched off (no preview meanwhile). Construction planes and axes have a fixed drawing size. Edges and faces that are selected in
the viewport when a dialog opens are not taken (profiles are).

## Files (T-42, `src/files/`)

`Files` (`mod.rs`) is installed by `window.rs` and owns `win.new`, `win.open`, `win.open-recent`, `win.save` and
`win.save-as`, the file name of the document (`None` until it is saved), the autosaver and the recent menu. `project.rs`
turns the session into a `Project` (`build_project`: the document, the embedded files it uses, the STEP of the model
only when `Session::current_model` says no rebuild runs or waits) and back; `decision.rs` holds what needs no widgets and
is unit tested (the meaning of the answers, `proceeds`, the recovery text, the recent entries); `prompts.rs` the dialogs.

- **Unsaved changes**: `confirm_discard` asks (Save, Discard, Cancel; Esc cancels) before New and before closing the window or Ctrl+Q; Open and recent files ask once, after the file was chosen and read (`app.quit` closes the windows). One question at a time (`asking`). Save without a
  file name asks for one first; the action behind the question runs only when the save worked. A project is read in the
  background (`opening` allows one read at a time); the question is asked again when the document was edited meanwhile.
- **Save As** adds `.daidalos`; when that changed the picked name to one that exists, replacing is asked.
- **Recent files**: the ten newest local `.daidalos` entries of the GTK recent list; the list is not checked on disk,
  a file that cannot be opened is removed from it. Not used in smoke and bench runs (`real_run` false), like autosave
  and recovery.
- **Saving off the UI thread (F-2)**: `SaveSnapshot` (`project.rs`) captures the document, the shared assets, the current model and the thumbnail on the main thread; `write_to` zips and takes the kernel lock for the STEP part in `workers::blocking`. The document is marked saved only when `Session::serial` did not move meanwhile (`decision::save_state`); otherwise the file exists, the document stays unsaved and what waited for the save (New, close) does not run. A project saved during a rebuild has no STEP part. The thumbnail (T-53, `thumbnail.rs`) is the viewport rendered to at most 256 px.
- **Autosave and recovery**: the autosaver of `daidalos-io` ticks every 10 s while the document is unsaved. At start the
  newest copy of a crashed session is offered. Recover loads it as an unsaved document without a file name (its
  original path is only a hint, shown in the toast), writes a copy of it at once and then deletes all older copies;
  Discard deletes all copies; closing the dialog (Later) and a failed recovery delete nothing.
- **Autosave on a worker**: a tick moves the autosaver to a worker thread and back; a failure or a missing recovery folder shows one toast per session. Recovery reads its copy on a worker.
- **Tests**: `decision.rs`, `project.rs`, the session tests (`load_project`, `mark_saved`, `current_model`) and the smoke
  part `files` (headless, no dialogs; the dialogs and the recovery offer are not driven by it).

## Export and import (T-43, `src/transfer/`)

`Transfer` (`mod.rs`) is installed by `window.rs` and owns `win.export` (Ctrl+E) and `win.import` (Ctrl+I); both are in
the main menu and the shortcuts window. It is the only place that calls the export and import pipelines of
`daidalos-io`; the dialogs hold plain drafts that are unit tested (`export_draft.rs`, `import_draft.rs`).

- **Export** (FR-7): the dialog chooses binary STL, 3MF or STEP, the bodies (the ones the selection touches, or all
  visible ones) and, for the mesh formats, the quality: Coarse, Normal, Fine (the deviation in mm and the angle are
  shown) or Custom (typed, range-checked). The unit is always mm. Export is possible only while bodies are chosen and
  the numbers are usable. Then the file chooser (a name without extension gets the format's), the preparation
  (tessellation and watertight check) in the background from `Session::current_model` (so only after a finished
  rebuild), a question that lists the findings (open or flipped meshes, skipped bodies) with Export Anyway or Cancel,
  the atomic write in the background and a toast with the number of bodies, triangles and the size the slicer shows.
- **Import** (FR-10): the file chooser (STEP, STL, 3MF; the format is detected by content), the file is read and checked
  in the background (STEP in its own process; hostile files end in an error dialog). The dialog shows the format, the
  unit (mm, cm, m, in; not for 3MF, which declares its unit), the detected size in mm, one line per body and the
  warnings (for example "check that the unit is right"); changing the unit changes the size at once. Import is one
  `Session::edit` ("Import <name>"): one undo step, the files are embedded in the project.
- **Smoke part `transfer`**: builds and presents both dialogs and drives them through their accessors, exports the
  `block` demo to STL, 3MF and STEP (`Transfer::prepare` + `write`, size 40 x 20 x 5 mm, watertight, file signatures),
  imports the STL through the dialog, checks the rebuilt mesh and undoes the import. The file choosers and the
  warning question are modal and not driven.
- **One flow at a time**: a `Busy` claim (`busy.rs`) is held from the dialog to the end of the work; a dismissed dialog frees it. The selection is captured when the export dialog opens (`ExportRequest`). The import is prepared on a copy of the document in the background (`import_draft::prepare`) and committed with one `Session::edit` only when `Session::serial` is unchanged; otherwise it is dropped and the user told.
- **Limit**: a `--demo` document has an engine without an asset store, so an import into a demo cannot be rebuilt
  (New and Open projects are fine; the smoke part reloads the demo as a project).

## Timeline and parameters (T-40, T-41)

**Timeline (`src/timeline/`).** The bottom bar lists every step of the document as a chip (icon, name; the icon is the
one of the tool that makes the step, a pencil for sketches, from `items.rs::icon_name`) in timeline order, scrolls
sideways, and holds the rebuild status at its right end. `items.rs` is pure: `items(&Document)` (one `Item` per step with
its `Mark` normal / suppressed / failed(message) and `rolled_back`), `marker_gap`, `rollback_for`, `gap_at` (the gap
under the pointer from the centres of the chips) and `menu_sections` (what the context menu offers); they are unit
tested. `Timeline` (`mod.rs`) observes the session (`Change::{Document, States, Model}`) and replaces the chips only
when the items or the marker changed. Everything it does is a session edit (one undo step each), so Undo and Redo cover
it (`session/steps.rs`: `set_rollback`, `move_step`, `check_move`).

- **Rollback marker** (`marker.rs`): a bar between two chips. Dragging it (a `GestureDrag` on the strip that starts only
  on the marker) moves it between the chips; on release the model is rolled back to the step before it ("Roll back to
  'X'"); at the end it rolls forward again. Steps after the marker are dimmed. New steps are inserted after the marker
  (the document does that). Keyboard users: "Roll Back to Here" and "Roll Forward to End" in the context menu.
- **Reorder** (`chip.rs`): a chip is a drag source (the step id) and a drop target: dropping a step on another gives it
  that place. While a step is over a chip, a frame says whether that is allowed (accent colour) or blocked (error colour,
  no drop), from `Document::move_step`'s dependency check; a refused drop says why in a toast. Keyboard: Alt+Left and
  Alt+Right, "Move Earlier" / "Move Later" in the menu.
- **Context menu** (right click, Menu key, Shift+F10; `actions.rs`, actions `timeline.*`): Edit (when a dialog edits
  the step), Rename (a dialog that checks the name as it is typed), Suppress / Unsuppress, Roll Back to Here / Roll
  Forward to End, Move Earlier / Later, Delete (the confirmation of the browser, `browser::actions::confirm_delete`,
  which names the steps that will be flagged). Double click or Enter edits the step (`win.edit-step`; a step without
  a dialog opens the rename dialog), F2 renames, Delete deletes.
- **Errors** (AC-4.10): a failed step (or one flagged because a step it depended on was deleted) gets a red frame, a
  warning icon and its message under the name (cut at 28 characters, the tooltip has all of it, "Failed: ..."). The
  model keeps the bodies of the last good step (T-14), so the viewport shows the last valid state.
- Suppressed steps are struck through, selected chips (click) are tinted. The chip styles are in `panels.rs` (`TIMELINE_CSS`).

Smoke hooks (`Timeline::{shown, chip_view, marker_position, drag_marker, drop_step, drop_problem, menu_of, run,
activate}`) go through the same functions as the gestures; the gestures themselves (pointer drag, drag and drop) are not
driven by synthetic pointer events.

**Parameters (`src/parameters/`).** `win.parameters` (header button with the calculator icon, Ctrl+Alt+R) opens a
dialog with one row per user parameter: name, expression, value (in the unit of the row), unit, comment and a remove
button, plus "Add Parameter". `draft.rs` is pure: `Draft` rows, `check` (names valid, unique, renamable; expressions
evaluated together as one `ParameterTable`, so a row that uses another row's new value, an unknown name, a wrong
dimension and a cycle between rows show at once), `is_changed`, `apply` (remove, rename, set; one document edit). The
dialog re-checks all rows on every keystroke; Apply is enabled only when no row has a problem and something changed (it is `Document::set_parameters`, the final list checked as a whole, so row order and swaps do not matter),
and it is the undo step "Edit parameters". A parameter that a step or another parameter uses cannot be renamed (the
message names the user); removing a used parameter is allowed (the expressions that use it fail and the rebuild flags
the steps; undo brings it back). A parameter change rebuilds the model like any edit (AC-5.6).

**Expression entry (AC-5.4, AC-5.5).** Every numeric field in the application is a text field checked by
`forms/expr.rs` (feature dialogs), `sketching/numeric.rs` and the dimension tool (sketch), so a number, a unit
(`mm cm m in ft deg rad`), arithmetic, parentheses, functions and parameter names work everywhere; a unit test
(`parameters/mod.rs`) keeps a spin button or scale from slipping in. Undo and redo are the header buttons and
Ctrl+Z / Ctrl+Shift+Z.

**Smoke.** `smoke_timeline.rs` (part `timeline`, about 12 s) runs on the `parts` demo: chips and selection, the dialog
through the window action (cycle and syntax error, Apply, binding an extrusion to `depth`, changing it to 8 mm and
watching the volume follow, refusing a rename of a used parameter, Cancel), a fillet through its dialog, the rollback
marker (drag to the extrude and back, undo, redo, the volume at each stage), a fillet of 50 mm with the error on its
chip and the block kept, the menu (suppress, unsuppress, rename dialog), double click opening the Edit dialog, and on the
`solids` demo a blocked drop, a drop, Move Earlier, undo and the delete question. It writes
`timeline-{parameters,rollback,error}-{light,dark}.png`.

## Sketch mode (T-35, `src/sketching/`)

**Starting.** "New Sketch" (Create/Edit menu, Ctrl+Alt+S, `win.tool-sketch`) is `SketchTool`: with a planar face selected it
sketches on that face (`Model::face_plane` and `face_reference`); otherwise the palette bar over the viewport offers
the plane buttons XY, XZ, YZ and the construction planes of the model (a column of buttons on the left edge of the
viewport). The step is made by one command ("New Sketch",
one undo step) and the tool enters edit mode. "Edit Sketch" (browser context menu, double click on a sketch row,
`win.edit-step`) opens an existing sketch (`registry.editing`). The camera turns to look at the plane (`Look At`
button repeats it), the model is dimmed (`OverlayItem::Veil`), the plane shows a grid (spacing 1-2-5 steps by zoom,
axes coloured) and the viewport mode is `Tool`. Finish: the Finish Sketch button (bottom right), Enter with nothing in progress, or
Escape twice when there is nothing to step back from (the first one only asks, the hint says so; anything but moving the
pointer takes it back). Every completed piece is stored already, so leaving only ends the mode.

**Drawing.** The palette is a column of icon buttons with tooltips (name and key) in groups: Line | Rectangle, Center
Rectangle | Circle, 3-Point Circle | 3-Point Arc, Center Arc | Ellipse, Polygon, Point, Spline | Construction, Grid |
Look At; the symbolic icons are `data/icons/scalable/actions/daidalos-sketch-*-symbolic.svg` (checked by the smoke run);
keys
(when no number is being typed): L line, R rectangle, C circle, A 3-point arc, E ellipse, G polygon, P point, S spline,
X construction toggle. Each tool is a `Drawing` state machine (`sketching/draw/`): click, click; a press-drag-release
also works; right click, Enter or a double click end a chain or spline; Escape clears typed text, then steps back, then
leaves the tool, then clears the selection, then (twice) finishes the sketch. Right click ends, Delete removes the selected entities with
what depends on them (and the loose end points), as one undo step.

| Tool | Picks | Made |
|---|---|---|
| Line | start, ends (chain; ending on the first point closes) | lines sharing points; a free end within 2 degrees of horizontal or vertical is made so and constrained (the marker says Horizontal or Vertical; not for ends on the grid or snapped to something, not while Alt is held); typed length becomes a dimension (a negative one only turns the direction round, zero is an error) |
| Rectangle / Center Rectangle | two corners / centre and corner | 4 lines, 2 horizontal + 2 vertical constraints, typed width/height dimensions; the two clicked corners share an existing point or are bound to the curve or midpoint they snapped to; the centre one has a construction diagonal with the centre at its midpoint |
| Circle / 3-Point Circle | centre + radius / 3 points | circle with centre point; typed radius is a dimension; picked existing points become coincident |
| 3-Point Arc / Center Arc | start, end, point on arc / centre, start, end | counter-clockwise arc (ends swapped when picked clockwise); typed radius and sweep; picked ends share an existing point (start) or get a coincident constraint (end, when it was clicked and not typed); the third point of a 3-point arc is bound the same way |
| Ellipse | centre, major end, minor radius | ellipse (not part of profiles yet); the major vertex shares an existing point it snapped to |
| Polygon | centre, corner or side middle | n lines + construction circle (coincident corners or tangent sides) + equal sides; `+`/`-` sides, `I` inscribed/circumscribed |
| Point | click | point (on a curve or midpoint when snapped) |
| Spline | points | fit-point spline, `K` switches to control points (display is an approximation) |

**Numeric entry** (`numeric.rs`, T-144): type a digit, `.`, `-` or `(` while drawing and the text replaces the pointer (Length,
Angle; Width, Height; Radius and Diameter; Sweep); Tab and Shift+Tab (`ToolKey::BackTab`) move between the boxes and wrap, Backspace
edits, Enter places, Escape clears. The text is an expression of the model language (`12`, `2 * width`, `45 deg`), checked with
the parameters. `NumericInput::boxes` gives `FieldBox`es (label, text, `FieldState::{Live, Typed, Error(reason)}`, active) that
`Drawing::readout` hands to `OverlayItem::Fields`; `tools/paint.rs::fields` draws each as a framed box, the active one with a
thick frame and a cursor that blinks with the clock tick (`Work::blink`, `tool::blink_on`). `NumericInput::linked` makes the
circle's diameter follow its radius. **Selected element** (`element.rs`, T-145): a selected circle, line or rectangle (a selected
profile or its four lines) shows its size in the same boxes (`Work::element`, `sync_element`); Enter applies it with
`Work::element_enter` as one `store_as` step (an existing dimension is revalued, else one is added; a line's angle is set on the end point and solved,
so constraints that keep the angle refuse it).

**Snapping** (`snap.rs`, `grid.rs`): `Sketch::snap` candidates (endpoint, centre, midpoint, intersection, on curve,
perpendicular/tangent hints, inferred horizontal/vertical alignment with a guide line), then the grid (toggle). The
result says what a new point is bound to: an existing point is shared (the coincident constraint), a curve gets a
`Coincident`, a line middle a `Midpoint`, an intersection two coincidents. The snap marker (ring and name) is drawn by
the sketch tool, because the working sketch lives in the tool; the host's `snap` hook still serves body vertices.

**Working sketch.** `Work` holds a copy of the sketch; each completed piece is solved (a sketch that does not converge is
refused and the piece undone) and stored by a command that replaces the step's `SketchData` ("Sketch: Line", one undo
step; the session rebuilds). Undo, redo or any other change of the step makes the tool reload the sketch on the next
tick (the step `Arc` differs); undoing the "New Sketch" step ends sketch mode. Profiles (`Sketch::profiles`) are shaded
translucent so the fillable regions show; the Extrude dialog's profile list uses the stored data, so it works at once.
Sketch entities are picked in edit mode (nearest within 10 px, points first), Ctrl toggles, and the selection is mirrored
into the viewport selection as `SelectionItem::SketchElement`.

**Drawing it.** The overlay is cairo (`tools/paint.rs`): new `OverlayItem::Curve` (a sketch curve, the frame stored once), `Fill`, `Veil`, `Grid` (over the part of the plane the viewport shows: its corners are projected onto the plane, `ToolHost::visible_bounds`) and the `Stroke` styles
(muted sketch, active, dashed construction, hover, selected, rubber band, guide, grid, axes). Finished sketches (visible
per the browser eye, from `Model::sketch_output`) are a layer under the tool's items (`sketching/layer.rs`), thin lines;
the sketch being edited is left out of it. A polyline with a point behind the camera is clipped per segment. The tool
splits what it draws: `Tool::backdrop` (profiles and curves of the sketch, a shared `Rc` that `Work::backdrop` builds
again only when the sketch, the selection or the hover changed, tested with 500 lines) and `Tool::overlay` (veil, grid,
rubber band, marker and readout, computed on events and ticks). The canvas is painted when one of the groups changed by
value or identity, or the camera moved. A move of the pointer copies the sketch for a backup only for inputs that can
complete a piece.

**Framework additions.** `Tool::palette` (`Palette`: groups of `PaletteButton`, plain or toggle, with an icon) / `backdrop` / `active_sketch`, `ToolEvent::Action`, `ToolKey::Backspace/Tab`,
`ToolController::event` returns whether the event was used (used keys do not reach the viewport; ctrl/alt keys stay with
the application), `ToolHost::{pixel_size, model, selection, set_selection, face_reference, look_at_plane, visible_bounds}`,
`Viewport::look_at_frame`.

**Smoke.** `smoke_sketch.rs` makes a sketch on XY with scripted events at pixels projected from sketch coordinates (the
sketch point of each event is computed the way the application does it, from the camera ray, and compared with the
intended one)
(rectangle, circle hole, line), checks the two profiles after the rebuild, finishes, extrudes the ring with the Extrude
dialog (volume 5 * (30 * 20 - pi * 25)) and writes `sketch-mode-{dark,light}.png`.

**Limits.** Ellipses and
splines are drawn but do not make profiles; no tangent arcs; the camera keeps its distance when
the view is turned to the plane (the Look At button, and a new sketch when "Auto-fit view" is on; its target moves onto the plane, so the pixel size for snapping and the grid is that of the
plane in a view along the normal; in a perspective view that is off the normal it is approximate); a sketch whose plane
is gone (the face or plane it lies on no longer exists) says "The sketch plane no longer exists" and a model that has not
caught up says it is still being rebuilt.
Every completed piece starts a rebuild at once (unthrottled, a
debounce while drawing is not done) and the profiles are computed twice (the tool's working copy and the rebuild).
Spline curves are drawn with a Catmull-Rom (fit) or B-spline (control) evaluation of their own, not the model's curve;
the two differ slightly. Pointer rays that are nearly parallel to the plane (under 0.06 degrees) or meet it further than
1e6 mm away give no sketch point (`SketchFrame::intersect`).

## Constraints, dimensions and states (T-36, `src/sketching/`)

**Constraint tools** (`constrain/`: `kind.rs` the eleven tools, `plan.rs`, `apply.rs`, `describe.rs`). Coincident, Horizontal,
Vertical, Parallel, Perpendicular, Tangent, Equal, Concentric, Midpoint, Symmetric and Fix are in a popover of the palette
(an icon button with a tooltip: name, what it needs, key) and have the key Shift+letter (C H V P N T E O M S F) while the
viewport has the focus. Two ways to use one: select entities first and press the tool (it applies when the selection
fits), or press the tool and pick the entities in order (`Plan::More` says what is next in the hint line; the tool stays for the next
pair; Escape or Enter leaves it). `plan(sketch, tool, picks)` is the one pure function behind both: it maps the picks to
`Constraint`s (several lines at once get one each) or says why not, as a toast ("Parallel needs two lines.").
`apply` adds the constraints to a copy, solves, runs `Sketch::analyze` and refuses with a message that names the
constraints (`Redundant: Horizontal (Line 5) ...`, `Conflict: Length 10 mm (Line 5), Length 25 mm (Line 5) cannot all hold`,
or `would collapse Line 5 to a point` for parallel plus perpendicular, which only a collapsed line satisfies); the sketch is
then as it was and the undo stack is untouched; the constraints it clashed with are selected (their glyphs and dimensions
highlighted) and the hint line names them until the next click or key (AC-3.6). One application is one undo step `Constrain: Parallel`.

**Dimension tools** (`dimension/`: `plan.rs`, `layout.rs`, `items.rs`, `flow.rs`). "Dimension" (key D) picks by what is clicked
(a line: its length; a circle: its diameter, an arc: its radius; two points or a point and a line: the distance; two lines:
the angle, or the distance when they are parallel); Distance, Radius, Diameter and Angle are explicit tools in a second popover.
Flow (`DimFlow`, a pure state machine): click the entities (a click on empty space with one line picked takes its length),
move the pointer so the label follows, click to fix it, type the value in the inline entry, Enter. The entry is a `NumericInput`
that accepts letters first and shows the evaluated value or the error next to the label (`Length: width / 2| = 20 mm`,
`... (unknown name)`); it uses the same `check_expression` as the forms, so `10 mm`, `width / 2`, `45 deg` and parameter
names work. Enter with nothing typed keeps the measured value. Selected entities that make a dimension go straight to the label.
A dimension that contradicts the sketch is refused like a constraint. Editing: double click on a dimension (line or label), or
select it and press Enter: the entry opens with the old expression.

**Expressions** are stored in `SketchStep::bindings` (constraint index to expression; the model had this field since T-12 and its
rebuild applies it before the solve, so a parameter change moves the sketch and everything after it). The sketch tool keeps the
working copy in `Work::bindings`, writes it together with the geometry (`commit::set_sketch`: a binding of something that is not a
dimension any more is dropped), evaluates it again when it loads a step or when a parameter changes while the sketch is open
(`Work::follow`), and the drawing tools keep the text of an expression that was typed (`Ctx::dimension`; a plain number is a
plain value, as is a negative one whose size is its absolute value). That replaces "typed numbers are evaluated once" of T-35.
`Document::set_parameter` of a parameter that bound dimensions use re-solves the sketch in the rebuild (tested: area and extrude volume).

**Glyphs** (`glyphs.rs`, `tools/glyph.rs`). `OverlayItem::Glyph` is a small plate with a symbol drawn with cairo (parallel
bars, perpendicular corner, coincident dot in a ring, tangent, equal, H, V, lock, symmetric, midpoint, concentric), placed
`GlyphKind` at the middle of the line, at the point, at the tangent point, 15 px above it; glyphs on the same spot are spread
side by side. View menu "Sketch Constraints" (Ctrl+Alt+K) and the eye button of the palette hide them (dimensions stay).
Glyphs and dimensions are hit in screen space: the pointer pixel is compared with the projected place of the glyph plus its
pixel offset and with the projected lines, arc and label of a dimension (`Host::project`), so selection works in an orbited,
tilted or mirrored view. The laid out dimensions are cached per state of the sketch and zoom (`Work::shape_of`), so pointer
moves, hovers and selections do not lay them out again. A click on a glyph selects its constraint (Ctrl toggles), Delete removes the selection as one undo step, hovering a glyph or a
dimension highlights the entities it constrains. `OverlayItem::Arc` (angle dimensions) and `Tag` (centred text of a dimension)
are the other new primitives; dimension lines and arrows are polylines.

**States.** After every change `Work::refresh_analysis` runs `Sketch::analyze`: entities are blue (under-constrained, as
before), green (`Stroke::Fixed`) when fully constrained, red when they belong to a conflict; constraints in a conflict are red
(glyph, dimension), redundant ones orange. The status line at the top of the viewport (`Tool::status`, a pill, colour by tone)
says `Fully constrained`, `N degrees of freedom` or `Conflict: ... (click to select)`; a click selects the constraints of the
problem. The properties panel of a sketch row shows constraints, dimensions with expressions, degrees of freedom and the state.

**Dragging.** With no tool active, pressing on geometry and moving more than 4 px pulls it live (`drag.rs`: a point, both ends of
a line, the centre of a circle, arc or ellipse) with `Sketch::drag`, which keeps the constraints; a point without constraints
follows directly. The release stores one undo step `Sketch: Drag`; a drag that moved nothing (a pinned corner) stores nothing, one
that cannot satisfy the constraints is undone with a message. Each move may spend 50 ms in the solver (`MOVE_BUDGET`; a solve that runs out of time keeps the best state, the release solves
again with the full budget); the analysis and the glyph places are refreshed on the release only, a drag that cannot keep the
constraints shows its entities red meanwhile. Escape during a drag puts the sketch back and the release that follows is ignored.

**Smoke.** `smoke_constraints.rs` draws a rectangle, fixes a corner, dimensions it with the parameter `plate` and a number
(through key events), checks "Fully constrained" and four green curves, adds a tangent circle, a parallel and an equal line,
checks the glyphs, the refusal of a contradicting length, a drag along the tangent line, that a pinned corner stays, a conflict
made through the document (red status, red curves, click selects the offenders, undo clears), and that changing `plate`
changes the profile area. Screenshots `constraints-{state,conflict}-{dark,light}.png`. See Smoke mode for the parts and watchdogs.
It does not depend on the window being visible or focused: real pointer and key input is blocked (`block_real_input`: a pointer
that rests over the window sent stray moves that made the marker check flaky), camera transitions are finished with
`Viewport::settle_camera`, frames are read back with a synchronous render (`Viewport::capture`), and one transition still
runs on the real frame clock (skipped with a note when no frames arrive within 5 s). Window screenshots are tried again
(`screenshot_retry`).

**Limits of T-36.** Label positions are kept while the sketch tool is open and are not stored in the file (a reopened sketch
puts labels at default places); no reference (driven) dimensions; the inline entry is the tool's own text next to the label (a
`NumericInput` painted in the overlay), not a GTK entry, so there is no caret movement or selection with the mouse; the conflict case cannot be made with the tools (they refuse it),
only through a file or an edit of the document; dimensions and glyphs of sketches that are not being edited are not drawn; a parameter
that changes while the sketch is open moves the working sketch on the next event or tick, but the stored step keeps the old
numbers until the next store (the rebuild applies the expressions anyway).

## Snapping, projection, edit tools and profile picking (T-37, `src/sketching/`)

**Snapping** (`snap.rs`, AC-3.7). The sources and their priority (the pointer takes the best rank within the snap
distance of 10 px, the nearer one of two of the same rank): 0 endpoint and centre of the sketch (shares the point), 1 midpoint
of a line (`Midpoint`), 2 quadrant of a circle or arc at 0/90/180/270 degrees on the arc (`Coincident` with the curve), 3
intersection (a `Coincident` with each curve), 4 perpendicular or tangent foot from the start of what is drawn, 5 corner of a
body seen in the sketch plane, 6 edge of a body seen in the plane, 7 on a curve, 8 horizontal/vertical alignment with a point
(a dashed guide line), 9 the grid. Body corners and edges and projected geometry bind nothing (position only: the sketch cannot
constrain geometry that follows a body); an intersection of an own and a projected curve binds to the own one. The marker
is a ring with the name of the source (`Endpoint`, `Quadrant`, `Projected point`, `Body edge`, ...). The popover of the palette
(the "snap" button, stays open) switches every source (`SnapSources`, `SOURCES`; the grid has its own button); **Alt** held while
the pointer moves switches all snapping off (`Ctx::snap`). Projected curves are added to a copy of the sketch for the snap
query (`with_projected`), the bodies' corners and edges come from `ToolHost::visible_geometry` seen in the plane
(`reference::body_lines`, rebuilt when a body's geometry changes).

**Projection** (`edit/project.rs`, AC-3.7). The Project button (key J, bar next to Grid) lets a click pick a face or an edge of a
body in the viewport while the sketch owns the left button (`ToolHost::pick_item`, filter Smart; the dimmed model stays pickable) and
the hover highlights what a click takes. A face stands for its boundary edges; a corner cannot be projected (there is no vertex
reference). One command, `Sketch: Project`, appends the `EdgeRef`s to `SketchStep::projected_edges` (references as of the step
before the sketch, `ToolHost::projection_edges`); the same edge twice is refused. The model turns them into curves on every
rebuild (see the model README); the tool takes them from the model's newest `SketchOutput` (`Work::sync_references`, so they
appear when the rebuild is done and follow parameter changes) and draws them violet and dash-dot (`Stroke::Projected`).
They are real geometry: profiles count them (an extruded profile of projected edges works, tested), they snap, and they
cannot be moved or constrained. A click on one in select mode selects the projection (hover lights it), Delete removes it from
the step (`Sketch: Remove projection`). A projected edge that disappears fails the sketch step on the timeline with the message
and a toast. Limits: trim, extend and the other operations ignore projected curves as cutters; no vertices.

**Edit tools** (`edit/`, AC-3.8). Each is a `Drawing` (hint, preview, Escape steps back, one undo step through
`Work::drive`, labelled `Sketch: Trim`, ...), in the Modify popover (key in brackets): **Trim** (T; click the part between the cuts of
other curves, the part is previewed red; circles need two cuts), **Extend** (W; click near the end, it runs to the next curve it meets,
"there is nothing to extend it to" otherwise; the result is previewed), **Offset** (O; click a curve and the connected chain is taken,
the distance is that of the pointer or a typed expression, both sides are previewed, the chosen one strongly; `C` switches the
parallel and distance constraints), **Mirror** (I; select entities first or click them, Enter, click the line; `C` switches the
symmetric and equal constraints), **Rectangular** and **Circular Pattern** (click the entities, Enter, a circular one then the
centre), **Fillet** (F) and **Chamfer** (click the corner of two lines or pick the two lines, move the pointer or type the radius or
distance, click or Enter, preview; `C` switches the tangent constraints of a fillet). The patterns open a form in the
properties panel (`edit/pattern.rs`, a `StepEditor` of the sketch step with the fields count/spacing, count/angle and a switch;
`FormSession` with the `OverlayOnly` preview backend, so the live preview is the curves the tool draws; OK is one undo step
`Sketch: Rectangular Pattern`, Cancel/Esc leaves the sketch as it was, an undo while the panel is open closes the sketch tool
like any dialog). The operations are the sketch crate's (see its README) and keep entity and constraint ids (ids are never
reused), so `SketchStep::bindings` (by constraint index) keep their dimensions: a constraint an operation had to drop (a length on a
trimmed line) is listed in a toast ("Removed constraints: Length 20 mm (Line 3).") and its binding goes with it. Typed values are
expressions of the model language like everywhere else. Not done: Delete/Move/Rotate/Scale of the selection as operations and
Move/Copy by dragging (the existing drag moves geometry live).

**Profile picking** (AC-3.9). In sketch mode a click inside a shaded region selects that profile (`Work::profile_selected`, Ctrl adds or
removes, a click outside clears), the hovered one lights up; a ring is one profile (outer loop minus its holes) and an island in a hole
another (`sketching/profile.rs`, the smallest region that contains the point). They are mirrored into the viewport selection as
`SelectionItem::Profile { sketch, profile }` (the profile id of the rebuild, projected curves included) and stay selected when
the sketch is finished. Outside sketch mode the pick filter **Profiles** (viewport filter menu; the Select toggle of a profile field
sets it) lets a click pick the profile of a visible finished sketch (`viewport/profile_pick.rs`: the ray meets the planes of the
visible sketches, `Viewport::set_pickable_sketches` is kept by the tool layer, which also shades the regions faintly and lights the
hovered and selected ones, `sketching/layer.rs`). The Extrude dialog's profile field captures such picks (Ctrl for several,
`forms/capture.rs`) and takes profiles that are selected when it opens (`FeatureTool::activate`).

**Smoke.** `smoke_edit.rs` draws a rectangle, a line across it and a circle (grid off), trims, offsets, mirrors, patterns (through the
panel and its OK button), fillets and extends them by events at projected pixels, checks each result and undo label, finishes the
sketch, picks two profiles with the Profiles filter (the second with Ctrl), extrudes them with the dialog (volume = area x 5 mm),
starts a sketch on the top face of the new body, projects the face (8 edges, 4 profiles after the rebuild) and writes
`edit-{trim,offset,pattern,profiles,project}-{dark,light}.png`. See Smoke mode for the parts and watchdogs.

**Notes on T-37.** The snap switches are kept while the application runs (the next sketch starts with them as they were) and are not saved in the settings. The snapping uses the sketch itself (not copied) and, with projected curves, a merged copy that is kept until the sketch changes. Previews of extend, offset, mirror, fillet and chamfer are kept per pointer pixel, sketch revision and tool state (`PreviewCache`). Offset refuses a typed negative distance (the side is the one the pointer is on). Fillet/chamfer say "These lines do not meet at a corner." when the second line is picked. Removing a projection checks the edge's key as well as its position. Profile hover and picking ignore occlusion by bodies (the ray meets the sketch planes); the loop polygons of profiles are computed per pick (cheap for sketches of this size, not cached).

**Limits of T-37.** Trim/extend/offset/mirror/fillet work on lines, arcs and circles only (ellipses and splines are copied by mirror and
patterns); projected curves are no cutters; a rectangular pattern runs along the sketch's x and y axes; the pattern panel's entries do not
show a value set from code until focused (GTK); picking body geometry in `Tool` mode costs one id pass per hover step of 2 px.

## Viewport (`src/viewport/`, T-29 and T-30)

The viewport is a `GtkGLArea` in a `GtkOverlay` (the overlay shows a message when there is no GL). Everything that can be
decided without GL is plain Rust with unit tests; only `gl/` talks to OpenGL.

| File | Content |
|---|---|
| `widget.rs` | `Viewport`: the GLArea, realize/render/unrealize, the model feed (`show_model`, `set_hidden_bodies`, `set_quality`), overlays and scene observers, camera commands, display options, frame capture for the smoke test |
| `camera.rs`, `pose.rs` | `Camera` (turntable/trackball orbit, pan, zoom to cursor, fit, perspective/orthographic, dynamic clip planes, rays, `project`), `Pose`, `Transition` (eased), `StandardView` |
| `cube.rs` | View cube: where it is drawn, pointer hit test, the 26 regions (6 faces, 12 edges, 8 corners) and the direction each selects |
| `controls.rs` | Gestures: drag, scroll, pinch, motion (the table below); pure `drag_action`, `scroll_action`, `scroll_zoom_factor`, `pinch_factor` |
| `actions.rs` | `win.view-*`, `win.shading`, `win.show-*` actions, accelerators, the View menu |
| `selection.rs` | Selection model without GL or GTK: `SelectionItem`, `Selection` (ordered, replace/toggle/add), `ClickMode`, `PickFilter`, `SelectionStore` (hover item and change observers), re-targeting after a rebuild |
| `picking.rs` | Picking id encoding and decoding, the rules `resolve` (filter and priority), the CPU picker `pick_cpu` (reference and fallback) |
| `scene.rs` | `Scene` (bodies with `Arc<BodyGeometry>`, visibility, transform, display options), `SceneUpdate` (stale updates ignored), `ShadingMode`, grid spacing |
| `geometry.rs` | `BodyGeometry`: vertices, indices and edge segments from a kernel `Mesh` (solids) or a `MeshData` (imported meshes: creased normals, feature edges) |
| `job.rs` | Tessellation off the UI thread: `run_job`, `GeometryCache`; one `gio::spawn_blocking` task per body, the kernel lock only for that body |
| `cache.rs` | `BufferCache<K, T>`: which GPU buffers exist for which body and revision (generic, tested without GL) |
| `colors.rs` | `ViewportColors::from_palette`: every viewport colour from `style::Palette` (light/dark, accent) |
| `bounds.rs`, `demo.rs` | `Aabb`; the demo documents built in code: `bracket` and `block` (`--demo bracket`, `--demo block`) |
| `gl/` | `loader.rs` (libepoxy by `dlopen`), `program.rs`, `shaders.rs`, `body.rs` (GPU buffers), `target.rs` (MSAA target and the id image), `cube_mesh.rs`, `labels.rs` (cairo label atlas), `renderer.rs` + `passes.rs` (frame), `pick.rs` (id pass), `highlight.rs` (selection and hover highlights) |

### Rendering

Forward renderer in this order: faces, origin planes, ground grid, edges, plane outlines and axes, view cube.

- **Faces**: Blinn-Phong with a headlight and a weaker fill light (both fixed to the camera), per-vertex normals as the
  kernel provides them (smooth on curved faces, sharp between faces because every face has its own vertices). Imported
  meshes get creased normals (35 degrees) and feature edges. Faces are pushed back with polygon offset so edges on them win.
- **Edges**: instanced screen-space quads (no geometry shader): every segment of the kernel's edge polylines is one
  instance of a 4-vertex strip, clipped at the camera plane, 1.5 px wide, opaque (the multisampled target smooths them).
- **Shading modes** (View menu, `win.shading`): shaded with edges (default), shaded, wireframe (all edges, no faces),
  hidden line (faces in the background colour fill the depth buffer, edges on top).
- **Grid**: a square on the plane z = 0 whose lines are computed per pixel: two decades at once (about 40 px apart), the
  finer one fades out, the whole grid fades with distance and at grazing angles. **Origin planes** XY/XZ/YZ are
  translucent quads with outlines, **axes** are the positive halves in red/green/blue. Sizes follow the model bounds
  (at least 50 mm). All three can be switched off in the View menu (AC-2.6).
- **MSAA**: GtkGLArea has no multisampling, so the frame is drawn into an own framebuffer with 4x multisampled colour
  and depth renderbuffers (falls back to 2x, 1x, and to drawing straight into GTK's framebuffer) and resolved with a blit.
- **HiDPI**: sizes in device pixels (`scale_factor`), line widths and the cube scale with it; pointer input is in logical pixels.
- **Buffers**: one vertex buffer, index buffer and edge instance buffer per body, in `BufferCache` keyed by body id and
  geometry revision. A body is uploaded only when its revision changed; a model that changes one body re-tessellates
  and re-uploads only that body (the tessellation cache compares the shape `Arc`).
- **Colours** come from `style::Palette` through `ViewportColors` and follow light/dark and the accent colour.

### Selection and picking (T-31)

**Model** (`selection.rs`, pure). A `SelectionItem` is `Body(id)`, `Face { body, index }`, `Edge { body, index }`,
`Vertex { body, index }` or the placeholder `SketchElement { sketch, element }` (T-35). Face and edge indices are the
kernel's (`face_infos`/`edge_infos`, the same as `Mesh::face_ranges`/`edge_polylines`); the kernel has no vertex list, so
a vertex is a corner point of the edge polylines (each position once) and its index is the position in
`BodyGeometry::points`. `Selection` keeps the items in the order of selection without duplicates; `click(mode, item)`:
`Replace` (plain click; a click on nothing clears), `Toggle` (Ctrl; on nothing: no change), `Add` (Shift). The
`SelectionStore` (`viewport.selection()`, an `Rc`) holds the selection and, separately, the hovered item, and calls
observers (`connect(|store, event| ..)`, event `Selection` or `Hover`, `disconnect(id)`) after each change; observers may
read and change the store. The browser, the properties panel and the measure tool (T-32) and the tools (T-34 and later) connect to it.
`PickFilter` (View menu, section Select, `win.select-filter`): Smart (default: a vertex within a few pixels, else an edge
within a few pixels, else the face under the pointer), Faces, Edges, Vertices, Bodies. Alt+click and double click select
the whole body whatever the filter. A face hit on an imported mesh is the body (a mesh has no topology; its feature edges
are drawn but not pickable).

**Rebuilds.** Every new tessellation of a body re-targets its selected faces, edges and vertices. When the kernel shape
is the same one (`BodyGeometry::shape`, same counts; only the mesh preset changed) the indices are kept as they are.
Otherwise the item is looked up in the new geometry by place, size and orientation (`face_marks`/`edge_marks` taken from
the kernel's signatures: centre, area or length, surface or curve kind, normal of a flat face; tolerance 0.01 mm plus
1e-4 of the body size, sizes within 2 %, same kind, flat normals within 8 degrees, so the other side of a thin wall is
not taken for the same face). What cannot be found is dropped, a body that vanishes takes its items along. The model's `FaceRef`/`EdgeRef` (naming, T-15) are not used: resolving them needs the
kernel lock and the shape, and the viewport only has meshes. A feature that moves a face by more than the tolerance
therefore clears that face from the selection (the hover is cleared on every update).

**Id pass** (`gl/pick.rs`, `shaders.rs`). On a click and when the pointer has rested for 50 ms (never on every motion
event) the visible bodies are drawn into an offscreen RGBA8 image of the area size (device pixels, one sample, no blending,
no dithering, scissored to a window of 3 logical pixels around the pointer): faces (same polygon offset as the visible
pass), edges as screen space quads 4 px wide, vertices as 8 px point sprites, depth test less or equal, the camera of the
visible frame. Faces are not drawn in wireframe mode (so they are not pickable and hide nothing); edges are drawn in every
mode but hidden behind faces where faces are drawn. The window is read back after each kind was drawn (a 1x1 read of the
pointer's own pixel after the faces, the window after the edges, the window after the vertices), so a wider edge never
hides the face under the pointer; the nearest edge and the nearest vertex to the pointer win. Id (32 bit, red is the least
significant byte):

```
bits 31..30 kind (0 nothing, 1 face, 2 edge, 3 vertex)   bits 29..20 body slot   bits 19..0 item index (0xFFFFF = none)
```

The slot is the position in the list of visible bodies of that frame. Limits: 1024 bodies per pick (the rest is drawn but
not pickable), 1 048 575 faces, edges or vertices per body (higher indices are not pickable but still hide what is behind
them). `picking::pick_cpu` does the same on the CPU (ray against the triangles per face range, screen space distance to the
segments and corners, a face in front hides a point); it is the reference in the smoke test and the fallback when there is
no GL. Hidden-point tests there are made at the point itself, the id image also sees a vertex sprite that pokes out beside
an occluder, so the two can differ at such places (the smoke test reports the agreement on the plate).

**Highlights** (`gl/highlight.rs`, after the edges, depth test less or equal, no depth writes): selected faces get a
translucent tint of the accent colour, selected bodies a lighter tint and an accent outline, selected edges a 3.5 px accent
line, selected vertices a 12 px round marker; the hovered item the same in the lighter accent (`ViewportColors::hover`).
Light/dark and the accent colour follow the palette.

**Modes.** `ViewportMode`: `Select` (default: left click picks, left drag orbits), `OrbitOnly` (left drag orbits, no
picking or hover), `Tool` (the left button belongs to a tool, no orbit, no picking; middle and right still move the camera;
sketch tools of T-34/T-35 set it with `Viewport::set_mode`). The view cube always takes its clicks.

**From a selection to a model reference (tools, T-34 and later).** A tool that makes a step from the selection calls
`viewport.reference_for(&item)`: for `Face` and `Edge` it returns `ItemReference::Face(FaceRef)` / `Edge(EdgeRef)`, made by
`Model::face_ref_for` / `edge_ref_for` (kernel lock inside, the step is the last built one, the body is set). It refuses
with a readable message when the item is stale: the body on screen was tessellated from another kernel shape than the
current model has (`BodyGeometry::shape` against the model's `Arc<Shape>`; a rebuild is under way or done), or the index
does not exist. A `Body` is referenced by its id. A corner is `ItemReference::Point` (its position, T-39). Selections of items that a tool does not accept are its own business
(it filters with `item.kind()`).

### Model feed

`Viewport::show_model(Arc<Model>)` starts a job: the layout (which bodies, visible or not) goes to the scene first, then
each body is tessellated in a thread-pool task (`Kernel::lock()` per body, mesh preset from the settings) and arrives as
a `SceneUpdate`. A newer model makes the older job stop before its next body (generation counter, the scene also ignores
stale updates). Old geometry keeps showing until the new one arrives. The camera moves only as FR-19 says: a file that was just opened is fitted once (`Session::take_just_loaded`,
`Viewport::fit_next_model`), and with the setting "Auto-fit view" (`auto-fit`, default off, `LayoutStore::auto_fit`,
`Viewport::set_auto_fit`) every model whose extent changed is fitted. The origin plane quads are drawn only while a
new sketch waits for its plane (`Tool::origin_planes`, `Viewport::set_origin_planes`); a click on a quad
(`picking::origin_plane_at`, `Viewport::connect_plane_click`) sends the action of the plane's button.
FR-27 (T-128 to T-130): a dialog field that asks for an axis or a plane also takes the origin ones by a click in the
viewport. `viewport/origin.rs` has the pure hit tests (`origin_axis_at`: screen distance to the three drawn half axes,
also edge-on; `origin_pick_at`: the quad ray test of FR-18, an axis wins over the quad it lies in, a body face in front
wins over both), `viewport/origin_pick.rs` the viewport side (`set_origin_handler`, `set_origin_axes`, `origin_target`;
hover highlight in `DisplayOptions::origin_hover` drawn by `gl/passes.rs`, tooltip "Pick an axis" / "Pick a plane";
`click_at` hands the click to the handler instead of changing selection or camera). The `Picker` (`forms/picker.rs`)
is that handler and fills the asking field (`forms/capture.rs` `origin_wanted`, `origin_value`); `FormSession::asked`
(the field in select mode, else the first empty required one) decides, `FeatureTool::origin_planes` shows the quads
only while that field is a plane. Fields: `docs/dev/axis-plane-fields.md`; real-click checks: `smoke_flow_origin.rs`.
Mesh bodies (`MeshData`) go through the same path. `--demo bracket` builds a small document in
code (plate with rounded corners, two holes, a pocket, and a block as second body) and rebuilds it on a worker thread; `--demo block` is one 40 x 20 x 5 mm block with a spare parameter. Both load through the session (`session::drive::load_demo`).

FR-26 (T-118, T-120 to T-122): handles for Extrude and Cut (shared dialog), Revolve (ring), the offset plane, Move (three axis arrows), Rotate (ring), Scale (one arrow, or three when not uniform; the arrow sets the factor through a reference length), Fillet, Chamfer, Shell, Hole depth and the spacings of a linear pattern (see docs/dev/handles-design.md for where each stands). A drag writes the field's own default unit. Base: on-canvas handles. A dialog's editor declares handles (`StepEditor::handles` returns
`forms/handles.rs` `HandleSpec`s: an arrow along a line or a ring about an axis, the expression field it drives, and a
`factor` between the field value and the handle's world value); `FormPanel` gives the viewport a `HandleHost`
(`FormHandles`) and takes it back on `dispose`. `viewport/handles.rs` is pure (placing at constant screen size, hit test,
drag to value, ring angle, snapping), `viewport/handle_view.rs` the viewport side (hover, press capture before the
view cube, camera and every pick in `controls.rs`, drag, writes through `HandleHost::set_value`), `viewport/handle_paint.rs`
the cairo drawing on a drawing area over the viewport. A drag writes a plain number into the field text through
`FormSession::set_text`; a field that is not one plain number locks its handle (`forms/handles.rs` `is_plain_number`).
Real-drag checks (Extrude, Move per axis, Rotate, Scale, with the committed step and the model): `smoke_flow_handles.rs`. Design: `docs/dev/handles-design.md`.
Only the dialogs that have a base model (the tool dialogs that open on the model) have handles: the sketching, edit and pattern-path forms do not. In Edit mode the base model is the model as built just before the edited step (`forms/before.rs`: the form's document with the rollback marker on the nearest earlier step that is not suppressed, rebuilt once when the dialog opens), so the arrows of Move, Scale and the pattern stand at the bodies as they were before the step; they appear when that rebuild is done, and there are none when no step comes before it or an earlier step fails. A drag past the field's range stays at the range (a factor never below 0.001, a radius, depth or thickness never below its minimum).

### Controls

| Input | Action |
|---|---|
| Left or middle mouse drag | Orbit (turntable: Z stays up, the view cannot flip over the poles) |
| Shift + left/middle drag, right drag | Pan |
| Ctrl + left/middle drag | Zoom |
| Mouse wheel | Zoom towards the pointer |
| Touchpad two-finger scroll | Orbit; with Shift pan; with Ctrl zoom |
| Pinch | Zoom towards the fingers |
| Click on the view cube (face, edge or corner) | Animated turn to that view; hovering highlights the part |
| Left click (no drag: at most 4 px) | Select the item under the pointer (see the pick filter); on empty space: clear |
| Ctrl + click / Shift + click | Toggle the item in the selection / add it |
| Double click, Ctrl+Shift + click, Alt + click | Select the whole body (some compositors take Alt+click for moving windows; the other two always arrive) |
| Pointer at rest (50 ms) | Hover highlight of the item that a click would select |
| Escape / Ctrl+A (viewport focused) | Clear the selection / select all visible bodies (Escape that finds nothing selected is passed on to tools and dialogs) |
| View menu, section Select | Pick filter (Smart, Faces, Edges, Vertices, Bodies), Select All Bodies, Clear Selection |
| Home (viewport focused) / Ctrl+Home | Zoom to fit |
| KP_Decimal or Shift+Home (viewport focused) / Ctrl+Shift+Home | Zoom to the selection (everything when nothing is selected) |
| Numpad 1 / 3 / 7 / 0 (viewport focused) | Front / right / top / isometric; with Ctrl: back / left / bottom |
| Alt+1 .. Alt+7 | Front, back, left, right, top, bottom, isometric (work everywhere, also without numpad) |
| Numpad 5 (viewport focused) or Alt+8 | Toggle perspective / orthographic |
| Alt+9 | Toggle trackball orbit |
| Alt+G | Show or hide the grid (the origin axes are always drawn; the origin plane quads only show while a new sketch waits for its plane) |
| M (viewport focused) / Ctrl+M | Measure tool on or off; Esc ends it, Ctrl+C copies the card |

Plain keys (Home, numpad) are a shortcut controller on the viewport, so a future text entry keeps them; application accelerators all carry a modifier. All of this is also in the View menu of the header bar. Standard views keep target and distance and only turn the
camera; "fit" and the first model frame the bounds. Transitions are driven by the frame clock (tick callback), user input
cancels them. Left drag orbits and a plain click (at most 4 px of movement) selects. A press on the view cube's square
but outside the cube itself orbits like anywhere else. **Sketch tools (FR-3) must take the left button from the camera**
(gate orbit/zoom by the tool mode in `controls.rs::drag_action`). The automatic framing of a new model stops as soon as the user touches the camera.

### GL requirements

An OpenGL ES 3.0 context (every GTK4 backend can create one; GTK's own renderer uses it). The shaders also compile as
desktop GLSL 3.30 (`gl/shaders.rs::header`), but the area asks for ES because NVIDIA's EGL on Wayland refuses a desktop
GL 3.3 context. Function pointers come from libepoxy loaded with `dlopen` (`libloading`), so no `-devel` package and no
EGL/GLX code are needed. If no context can be created or a shader does not compile, a message is shown in the area
(and logged), the application keeps working, and the smoke run prints `viewport: SKIPPED (...)` instead of failing.
Only the ES path is used today; the `#version 330 core` header in `gl/shaders.rs` is unreachable (and untested) until the area asks for desktop GL.
The no-GL skip path of the smoke run was exercised by hand with an earlier version (GL 3.3 refused); its decision logic (`gl_verdict`) is unit tested.
The mesh preset follows the `mesh-preset` GSettings key live (`LayoutKeeper::follow_mesh_preset` -> `Viewport::set_quality`); there is no preferences UI yet.
Context loss: unrealize deletes every GL object, realize makes new ones (the scene stays, buffers are uploaded again).

### Dependencies of the viewport

`glow =0.18.0` (GL bindings that accept any loader), `glam =0.34.4` (vectors, matrices, quaternions; the OpenGL
projection matrices are two small functions in `camera.rs` because glam 0.34 moved its own to a `camera` module with other
conventions), `libloading =0.8.9` (libepoxy). Face labels of the cube are drawn with cairo (`gtk::cairo`).

## Dependencies

`gtk4 =0.11.5` (feature `v4_14`) and `libadwaita =0.9.2` (feature `v1_5`) are the newest published gtk4-rs crates; they
pull `gdk4`/`gsk4` 0.11.5 and `glib`/`gio`/`pango` 0.22. `glib`, `gio` and `pango` are also direct dependencies with the
feature levels of Ubuntu 24.04 (`v2_80`, `v2_80`, `v1_52`), only to lower the levels of the lower layers; the code
uses them through the `gtk` re-exports.

`pulldown-cmark =0.13.6` (default features off) renders the manual's Markdown (T-55); it brings `bitflags` and `memchr` (already in the lock) and `unicase`. `flate2 =1.1.11` (feature `zlib-rs`, already in the lock through `zip`) encodes the screenshots' PNG files. Both build from `cargo vendor --locked --versioned-dirs` offline (proved in the CI image without network, T-54).

**Baseline (T-50).** The application runs on GTK 4.14 and libadwaita 1.5 and looks right on newer systems:

| System | GTK | libadwaita | GLib | Pango |
|---|---|---|---|---|
| Ubuntu 24.04 LTS (baseline) | 4.14.5 | 1.5.0 | 2.80.0 | 1.52 |
| Debian 13 | 4.18.6 | 1.7.6 | 2.84 | 1.56 |
| Development machine (Fedora) | 4.24 | 1.10 | newer | newer |

**Rule: never use an API newer than GTK 4.14 / libadwaita 1.5 without a run-time guard.** The feature levels make the
compiler reject newer Rust APIs. What it cannot see are properties and signals used by name, CSS classes, named colours
and action names: check those against the baseline by hand, and guard them with `gtk::minor_version()` /
`adw::minor_version()` (the library that runs, not the one that was built against). What had to change:

- Shortcuts: `AdwShortcutsDialog` (1.8) became `GtkShortcutsWindow` (deprecated since GTK 4.18, but still there and
  without a deprecation warning at the 4.14 level); the accelerators still come from the actions (`shortcuts.rs`).
- Accent colour: `StyleManager::accent_color_rgba` (1.6) is read as the property `accent-color-rgba` when
  `adw::minor_version() >= 6`; before that the viewport uses libadwaita's blue (`style.rs`).
- Toasts: `ToastOverlay::dismiss_all` (1.8) became a record of the live toasts in `toasts.rs` (`show`, `dismiss_all`).

### Testing on the baselines

`packaging/debian/Containerfile.build` builds the image `daidalos-build-ubuntu2404:occt79` (Ubuntu 24.04, the private
OpenCascade 7.9.3 build in `/opt/occt`, the GTK/libadwaita development packages, Xvfb, Mesa llvmpipe and Rust). The
OpenCascade layer takes 15 to 40 minutes once and is cached.

```
podman build --target build -f packaging/debian/Containerfile.build -t daidalos-build-ubuntu2404:occt79 packaging/debian
packaging/debian/smoke-baseline.sh ubuntu:24.04     # builds in the image, runs `daidalos --smoke` under Xvfb
packaging/debian/smoke-baseline.sh debian:trixie    # runs the same binary on Debian 13 (runtime packages only)
```

Both runs passed with 174 checks and no skipped part (Ubuntu 24.04: GTK 4.14.5, libadwaita 1.5.0; Debian 13: GTK 4.18.6, libadwaita 1.7.6; Xvfb with llvmpipe). The OCCT libraries carry no run path of their own, so the script sets `LD_LIBRARY_PATH=/opt/occt/lib` (the package of T-51 gives them one). The cargo target directory is a separate bind mount (`$DAIDALOS_CONTAINER_TARGET`, default
`~/.cache/daidalos-container-target`), never the repository's `target/`. The GL part of the smoke run uses Mesa's
software renderer (llvmpipe); a viewport part that reports SKIPPED is not a pass.

## Run

```
cargo run -p daidalos-app            # normal start
```

## Smoke mode

```
target/debug/daidalos --smoke                      # all parts in order, watchdog 300 s (about 65 s on the development machine)
target/debug/daidalos --smoke-part tools           # one part: window, viewport, panels, tools, features, sketch, constraints, edit, modify, timeline, files, transfer, manual, tutorial (watchdog 120 s; 3 to 18 s each); several: --smoke-part window,constraints
DAIDALOS_SCREENSHOT_DIR=/some/dir target/debug/daidalos --smoke   # also writes shell-*.png, viewport-*.png and panels-*.png
cargo run -p daidalos-app -- --demo bracket          # the demo model in the viewport
```

There is deliberately no environment variable that turns smoke mode on (a stray one would turn every launch into a smoke run); `DAIDALOS_SMOKE_WATCHDOG` (seconds, clamped to 10 to 3600, ignored when it is no number) only changes the limit after which a run or part is killed with exit code 2. Every part loads the demo it needs, so it runs alone; `cargo test` runs the parts one after the other as separate processes (`tests/smoke.rs`, 150 s each), so a slow machine fails one named part. The packaging scripts loop over the parts with `timeout 300` each. The run is `NON_UNIQUE`, so it neither forwards to a running Daidalos nor gets swallowed by one. Without a display it prints `smoke: SKIPPED (no display)` and exits 77. A screenshot that cannot be written fails the run.

Builds the window, presents it, runs about 30 seconds and checks: panel toggle actions, light/dark switching and
palette, about dialog (version without build number), layout round-trip through the store, the viewport (below) and
the breakpoints at 640 px width.

Viewport checks (`smoke_gl.rs`): the demo bracket is tessellated (two bodies, triangles), one GPU buffer set per body,
no GL errors, zoom to fit centres the model, zoom to selection targets the selection, a coarser mesh preset gives fewer
triangles and the original comes back, every view accelerator is registered. Then nine scenarios (shaded with edges
dark and light, wireframe dark and light, hidden line, shaded, orthographic isometric, front, top) are drawn twice:
once without grid, planes, axes and cube, read back with `glReadPixels` and judged (not only background, lit pixels exist
and vary, edge-coloured pixels exist, no lit faces in line modes, no GL errors), once complete for the PNG
`viewport-<scenario>.png`. Then an animated change to the top view must end exactly there and a click on the middle
of the view cube must pick the facing side. Last the selection (`smoke_pick.rs`): the id pass is compared with the CPU
picker at the face centres, edge middles and corners of the demo block (26 of 26 must agree, the plate is only reported) and
finds the top face, an edge of it and a corner at the pixels computed from the geometry; clicks with replace, toggle and
Alt, clear on empty space, the five pick filters, hover, orbit-only mode, select all, observers; then ten screenshots
`viewport-select-{face-hover-edge,edge,vertex,body,multi}-{light,dark}.png`, each of which must differ from the plain frame. Then the panels (`smoke_panels.rs`): browser rows per group, renaming through the field with the inline error, the widget showing the new name, selection sync both ways, the volume of the plate against its analytic value (17887.78 mm3), face and parameter pages, two faces 14 mm apart at 180 and 90 degrees, two bodies 10 mm apart, the eye hiding a body in the scene, suppressing a sketch with a rebuild, badge and undo, and screenshots of the whole window `panels-{demo,selected,measure}-{light,dark}.png`. Without a GL context the viewport part prints `viewport: SKIPPED (<reason>)` and the run still passes. Prints one `ok`/`FAIL` line per check and exits 0 only when everything passed. It uses a memory settings
backend, so it never changes the real settings. `cargo test` runs it once (`tests/smoke.rs`, with a watchdog thread instead of `timeout`) only when `DAIDALOS_GUI_TESTS=1` is set, a display variable is set and
the display opens (exit 77 = skipped); without the opt-in the tests print `SKIPPED (GUI test)` and CI does not run them (run them locally before a release, or with `packaging/ci/check.sh --gui`); the screenshots are rendered by GTK itself (`WidgetPaintable` + renderer), no external tool needed.

## Benchmark (`--bench`, T-33)

```
cargo build --release -p daidalos-app
timeout 200 target/release/daidalos --bench [--bench-frames 300] [--bench-json numbers.json]
cargo run --release -p daidalos-app -- --demo heavy      # the benchmark scene to orbit by hand
```

`bench.rs` (driver) and `bench_report.rs` (numbers, table, JSON) run the `heavy` demo (`viewport/demo_heavy.rs`: a plate
with 133 holes and a bumpy torus as an imported mesh, 50 296 triangles) and orbit the camera in three display modes.
`viewport/probe.rs` holds the hooks: `glFinish` timing inside the render callback (`start_probe`), a frame clock driven
orbit (`start_orbit`), timed uploads and a body replace. Like the smoke run it uses the memory settings backend and does
not forward to a running instance; without a display it prints `bench: SKIPPED` / exits 77. It checks only that frames
were drawn without GL errors (`cargo test` runs it with 30 frames); fps are printed, never asserted. Numbers, the
procedure to measure by hand with the GTK inspector and what was optimised: `docs/performance.md`.

## Manual (FR-11, `src/manual/`, `docs/manual/`)

The manual is the Markdown pages of `docs/manual/` (`index.md`, `getting-started.md`, `tool-reference.md`, `on-canvas-handles.md`,
`files-and-export.md`, `shortcuts.md`, `troubleshooting.md`) and the images of `docs/manual/images/`. They are the only
copy of the text: `build.rs` writes `OUT_DIR/manual_data.rs` with an `include_str!`/`include_bytes!` entry per page and
image and re-runs when the folder changes, so the manual is part of the binary and nothing is read at run time (it opens
the same from `cargo run`, the `.deb` and the Flatpak). A new page file must also be added to `data::ORDER` (a test checks
that both lists agree).

- **Renderer (T-55).** `pulldown-cmark =0.13.6` (no default features; it needs `bitflags`, `memchr` and `unicase`, the
  only new crates, and builds offline from `cargo vendor`) turns a page into events; `blocks.rs` folds them into a block
  tree (`Block`, `Inline`: headings with GitHub style anchors, paragraphs, lists, tables, code blocks, quotes, bold,
  italic, inline code, links, images) that is tested without a display; `view.rs` draws it with labels (Pango markup),
  boxes (a table is a column of boxes with equally wide cells: a `GtkGrid` of wrapping labels reported a minimum height far above its natural height, which GTK warns about) and pictures (images with alt text). No web engine. A link to a web address is handed to the system, any
  other link is followed inside the manual (`links.rs`).
- **Window (T-56).** `app.help` (F1 and Help in the main menu) shows one `ManualWindow` (its own `adw::Window`, not
  modal): contents list (pages and their headings) with a search entry that filters by name (type the name, Enter opens
  the first match), back and forward (Alt+Left/Right), the footer with the version without build number, the author and the
  MIT licence. Closing the window only hides it (`hide_on_close`), so there is no `closed` signal to wait for and no
  dialog slot to keep; it is destroyed with the main window. The last page is the GSettings key `manual-page` (checked to
  exist when it is read).
- **Tests without a display (`manual/tests.rs`).** Every link and image reference of every page resolves (also an
  anchor to a heading); the tool index of `tool-reference.md` lists exactly the ids of the tool registry plus the dialogs
  (`UTILITIES`), so a new tool fails the build until it has an entry; the shortcut tables of `shortcuts.md` equal the
  registered accelerators (the app's, the view's, the tools' and the keys of the 3D view; a new accelerator needs a title in
  the test and a row in the page); the images the pages refer to are exactly the images of `screenshots::SHOTS` and exactly
  the committed files; each image is at most 150 KB, all together at most 4 MB. CI runs them with `cargo test`; CI never
  regenerates images. The smoke part `manual` draws every page under a display (local, opt-in).

## Screenshots for the manual (T-58, T-59, `src/screenshots/`)

```
xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- \
  target/debug/daidalos --screenshots docs/manual/images
```

`daidalos --screenshots <dir>` opens the window at a fixed size (1280 x 800 content, whatever the window manager or a shadow does; it makes the window ask for that size; the images show a dialog only when it is the window's own visible dialog and the run fails when two images are byte-identical) in the light colour scheme,
drives the application into each state of the table `SHOTS` (empty document, sketch with constraints, Extrude dialog,
Fillet dialog, timeline, Parameters dialog, Export dialog, Import dialog, measure card, browser, the plane buttons of
New Sketch, the Create/Edit menu, the properties panel and the 14 dialogs of Revolve, Sweep, Loft, Combine, Chamfer, Shell,
Hole, Draft, Mirror, Pattern, Move / Copy, Scale, Construction Plane and Construction Axis, plus (T-116, T-125) the Settings window and its shortcuts page, the Create/Edit bar, the browser with groups, Scale per axis, the handles of Move and Rotate (and a locked one) and the origin planes of a plane field: 36 images, `tools.rs` has
the tool dialogs, which are opened and filled but never committed) with the drivers of
the smoke run (`smoke_constraints`, `smoke_features`, `smoke_modify`, `smoke_panels`, `smoke_transfer`), renders the
window's widget tree to a PNG file with a deterministic name (`<name>.png`) and exits non-zero when a state cannot be
reached, the window has not the fixed size or an image is over 150 KB. Run it under Xvfb (`xvfb-run`) with the software renderer
(`LIBGL_ALWAYS_SOFTWARE=1`, as the smoke run does), so that the images do not depend on the machine; the output is
reproducible only under `xvfb-run`, because a real compositor changes window sizes and the display scale; then commit the
changed files. Images are never made by CI.

**HARD RULE: the desktop and the screen are never captured.** The desktop can show private content. The generator renders
only the application's own widgets offscreen (`WidgetPaintable` and the window's `GskRenderer`, as `files/thumbnail.rs`
does for the project thumbnail). No screenshot portal, no X root capture (`magick x:root`, `import -window root`), no
`grim`, `spectacle`, `gnome-screenshot` or any other tool, and no screen recording: not in code, scripts, tests or CI.
`screenshots/guard.rs` fails the tests when such a name appears in a source, script or CI file. Do not make a manual
image by hand either; add a state to `SHOTS` and a driver to `scenes.rs`.

The Create/Edit menu is a popover, a surface of its own that the window's paintable does not hold: `render_menu` renders the
popover's own widget tree (`Area::Menu`). The software renderer is not byte-exact between runs for the 3D view (a few
pixels differ by one colour level), so regenerate and commit the images in the CI image and do not compare them byte for
byte. A shot that exceeds the budget on another renderer is made again at 85 % of its scale, up to four times.

Image size: an image is rendered at 75 % (60 % for views with the origin planes and the grid) of its area in the window,
is encoded by `png.rs` (8-bit RGB, adaptive row filters, best deflate level of `flate2`, which is already in `Cargo.lock`
for the zip crate; about 25 % smaller than GTK's own PNG writer) and has to stay within the budget.

## Settings

Schema: `data/io.github.Wyrmaster.Daidalos.gschema.xml` (window size and maximized state, panel visibility and widths,
mesh preset, last page of the manual). `build.rs` compiles it (`--strict`) into `OUT_DIR/schemas`; debug builds bake that path in (untrusted
load), release builds do not, so no installation is needed in development. Lookup order: `GSETTINGS_SCHEMA_DIR` (a path
list), the build directory (debug only), the installed schemas. Unit tests compare the schema XML with the Rust constants. When none has the
schema (for example `glib-compile-schemas` was missing), the store keeps the layout in memory only and the app still
starts. Stored values are always clamped (`WindowLayout::clamped`). Changes are saved 500 ms after the last one and on
close. For a system install copy the file to `/usr/share/glib-2.0/schemas/` and run `glib-compile-schemas` there (the
Flatpak does this in T-45).

## Editable shortcuts (FR-23, T-103 to T-106, `src/keymap/`)

One table, `keymap/table.rs` (`entries()`), holds every shortcut the owner can change: `id`, `Group`, label, `Scope` and the
default keys. Ids: the action name for window-wide accelerators (`win.save`, `win.tool-extrude`, `win.sketch-constraints`),
`view:<action>` for the plain keys of the 3D view (a shortcut controller on the area), `sketch:<tool>` for the 16 sketch
letters, `browser:{rename,delete,group}` for the keys of the browser list. The tools come from `tools::builtin::registry()`
(`ToolDef::accel` stays the default). Not in the table (AC-23.5): Escape, Enter, Tab, Backspace, the timeline keys,
Menu/Shift+F10 and the text-editing keys (`FIXED` lists the ones that are refused with their name).

- `chord.rs` (pure): `Chord`, parse and write of the GTK accelerator syntax, label (`Ctrl+Shift+S`), `is_text_key`.
- `map.rs` (pure): `Keymap` = table + changes. `check`/`rebind`/`clear`/`reset`/`reset_all`, `from_stored` (ignores a change
  for an unknown id, an unparsable text or a key that is refused now), `stored()` (only the changed ones, `""` for a cleared
  shortcut). Clash rule (`Scope::clashes_with`): a window-wide key clashes with every key; `View` and `Sketch` clash with each
  other and themselves; `Browser` only with itself. A window-wide or browser key that types a character needs Ctrl or Alt; a
  sketch letter is one plain letter. A refusal (`Refusal`) names the owner of the key and changes nothing (AC-23.2).
- `live.rs`: the `Keymap` in force (one per thread, defaults in unit tests), `on_change` watchers, `accelerators`, `labels`,
  `sketch_tool_of`, `sketch_letter_of` (the sketch tool and its tips read these).
- `apply.rs` (GTK): `install` (at the start of `activate`: reads the store, sets `set_accels_for_action`, follows the store,
  also outside changes), `follow` (a `ShortcutController` refilled after every change: 3D view, browser), `change` (edit the
  keys and write them to the store), `hold` (takes the window-wide accelerators off while the page waits for keys).
- `capture.rs`: a key press as a `Chord` (modifier alone: wait, plain Escape: cancel).
- Store: `settings/shortcuts.rs`, key `shortcuts` (`a{ss}`, id to accelerator, only changed ones), `LayoutStore::{shortcut_changes,
  set_shortcut_changes, watch_shortcuts, follow_outside_shortcut_changes}`.
- Places that read the keys: header tooltips (follow changes), menus (GTK), `shortcuts.rs`, the Create/Edit bar tooltips
  (`ToolsUi::follow_keys`), `sketching/tool.rs` (`shortcut`, `tool_tip`), `manual/tests.rs` (compares the manual with the
  table's defaults). The manual text describes a fresh installation and says how to change keys.
- UI: `settings_shortcuts.rs`, reached from the row "Keyboard shortcuts" in `settings_window.rs` (an `AdwNavigationView`).
  Row = action label + key button (click, press keys) + clear + reset; "Reset all" at the top.
- Tests: `keymap/tests.rs` and the unit tests of the modules; `smoke_launch/static_checks.rs` (`check_keymap`: every
  window-wide shortcut is an existing action with its keys registered); real-input check `smoke_flow_keys.rs` (rebind,
  use, refusal with the owner's name, Escape, reset).

## Comparison with Stencil (T-28)

Planned: run `flatpak`/installed Stencil and `daidalos` side by side, compare header bar height, button spacing, icon
style and sidebar widths in light and dark mode, using the screenshots from smoke mode next to a screenshot of Stencil,
and adjust `header.rs`, `panels.rs` and the CSS there.

## Known limits

- Feature dialogs (T-38): no taper angle, no second distance, no closed loft and no body edges as a sweep path (not in the model's payloads); the browser lists no feature rows, so a join, a cut or a combine is edited only through the `win.edit-step` action until T-40's timeline; axes and paths cannot be picked in the viewport as sketch elements (sketch elements are not selectable outside sketch mode), only from the lists, and only a straight body edge is picked for an axis; overlays of axes, paths and loft numbers appear for sketches on an origin plane or an offset of one; the entries of a loft list are cut off with an ellipsis in the narrow panel.
- T-33 notes: profile the per-call overhead of libepoxy's lazy function stubs (every GL call goes through `epoxy_glXxx`) and consider resolving the function pointers once.

- Viewport: the frame rate of AC-2.7 is not measured yet (T-33).
- Picking: sketch elements are not picked yet (T-35); the selection of a face does not survive a change that moves the face by more than 0.01 mm (see Selection and picking); the id pass allocates one image of the area size on the first pick and again on every size change; point sprites above the driver's maximum size are clamped by GL (8 and 12 px are far below it).
- Viewport: planes, grid and bodies are not sorted for transparency; the translucent origin planes are drawn after the opaque bodies without depth writes, which is correct against bodies but not between planes.
- Viewport: mesh bodies have no per-body colours or transforms beyond the identity (`SceneBody::transform` is in place for later); a body of more than 2^31 indices is refused.
- Viewport: one MSAA target is allocated for the area size and recreated on every size change (no pooling).

- The version logic of `build/version.rs` is unit-tested in `tests/version.rs`.
- Session: sketch and construction visibility is not saved; undo and redo restore the document and the rebuild stores the states again; New, Open and Save are T-42.
- Browser: only bodies, sketches, construction geometry and parameters are listed (features belong to the timeline of T-34); selecting several non-body rows uses the first; parameters are renamed only when nothing uses them.
- Properties: cones, spheres and tori show no radius; mesh bodies have no per-face data.
- Measure: distance on curved faces is the tessellation's (marked with ≈); a pair above 20 million triangle pairs falls back to the bounding boxes; no radius for cones, spheres, tori.
- Window size is saved on close and on panel/maximize changes, not on every resize.
- Panel widths are stored and applied at start but cannot be resized by the user yet.
- The app icon is the drafting compass (T-44): `packaging/common/icons/`, compiled into the binary through a symlink in `data/icons/scalable/apps/`; the window itself has no default icon name set, so under `cargo run` only the About dialog shows it.

## Launch audit (`--smoke-launch`) and what it does not cover

`daidalos --smoke-launch` starts the application through the normal `activate()` and `keep_alive` path (the audit holds only weak handles) and drives the real window: its actions, header buttons, menus, palette buttons, dialogs, context-menu actions and key controllers, then one end-to-end scenario (New, sketch, Extrude, Fillet, undo/redo, timeline, browser, Save As, New, Open, export and import, Measure, Parameters). Every check names an observable effect. Set `DAIDALOS_AUDIT_TRACE=1` to print each check as it is recorded. Waits are on conditions; the few short pauses only keep a dialog from being closed before the compositor focused it (that races GTK's Wayland text input).

"functions driven" counts ids the audit recorded, including meta ids (for example `menus`, `accelerators`, `state.*`, `draw.*`, `launch`), so it is larger than the number of GActions. The list of what is not drivable is printed with it.

Not covered by the audit:
- Real pointer gestures (click-select, hover, orbit, pan, pinch): a gesture needs a GdkEvent for its button; tool pointer events are fed through `ToolsUi::dispatch` instead.
- Delivery of accelerator key presses: only their parsing, their actions and clashes are checked; the key controllers of the viewport, timeline chips and browser are driven by emitting their signals.
- Drag and drop (timeline marker and chips, browser rows).
- Autosave, the recovery question, the recent-projects list and GSettings layout memory: scripted runs switch them off (`real_run = false`).
- Native choosers (Open, first Save, Save As, Export, Import): the steps after them are driven directly (`Files::open_path`, `write_to`, `Transfer::prepare`/`write`, the Import dialog).
- The narrow-window layout is checked only when the compositor lets the window shrink (otherwise it is listed as not drivable).
