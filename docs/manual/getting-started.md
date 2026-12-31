# Getting started

![The empty document](images/empty-document.png)

This tutorial takes about 15 minutes. You make a small printable plate, 40 mm long, 20 mm wide and 5 mm thick, with
rounded top edges, and export it as an STL file for your slicer. On the way you meet the main ideas of Daidalos: a
sketch with constraints, a feature that turns the sketch into a solid, a timeline of steps, and export.

## Before you start

Start Daidalos. It opens an empty document called "Untitled". The 3D view in the middle shows the three origin axes,
the grid and the view cube (the origin planes XY, XZ and YZ appear only when you start a sketch) in the top right corner. The Browser on the left lists bodies, sketches
and parameters (it says "No Bodies Yet" for now), the Properties panel on the right describes what you select, and the
timeline along the bottom will list every step you make.

The header bar has the buttons you need in this tutorial:

| Side | Buttons, in order | What they do |
|---|---|---|
| Left | Browser, New, Open, Recent Projects, Save, Undo, Redo | Browser panel toggle and the file and history actions |
| Right | Measure (ruler), Parameters (calculator) | The measure tool and the parameters dialog |
| Right | Create/Edit (plus sign) | The menu of every tool: Sketch, Solid, Modify, Transform, Construct |
| Right | View (eye), Properties, Main Menu | View options, Properties panel toggle, and the menu with Save As, Import, Export, Help and About |

If a step goes wrong, press `Ctrl+Z` to undo it. Every edit is one undo step. Hover over a button to see its name and
its shortcut. Press `F1` at any time to open this manual.

