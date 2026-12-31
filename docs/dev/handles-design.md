# On-canvas handles (FR-26, T-118): design

Status: base built and proven with the Extrude distance arrow; the other operations (T-119 to T-122) wait for approval.
Code: `viewport/handles.rs` (pure), `viewport/handle_view.rs`, `viewport/handle_paint.rs`, `forms/handles.rs`,
`StepEditor::handles`, `controls.rs`, `forms/widgets.rs`. Tests: `viewport/handles.rs`, `forms/handles.rs`,
`forms/tests_handles.rs`; real drags: `smoke_flow_handles.rs`.

## Handle model

A handle is one-dimensional and has two shapes (`HandleShape`):

- `Arrow { origin, direction }`: a signed distance along a line. The grip sits at `origin + direction * value` (mm).
- `Ring { center, axis }`: an angle about an axis (radians); the grip sits on the ring at that angle.

A `HandleModel` is `{ id, shape, unit (Length | Angle), value (world units), locked: Option<String> }`. `id` names the
handle within the dialog (`"distance"`), `locked` is the tooltip text when the handle cannot be dragged. Hover and drag
state live in the viewport, not in the model (they belong to the pointer).

Where the value sits: the editor declares a `HandleSpec { id, field, kind (Length | Angle), shape, factor }`.
`world value = field value (mm or rad) * factor`. The factor carries what the dialog does around the field: negative
for Flip, one half when the field is the whole extent and the arrow sits at half of it (Symmetric). Mover and Rotate
(T-121) will use factor 1, Scale a ratio field with its own mapping (see open questions).

## Where it is drawn: its own cairo layer, not `tools/paint.rs` and not the GL pass

- `tools/paint.rs` draws the overlay items of the *active tool* on the tools UI canvas, and that canvas is only redrawn
  when its items or the camera pose change. Handles are not tool items: they belong to the dialog, they change on hover
  and during a drag, and they are interactive. Putting them there would tie them to `ToolsUi` and its item lists.
- The GL passes (`gl/passes.rs`, as used for the origin hover highlight) are depth tested against the model by the
  renderer and need a shader and a vertex path for thick arrows; a handle inside a body would vanish.
- Chosen: a `gtk::DrawingArea` owned by the viewport and added to its `gtk::Overlay` at construction (`HandleState`,
  `can_target = false`, hidden while there is no handle). Cairo draws solid polygons, constant in pixels, over the model
  without a depth test. The closest precedent for the *interaction* is `origin_pick.rs` / `origin.rs`: a handler object
  set by the dialog (here `HandleHost`), a pure hit test next to a viewport side, hover state with cursor and tooltip,
  and `Rc::ptr_eq` when a dialog takes its host back so an old dialog cannot clear the new one's.
- Constant screen size: arrows are `ARROW_LENGTH` (46 px) long with an 18 px head; the ring has a radius of
  `RING_RADIUS` (54 px) in pixels. The world size comes from the camera (`pixel_size` at the handle's depth, perspective
  or orthographic) so the ring is a true circle about the axis seen in perspective. Colours: selection colour, hover
  colour when lit, grey when locked, a background-coloured outline so it reads on every surface.
- Redrawn when the dialog notifies (`FormPanel::update` calls `Viewport::handles_changed`, which asks the host again),
  when hover or drag change, and when the camera pose changes (a tick callback on the canvas, only while visible).

## Hit test before the pick, hover, cursor

- `handles::hit` takes the nearest handle within `HIT_RADIUS` (9 px) of its shaft (arrow) or its line (ring); the middle
  of a ring is not a hit. Handles about equally near are told apart by the one whose nearest point is nearer its tip
  (the three Move arrows start at one point and point apart), then by the editor's order.
- Pointer motion without a button (`attach_motion`): `update_handle_hover` hit-tests at once (no 50 ms hover delay: it is
  cheap and has to feel direct). A hover sets the cursor (`grab`, `not-allowed` for a locked one), shows the locked
  tooltip, clears the item and origin hover, and `hover_at` (the delayed pick) stays away while the pointer is on a
  handle. Leaving restores the cursor.
