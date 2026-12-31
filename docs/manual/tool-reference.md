# Tool reference

## Tool index

Every tool of the Create/Edit menu and every dialog has one entry below. The ids are the internal names of the tools.

| Tool | Id |
|---|---|
| [New Sketch](#new-sketch) | `sketch` |
| [Extrude](#extrude) | `extrude` |
| [Revolve](#revolve) | `revolve` |
| [Sweep](#sweep) | `sweep` |
| [Loft](#loft) | `loft` |
| [Combine](#combine) | `combine` |
| [Fillet](#fillet) | `fillet` |
| [Chamfer](#chamfer) | `chamfer` |
| [Shell](#shell) | `shell` |
| [Hole](#hole) | `hole` |
| [Draft](#draft) | `draft` |
| [Mirror](#mirror) | `mirror` |
| [Pattern](#pattern) | `pattern` |
| [Move / Copy](#move--copy) | `move` |
| [Scale](#scale) | `scale` |
| [Construction Plane](#construction-plane) | `plane` |
| [Construction Axis](#construction-axis) | `axis` |
| [Parameters](#parameters) | `parameters` |
| [Measure](#measure) | `measure` |
| [Browser](#browser) | `browser` |
| [Timeline](#timeline) | `timeline` |
| [Export](#export) | `export` |
| [Import](#import) | `import` |

## How the tools work

![The properties panel at the right edge of the window, showing the properties of the selected body](images/properties-panel.png)

**The Create/Edit menu.** The plus button in the header bar opens the Create/Edit menu. It has five sections: Sketch, Solid
(Extrude, Revolve, Sweep, Loft, Combine; the groups below call this "Features"), Modify, Transform and Construct. A tool
that cannot work yet is greyed out: Extrude and Revolve need a sketch with a closed region, Sweep needs such a region
and a path, Loft needs two regions, Combine needs two solid bodies, Fillet, Chamfer, Shell, Hole, Draft, Mirror and
Pattern need a solid body, Move / Copy and Scale need any body (imported mesh bodies included), and the Construct
tools always work. Every tool has a shortcut, listed in [Keyboard shortcuts](shortcuts.md).

**The Create/Edit bar.** A bar along the top of the 3D view has the same tools as the menu, one button each, so a tool is
one click away. Hover over a button to see its name and shortcut. Combine appears as three buttons, Join, Cut and
Intersect, which open the Combine dialog with that operation set. A button of a tool that cannot work yet is greyed out and
its tooltip says what it needs (for example "Needs a solid body"). The bar is hidden while a sketch is open; the sketch
tools take its place. A click opens the same dialog as the menu, with what you had selected already taken over.

![The Create/Edit bar along the top of the 3D view, with Join, Cut and Intersect enabled because the document has two solid bodies](images/create-edit-bar.png)

**Combine in the context menu.** With two or more bodies selected, a right click on one of them in the 3D view, or on one
of them in the browser, shows Join, Cut and Intersect. The Menu key (or `Shift+F10`) with the 3D view focused opens the same
menu without the mouse. Each entry opens the Combine dialog with the selected bodies taken over (the first becomes the
target, the others the tools) and the operation set. Nothing happens before you press OK. With fewer than two solid bodies
selected the entries are not shown, and a right click on empty space shows no menu.

**Dialogs.** Every tool except New Sketch opens its dialog in the panel on the right. The dialog shows a live preview in
the 3D view, validates every field as you type (a problem is shown under the field, for example "Select a profile." or
"Enter a value or an expression."), and has OK and Cancel. OK is enabled when every field is valid. `Enter` confirms,
`Esc` cancels. One OK is one undo step. To change a step later, double-click its chip in the timeline (or choose Edit in the
menu of the chip): the same dialog opens with the values of the step.

**Picking.** A field that wants a face, an edge, a profile, a body, a plane or an axis takes what you pick in the 3D view,
with its Select button off or on. Click the item and the field that fits it takes it (an edge goes to an edge field, a
face to a face or plane field, a click on a body's face to a body field); the picks are listed under the field as chips
with a remove button, and the item is highlighted. The Select button forces one field: switch it on and every click goes
to that field. While a field waits for a pick, the line under the dialog says what is wanted ("Pick edges in the viewport.")
and only matching items light up under the pointer. The X, Y and Z axes and the three origin planes can be clicked too while
a field asks for an axis or a plane (the planes appear only then), see [Picking the origin axes and planes](on-canvas-handles.md#picking-the-origin-axes-and-planes);
a field that already holds a value is replaced by a click in the 3D view only while its Select button is on.

**Handles.** Many dialogs draw arrows or a ring in the 3D view that you can drag instead of typing a number, see
[Handles in the 3D view](on-canvas-handles.md).

- A selection made before the tool is started is taken over by the dialog when it fits a field. An item that fits no field
  is not dropped silently: the dialog says so in a note.
- `Ctrl`-click adds an item to a field that takes several, and takes out an item that is already in it. A click on empty
  space does not clear the field. In a dialog with such a field a plain click toggles the item too, so the double click that
  selects a whole body does not work there; a body field still takes the body from a click on any of its faces.
- A click on a profile of a sketch (the shaded region) picks only that profile; a click on a curve or a corner of a finished
  sketch, on its row in the [Browser](#browser) or on its chip in the [Timeline](#timeline) picks the whole sketch, which
  stands for all its closed profiles. A sketch without a closed profile says "That sketch has no closed profile, so there
  is nothing to use." Sweep takes the path from a click on a curve.
- While the preview is shown, the first click on a face or edge may hide it so that the model can be picked; the dialog
  repeats the click for you and shows the preview again.

Bodies, planes and axes can usually also be chosen from a list. Something that comes later in the timeline than the step
being edited cannot be used by it ("That comes after this feature in the timeline and cannot be used by it.").

**Numbers.** Every number field is a text field that accepts a number, a unit (`mm cm m in ft deg rad`), arithmetic
(`+ - * / ^` and brackets), the functions `sin cos tan asin acos atan sqrt abs min max`, the constant `pi` and the names
of your parameters, for example `height / 2` or `2 * 3 mm`. A plain number is read in the unit of the field (mm for a
length, degrees for an angle). A value outside the allowed range is marked under its field ("The value is outside the
allowed range (...)"). Use [Parameters](#parameters) to name values you want to change in one place.

**Failures.** The model is rebuilt after every edit. A step that cannot be built gets a red frame in the
[Timeline](#timeline) with the message of the kernel (for example "the fillet failed: the radius may be too large for the
selected edges"); the model keeps the bodies of the last good step. See [Troubleshooting](troubleshooting.md).

## Sketch

### New Sketch

![New Sketch asks for the plane with the buttons XY, XZ and YZ at the left edge of the 3D view](images/new-sketch.png)

![An example sketch with constraints](images/sketch-constraints.png)

**Purpose.** A sketch is a flat drawing of lines, arcs and circles on a plane. Closed shapes in it become profiles that
Extrude, Revolve, Sweep and Loft turn into solids. Sketches are driven by constraints and dimensions, so a part can be
resized later by changing numbers.

**Start it.** Create/Edit menu, Sketch, New Sketch (`Ctrl+Alt+S`). With a flat face selected in the 3D view the sketch is made
on that face. Without one, a column of buttons at the left edge of the 3D view asks for the plane: XY, XZ, YZ and one
button for every construction plane of the document. The three origin planes also appear as squares in the 3D view while
the question is open: click a square, or a button, and the sketch starts on that plane. While you move the pointer, the
square under it, or the flat face of a body under it, lights up as a filled surface with a bold outline, and the line at the
bottom of the view names it ("XY plane", "Face of Body 1"); a curved face does not light up, because a sketch needs a flat
surface. When the pointer leaves, the light and the name go at once. The squares are drawn only while the question is open;
in every other state the view shows just the three axis lines. With a flat face selected no question is asked and no square
is drawn. To edit an existing sketch, double-click its row in the Browser or
its chip in the timeline, or choose Edit Sketch in their menus.

**In sketch mode.** The camera turns smoothly to look straight at the plane (keeping your zoom and centre), the model is dimmed, a grid is drawn and the left mouse button
belongs to the sketch (the middle and right buttons still move the camera). The column of buttons holds the drawing
tools, popovers with more tools, and a few switches. The line at the top says how many degrees of freedom are left, or
"Fully constrained" (green), or names a conflict. The line at the bottom is the hint for the tool in use. Finish the
sketch with the Finish Sketch button at the bottom right, with `Enter` when nothing is in progress, or press `Esc` twice
(the first `Esc` only asks: "Press Esc again or Enter to finish the sketch."). Finishing always does something: the
normal 3D view comes back with the palette gone and the camera back where it was when the sketch started (unless you
orbited, panned or zoomed while sketching: then it stays as you left it), and the sketch is a step in the timeline and a
row in the Browser. A
sketch with nothing drawn leaves no step. Every finished piece is stored at once as its own undo step ("Sketch: Line",
"Constrain: Fix", and so on), so leaving never loses anything. With a line half drawn, `Esc` first steps back the pending point and the next `Esc` leaves the drawing tool; then two `Esc` end the sketch. A finished sketch can be picked in the 3D view: its
corners, curves and shaded regions highlight under the pointer and can be selected and measured (see
[Picking](#how-the-tools-work) and [Measure](#measure)).

**Selecting and moving.** With no tool active, click a line, point, circle, dimension or constraint symbol to select it
(`Ctrl`-click toggles). Click inside a shaded region to select that profile. Drag a point or a curve to pull it: the sketch
follows its constraints. `Delete` removes the selection together with what depends on it, as one undo step. Hold `Alt`
while moving the pointer to switch snapping off.

**Typed values.** While a tool is drawing, the sizes it needs (radius and diameter, width and height, length and angle) are
shown as text boxes next to the pointer, each with a frame; the box that receives your typing has a thick frame and a
blinking cursor, and a box shows the live value from the pointer until you type in it. Type a number (digits, `.`, `-` or
`(` start it) and it replaces the pointer; no click is needed first. `Tab` moves to the next box and `Shift+Tab` to the
previous one, and both wrap around. `Backspace` edits, `Enter` places, `Esc` clears the typed text first. A circle has a
Radius and a Diameter box that follow each other: type 5 in the radius and the diameter shows 10; type in the diameter and
the radius follows. The text is an expression, so `2 * width` or `45 deg` work; a text that cannot be read turns its frame
red and says why, and `Enter` is refused until it is fixed. A typed value becomes a dimension of the sketch.

![A rectangle being drawn: the width is typed as 40 mm, the height box has the cursor and shows the live value](images/sketch-size-boxes.png)

**Changing a size in the boxes.** With no tool active, select a circle, a line or a rectangle (click inside it to select the
rectangle) and its size appears in the same boxes at the element: Radius and Diameter, Length and Angle, Width and Height.
`Tab` jumps between them, type a value and press `Enter`: the element changes as one undo step, and an existing dimension of
that size gets the new value. If the constraints of the sketch cannot keep the new size (for example the angle of a line that
is constrained horizontal), the sketch stays as it was and the reason is shown. `Esc` clears what you typed.

**Printing.** Draw the outline of the part in its real size in millimetres. Keep holes and cut-outs as separate closed
shapes inside the outline: the region between them becomes the profile, holes included.

**Limits and messages.** Ellipses and splines can be drawn but do not form profiles. Trim, Extend, Offset, Mirror, Fillet and
Chamfer work on lines, arcs and circles. There are no tangent arcs. A sketch that cannot be solved refuses the new piece. A sketch whose
plane is gone says "The sketch plane no longer exists (...)", and one that is opened while the model is still building says
"The model is still being rebuilt; try again in a moment." A suppressed sketch says "The sketch is suppressed; unsuppress it to
edit it."

### Grid snap and the settings window

![The Settings window with the grid snap precision, Auto-fit, the Work area colours and the Keyboard shortcuts row](images/settings-window.png)

Grid snapping is on whenever a sketch starts. The Grid button in the sketch tool column switches it off and on; its tooltip
shows the state and the precision ("Snap to the grid, 0.25 mm: on"). With snapping on, a point you place with the mouse
lies on a multiple of the precision, at every zoom level; zooming does not change where points snap. The grid lines drawn
follow the precision: when they would be closer than 14 pixels on the screen only every n-th line is drawn (a multiple of
the precision), but snapping still uses the precision itself. Endpoint, midpoint and projected-geometry snaps still win
over the grid when the pointer is near them, and a value you type into a dimension or a numeric field is never rounded to
the grid.

The precision is set in the Settings window: Main Menu, Settings, or `Ctrl+,`. Enter it in millimetres, from 0.001 to
1000 (the default is 1). A value that is not a number, zero or outside the range is refused with a message that names the
range, and the previous value stays in use. A change takes effect at once in an open sketch; no restart is needed.

The Settings window also has the switch Auto-fit view, off by default. With it off the view does not move by itself: not
after a feature, an edit or a rebuild. Only you move it (orbit, pan, zoom, the view buttons and Zoom to Fit), except that
opening a file fits the view once, and that a sketch turns the view to look straight at its plane when it starts and turns
it back when it ends (this happens with the switch on or off). With the switch on, the view also fits the model when
its extent changes.

**Work area.** The row Work area chooses the colours of the 3D view only (background, grid, edges, sketch and overlay
colours): Follow the app (the default), Light or Dark. Menus, header bar, timeline, browser and properties panel always keep
the scheme of the application, so a dark application can have a light work area and the other way round. A change applies at
once and is remembered.

**Keyboard shortcuts.** The row Keyboard shortcuts opens a page that lists every shortcut by group (application, view, tools,
the keys of the 3D view, sketch tools, sketch constraint keys, browser) with its action and keys. Click a row and press the
new keys; a key that another action uses is refused with that action's name. This manual always lists the default keys; see
[Changing a shortcut](shortcuts.md#changing-a-shortcut) for the details.

![The keyboard shortcuts page of the Settings window](images/settings-shortcuts.png)

### Drawing tools

![The sketch tool column at the left edge of the 3D view, with an example sketch](images/sketch-constraints.png)

The tools are in the column at the left edge of the sketch. Hover over a button to see its name and key. A key works when
no number is being typed. The keys are the defaults; you can change them in the Settings window, see
[Changing a shortcut](shortcuts.md#changing-a-shortcut).

| Tool | Key | How to use it |
|---|---|---|
| Line | `L` | Click the start, then each end: a chain of lines that share points. Clicking the first point closes it. Right click, `Enter` or a double click ends the chain. Type a length (`Tab` for the angle). A free end within 2 degrees of horizontal or vertical is made horizontal or vertical. |
| Rectangle | `R` | Click two opposite corners, or click one and type width, `Tab`, height, `Enter`. Four lines with horizontal and vertical constraints. |
| Center Rectangle | | Click the centre, then a corner. Adds a construction diagonal with the centre at its middle. |
| Circle | `C` | Click the centre, then click or type the radius or the diameter. |
| 3-Point Circle | | Click three points on the circle. |
| 3-Point Arc | `A` | Click start, end and a point on the arc. The arc runs counter-clockwise. |
| Center Arc | | Click the centre, the start and the end. |
| Ellipse | `E` | Click the centre, the end of the major axis, then the minor radius. Does not form profiles. |
| Polygon | `G` | Click the centre, then a corner or a side middle. `+` and `-` change the number of sides, `I` switches inscribed and circumscribed. |
| Point | `P` | Click a point. |
| Spline | `S` | Click fit points; `K` switches to control points. Right click or `Enter` ends it. Does not form profiles. |

Three more buttons sit below the tools. Construction (`X`) makes what you draw next construction geometry: drawn dashed,
used for constraints and snapping, but never part of a profile. Grid snaps the pointer to the grid (see below). Project (`J`) lets you
click a face or an edge of a body to bring its outline into the sketch as violet dash-dot curves that follow the body
(they snap and form profiles, but cannot be moved or constrained; `Delete` removes one). Next come the Dimension
button, a button that shows or hides the constraint symbols (View menu: Sketch Constraints, `Ctrl+Alt+K`) and, last,
Look At, which turns the camera back to the sketch plane after you have orbited away from it.

The snap popover switches each snap source: Endpoints, Midpoints, Centres, Quadrants, Intersections, On curve,
Perpendicular, Tangent, Alignment guides, Projected geometry and Body edges and corners. A ring with the name of the source
marks what the pointer snaps to. An existing point is shared, a curve gets a Coincident constraint, a line middle a
Midpoint constraint.

### Constraints

![An example sketch with constraint symbols on its lines](images/sketch-constraints.png)

A constraint fixes a relation between entities. Two ways to use one: select the entities first and press the tool (it is
applied at once if the selection fits), or press the tool and click the entities in order (the hint says what is next;
`Esc` or `Enter` leaves the tool). The eleven tools are in the constraints popover; each also has `Shift` plus its letter
while the 3D view has the focus. The letters can be changed in the settings (Keyboard shortcuts); the table shows the defaults.

| Constraint | Key | Needs |
|---|---|---|
| Coincident | `Shift+C` | two points, or a point and a curve |
| Horizontal | `Shift+H` | a line, or two points |
| Vertical | `Shift+V` | a line, or two points |
| Parallel | `Shift+P` | two lines |
| Perpendicular | `Shift+N` | two lines |
| Tangent | `Shift+T` | a line and a circle or arc, or two circles or arcs |
| Equal | `Shift+E` | two lines, or two circles or arcs |
| Concentric | `Shift+O` | two circles, arcs, ellipses or points |
| Midpoint | `Shift+M` | a point and a line |
| Symmetric | `Shift+S` | two points and a line as the axis |
| Fix | `Shift+F` | a point, or a line, circle or arc to fix in place |

A constraint that contradicts the sketch or repeats what already holds is refused with a message, for example "Conflict:
Length 10 mm (Line 5), Length 25 mm (Line 5) cannot all hold. Remove one of them or change a dimension.", "Redundant:
Horizontal (Line 5) already follow from each other, so nothing was added." or "Conflict: ... would collapse ... to a point."
The constraints involved are selected so you can see and delete them. Colours: blue is under-constrained, green fully
constrained, red in conflict, orange redundant. Click a constraint symbol and press `Delete` to remove it.

### Dimensions

![An example sketch with its dimensions shown on the lines](images/sketch-constraints.png)

A dimension fixes a size. The Dimension tool (`D`) decides by what you click: a line gives its length, a circle its diameter,
an arc its radius, two points or a point and a line a distance, two lines an angle (or the distance when they are
parallel). The popover next to it has the explicit tools Distance, Radius, Diameter and Angle. Click the entities, move the
pointer so the label follows, click to place the label, type the value and press `Enter`. With nothing typed `Enter` keeps
the measured value. The value is an expression: type `width / 2` and the dimension follows the parameter (the label then
reads `fx 20 mm`). Double-click a dimension, or select it and press `Enter`, to edit it. A dimension that contradicts the
sketch is refused like a constraint. Dimensions are in mm and degrees.

### Edit tools

![The sketch tool column at the left edge of the 3D view of an example sketch (the Modify popover is not open)](images/sketch-constraints.png)

The Modify popover of the sketch column holds these tools. Each one is one undo step.

| Tool | Key | How to use it |
|---|---|---|
| Trim | `T` | Click the part of a curve between two cuts; it is previewed in red and removed. A circle needs two cuts. |
| Extend | `W` | Click near the end of a curve; it runs to the next curve it meets ("there is nothing to extend it to" otherwise). |
| Offset | `O` | Click a curve, the connected chain is taken; move the pointer or type the distance. `C` switches the parallel and distance constraints. |
| Mirror | `I` | Select entities (or click them), press `Enter`, then click the line to mirror about. `C` switches the constraints. |
| Rect. pattern | | Click entities, `Enter`, then fill the count and spacing in the panel on the right. |
| Circ. pattern | | Click entities, `Enter`, click the centre, then fill the count and angle in the panel. |
| Fillet | `F` | Click the corner of two lines, move the pointer or type the radius, click or `Enter`. `C` switches the tangent constraints. "These lines do not meet at a corner." if they do not meet. |
| Chamfer | | Like the sketch fillet, with a distance. |

A trim can drop a constraint that no longer makes sense (a length on a trimmed line); it is listed in a message ("Removed
constraints: Length 20 mm (Line 3).").

## Features

### Extrude

![The Extrude dialog on an example part](images/extrude-dialog.png)

**Purpose.** Pushes a closed sketch region straight out into a solid. The most common way to start a 3D printed part.

**Start it.** Create/Edit menu, Solid, Extrude (`Ctrl+Shift+X`). It needs a sketch with a closed region.

**Fields.**

- Profile: one or more closed regions of a sketch. A sketch with exactly one region is preselected. Click a region to pick
  only that one, click a curve of the sketch (or its entry in the Browser or the timeline) to pick all its regions, and
  `Ctrl`-click to add or remove one. A sketch selected before Extrude is started is taken over. The sketch may lie on an
  origin plane, on a flat face of a body or on a construction plane: the result is the same. Revolve, Sweep (profile) and
  Loft (sections) take sketches the same way.
- Extent: Distance, Through all, To face, To plane or To body.
- Distance (mm, an expression such as `height / 2`, default 10 mm, negative goes the other way): shown for Distance.
- Face, Plane or Body: what the extrusion ends at, for the "To" extents. A plane must be parallel to the sketch.
- Flip direction: extrude against the sketch normal (Distance and Through all).
- Symmetric: half of the distance to each side (Distance and Through all).
- Operation: New body, Join, Cut or Intersect, with a Target body for the last three. Cut removes material (pockets and
  slots), Join adds a boss to an existing body.

**Printing.** Extrude the footprint of a part to its height; extrude a circle as a Cut through all to make a hole.

**Limits.** Distance up to 1 000 000 000 mm. No taper angle and no second distance. Editing an extrusion can switch between
New body and the other operations; if another step uses the body, the dialog tells you which one ("The body ... is used
by ... . Join, Cut or Intersect would remove it: delete or change ... first.").

### Revolve

![The Revolve dialog with a ring profile turned about the Y axis](images/revolve-dialog.png)

**Purpose.** Turns a closed sketch region about an axis: pulleys, knobs, vases, anything round.

**Start it.** Create/Edit menu, Solid, Revolve (`Ctrl+Shift+R`). It needs a sketch with a closed region.

**Fields.** Profile; Axis (a sketch line, an origin or construction axis, or a straight edge); Full revolution (switch,
default on, a 360 degree turn); Angle (default 90 deg, shown when Full revolution is off, from a very small angle up to 360
degrees); Operation and Target body as for Extrude.

**Messages.** "Select a profile.", "Select the axis to turn about."

### Sweep

![The Sweep dialog with a circle profile and a path](images/sweep-dialog.png)

**Purpose.** Moves a closed profile along a path: pipes, rails, handles.

**Start it.** Create/Edit menu, Solid, Sweep (`Ctrl+Shift+W`). It needs a profile and a path (lines, arcs and circles of a sketch).

**Fields.** Profile (a closed region across the start of the path); Path (curves of a sketch that touch end to end);
Orientation (Corrected Frenet follows the path without twisting and is the usual choice, Frenet turns with the curvature
and can twist on straight parts, Fixed keeps the profile orientation); Operation and Target body.

**Limits.** Body edges cannot be used as a path, only sketch curves. Messages: "Select a profile.", "Select the path."

### Loft

![The Loft dialog with two profiles](images/loft-dialog.png)

**Purpose.** Builds a solid that passes through several profiles: transitions from a circle to a square, bottles.

**Start it.** Create/Edit menu, Solid, Loft (`Ctrl+Shift+L`). It needs two closed regions.

**Fields.** Profiles (in the order the loft passes through them, at least two; the message is "A loft needs at least two
profiles."); Surface: Smooth (a smooth surface through all profiles) or Ruled (straight surfaces between neighbours);
Operation and Target body.

**Limits.** No closed loft.

### Combine

![The Combine dialog with a target and a tool body](images/combine-dialog.png)

**Purpose.** Joins, cuts or intersects whole bodies with each other.

**Start it.** Create/Edit menu, Solid, Combine (`Ctrl+Shift+B`). It needs two solid bodies.

**Fields.** Target body (kept and changed); Tool bodies (one or more; joined, cut away or intersected); Operation (Join, Cut
or Intersect); Keep tools (off by default: the tool bodies are used up and disappear; on: they stay as bodies of their own).

**Messages.** "Select the target body.", "Select at least one tool body.", "The target body cannot also be a tool."

## Modify

### Fillet

![The Fillet dialog](images/fillet-dialog.png)

**Purpose.** Rounds edges. On a printed part, rounded outer corners print better and are stronger.

**Start it.** Create/Edit menu, Modify, Fillet (`Ctrl+Shift+F`). It needs a solid body.

**Fields.** Edges (switch Select on and click edges of one body; clicking a face adds all its edges; click an edge again to
take it off); Tangent chain (a picked edge brings the edges that continue it without a corner); Radius (default 1 mm,
from 0.001 mm to 1 000 000 000 mm).

**Messages.** "Pick the edges of one body." If the radius is too large the step fails with "the fillet failed: the radius
may be too large for the selected edges".

**Printing.** Rounded outer corners print cleaner and crack less than sharp ones. Keep the radius larger than a nozzle width.

### Chamfer

![The Chamfer dialog with the four edges of the top face](images/chamfer-dialog.png)

**Purpose.** Cuts a flat bevel on edges instead of a round. A 45 degree chamfer prints without support where a fillet
would overhang.

**Start it.** Create/Edit menu, Modify, Chamfer (`Ctrl+Shift+H`). It needs a solid body.

**Fields.** Edges and Tangent chain as for Fillet; Distance (default 1 mm, from 0.001 mm to 1 000 000 000 mm, how far the bevel reaches along both faces).

**Messages.** If the distance is too large: "the chamfer failed: the distance may be too large for the selected edges".

### Shell

![The Shell dialog with the top face open](images/shell-dialog.png)

**Purpose.** Hollows a body out and leaves walls of a given thickness: covers, enclosures, lightweight parts.

**Start it.** Create/Edit menu, Modify, Shell (`Ctrl+Shift+T`). It needs a solid body.

**Fields.** Body; Faces to remove (switch Select on and click the faces that are left open; at least one); Wall thickness
(default 2 mm, at least 0.001 mm, the walls grow inwards).

**Messages.** "Select the body to hollow out.", "Select at least one face to remove.", "These faces belong to another body.",
"the shell failed: the wall thickness may be too large for the body".

**Printing.** Keep the wall at least two to three nozzle widths thick.

### Hole

![The Hole dialog with a counterbore hole on the top face](images/hole-dialog.png)

**Purpose.** Drills simple, counterbored or countersunk holes.

**Start it.** Create/Edit menu, Modify, Hole (`Ctrl+Alt+H`). It needs a solid body.

**Fields.** Position: On a face (Face, Offset X and Offset Y from the middle of the face, in mm) or At the points of a sketch
(a Sketch on a face of the body: every point and every circle centre gets a hole); Diameter (default 5 mm); Type: Simple,
Counterbore (Head diameter default 9 mm, Head depth default 3 mm) or Countersink (Head diameter, Angle default 90 deg, from 1
to 179 degrees); Depth: Distance (Depth distance, default 10 mm) or Through all.

**Messages.** "Select the face to drill into.", "Select the sketch with the hole positions.", "The sketch has to lie on a face of
the body.", "The sketch has no points or circles to put holes at.", "The face does not say which body it belongs to." A hole step
with several positions cannot be changed in its dialog ("delete it and make the holes again to change them").

**Printing.** Printed holes come out a little small: add 0.1 to 0.3 mm to the Diameter, or use a parameter for the clearance.

### Draft

![The Draft dialog with the four side faces](images/draft-dialog.png)

**Purpose.** Tilts faces by an angle, for example so that a part leaves a mould.

**Start it.** Create/Edit menu, Modify, Draft (`Ctrl+Shift+D`). It needs a solid body.

**Fields.** Faces (switch Select on); Neutral plane (a plane or a flat face; the faces keep their place where they meet it);
Pull direction (an axis or a straight edge); Angle (default 5 deg; positive narrows the body along the pull direction; at
most about 86 degrees).

**Messages.** "Select the faces to tilt.", "Select the neutral plane.", "Select the pull direction.", "the draft failed: a
selected face cannot be drafted with this angle and direction".

## Transform

### Mirror

![The Mirror dialog with a body and a plane](images/mirror-dialog.png)

**Purpose.** Makes the mirror image of bodies or earlier features about a plane and joins it to the body.

**Start it.** Create/Edit menu, Transform, Mirror (`Ctrl+Shift+M`). It needs a solid body.

**Fields.** Bodies (to mirror); Features (earlier joins and cuts to repeat on the other side); Mirror plane (an origin or
construction plane, or click a flat face).

**Messages.** "Select bodies or features to mirror.", "Select the mirror plane."

### Pattern

![The Pattern dialog with a rectangular pattern of three copies](images/pattern-dialog.png)

**Purpose.** Repeats bodies or features: a row or grid of holes, ribs around a hub.

**Start it.** Create/Edit menu, Transform, Pattern (`Ctrl+Shift+P`). It needs a solid body.

**Fields.** Bodies or Features to repeat; Pattern: Rectangular (Direction, Count and Spacing, and a Second direction with
Second count and Second spacing for a grid), Circular (Axis, Count, Full circle, or Angle given as Total angle or Angle between
copies and Angle) or Along a path (Path, Count, Whole path or a Length). Counts include the original.

**Limits.** At most 1000 copies ("At most 1000 copies are made; the pattern is limited to that."). Messages: "Select bodies or
features to repeat.", "Select the direction.", "Select the second direction.", "Select the axis to turn about.", "Select the path."

### Move / Copy

![The Move / Copy dialog with a copy moved 60 mm along X](images/move-dialog.png)

**Purpose.** Moves and rotates bodies, or makes a moved copy. Works on solid and imported mesh bodies.

**Start it.** Create/Edit menu, Transform, Move / Copy (`Ctrl+Alt+M`). It needs a body.

**Fields.** Bodies; Move X, Move Y, Move Z (mm); Rotate (switch) with Axis and Angle (turns about the axis before the move);
Copy (leave the original and make a new body for every copied body).

**Printing.** Use it to lay several parts out on the print bed before you export them together.

**Messages.** "Select the bodies to move."

### Scale

![The Scale dialog with a factor of 1.5](images/scale-dialog.png)

**Purpose.** Makes bodies larger or smaller about a point that stays where it is. Works on solid and imported mesh bodies.

**Start it.** Create/Edit menu, Transform, Scale (`Ctrl+Alt+C`). It needs a body.

**Fields.**

- Bodies: the bodies to scale. A selected [group](#browser) of bodies brings all its bodies, hidden ones included.
- Scale about: the point that stays fixed. Body centre (the default: the centre of the body's bounding box stays where it
  was, so the body grows or shrinks in place), Coordinate origin, Selected face (the centre of a face you pick) or Selected
  point or vertex (the Face or Point field then asks for it). The preview shows the point. With several bodies or a group,
  Body centre is the common centre of all of them, so their distances change by the same factor and none moves away on its
  own.
- Uniform (on by default): one Factor for every direction, from 0.001 to 1000 (default 2; 2 doubles every size).
- With Uniform off there are three factors, Factor X, Factor Y and Factor Z (each 0.001 to 1000, default 1), applied along
  the X, Y and Z directions of the model. The fixed point works the same for each factor.

![The Scale dialog with Uniform off: the factors 1.5, 1 and 2 and the three arrows at the block](images/scale-axes-dialog.png)

**Curved surfaces.** With different factors a circle becomes an ellipse. Flat faces stay flat, but a curved surface
(a cylinder, a sphere, a fillet) is turned into an approximated surface. The dialog shows a note under Uniform when the
factors differ. With the same factor in every direction the shapes stay exact. If the kernel cannot do the scaling the step gets a red frame in the [Timeline](#timeline) with the reason, like
any other failed step.

**Handles.** In the 3D view an arrow (a line from the fixed point) sets the factor; with Uniform off there is one arrow per
axis. See [Handles in the 3D view](on-canvas-handles.md).

**Printing.** Scale a part by 1.02 to make up for shrinkage of the material. Scale one direction only (X 1.05, Y 1, Z 1) to
make a part longer without touching its holes. Messages: "Select the bodies to scale."

**Limits.** A step saved by an older version has one factor and scales about the coordinate origin, and still gives the same
shape.

## Construct

### Construction Plane

![The Construction Plane dialog with an offset from the YZ plane](images/plane-dialog.png)

**Purpose.** A plane you can sketch on or mirror about, where no face exists.

**Start it.** Create/Edit menu, Construct, Construction Plane (`Ctrl+Alt+P`). It always works.

**Fields.** Type: Offset from a plane (Plane, and Distance along its normal, negative goes the other way), Angle to a plane
(Plane, Axis that the plane turns about, Angle), or Through three points (First, Second and Third point: switch Select on and
click a corner of a body, or choose the origin).

**Messages.** "Select the plane or flat face to start from.", "Select the point."

### Construction Axis

![The Construction Axis dialog with two points](images/axis-dialog.png)

**Purpose.** An axis for Revolve, Pattern, Draft or Move.

**Start it.** Create/Edit menu, Construct, Construction Axis (`Ctrl+Alt+A`). It always works.

**Fields.** Type: Through two points (First and Second point) or Along an edge (Edge: switch Select on and click a straight edge).

**Messages.** "Select a straight edge.", "Select the point."

## Document tools

### Parameters

![The Parameters dialog](images/parameters-dialog.png)

**Purpose.** A parameter is a named value, such as `width = 40 mm`. Use its name in any number field and the model follows
when you change the parameter.

**Start it.** The calculator button in the header bar, or `Ctrl+Alt+R`.

**The dialog.** One row per parameter with Name, Expression, Value (calculated, in the unit of the row), Unit (mm, cm, m, in,
ft, deg, rad or none) and Comment, and a remove button. Add Parameter adds a row. Apply stores the changes as one undo step
("Edit parameters"); it is enabled only when every row is valid and something changed. Cancel throws the changes away.

**Names and expressions.** A name uses letters, digits and `_`, does not start with a digit, has at most 64 characters, and
is not `pi`, a unit or a function name ("'x' is not a valid name: letters, digits and '_', not starting with a digit, not a
unit or function."). Names are unique. An expression may use the other parameters; a cycle, an unknown name or a wrong unit is
shown under the row at once.

**Limits.** At most 5000 parameters, expressions up to 1024 characters. A parameter that a step or another parameter uses
cannot be renamed (the message names the user). You may remove a used parameter: the steps that use it fail until you fix
them, and undo brings it back. "Cannot apply the parameters" is shown when the final list is refused.

### Measure

![The measure card on an example part](images/measure-card.png)

**Purpose.** Shows distances, angles, sizes and radii of what you select.

**Start it.** The ruler button in the header bar, View menu, Tools, Measure, `Ctrl+M`, or `M` while the 3D view has the focus.
It only reads the selection, picking works as always. `Esc`, the close button on the card or the toggle ends it.

**The card** (top left of the 3D view, updated live; the copy button or `Ctrl+C` copies it):

| Selection | The card shows |
|---|---|
| one point, edge or face | position, length (edge), area (face), radius and diameter of a circle, arc or cylinder, bounding box |
| a sketch corner, curve or region | the position of a corner, the length or radius of a curve, the area and perimeter of a region (for a 40 x 20 mm rectangle: 800 mm², 120 mm) |
| two things | distance with the offsets along X, Y and Z, angle, radii, bounding box of both |
| more | radii and the bounding box of all |

A distance is exact (for example `5 mm`) between flat faces, straight edges and points, shows `≈` when a curved thing is
involved (off by at most the mesh deviation) and `at least` when only bounding boxes could be compared. Between two solid
bodies it is the exact distance. The angle between two flat faces is the angle of the material (90 for the sides of a box,
0 for parallel faces that look away from each other, 180 for a flat continuation), with the plain angle between the normals on a
second line. Cones, spheres and tori show no radius. A pair of very large parts (over 20 million triangle pairs) falls
back to bounding boxes.

**Printing.** Check wall thickness (distance between two faces), hole diameters and the overall size before you export.

### Browser

![The browser](images/browser.png)

**Purpose.** The list of the document: Bodies, Sketches, Construction (planes and axes) and Parameters. Empty groups are
left out; a header collapses its group. With nothing in the document the Browser says "No Bodies Yet".

**Start it.** The Browser button (left end of the header bar) or `F9`. The Properties panel is `Shift+F9`.

**What you can do.** Click a row to select it: a body row selects the body in the 3D view, and the Properties panel on the
right describes it (kind, volume, surface area, size and corners in mm, the step that made it); selecting faces, edges or
points in the 3D view describes them (area, length, radius, position). The eye shows or hides a body, a sketch or a
construction plane or axis (hiding a body hides it from "All visible bodies" in the export too). Rename with a double
click (on a sketch row a double click opens the sketch instead), `F2` or `Enter`; the entry checks the name as you
type (empty, padded, too long or duplicate names are refused with the reason). Right click for Edit Sketch (or Edit
Feature), Rename, Show Only, Show All, Suppress, Unsuppress, Group, Move to Group, Ungroup and Delete. Delete (or the key
`Delete`) asks first and names the steps that depend on the item and will be flagged. Suppress turns a step off without deleting it. A row can
carry a badge: an error (with the message), stale, suppressed, or "not built". Double-click a sketch row, or choose
Edit Sketch, to edit the sketch.

**Groups.** Bodies and sketches can be collected in named groups to keep a bigger model tidy. A group holds either bodies
or sketches, and groups nest to any depth inside the Bodies and Sketches sections.

![The browser with the group Housing, which holds the group Mounting parts with both bodies](images/browser-groups.png)

- Make a group: pick rows and press the New group button at the top of the browser, choose Group in the right-click menu
  (`Ctrl+G`), or drag items and groups onto a group (or out of one). Move to Group in the menu does the same without the
  mouse. Dropping a body into a group of sketches, or the other way round, is refused with a note.
- A group has a free name (duplicates are allowed). Rename it like any row: double click, `F2` or `Enter`.
- The eye, selecting and the arrow that collapses or expands a group apply to everything inside it, nested groups included.
- **A group in an operation.** When you select a group of bodies, every dialog with a Bodies field takes all its bodies,
  nested ones included, as if you had picked them one by one: Move / Copy, Scale (about the common centre), Mirror,
  Pattern, Combine, Fillet, Shell and the others. Bodies of the group that are hidden are included too, and stay hidden.
  Sketches in a group are not affected by this.
- Ungroup (right-click menu) and deleting a group move its contents to the group above, or to the section; they are never
  deleted with it. Delete on an item deletes only that item.
- A body made by a feature joins the group of the body it came from. A Combine result lands in the group of the target
  body.
- Groups are saved in the project file and come back as saved. They only organise the list: the timeline, the geometry and
  every export are the same with and without groups, and the groups themselves are not exported.

### Timeline

![The timeline of an example part](images/timeline.png)

**Purpose.** The list of every step of the model in order, along the bottom: sketches, features, constructions. It is the
history of the part and the way to change it.

**What you see.** One chip per step with an icon and its name. Selected chips are tinted, suppressed steps are struck
through, a failed step has a red frame, a warning icon and its message (the tooltip has the whole text, "Failed: ..."). At the
right end it shows "Rebuilding step 3 of 7" with a Cancel button while the model is rebuilt; after Cancel it says "Rebuild
cancelled: the model is out of date" and offers Retry.

**What you can do.**

- Double-click a chip or press `Enter` to edit the step in its dialog (a step without a dialog opens the rename dialog).
- `F2` renames, `Delete` deletes (with the same question as the Browser).
- Right click, the Menu key or `Shift+F10` opens the menu: Edit, Rename, Suppress or Unsuppress, Roll Back to Here, Roll
  Forward to End, Move Earlier, Move Later, Delete.
- Drag the bar between the chips to roll the model back to an earlier step; steps after it are dimmed and new steps are
  inserted after the bar. Drag it to the end to roll forward.
- Drag a chip onto another to change the order, or press `Alt+Left` and `Alt+Right`. A frame shows whether the move is allowed;
  a refused move says why (a step cannot move before something it depends on).

Every timeline action is one undo step.

### Export

![The export dialog](images/export-dialog.png)

**Purpose.** Writes bodies to a file for printing or other programs.

**Start it.** Main Menu, Export, or `Ctrl+E`. Details are in [Files and export](files-and-export.md#export).

**Fields.** Format (STL (binary), 3MF, STEP); Bodies (Selected bodies, or All visible bodies; the first is the
default when something is selected); for the mesh formats Mesh quality: Coarse, Normal or Fine (the maximum deviation in mm
and the angle are shown) or Custom with Deviation (mm) and Angle (degrees). The unit is always mm. Export is possible only
while at least one body is chosen and the numbers are usable.

**Messages.** "No body is selected. Select a body, or export all visible bodies.", "No body is shown. Show a body to export
it.", "The model is being rebuilt. Wait until it is finished, then export.", "Another export or import is still under way",
"The export was not done: The file is the open project. Choose another name, so the project is not overwritten.", and the
question "Export with warnings?" with Export Anyway.

### Import

![The import dialog](images/import-dialog.png)

**Purpose.** Brings a STEP file in as solid bodies, or an STL or 3MF file in as mesh bodies.

**Start it.** Main Menu, Import, or `Ctrl+I`. Details are in [Files and export](files-and-export.md#import).

**Fields.** The dialog shows the Format found (by content, not by extension), the Unit of the file (mm, cm, m or in; not for
3MF, which declares its own), the Detected size in mm, one line per body and any warnings. Changing the unit changes the
size at once. Import adds the bodies as one undo step.

**Limits.** Mesh bodies can be measured, moved, scaled and exported, but not filleted or shelled. See
[Troubleshooting](troubleshooting.md#a-file-cannot-be-opened-or-imported).