The model is always in millimetres. You can type other units in any number field (for example `2 cm` or `0.5 in`),
see [Units](files-and-export.md#units).

## Sketch the profile

![The Create/Edit menu with its sections Sketch, Solid, Modify, Transform and Construct](images/create-menu.png)

1. Open the Create/Edit menu (plus sign in the header bar) and choose New Sketch in the section Sketch. The shortcut is
   `Ctrl+Alt+S`. The menu in the picture writes the modifiers in the application's own order (`Shift+Ctrl+X`); this
   manual writes `Ctrl+Shift+X`, the same keys.
2. The three origin planes appear in the 3D view, and a column of buttons at the left edge. Click the XY plane in the
   view, or the XY button. While you move the pointer over the planes (and over flat faces of bodies) the one under it lights
   up and the line at the bottom of the view names it, for example "XY plane". The sketch is made on the XY plane, the rest
   of the model is dimmed and a grid is drawn. The view turns smoothly to look straight at the plane, and returns to your
   3D view when you finish the sketch.
3. The column now holds the sketch tools (hover over a button for its name and key). Click the Rectangle button, or
   press `R`.
4. Click once near the middle of the grid for the first corner. Move the pointer up and to the right of the first
   corner. Without clicking again, type `40`, press `Tab`, type `20` and press `Enter`. Instead of typing you can
   click the opposite corner.

![New Sketch asks for the plane with the buttons XY, XZ and YZ at the left edge of the 3D view](images/new-sketch.png)

The rectangle is made from four lines that share their corner points. Daidalos adds a Horizontal constraint to the two
long sides and a Vertical constraint to the two short sides, and because you typed the width and the height they became
dimensions of 40 mm and 20 mm. The line at the top of the 3D view tells you how much freedom is left: it should read
"2 degrees of freedom" (the rectangle can still slide around on the plane).

## Constrain the sketch

A constraint fixes a relation, a dimension fixes a size. A sketch whose shapes cannot move any more is "fully
constrained", and Daidalos shows it in green. Pin the rectangle in place:

1. Press `Esc` once to leave the Rectangle tool (the hint line at the bottom says "Pick a tool, or click to select and
   drag. Enter finishes the sketch.").
2. Click the lower left corner point of the rectangle to select it.
3. Press `Shift+F` (Fix), or open the constraints popover in the tool column (the button with the constraint icon) and
   choose Fix. The corner is locked where it is.

The status line at the top of the 3D view now reads "Fully constrained" and the lines turn green.

![A sketch with constraints (an example sketch, not the plate)](images/sketch-constraints.png)

The picture shows a different example sketch, so its sizes and its freedom count differ from yours. It shows constraint
symbols (H, V, lock), dimensions (the labels with mm) and the status line.
To change a size later, double-click its dimension label and type a new value, or use the Dimension tool: press `D`,
click a line, click an empty spot (the length is taken), click where the label should stand, type the value and press
`Enter`. A value can be an expression such as `width / 2`, see the Parameters tool in the
[Tool reference](tool-reference.md#parameters).

Finish the sketch with the blue Finish Sketch button at the bottom right of the 3D view, or press `Enter` with nothing
in progress. A step called "Sketch" appears in the timeline and in the Browser under Sketches.
While you draw, points snap to a grid; the Grid button in the sketch column switches that off and on, and the precision is
set in the Settings window (`Ctrl+,`), see [Grid snap](tool-reference.md#grid-snap-and-the-settings-window). A finished
sketch can be clicked in the 3D view, in the Browser or in the timeline: Extrude then takes it as its profile.

## Extrude the profile

1. Open the Create/Edit menu and choose Extrude in the section Solid (`Ctrl+Shift+X`). The dialog opens in the panel on the
   right.
2. The profile of your rectangle is already chosen in the Profile field (a sketch with exactly one closed region is
   picked for you). If it is not, click the Select button and click the shaded rectangle in the 3D view.
3. Leave Extent on Distance, type `5 mm` in the Distance field and leave Operation on New body. A preview of the solid
   is shown in the 3D view while you type.
4. Click OK (or press `Enter`). Esc or Cancel throws the dialog away.

![The Extrude dialog (an example part with a distance of 12 mm)](images/extrude-dialog.png)

The picture shows a different example part (a distance of 12 mm); yours has 5 mm.

A body appears in the Browser under Bodies and an "Extrude" step is added to the timeline. Drag with the left mouse
button to orbit the view, hold `Shift` while dragging to pan, and use the mouse wheel to zoom. Click a face of the view
cube to look at the part from that side.

## Round the edges with a fillet

1. Open the Create/Edit menu and choose Fillet in the section Modify (`Ctrl+Shift+F`).
2. In the Edges field click Select to switch picking on, then click the top face of the plate in the 3D view. A face
   adds all its edges, so the four edges of the top face are picked. Click an edge again to take it off.
3. Leave Tangent chain off and type `2 mm` in the Radius field. The preview shows the rounded edges.
4. Click OK.

![The Fillet dialog](images/fillet-dialog.png)

If the radius is too large for the part, the step fails: its chip in the timeline gets a red frame and a warning icon,
and the message is "the fillet failed: the radius may be too large for the selected edges". The viewport keeps showing
the last good state. Double-click the chip to edit the step and enter a smaller radius.

The timeline at the bottom now shows three chips: Sketch, Extrude and Fillet.

![The timeline of an example part with two steps](images/timeline.png)

The picture shows a different example part with two steps; yours has the three chips named above.

You can click a chip to select the step, double-click it to edit it (the same dialog opens again), and drag the bar at
the end of the timeline back to see the model as it was before a step. Everything after that bar is dimmed. Drag the bar
to the end to roll forward again.

## Check the size

The plate should measure 40 x 20 x 5 mm. Check it before you print:

1. Click the body's row in the Browser. The Properties panel on the right shows its volume, surface area and its size in
   mm.
2. To measure between two faces, press `M` with the 3D view in focus (or `Ctrl+M`, or click the ruler button in the
   header bar). Click the left end face of the plate and `Ctrl`-click the right end face. A card at the top left of the
   3D view shows the distance, 40 mm.

![The measure card on an example part](images/measure-card.png)

The picture shows a different example part, measured between two faces 14 mm apart; yours reads 40 mm.

Press `Esc` to close the measure card.

## Export an STL file

1. Save your work first with `Ctrl+S`. Daidalos asks for a name and adds the extension `.daidalos`.
2. Open the Main Menu (three lines, top right) and choose Export, or press `Ctrl+E`.
3. Choose the format STL (binary). In Bodies choose "Selected bodies" or "All visible bodies". Leave Mesh quality on
   Normal.
4. Click Export. In the file chooser type a name such as `plate.stl` and confirm.

![The export dialog](images/export-dialog.png)

A message at the bottom reads "Exported 1 body, N triangles, 40 × 20 × 5 mm, to plate.stl" (N is the number of
triangles). The size in the message is what your slicer should show when it opens the file; the unit of the STL
numbers is mm, set the same in the slicer if it asks. Before it writes, Daidalos checks that the mesh is closed. If it
finds problems it lists them in a question "Export with warnings?"; a closed solid like this plate normally exports
without one.

If you see "The model is being rebuilt. Wait until it is finished, then export.", wait a moment until the progress
indicator at the bottom disappears, then export again.

## Where to go next

- [Tool reference](tool-reference.md): every tool and dialog, with its fields and typical uses.
- [Files and export](files-and-export.md): save, open, recovery, import, 3MF and STEP export, printing tips.
- [Keyboard shortcuts](shortcuts.md): all shortcuts, including the keys of sketch mode.
- [Troubleshooting](troubleshooting.md): what to do when a step fails or a file will not open.

Try these next. Open Parameters (the calculator button), add a parameter `height` with the expression `5 mm`, and type
`height` into the Distance field of the Extrude step: the part follows when you change the parameter. Add holes with
the Hole tool, or hollow the plate out with Shell.
