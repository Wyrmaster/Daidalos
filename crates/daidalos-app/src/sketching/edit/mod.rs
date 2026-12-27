//! The sketch operation tools (T-37, AC-3.8): trim, extend, offset, mirror, fillet, chamfer and the patterns. Each is a
//! `Drawing` like the drawing tools, so it gets hints, a preview, Escape and the one-undo-step store of
//! `Work::drive` ("Sketch: Trim"). The operations themselves are `daidalos_sketch::Sketch::{trim, extend, offset,
//! mirror, fillet, chamfer, rectangular_pattern, circular_pattern}`; they keep entity and constraint ids (ids are never
//! reused), so the expressions stored by constraint index stay with their dimensions. What an operation had to drop
//! (a length on a trimmed line) is listed in a toast.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use daidalos_sketch::{ConstraintId, EditResult, EntityId, EntityKind, Sketch};

use super::constrain::describe::constraint_name;
use super::draw::{Ctx, Drawing};
use super::geom::{Pt, sample};
use super::pick::nearest_of;
use crate::tools::overlay::{OverlayItem, SketchFrame, Stroke};

pub mod corner;
pub mod extend;
pub mod mirror;
pub mod offset;
pub mod pattern;
pub mod project;
pub mod trim;

/// The curve (not a point) of the sketch the pointer is on.
pub fn curve_at(ctx: &Ctx, p: Pt) -> Option<EntityId> {
  nearest_of(ctx.sketch, p, ctx.tolerance, false)
}

/// The curve of an entity as an overlay item in the given style.
pub fn curve_item(sketch: &Sketch, frame: SketchFrame, id: EntityId, stroke: Stroke) -> Option<OverlayItem> {
  let points = sample(sketch, id);
  (points.len() >= 2).then_some(OverlayItem::Curve { frame, points, stroke })
}

/// The curves a clone of the sketch got from an operation, as preview items.
pub fn preview_items(after: &Sketch, created: &[EntityId], frame: SketchFrame, stroke: Stroke) -> Vec<OverlayItem> {
  created
    .iter()
    .filter_map(|id| curve_item(after, frame, *id, stroke))
    .collect()
}

/// A preview that is kept while what it was made from stays the same, so pointer moves within one pixel run no operation.
#[derive(Default)]
pub struct PreviewCache {
  slot: RefCell<Option<(u64, Vec<OverlayItem>)>>,
}

impl PreviewCache {
  /// The items for `key`, made by `make` only when the key is not the one of the last call.
  pub fn get(&self, key: u64, make: impl FnOnce() -> Vec<OverlayItem>) -> Vec<OverlayItem> {
    if let Some((known, items)) = self.slot.borrow().as_ref()
      && *known == key
    {
      return items.clone();
    }
    let items = make();
    *self.slot.borrow_mut() = Some((key, items.clone()));
    items
  }
}

/// What a preview depends on: the pointer in whole pixels, the revision of the sketch and the tool's own state.
pub fn preview_key(ctx: &Ctx, at: Pt, state: impl Hash) -> u64 {
  let pixel = (ctx.tolerance / crate::sketching::work::SNAP_PIXELS).max(1e-9);
  let mut hasher = DefaultHasher::new();
  ((at.0 / pixel).floor() as i64, (at.1 / pixel).floor() as i64).hash(&mut hasher);
  ctx.rev.hash(&mut hasher);
  state.hash(&mut hasher);
  hasher.finish()
}

/// The most constraints a message names.
const MAX_NAMED: usize = 4;

/// The toast text for what an operation removed (`None` when it removed no constraint the user could see): names come from
/// the sketch as it was before.
pub fn removed_text(before: &Sketch, removed: &[ConstraintId]) -> Option<String> {
  let names: Vec<String> = removed
    .iter()
    .filter(|id| before.is_internal(**id) == Ok(false))
    .map(|id| constraint_name(before, *id))
    .collect();
  if names.is_empty() {
    return None;
  }
  let more = names.len().saturating_sub(MAX_NAMED);
  let shown = names.iter().take(MAX_NAMED).cloned().collect::<Vec<_>>().join(", ");
  Some(if more > 0 {
    format!("Removed constraints: {shown} and {more} more.")
  } else {
    format!("Removed constraints: {shown}.")
  })
}

/// Tells the user which constraints the operation dropped.
pub fn report_removed(ctx: &mut Ctx, before: &Sketch, result: &EditResult) {
  if let Some(text) = removed_text(before, &result.removed_constraints) {
    ctx.notes.push(text);
  }
}

