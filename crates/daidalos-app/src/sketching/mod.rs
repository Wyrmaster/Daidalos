//! Sketch mode (T-35): creating a sketch on a plane or a face, editing it, and the drawing tools.
//!
//! - `tool.rs`: `SketchTool`, the tool that is active while a sketch is edited (also "New Sketch" and "Edit Sketch");
//!   `work.rs`: its state (working sketch, drawing, selection) and how a completed piece is stored (one undo step).
//! - `draw/`: one state machine per drawing tool behind the `Drawing` trait (line, rectangle, circle, arc, ellipse,
//!   polygon, point, spline).
//! - `snap.rs`, `grid.rs`: snapping to the sketch's own geometry (`Sketch::snap`), inferred alignment and the grid.
//! - `numeric.rs`: typed numbers while drawing. `geom.rs`: plane geometry and sampling. `pick.rs`: the entity under the
//!   pointer. `render.rs`: the sketch as overlay items. `layer.rs`: the finished sketches shown in the viewport.
//!   `commit.rs`: the document changes.
//!
//! Everything here is GTK-free and unit tested; the palette bar and the painting are in `tools/`.

pub mod commit;
pub mod constrain;
pub mod dimension;
pub mod drag;
pub mod draw;
pub mod edit;
pub mod element;
pub mod geom;
pub mod glyphs;
pub mod grid;
pub mod layer;
pub mod modes;
pub mod numeric;
pub mod pick;
pub mod profile;
pub mod reference;
pub mod render;
pub mod snap;
pub mod status;
pub mod tool;
pub mod work;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_attack_boxes;
#[cfg(test)]
mod tests_constraints;
#[cfg(test)]
mod tests_element;
#[cfg(test)]
mod tests_grid;