- Press (`controls.rs` `target_of`): the left button asks the handle first, before the view cube, the camera drag and
  the click pick. Grabbed: `DragTarget::Handle`. On a locked or end-on handle: `DragTarget::None`, the press is swallowed
  (no orbit, no pick). Nothing: the old code path, unchanged. A click without movement on a handle does nothing (it
  neither picks nor clears the selection); a click elsewhere picks as before (FR-17).
- Behind the camera: `place` returns `None`, the handle is neither drawn nor hit. Inside a body: handles are drawn
  without a depth test and are hit before the pick, so a body never hides them. A line seen (nearly) end-on has no
  direction on the screen: the arrow is drawn pointing up, is hit, and a press on it is swallowed (not dragged).
- Interaction with the origin picks (FR-27): the handle test runs first; a pointer on a handle shows no origin hover and
  the click is not handed to the origin handler. Where a handle and an origin axis overlap, the handle wins; the axis is
  still pickable a few pixels away. Same for picks (FR-17).

## Drag capture and the camera

The drag gesture of `controls.rs` already owns the left button. `drag_begin` decides a `DragTarget`; `Handle` makes
`drag_update` call `Viewport::handle_drag(at, ctrl)` and never `drag_camera`, never `user_moved`, never touches the
selection. `drag_end` and `connect_cancel` call `handle_release` (the sequence cancelled by the compositor also ends the
drag). The view cube, scrolling and other buttons are unchanged, so the camera keeps its pose (FR-19).

## From the drag to the field

1. At the press the viewport keeps the handle's screen geometry and its value (`Drag`). The mapping from pointer to
   value is measured against that geometry, not against the arrow that follows the value while the drag runs.
2. Arrow: `drag_distance` = start + projection of the pointer movement on the line's direction on the screen, divided by
   the pixels per world unit along that line. Ring: `ring_step` adds up the signed angle the pointer sweeps about the
   ring centre per motion step (never more than half a turn per step, so going round adds up); the sign follows whether
   the axis points at the viewer.
3. Snapping: `snap(value, snap_step(unit, grid precision, fine))`. The step is the grid precision of the settings
   (`sketching::grid::precision()`, FR-12) for a length and 1 degree for an angle; Ctrl is a tenth of that.
4. `HandleHost::set_value(id, world)`; `FormHandles` calls `FormSession::set_handle_value`, which recomputes the specs
   from the current values, finds the spec by id, requires that the field's text is one plain number, divides by the
   factor and writes `shown(kind, number)` (`12.5 mm`, `45 deg`) with the normal `set_text`. From there the existing
   path runs: `revision` increments, the debounced preview is scheduled, the observers are notified, the entry row
   shows the text (`update_entry.set_text`), `FormPanel::update` asks the host again and the arrow moves to its snapped
   place. A drag therefore does exactly what typing does; the preview is not queued up because the controller already
   supersedes pending rebuilds.
5. Typing in the field: the same notify makes `handles_changed` ask `handle_models` again, which evaluates the field
   text (`check_expression`). The handle follows what is typed. A text without a value (empty, wrong) has no handle
   until it has one again.
