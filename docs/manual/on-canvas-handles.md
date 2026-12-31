# Handles in the 3D view

Many dialogs show arrows or a ring in the 3D view while they are open. You can drag one instead of typing a number. The
preview follows the drag, and the field in the dialog shows the value. The same page explains how to click the origin axes
and planes of the model for the dialog fields that ask for them.

## Dragging a handle

![The Move dialog with three arrows at the block, one for each direction](images/handles-move.png)

- **Arrows and rings.** An arrow changes one distance along one line. A ring changes one angle about one axis. Every handle
  changes exactly one field, so one drag changes one value.
- **Both ways.** Dragging writes the field, and typing in the field moves the handle. OK, Cancel and `Esc` work as always:
  `Esc` during a drag puts the field back to what it was before the drag.
- **Snapping.** A distance snaps to the grid precision of the [Settings](tool-reference.md#grid-snap-and-the-settings-window)
  window, an angle to whole degrees. Hold `Ctrl` while dragging for fine steps (a tenth of that).
- **Units.** A drag writes the unit of the field (`mm`, `deg`); a value typed as `1 in` reads `25.4 mm` after a drag.
- **The camera stays.** Showing or dragging a handle never moves the view. The handle has a constant size on the screen, is
  drawn over the model (a body never hides it), and lights up with a changed cursor when the pointer is within a few pixels
  of it. A click anywhere else picks as before, see [Picking](tool-reference.md#how-the-tools-work). A handle that lies
  behind the camera is not shown. One that points almost straight at you is drawn but cannot be dragged; turn the view or
  type the value.

## Which dialog has which handle

| Dialog | Handle |
|---|---|
| [Extrude](tool-reference.md#extrude) (also Cut) | One arrow along the normal of the profile, at its centre. Dragging through zero reverses the direction (a negative distance). Symmetric and two-sided stay options of the dialog. |
| [Revolve](tool-reference.md#revolve) | A ring for the angle. |
| [Construction Plane](tool-reference.md#construction-plane) | An arrow along the normal of the plane for the offset. |
| [Move / Copy](tool-reference.md#move--copy) | Three arrows, X, Y and Z, each dragged on its own and changing only its own field. With Rotate on, a ring about the chosen axis for the angle comes in addition to the three arrows. |
| [Scale](tool-reference.md#scale) | An arrow on a line from the fixed point for the factor; with Uniform off, three arrows, one per axis. |
| [Fillet](tool-reference.md#fillet), [Chamfer](tool-reference.md#chamfer), [Shell](tool-reference.md#shell) | An arrow at the picked edge or face for the radius, the distance or the thickness. |
| [Hole](tool-reference.md#hole) | An arrow for the depth. |
| [Pattern](tool-reference.md#pattern) | With a rectangular pattern, one arrow per direction, each for the spacing of its own direction (the second arrow appears when "second direction" is on). |

Mirror and Combine have no handle. For several bodies or a group of bodies, the arrows and rings of Move, Rotate and Scale
sit at their common centre.

![The Move dialog with a ring about the Z axis for the Rotate angle](images/handles-rotate.png)

## Fields with a parameter or a formula

A handle only sets plain numbers. When a field holds a parameter or a formula (for example `width / 2` or `10 mm + 20 mm`),
a drag would destroy it, so the handle is locked: it is shown in grey at the evaluated value, the cursor shows that it
cannot be dragged, and its tooltip says "This value is a parameter or a formula. Change it in the field; a handle only sets
plain numbers." Plain numbers in the other fields of the same dialog are dragged freely.

![The Move dialog with a formula in Move X: the X arrow is grey and locked, the Y and Z arrows are free](images/handles-locked.png)

## Editing an existing step

When you open a step from the timeline to edit it, the arrows of Move, Scale and the pattern stand at the bodies as they
were before that step, not at the result of the step, so they sit where the step starts.

## Picking the origin axes and planes

A dialog field that asks for an axis or a plane can take the X, Y and Z axes and the three origin planes of the model by
clicking them in the 3D view. The list in the field stays and works as before.

![The Mirror dialog waiting for its plane: the three origin planes are drawn and can be clicked](images/pick-origin-plane.png)

- **Axes.** The X, Y and Z lines of the origin are always drawn. They react to the pointer only while a field asks for an
  axis (for example the axis of Revolve, Rotate, Pattern, the pull direction of Draft or the axis of an angled construction
  plane): they light up under the pointer and a click fills the field. Straight edges and construction axes are picked as
  before.
- **Planes.** The three origin planes are drawn as squares only while a field asks for a plane (the Mirror plane, the
  neutral plane of Draft, the base plane of a construction plane, the plane of "To plane" in Extrude), and while a new sketch
  waits for its plane. They light up under the pointer and a click fills the field. Flat faces and construction planes are
  picked as before. In every other state the squares are hidden.
- **The nearest wins.** Where an axis or a square and a body lie under the pointer, the item nearest to the camera is
  picked: a flat face in front of a square is picked instead of the square, and a square in front of a body is picked
  instead of the body. A body that offers no matching edge or face picks nothing for such a field.
- **The line under the dialog** says what is wanted (for example "Pick a plane in the viewport."), and only matching items light up.
- Hiding or showing bodies in the browser, or a rebuild of the model, does not stop the axes and planes from being pickable
  while the field asks.