/// The lines and arcs that continue `start` through the point `through`, nearest first, without repeating one in `seen`.
fn continue_from(sketch: &Sketch, start: EntityId, through: EntityId, seen: &[EntityId]) -> Vec<EntityId> {
  let mut chain = Vec::new();
  let (mut here, mut point) = (start, through);
  loop {
    let next: Vec<(EntityId, EntityId)> = sketch
      .entities()
      .filter(|(id, _)| *id != here && !seen.contains(id) && !chain.contains(id))
      .filter_map(|(id, entity)| other_end(&entity.kind, point).map(|far| (id, far)))
      .collect();
    let [(id, far)] = next[..] else { break };
    chain.push(id);
    (here, point) = (id, far);
  }
  chain
}

/// The far end point of a line or arc that has `point` as one end.
fn other_end(kind: &EntityKind, point: EntityId) -> Option<EntityId> {
  let (a, b) = match kind {
    EntityKind::Line { a, b } => (*a, *b),
    EntityKind::Arc { start, end, .. } => (*start, *end),
    _ => return None,
  };
  match point {
    p if p == a => Some(b),
    p if p == b => Some(a),
    _ => None,
  }
}

fn ends(kind: &EntityKind) -> Option<(EntityId, EntityId)> {
  match kind {
    EntityKind::Line { a, b } => Some((*a, *b)),
    EntityKind::Arc { start, end, .. } => Some((*start, *end)),
    _ => None,
  }
}

/// The lines and arcs connected end to end with `start`, in the order along the chain (a circle is a chain of its own).
/// A chain ends where more than one curve meets or where nothing continues; a closed loop is the curves once around.
pub fn chain_of(sketch: &Sketch, start: EntityId) -> Vec<EntityId> {
  let Some((a, b)) = sketch.entity(start).ok().and_then(|entity| ends(&entity.kind)) else {
    return vec![start];
  };
  let mut forward = continue_from(sketch, start, b, &[start]);
  let seen: Vec<EntityId> = std::iter::once(start).chain(forward.iter().copied()).collect();
  let backward = continue_from(sketch, start, a, &seen);
  let mut chain: Vec<EntityId> = backward.into_iter().rev().collect();
  chain.push(start);
  chain.append(&mut forward);
  chain
}

/// Whether a drawing of this module is meant (palette ids).
pub fn is_edit_tool(id: &str) -> bool {
  EDIT_TOOLS.iter().any(|tool| tool.0 == id)
}

/// One edit tool: id, label, tip and how to make one.
pub type EditTool = (&'static str, &'static str, &'static str, fn() -> Box<dyn Drawing>);

/// The edit tools: id, label, tip and how to make one. Shown in the Modify popover in this order.
pub const EDIT_TOOLS: [EditTool; 9] = [
  (trim::ID, "Trim", "Trim: click the part to remove", || {
    Box::new(trim::Trim::default())
  }),
  (extend::ID, "Extend", "Extend: click near the end", || {
    Box::new(extend::Extend::default())
  }),
  (offset::ID, "Offset", "Offset a chain of lines and arcs", || {
    Box::new(offset::Offset::default())
  }),
  (mirror::ID, "Mirror", "Mirror entities about a line", || {
    Box::new(mirror::Mirror::default())
  }),
  (
    pattern::RECT_ID,
    "Rect. pattern",
    "Rectangular pattern of entities",
    || Box::new(pattern::PatternPick::new(false)),
  ),
  (
    pattern::CIRC_ID,
    "Circ. pattern",
    "Circular pattern of entities",
    || Box::new(pattern::PatternPick::new(true)),
  ),
  (
    corner::FILLET_ID,
    "Fillet",
    "Fillet: round a corner of two lines",
    || Box::new(corner::Corner::new(false)),
  ),
  (
    corner::CHAMFER_ID,
    "Chamfer",
    "Chamfer: cut a corner of two lines",
    || Box::new(corner::Corner::new(true)),
  ),
  (
    project::ID,
    "Project",
    "Project edges of bodies into the sketch",
    || Box::new(project::Project),
  ),
];

/// Makes the drawing of an edit tool.
pub fn edit_tool(id: &str) -> Option<Box<dyn Drawing>> {
  EDIT_TOOLS.iter().find(|tool| tool.0 == id).map(|tool| tool.3())
}

#[cfg(test)]
mod tests;
