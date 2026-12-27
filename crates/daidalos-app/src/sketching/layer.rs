//! The sketches of finished steps, shown in the viewport as thin lines while they are visible (the eye in the browser).

use daidalos_model::document::{Document, StepId, StepKind};
use daidalos_model::rebuild::Model;

use super::render::{Marks, sketch_items};
use crate::session::{RowKey, ViewState};
use crate::tools::overlay::{OverlayItem, SketchFrame};

/// Every built, visible sketch except `skip` (the one being edited draws itself).
pub fn sketch_layer(document: &Document, model: &Model, view: &ViewState, skip: Option<StepId>) -> Vec<OverlayItem> {
  document
    .timeline()
    .iter()
    .filter(|step| matches!(step.kind, StepKind::Sketch(_)) && Some(step.id) != skip)
    .filter(|step| view.is_visible(&RowKey::Step(step.id)))
    .filter_map(|step| model.sketch_output(step.id))
    .flat_map(|output| {
      let frame = SketchFrame::from_plane(&output.plane);
      sketch_items(&output.sketch, frame, false, &Marks::default())
    })
    .collect()
}
