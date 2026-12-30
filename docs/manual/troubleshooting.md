# Troubleshooting

Find the message you see below. If nothing here helps, see [Reporting a problem](#reporting-a-problem).

## The 3D view stays black or empty

- **Nothing is shown and the Browser says "No Bodies Yet".** The document has no body yet. Make a sketch and extrude it,
  see [Getting started](getting-started.md).
- **The bodies are there but the view is empty.** Check the eyes in the Browser: a hidden body is not drawn. Press `Ctrl+Home`
  (Zoom to Fit) in case the part is out of view. A body whose step failed shows the last good state or nothing, see
  [A step shows an error](#a-step-shows-an-error).
- **The view shows "3D View Unavailable".** Daidalos needs OpenGL ES 3.0. The message under the title says what failed, for
  example "The OpenGL context could not be created: ...". The rest of the program keeps working (Browser, timeline, dialogs
  and export do not need the 3D view), and the same text is printed to the terminal as `daidalos: 3D view unavailable: ...`. Try
  these in order:
  1. Update the graphics driver and Mesa and restart.
  2. Start Daidalos from a terminal and read the lines it prints.
  3. Force software rendering, slow but independent of the driver: `LIBGL_ALWAYS_SOFTWARE=1 daidalos`. For the Flatpak:
     `flatpak run --env=LIBGL_ALWAYS_SOFTWARE=1 io.github.Wyrmaster.Daidalos`.
  4. In a virtual machine, enable 3D acceleration for it, or use software rendering as above.
- **The view stays empty only while a rebuild runs.** A big model needs a moment; the bottom bar shows "Rebuilding step n of
  m".

## The model is being rebuilt

Every edit starts a rebuild of the model on a worker thread, and the bottom bar shows "Rebuilding step n of m" with a Cancel
button. Some actions need a finished model and say so:

- Export: "The model is being rebuilt. Wait until it is finished, then export." Wait for the progress to disappear and export
  again.
- Editing a sketch: "The model is still being rebuilt; try again in a moment."
- A new sketch on a construction plane: "That plane is not built yet."

If you pressed Cancel the bar says "Rebuild cancelled: the model is out of date" and offers Retry. The next edit also starts
a rebuild. Until it is finished the 3D view and the Properties panel show the previous state. A project saved while a rebuild
runs has no STEP part; it is rebuilt when it is opened.

## A step shows an error

When a step cannot be built, its chip in the [timeline](tool-reference.md#timeline) gets a red frame, a warning icon and its
message (hover for the whole text, "Failed: ..."), and its row in the Browser shows an error badge. Steps that came after it
and depend on it fail too. The model keeps the bodies of the last step that worked, so the view shows the last valid state.
Double-click the chip, change the values and press OK; or press `Ctrl+Z` to undo the change that broke it.

| Message | Meaning and what to do |
|---|---|
| the fillet failed: the radius may be too large for the selected edges | Use a smaller Radius, or fewer edges. |
| the chamfer failed: the distance may be too large for the selected edges | Use a smaller Distance. |
| the shell failed: the wall thickness may be too large for the body | Make the Wall thickness smaller, or remove more faces. |
| the draft failed: a selected face cannot be drafted with this angle and direction | Use a smaller angle or another pull direction. |
| the profile is invalid: its curves intersect themselves or each other, or a hole is not inside the outline | Edit the sketch: remove the crossing lines, close the outline, keep holes inside it. |
| the profile has no area | The region of the sketch is flat or empty. |
| The sketch plane no longer exists (...) | The face or plane the sketch lies on is gone (a step it depended on changed or was deleted). Edit the earlier step or undo. |
| The sketch is suppressed; unsuppress it to edit it. | Right click the step, Unsuppress. |
| This body was not built by the last rebuild. | Shown in the Properties panel: the step that makes the body failed or is rolled back. |
| the mesh would have more than 5 million triangles; use a coarser quality | Export with a coarser Mesh quality. |

A step whose parameter was removed or whose expression is wrong fails with the message of the expression (an unknown name, a
wrong unit). Open Parameters and fix the name or the unit, or undo. Deleting a step that others use is allowed after a
question that names the steps that depend on it; those steps are flagged. You can undo the delete.

## A sketch has a conflict or is over-constrained

A new constraint or dimension that contradicts the sketch is refused and the sketch stays as it was. The message names the
constraints involved, and they are selected so you can see them:

- "Conflict: Length 10 mm (Line 5), Length 25 mm (Line 5) cannot all hold. Remove one of them or change a dimension." Two
  values want different things from the same line. Delete one of them, or change its value.
- "Redundant: Horizontal (Line 5) already follow from each other, so nothing was added." The constraint is already implied by
  others. Nothing needs to be done.
- "Conflict: ... would collapse ... to a point." Parallel and perpendicular together can only be met by a line of zero length.
- "The constraints of the sketch cannot all be met." The sketch cannot be solved; a piece that makes it unsolvable is refused.

The line at the top of the 3D view in sketch mode says "Fully constrained" (green), "n degrees of freedom" (blue lines: it can
still move) or names a conflict in red ("Conflict: ... (click to select)"; a click on it selects the constraints). Press
`Delete` to remove the selected constraints, or `Ctrl+Z` to undo. A dimension that contradicts the sketch is refused the same
way. If you cannot find the cause, delete the dimensions one by one and add them again.

## A dialog says "That sketch has no closed profile"

You picked a sketch (or a curve of one) for Extrude, Revolve, Sweep or Loft, but its curves do not enclose a region. Close
the gaps (a point shared by the ends, or a Coincident constraint) and pick the sketch again: a closed region is shaded in
the finished sketch and can be clicked on its own.

## A file cannot be opened or imported

**A project does not open** ("The project could not be opened" with the reason):

| Reason | Meaning |
|---|---|
| this is not a Daidalos project file: ... | The file is not a `.daidalos` project. |
| the project file is damaged: ... | The file is cut off or changed. Use a recovery copy or a backup. |
| the project file is refused because it exceeds a limit: ... | The file is larger than Daidalos accepts (576 MiB, see [Files and export](files-and-export.md#the-project-file)). |
| the project file contains an unsafe entry (...) or an unknown entry ... | The file holds something Daidalos never writes; it is refused for safety. |
| the file has format version N, this program reads up to version 1; update the program | The file was saved by a newer Daidalos. Install the newer version. |
| the document refers to the embedded file '...', which is missing | The project lost an imported file. Import the original again. |
| ... is not a file on this computer | A recent entry points to a place Daidalos cannot read. |
| A project is already being opened | Wait until the first one is open. |

A recent entry whose file no longer exists is removed from the list.

**An import fails** ("The file could not be imported" with the reason):

| Reason | Meaning |
|---|---|
| this is not a STEP, STL or 3MF file: ... | The content is not one of the three formats, whatever the extension says. |
| the file is empty / the file is N bytes, more than the limit of ... | An empty file, or one over 512 MiB. |
| cannot read the STEP file: ... | The STEP file is damaged, has no solids ("the STEP file contains no solids"), has an invalid solid, or is over 256 MiB. STEP is read in a separate process, so a bad file never crashes Daidalos. |
| cannot read the STL file: ... / the STL file is empty / the file announces N triangles, more than the limit | A damaged or oversized STL (limit 5 000 000 triangles). |
| cannot read the 3MF file: ... / the 3MF file is damaged: ... / uses something that is not supported: ... | A damaged 3MF file, or one that uses features Daidalos does not read. |
| the file holds N bodies, more than the limit of 256 | Split the file. |
| The model is being rebuilt / Another export or import is still under way | Wait, then repeat. |
| The document was changed while the file was being imported, so nothing was imported. Import the file again. | You edited while it was prepared. Import again without editing. |

If the size in the import dialog looks wrong, change the Unit of the file: STL has no unit.

## The exported part is not printable

- **"Export with warnings?"** The closed-mesh check found open edges (holes), non-manifold edges, inconsistent orientation or
  triangles without area. A part built from solids is normally closed. Look at the body named in the message: a sketch profile
  that is slightly open, a step that failed, or an imported mesh that was already open. Fix the cause and export again, or
  choose Export Anyway if your slicer repairs meshes.
- **The slicer shows a different size.** Compare it with the size in the message after the export. A factor of 25.4 is a unit
  problem: STL has no unit, set the slicer to mm. Check the size in Daidalos with [Measure](tool-reference.md#measure).
- **Curves look faceted.** Use Fine mesh quality, or a Custom deviation of about 0.01 mm.
- **A body is missing in the file.** Check that it is visible (the eye in the Browser) for "All visible bodies", or selected for
  "Selected bodies". A body whose step failed is listed in the warning "was not exported: it was not built by the last
  rebuild". Imported mesh bodies are skipped in STEP ("an imported mesh cannot be written to STEP").
- **"No body is selected. Select a body, or export all visible bodies." / "No body is shown. Show a body to export it."** Select
  or show a body.
- **"The export was not done: The file is the open project."** You chose the project file as target. Choose another name.
- **"The export failed" / "The export stopped unexpectedly."** The reason follows in the dialog (for example no permission or a
  full disk). The old file is not damaged.
- **Features that are too thin or too small** are a design problem, not a file problem: measure walls and holes and compare
  them with your printer's limits.

## Recovery after a crash

If Daidalos did not close properly it asks "Recover your work?" at the next start. Recover opens the newest automatic copy as an
unsaved document; use Save As right away to keep it. Discard deletes the copies, Later keeps them and asks again. See
[Files and export](files-and-export.md#recent-projects-and-recovery).

## Flatpak: files and folders

The Flatpak version has no access to your home folder. It sees only the files you choose in the file chooser (a system
dialog, the file portal). If a file chooser does not appear or a folder is not offered, make sure the desktop portal service is
installed (`xdg-desktop-portal` and the portal of your desktop). Files you saved or exported are in the folder you chose.

## Reporting a problem

Open Main Menu, About Daidalos, and use "Report an Issue" in the dialog, or go to
<https://github.com/Wyrmaster/Daidalos/issues>. Please include:

- the version shown in the About dialog (it looks like `1.2.3`) and how you installed Daidalos (`.deb` or Flatpak),
- what you did, the exact message and what you expected,
- the lines Daidalos prints when it is started from a terminal,
- if possible a project file that shows the problem (a `.daidalos` file contains your model, so do not attach it if it is
  private).

## Contributor note: screenshots

The pictures in this manual are not captured from the desktop. They are rendered by the application itself, offscreen, from
its own widgets at a fixed window size in the light theme, so they stay current and never show anything private. Never take
a manual image by hand, and never use a screen capture tool.

To refresh them after a change of the interface (run the command exactly like this, under `xvfb-run`: the pictures are
reproducible only there, because a real compositor changes window sizes and the display scale):

```
xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- \
  target/debug/daidalos --screenshots docs/manual/images
```

The command drives the application into each state of the list in `crates/daidalos-app/src/screenshots/`, writes one PNG file
per state and exits with an error when a state cannot be reached. Then commit the changed files. Each image may be at most
150 KB and all together at most 4 MB; a test checks that the pages refer to exactly the images the command makes and that the
committed files are exactly those. CI never regenerates the images. To add a picture, add a state to the generator, run the
command, and reference the file from a page.