6. The written unit is the field's own (mm, deg); a value typed as `1 in` becomes `25.4 mm` after a drag.
7. Formula guard: `is_plain_number` is true for one number with an optional unit and optional minus
   (`12`, `-3.5 mm`, `30 deg`), false for a parameter name, a sum, a call, or anything else. A field that is not plain
   gives a handle at its evaluated value with `locked = Some(...)` (tooltip: "This value is a parameter or a formula.
   Change it in the field; a handle only sets plain numbers."). It is drawn grey with a `not-allowed` cursor and cannot
   be dragged. The guard is checked again in `set_handle_value`, so a field that became a formula between the press and
   a step is never overwritten.
8. OK, Cancel, Escape: untouched. The host is a view of the form; closing the dialog calls `dispose`, which clears the
   host (only if it is still this dialog's). A rebuild or a document change does not matter: the handle is recomputed
   from the form's values and the preview model on every notify.

## Review changes (after e5f6cd4)

- The drag mapping is exact: at the press the viewport keeps the camera; the value is the press-time value plus how far the
  point of the 3D line that lies closest to the pointer's ray has moved along the line (`handles::line_parameter`,
  `drag_along`). It is right in perspective and orthographic views and for lines that point strongly at the eye, and the
  grip stays under the pointer. A line parallel to the ray (end-on) has no such point: the press is swallowed. A ring is
  still measured by the angle the pointer sweeps about the ring's centre.
- While a handle is dragged, the scroll wheel, the touchpad scroll and pinch do not move the camera
  (`handle_view::camera_may_move`).
- Escape during a drag cancels the grab: the field gets the text it had at the press, and the selection is not cleared. A
  cancelled sequence (focus lost, the compositor took the pointer) does the same (decision: restore, so that a lost drag
  never leaves a half-made value behind). Releasing the button keeps the value.
- Installing a new host (a second dialog opens during a drag) ends the old drag, restores its field and clears the hover.
- The press is not given to a handle under the view cube, like the hover.
- The cursor is reset only when the handle code set it.
- A drag writes the field's own default unit (`mm`, `deg`, a plain number for a factor), also when the field was typed in
  another unit (`1 in` becomes `25.4 mm`). The state lives in `viewport/handle_core.rs` (pure, tested).

## How an editor declares handles (the API for T-120 to T-122)

```rust
// forms/editor.rs, default: no handles
fn handles(&self, values: &FormValues, document: &Document, preview: Option<(&Model, StepId)>) -> Vec<HandleSpec>;

// forms/handles.rs
HandleSpec::arrow(id, field, (origin, direction), factor)   // length field, grip at origin + direction * value
HandleSpec::ring(id, field, (center, axis), factor)          // angle field
```

Extrude (done, as the proof):

```rust
fn handles(&self, values: &FormValues, document: &Document, preview: Option<(&Model, StepId)>) -> Vec<HandleSpec> {
  // only for the Distance extent; the profile centre and the sketch normal come from the same helper as the overlay arrow
  vec![HandleSpec::arrow(DISTANCE, DISTANCE, (centre, normal), if flip { -1.0 } else { 1.0 } * if symmetric { 0.5 } else { 1.0 })]
}
```

How the other operations map (T-120 to T-122):

| Operation | Handles | Notes |
|---|---|---|
| Extrude, Cut | one arrow, profile centre, sketch normal | done; negative distance when dragged through zero |
| Offset plane | one arrow on the base plane's normal | base plane from the origin ref or the preview model (`plane_of`); the arrow sits at the base plane's origin |
| Revolve | one ring about the axis | angle field; axis from the chosen reference |
| Move | three arrows X, Y, Z at the common centre (bodies or group) | three specs, fields X, Y, Z, each factor 1 |
| Rotate | one ring about the chosen axis | the angle field |
| Scale | arrow(s) from the fixed point | needs a ratio mapping (see open questions) |
| Fillet, Chamfer, Shell | one arrow at the picked edge or face | direction: the face normal, or the bisector at the edge |
| Hole depth | one arrow along the hole axis | |
| Linear pattern | one arrow along the pattern direction | factor 1 on the spacing |

Several handles per dialog work already: `hit` picks one, each drag writes only its own field (AC-26.3).

## Built operations (T-120 to T-122)

`StepEditor::handles(values, document, &HandleContext)`; the context has the preview model, the model that was on screen when
the dialog opened (`FormSession::set_base_model`, set by `FeatureTool::activate`) and a cache for the bodies' bounding
box (the kernel may be busy with the preview; the handle must not flicker). Helpers: `forms/handle_geometry.rs`.

| Operation | Handle | Where, and the field |
|---|---|---|
| Extrude, Cut | arrow | profile centre, sketch normal, `distance` (factor: Flip -1, Symmetric 0.5); Cut is the Extrude dialog |
| Revolve | ring | about the axis, at the axis point nearest the profile, `angle`; none for a full turn |
| Offset plane | arrow | origin and normal of the base plane (origin plane, construction plane or face hint), `distance` |
| Move | arrows X, Y, Z | centre of the common bounding box of the bodies (base model), fields `x`, `y`, `z`, each on its own |
| Rotate | ring | about the chosen axis at the point nearest that centre, `angle` (when Rotate is on and the axis resolves) |
| Scale | arrow(s) | from the fixed point; uniform: towards the far corner of the box, reference = distance to it; else one arrow per axis with the extent along it. `HandleSpec::factor` multiplies the reference into the factor, so factor 1 is where the far corner is now; the drag writes hundredths |
| Fillet, Chamfer | arrow | at the first picked edge, across it, `size` |
| Shell | arrow | at the first open face, into the body, `thickness` |
| Hole | arrow | at the middle of the face (offsets are not followed), into the body, `depth` (none for through all) |
| Linear pattern | arrows | along each direction axis at the bodies' centre, `spacing_a` and `spacing_b` (second direction) |

Mirror and Combine have none. Values are clamped to the field's own range after snapping (a factor stays at 0.001 or above, a size, depth or thickness at its minimum; an Extrude distance may go negative). The Scale reference runs to the corner of the box farthest from the fixed point. When an existing step is edited, the base model is the model as built just before that step (`forms/before.rs`): the form's own document cut at the nearest earlier step that is not suppressed (and not later than the rollback marker) by setting the rollback marker on a copy, rebuilt once on an engine fork when the dialog opens (the cached steps are reused, nothing is rebuilt per mouse move). The arrows wait until it arrives; they stand at the bodies the step works on. The form's document does not change while the dialog is open, so the model cannot go stale. When nothing is before the step (it is the first one, or every earlier step is suppressed) or an earlier step fails, there is no base model and no arrow. Known limits: a
pattern or move whose bodies are not yet in the base model has no arrow; edge and face handles need the hint of the
reference; an axis that is an edge only has its hint (its place when it was picked).

## Tests

- Pure (`viewport/handles.rs`): placement at constant length and scale, behind the camera, end-on, foreshortening, drag
  distance (forward, through zero, across the line, up the screen), ring angle (sign, wrap, no motion), hit radius and
  priorities (nearest, tip side, not the ring's middle), snapping and Ctrl fine steps.
- Form (`forms/handles.rs`, `forms/tests_handles.rs`): `is_plain_number`, text for a value, locked and free models, the
  Extrude arrow's place on the profile normal, Flip and Symmetric factors, a drag writing the field and the preview
  volume following, typing moving the handle, negative distance through zero, formulas never overwritten, extent
  changes, a drag from the pointer through snapping into the committed step.
- Real input (`smoke_flow_handles.rs`, in the `flow` part): hover on the arrow, a real left drag, field and preview, camera
  and selection unchanged; a formula locks the arrow.

## Open questions for the Technical Lead

1. Scale: the field is a factor (a ratio), the handle a distance on a line from the fixed point. Proposal: the arrow's
   length from the fixed point is `factor * reference length` (the body's bounding box size along the line), so the drag
   sets the factor; `HandleSpec` gets an optional `reference` that multiplies into `factor`. Needs the model's extent in
   `handles()` (available through the preview/document).
2. Angle snapping is 1 degree (fine 0.1 degree), not tied to the grid precision (a length). OK?
3. A drag rewrites `1 in` as `25.4 mm`. Alternative: keep the unit the owner typed. Not done: it needs a unit-aware
   formatter; the field already shows the evaluated value in mm.
4. Arrows do not flip when the value goes negative (the arrow keeps pointing along the declared direction and the dashed
   guide line shows the side). Fusion 360 does the same.
5. While a dialog waits for a pick of a reference (`Select` on) the handles stay visible and draggable; they sit before
   the pick, so a click on one never picks. Should they be hidden while a reference field asks, to keep the screen calm?
