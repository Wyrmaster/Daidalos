# Files and export

This page explains how Daidalos keeps your work (the `.daidalos` project file), how it protects you from losing it, and how
parts get in and out as STEP, STL and 3MF files.

## Save and open

A Daidalos document is saved as one project file with the extension `.daidalos`. The window title shows the name of the
project ("Untitled" for a new one) and the line under it says "Unsaved changes" while there is something that is not saved.

| Action | Where | Shortcut |
|---|---|---|
| New | New button, left of the header bar | `Ctrl+N` |
| Open | Open button | `Ctrl+O` |
| Save | Save button | `Ctrl+S` |
| Save As | Main Menu, Save As | `Ctrl+Shift+S` |

- **Save** writes the project. A project that has no name yet asks for one in the file chooser "Save Project"; the extension
  `.daidalos` is added. When the name you typed already exists, Daidalos asks "Replace ...?" ("A file with this name exists
  already. Saving replaces it."). A message at the bottom confirms with "Saved name". Saving does not block the window: it
  runs in the background. If you change the model while it saves, the message says "Saved name, but the document changed while
  saving: the changes since then are not saved" and the document stays marked as unsaved.
- **Save As** saves under a new name and from then on the document is that file.
- **New** and **Open** replace the current document. When it has unsaved changes Daidalos asks "Save changes to name?"
  with Save, Discard and Cancel ("If you do not save, the changes since the last save are lost."). Closing the window and
  quitting (`Ctrl+Q`) ask the same question. Open asks only after you chose a file and it was read, so cancelling the
  chooser or choosing a file that cannot be read never asks. The same question appears when you open a file from the
  recent list.
- **Open** reads the file in the background. If it cannot be opened you get a message with the reason, see
  [Troubleshooting](troubleshooting.md#a-file-cannot-be-opened-or-imported). Only one project is opened at a time
  ("A project is already being opened").
- A project is always written to a temporary file next to the target first and then moved into place, so a crash or a
  full disk during saving leaves the old file intact. Saving over a symbolic link replaces the link with a regular file.
- Several instances of Daidalos must not save the same file: the last save wins, there is no lock.
- In the Flatpak version Daidalos has no general access to your files. Files you open, save, import or export go through the
  system file chooser, which gives the application access to exactly the file you pick.

## Recent projects and recovery

The Recent Projects button (clock icon, next to Open) lists the ten newest local projects. Choose one to open it. When the
file no longer exists it is removed from the list when you try to open it; the entry says "No recent projects" when the list
is empty.

**Automatic copies.** While the document has unsaved changes Daidalos writes a recovery copy about every minute (it
checks every 10 seconds, a copy is due when 60 seconds have passed since the last attempt) and keeps the newest three. The
copies are normal project files in a private folder (`~/.local/state/daidalos/recovery`, or below `$XDG_STATE_HOME`; in the
Flatpak version `~/.var/app/io.github.Wyrmaster.Daidalos/.local/state/daidalos/recovery`). They are removed after a successful save and when you close the
program normally. A message appears once if copies cannot be made ("Automatic recovery copies are not being made: ...").

**After a crash.** The next time you start Daidalos it finds the copies of a session that did not end properly and asks
"Recover your work?":

- **Recover** opens the newest copy as an unsaved document without a name, writes a copy of it at once and then deletes the
  older ones. A message says "Recovered the automatic copy; use Save As to keep it". Use Save As to give it a name.
- **Discard** deletes all copies.
- **Later** (or closing the question) keeps them and asks again at the next start.

Two running instances of Daidalos never offer each other's copies. A copy that is damaged is refused with "The copy could not
be recovered".

## The project file

A `.daidalos` file is a zip archive; you do not need to unpack it. It holds:

| Entry | Content |
|---|---|
| `project.json` | The document: steps, sketches, parameters, bodies. It carries a format version. |
| `model.step` | Optional. The solid bodies of the model as a STEP file, a fallback for other programs. It is left out when you save while the model is being rebuilt; the model is rebuilt when the file is opened. |
| `thumbnail.png` | Optional preview image. |
| `imports/...` | The original STEP, STL and 3MF files you imported, so the project does not depend on the files on disk. |

The version of Daidalos that wrote the file is stored as the zip comment (for example `Daidalos 1.2.3`). The **format
version** of the document is 1. A file with an older format version is migrated when it is opened. A file with a newer format
version is refused: "the file has format version N, this program reads up to version 1; update the program". Only entries
Daidalos writes are accepted; the reader refuses damaged, hostile and oversized files with a message instead of crashing.

**Limits.** A project file can be at most 576 MiB, hold at most 4096 entries, 512 MiB uncompressed in total, 256 MiB for a
single imported file and 16 MiB for `project.json`. A parameter list has at most 5000 entries.

## Import

![The import dialog](images/import-dialog.png)

Main Menu, Import, or `Ctrl+I`. Choose a STEP, STL or 3MF file (the chooser filter is "3D models (STEP, STL, 3MF)"; "All
files" is also offered). Daidalos recognizes the format by the content of the file, not by its extension; if the extension
disagrees it warns.

The file is read and checked in the background; a STEP file is read in a separate process, so a damaged one cannot crash the
application. The dialog then shows:

- **Format**: STEP, STL or 3MF.
- **Unit of the file**: mm, cm, m or in, "What the numbers in the file mean". STL files have no unit, so this choice matters:
  a part drawn in inches and read as mm comes out about 25 times too small. For a STEP file the unit declared in the file is already
  converted, so use this choice only to correct a file that declares the wrong unit. 3MF files declare their own unit and
  the choice is replaced by the note "The file declares its unit (...)".
- **Detected size**: the size in mm of everything in the file, which changes at once when you change the unit. Compare it with
  what you expect. If the largest dimension is under 0.1 mm or over 5000 mm the dialog adds a warning ("the largest
  dimension is ... mm; check that the unit (mm) is right").
- **Bodies**: one line per body, "name: solid, 40 × 20 × 5 mm" or "name: mesh with 480 triangles, 104 × 40 × 20 mm". Other
  warnings appear here: an open or inconsistent mesh, triangles without area, "the file holds N bodies; each becomes its own
  body".

Click Import to add the bodies. The whole import is **one undo step** ("Import name"), and the original file is embedded in
the project.

- **STEP** files become solid bodies that you can fillet, shell, combine and so on. Each solid of the file becomes its own
  body (at most 256). The assembly structure, names, colours and layers of the original are not kept, only the geometry.
- **STL and 3MF** files become **mesh bodies**: they can be shown, measured, moved, scaled and exported, but not filleted or
  shelled, and Daidalos cannot turn them into solid bodies you can edit.
- A file with one body takes the file name as the body name.

Limits: a file may be at most 512 MiB, a STEP file at most 256 MiB, a mesh at most 5 000 000 triangles. If an export or
import is already under way you get "Another export or import is still under way". If you change the document while an
import is being prepared, nothing is imported: "The document was changed while the file was being imported, so nothing was
imported. Import the file again."

## Export

![The export dialog](images/export-dialog.png)

Main Menu, Export, or `Ctrl+E`. The dialog has these fields:

- **Format**: STL (binary), 3MF or STEP.
- **Bodies**: "Selected bodies (n)" or "All visible bodies (n)". When a body is selected in the 3D view or the Browser the
  default is the selection, otherwise all visible bodies. Bodies you hid with the eye in the Browser are not exported with
  "All visible bodies".
- **Mesh quality** (STL and 3MF only; STEP holds the exact solids): Coarse (deviation 0.2 mm), Normal (0.05 mm, the
  default) or Fine (0.01 mm), each with its angle, or Custom with Deviation (mm, 0.001 to 5) and Angle (degrees, about 2.9 to
  85.9). The surfaces are written as triangles; finer quality makes smoother curves and larger files. Normal is right for most
  prints; use Fine for large, smoothly curved parts. Very coarse custom values can leave gaps that the closed-mesh check then
  reports.

Export is possible only while bodies are chosen ("No body is selected. Select a body, or export all visible bodies." /
"No body is shown. Show a body to export it.") and the numbers are usable ("The deviation must be a number.", "The angle must
be between ... and ... degrees."). Click Export. The model must be finished rebuilding: while it is not, the message is "The
model is being rebuilt. Wait until it is finished, then export."

Then the file chooser asks for a name; a name without extension gets the extension of the format. If the file exists you are
asked "Replace ...?". The open project file itself cannot be chosen: "The file is the open project. Choose another name, so the
project is not overwritten."

**Closed-mesh check.** Before anything is written Daidalos checks that every body is a closed, consistently oriented mesh,
which slicers need. If it finds a problem you see the question "Export with warnings?" with Export Anyway or Cancel, for example
"'name' is not a closed mesh: 4 open edges (holes)" (also non-manifold edges or edges with inconsistent orientation) or "'name' has 2
triangles without area". A body that could not be exported is listed too: "'name' was not exported: it was not built by the last
rebuild (a step failed or is rolled back)" or "an imported mesh cannot be written to STEP". The rest is still exported. The check
never blocks the export, it only warns.

**What is written.**

- STL (binary): one mesh. The bodies follow one another, nothing is joined. STL has no unit field.
- 3MF: one object per body, named after the body, with the unit declared (mm).
- STEP: the exact solids of the chosen bodies, in mm, no mesh. Imported mesh bodies are skipped.

The file is written to a temporary file and moved into place, so an error or a cancel never leaves a half-written file and
never damages an old one. When it is done a message says what was written: "Exported 1 body, 12 triangles, 40 × 20 × 5 mm, to
Block.stl". More than 5 million triangles are refused ("the mesh would have more than 5 million triangles; use a coarser
quality").

**Check the size in the slicer.** The size in the message is the size of the whole export in mm. Open the file in your slicer
and compare the size it shows with that. If the slicer shows 25.4 times too much or too little the unit was read wrongly (STL
has no unit; set it to mm). 3MF files carry the unit themselves.

## Units

- The model is always in **millimetres** and angles are in degrees. You may type other units in any number field: `mm cm m in
  ft` for lengths, `deg rad` for angles, for example `2 cm + 5 mm`. A plain number is read in the unit of the field.
- **Import**: you choose the unit the numbers in a STL or STEP file mean; 3MF declares it. The detected size is always shown in
  mm.
- **Export**: the numbers in STL, 3MF and STEP files are always in mm. There is no unit choice.

## Printing tips

- Export STL (binary) with Normal quality, or 3MF if your slicer reads it: it keeps the bodies as separate objects and
  declares the unit.
- Export "Selected bodies" to print one part of several, and use Move / Copy to lay parts out before you export them together.
- Take warnings of the closed-mesh check seriously: a mesh with holes is a common reason for odd slicer results. Parts made
  only from Daidalos solids are normally closed; imported meshes may not be.
- Check sizes with [Measure](tool-reference.md#measure) before you export, and compare the exported size with the slicer.
- Add clearance for holes and fits: printed holes come out a little small. Use a [parameter](tool-reference.md#parameters)
  for the clearance so you can tune it in one place.
- Keep walls at least a few nozzle widths thick and prefer [chamfers](tool-reference.md#chamfer) over overhangs that would
  need support.
- Save the project (`.daidalos`) as your master file, the STL is only the print copy.
