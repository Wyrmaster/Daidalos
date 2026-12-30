# Axis and plane fields of the dialogs (FR-27, T-128)

Every dialog field of `RefKind::Axis` or `RefKind::Plane` in `crates/daidalos-app/src/forms/`, found by searching the
field descriptions (`ref_field(..., RefKind::Axis | RefKind::Plane, ...)` and `FieldKind::Reference { kind, .. }`). For
each of them the origin axes (axis fields) or the origin plane quads (plane fields) are pickable in the viewport while
the field asks (it is the first empty required field, or its "Select" toggle is on).

| Dialog (file) | Field id | Label | Kind | Shown when |
|---|---|---|---|---|
| Move and Rotate (`transform.rs`) | `AXIS` | Axis | axis | Rotate is on |
| Pattern (`pattern.rs`) | `DIRECTION_A` | Direction | axis | rectangular pattern |
| Pattern (`pattern.rs`) | `DIRECTION_B` | Second direction | axis | rectangular pattern with Second direction |
| Pattern (`pattern.rs`) | `AXIS` | Axis | axis | circular pattern |
| Revolve (`revolve.rs`) | `AXIS` | Axis | axis | always |
| Mirror (`mirror.rs`) | `PLANE` | Mirror plane | plane | always |
| Draft (`draft.rs`) | `PLANE` | Neutral plane | plane | always |
| Draft (`draft.rs`) | `PULL` | Pull direction | axis | always |
| Construction plane (`construct.rs`) | `BASE` | Plane | plane | Type is not Three points |
| Construction plane (`construct.rs`) | `AXIS` | Axis | axis | Type is Angled |
| Extrude and other extents (`extrude.rs`) | `TO_PLANE` | Plane | plane | Extent is To plane |
| New Sketch (`sketching/tool.rs`, FR-18) | (no field) | the plane of the sketch | plane | the sketch waits for its plane |

Re-checked on the tree merged with main (Scale only got numeric per-axis factors; no new axis or plane field).

All of them hold one reference (`multiple: false`). Not in the list: the Axis construction dialog (`AxisEditor`) takes
points or a straight edge, Scale has no axis, Sweep and Loft take paths and profiles.

How a pick becomes the value: `forms/capture.rs` `origin_wanted(kind)` says which origin things the field asks for,
`origin_value(kind, pick)` gives the same `RefValue` as the list choice (`AxisRef::Origin`, `PlaneRef::Origin`).
