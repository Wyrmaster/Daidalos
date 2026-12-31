# Keyboard shortcuts

The same shortcuts are listed inside the application: Main Menu, Keyboard Shortcuts (`Ctrl+?`). The tables on this page are
checked against the default shortcuts of the application. If you changed a shortcut, the application shows your keys in
tooltips and menus (see [Changing a shortcut](#changing-a-shortcut)). Hover over any button in the header bar
to see its name and shortcut. The application shortcuts carry `Ctrl` or `Alt`, except the function keys (`F1`, `F9`, `Shift+F9`); plain letter keys
work only while the 3D view has the focus, so typing into a field never moves the camera. The application writes the
modifiers in menus and tooltips in its own order (for example `Shift+Ctrl+X`); this manual writes `Ctrl+Shift+X`, the
same keys.

## Changing a shortcut

The tables on this page show the keys of a fresh installation. Every shortcut except the fixed ones can be changed: Main
Menu, Settings, Keyboard shortcuts (`Ctrl+,`, then the row Keyboard shortcuts). The page lists the application, view and
tool shortcuts, the keys of the 3D view, the sketch letters, the sketch constraint keys (`Shift` and a letter) and the keys of the browser, each with its action and keys.

- Click a row, then press the new keys. `Esc` stops without a change; pressing only `Ctrl`, `Shift` or `Alt` is ignored.
- A key that another action already has is refused, and the message names that action. Nothing changes, so first change
  or clear the other one.
- The buttons at the end of a row clear the shortcut (the action stays in its menu and button) and give it its default
  back. Reset all gives every shortcut its default. An action with two default keys (Zoom to Selection: Numpad . and
  Shift+Home) has only the one new key after you change it; reset gives both back. Dead keys and compose keys cannot be
  used.
- A change applies at once and is remembered. Tooltips, menus, the shortcuts window (Main Menu, Keyboard Shortcuts) and
  the tips of the sketch tools show the keys in force.
- Window-wide shortcuts need `Ctrl` or `Alt`, except function keys, so typing into a field never starts a tool. A sketch
  letter is one plain letter, `A` to `Z`; a sketch constraint key is `Shift` and one letter. `Esc`, `Enter`, `Tab`, `Backspace`, `Ctrl+C`, `Ctrl+V`, `Ctrl+X`, `Ctrl+A` and
  the keys of the timeline are fixed and not offered.

## Application shortcuts

| Action | Shortcut |
|---|---|
| Quit | Ctrl+Q |
| New | Ctrl+N |
| Open | Ctrl+O |
| Save | Ctrl+S |
| Save As | Ctrl+Shift+S |
| Import | Ctrl+I |
| Export | Ctrl+E |
| Browser | F9 |
| Properties | Shift+F9 |
| Undo | Ctrl+Z |
| Redo | Ctrl+Shift+Z |
| Parameters | Ctrl+Alt+R |
| Measure | Ctrl+M |
| Settings | Ctrl+, |
| Keyboard Shortcuts | Ctrl+? |
| Help | F1 |
| Zoom to Fit | Ctrl+Home |
| Zoom to Selection | Ctrl+Shift+Home |
| Front | Alt+1 |
| Back | Alt+2 |
| Right | Alt+3 |
| Left | Alt+4 |
| Top | Alt+5 |
| Bottom | Alt+6 |
| Isometric | Alt+7 |
| Perspective / Orthographic | Alt+8 |
| Trackball Orbit | Alt+9 |
| Grid | Alt+G |
| New Sketch | Ctrl+Alt+S |
| Extrude | Ctrl+Shift+X |
| Revolve | Ctrl+Shift+R |
| Sweep | Ctrl+Shift+W |
| Loft | Ctrl+Shift+L |
| Combine | Ctrl+Shift+B |
| Fillet | Ctrl+Shift+F |
| Chamfer | Ctrl+Shift+H |
| Shell | Ctrl+Shift+T |
| Hole | Ctrl+Alt+H |
| Draft | Ctrl+Shift+D |
| Mirror | Ctrl+Shift+M |
| Pattern | Ctrl+Shift+P |
| Move / Copy | Ctrl+Alt+M |
| Scale | Ctrl+Alt+C |
| Construction Plane | Ctrl+Alt+P |
| Construction Axis | Ctrl+Alt+A |

## Keys in the 3D view

These keys work while the 3D view has the focus.

| Action | Keys in the 3D view |
|---|---|
| Zoom to Fit | Home |
| Zoom to Selection | Numpad ., Shift+Home |
| Front | Numpad 1 |
| Back | Ctrl+Numpad 1 |
| Right | Numpad 3 |
| Left | Ctrl+Numpad 3 |
| Top | Numpad 7 |
| Bottom | Ctrl+Numpad 7 |
| Isometric | Numpad 0 |
| Perspective / Orthographic | Numpad 5 |
| Measure | M |

## Mouse, touchpad and touch in the 3D view

| Input | Action |
|---|---|
| Left or middle drag | Orbit (the turntable keeps Z up and cannot flip over the poles) |
| `Shift` + left or middle drag, right drag | Pan |
| `Ctrl` + left or middle drag | Zoom |
| Mouse wheel | Zoom towards the pointer |
| Touchpad two-finger scroll | Orbit; with `Shift` pan; with `Ctrl` zoom |
| Pinch | Zoom towards the fingers |
| Left drag on an arrow or ring of an open dialog | Change its field (see [Handles](on-canvas-handles.md)); `Ctrl` while dragging gives fine steps; the camera does not move |
| Click on the view cube (face, edge or corner) | Turn to that view |
| Click | Select the item under the pointer; on empty space: clear the selection |
| `Ctrl` + click | Toggle the item in the selection |
| `Shift` + click | Add the item to the selection |
| Double click, `Ctrl+Shift` + click, `Alt` + click | Select the whole body (some desktops use `Alt` + click to move windows) |
| `Esc` | Clear the selection |
| `Ctrl+A` | Select all visible bodies |

A click moves at most 4 pixels; more than that is a drag. The pick filter (View menu, section Select) decides what a click
picks: Smart (a corner or an edge near the pointer, otherwise the face), Faces, Edges, Vertices, Bodies or Profiles.
While a feature dialog waits for a pick (Fillet, Extrude, Mirror and the others), a click fills the field that fits the item,
`Ctrl` + click adds or removes an item, and a click on empty space leaves the field as it is. Such a dialog with a field for
several items also toggles the item on a plain click, so the double click for a whole body is not available there. See
[Picking](tool-reference.md#how-the-tools-work).

While a tool is active in a sketch the left button belongs to the sketch: the middle and the right button still move the
camera.

## Sketch mode

These keys work in sketch mode while the 3D view has the focus and no number is being typed.

| Key | Action |
|---|---|
| `L` | Line |
| `R` | Rectangle |
| `C` | Circle |
| `A` | 3-Point Arc |
| `E` | Ellipse |
| `G` | Polygon |
| `P` | Point |
| `S` | Spline |
| `X` | Switch construction geometry on or off |
| `D` | Dimension |
| `T` | Trim |
| `W` | Extend |
| `O` | Offset |
| `I` | Mirror |
| `F` | Fillet (sketch corner) |
| `J` | Project |
| `Shift+C` | Coincident |
| `Shift+H` | Horizontal |
| `Shift+V` | Vertical |
| `Shift+P` | Parallel |
| `Shift+N` | Perpendicular |
| `Shift+T` | Tangent |
| `Shift+E` | Equal |
| `Shift+O` | Concentric |
| `Shift+M` | Midpoint |
| `Shift+S` | Symmetric |
| `Shift+F` | Fix |
| `Ctrl+Alt+K` | Show or hide the constraint symbols |
| `Enter` | Accept what is being drawn or typed; with nothing in progress, finish the sketch |
| `Esc` | Clear typed text, then go one step back, then leave the tool, then clear the selection, then (a second time) finish the sketch |
| `Delete` | Delete the selection and what depends on it (one undo step) |
| `Alt` held | Switch snapping off while the pointer moves |
| `Tab`, `Shift+Tab` | Next and previous text box of the sizes (also for a selected circle, line or rectangle) |
| `Backspace` | Edit the typed value |
| `Ctrl+Z`, `Ctrl+Shift+Z` | Undo and redo every finished piece |

Inside a tool: `+` and `-` change the number of sides of a polygon, `I` switches between inscribed and circumscribed,
`K` switches a spline between fit points and control points, `C` switches the constraints that Offset, Mirror and the sketch
Fillet add. Digits, `.`, `-` and `(` start a typed value (length, angle, radius, diameter, width, height). A right click or a double
click ends a line chain or a spline.

## Dialogs, lists and windows

| Where | Key | Action |
|---|---|---|
| Feature dialogs | `Enter` | OK (when every field is valid) |
| Feature dialogs | `Esc` | Cancel |
| Measure | `M` (3D view) or `Ctrl+M` | Measure on or off |
| Measure | `Esc` | End measuring |
| Measure | `Ctrl+C` | Copy the card |
| Browser | `F2` or `Enter` | Rename the selected row |
| Browser | `Delete` | Delete the selected row (asks first) |
| Browser | `Ctrl+G` | Group the selected rows |
| Browser | `Enter` on a group header | Open or close the group |
| 3D view | Menu key or `Shift+F10` | Open the context menu (Join, Cut, Intersect with two or more bodies selected) |
| Timeline | `Enter` | Edit the selected step |
| Timeline | `F2` | Rename the step |
| Timeline | `Delete` | Delete the step (asks first) |
| Timeline | `Alt+Left`, `Alt+Right` | Move the step earlier or later |
| Timeline | Menu key or `Shift+F10` | Open the step menu |
| Manual | `Alt+Left`, `Alt+Right` | Back and forward |
| Manual | `F1` | Open the manual |
