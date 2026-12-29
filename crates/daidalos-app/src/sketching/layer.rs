//! The sketches of finished steps, shown in the viewport as thin lines while they are visible (the eye in the browser).
//! While profiles can be picked (the `Profiles` filter) their regions are shaded faintly, and the hovered and selected ones
//! stand out (AC-3.9).

use daidalos_model::document::{Document, StepId, StepKind};
use daidalos_model::rebuild::Model;

use super::render::{Marks, profile_fills, sketch_items};
use crate::forms::overlays;
use crate::session::{RowKey, ViewState};
use crate::tools::overlay::{OverlayItem, SketchFrame};
use crate::viewport::selection::{PickFilter, SelectionItem};

/// What is shown of the profiles of finished sketches: whether they can be picked now, and which are hovered or selected
/// (sketch step and profile id).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileMarks {
  pub pickable: bool,
  pub hover: Option<(u64, u64)>,
  pub selected: Vec<(u64, u64)>,
}

fn profile_of(item: &SelectionItem) -> Option<(u64, u64)> {
  match item {
    SelectionItem::Profile { sketch, profile } => Some((*sketch, *profile)),
    _ => None,
  }
}

impl ProfileMarks {
  /// The marks for the viewport's filter, hovered item and selection.
  pub fn of(filter: PickFilter, hover: Option<SelectionItem>, selection: &[SelectionItem]) -> Self {
    Self {
      pickable: filter == PickFilter::Profiles,
      hover: hover.as_ref().and_then(profile_of),
      selected: selection.iter().filter_map(profile_of).collect(),
    }
  }

  fn shows_profiles(&self) -> bool {
    self.pickable || self.hover.is_some() || !self.selected.is_empty()
  }
}

/// The sketches that are shown (their eye is on) except `skip`: the ones whose profiles can be picked.
pub fn visible_sketches(document: &Document, view: &ViewState, skip: Option<StepId>) -> Vec<StepId> {
  document
    .timeline()
    .iter()
    .filter(|step| matches!(step.kind, StepKind::Sketch(_)) && Some(step.id) != skip)
    .filter(|step| view.is_visible(&RowKey::Step(step.id)))
    .map(|step| step.id)
    .collect()
}

/// The construction planes and axes that were built and whose eye is on: a translucent square with the name, a dashed line
/// with the name (`forms/overlays.rs` sizes them).
pub fn construction_layer(document: &Document, model: &Model, view: &ViewState) -> Vec<OverlayItem> {
  document
    .timeline()
    .iter()
    .filter(|step| view.is_visible(&RowKey::Step(step.id)))
    .flat_map(|step| match &step.kind {
      StepKind::ConstructionPlane(_) => model
        .plane_of(step.id)
        .map(|plane| overlays::plane_quad(&plane, &step.name))
        .unwrap_or_default(),
      StepKind::ConstructionAxis(_) => model
        .axis_of(step.id)
        .map(|axis| overlays::axis_line(&axis, &step.name))
        .unwrap_or_default(),
      _ => Vec::new(),
    })
    .collect()
}

/// Every built, visible sketch except `skip` (the one being edited draws itself).
pub fn sketch_layer(
  document: &Document,
  model: &Model,
  view: &ViewState,
  skip: Option<StepId>,
  marks: &ProfileMarks,
) -> Vec<OverlayItem> {
  visible_sketches(document, view, skip)
    .into_iter()
    .filter_map(|step| Some((step, model.sketch_output(step)?)))
    .flat_map(|(step, output)| {
      let frame = SketchFrame::from_plane(&output.plane);
      let mut items = Vec::new();
      if marks.shows_profiles() {
        let of_sketch = |pair: &(u64, u64)| (pair.0 == step.0).then_some(pair.1);
        let selected: Vec<u64> = marks.selected.iter().filter_map(of_sketch).collect();
        items.extend(profile_fills(
          &output.profiles,
          frame,
          &selected,
          marks.hover.as_ref().and_then(of_sketch),
        ));
      }
      items.extend(sketch_items(&output.sketch, frame, false, &Marks::default()));
      items
    })
    .collect()
}
