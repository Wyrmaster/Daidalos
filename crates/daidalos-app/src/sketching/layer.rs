//! The sketches of finished steps, shown in the viewport as thin lines while they are visible (the eye in the browser).
//! While profiles can be picked (the `Profiles` filter) their regions are shaded faintly, and the hovered and selected ones
//! stand out (AC-3.9).

use daidalos_model::document::{Document, StepId, StepKind};
use daidalos_model::rebuild::{Model, SketchOutput};
use daidalos_sketch::EntityId;

use super::render::{Marks, profile_fills, sketch_items};
use crate::forms::overlays;
use crate::session::{RowKey, ViewState};
use crate::tools::overlay::{OverlayItem, SketchFrame};
use crate::viewport::selection::{PickFilter, SelectionItem};

/// What is shown of finished sketches besides their lines: whether profiles can be picked now, and which profiles
/// (sketch step and profile id) and which edges and vertices (sketch step and element) are hovered or selected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileMarks {
  pub pickable: bool,
  pub hover: Option<(u64, u64)>,
  pub selected: Vec<(u64, u64)>,
  pub hover_element: Option<(u64, u64)>,
  pub selected_elements: Vec<(u64, u64)>,
  /// Sketches selected as a whole (the browser, the timeline): all their profiles stand out.
  pub sketches: Vec<u64>,
}

fn profile_of(item: &SelectionItem) -> Option<(u64, u64)> {
  match item {
    SelectionItem::Profile { sketch, profile } => Some((*sketch, *profile)),
    _ => None,
  }
}

fn element_of(item: &SelectionItem) -> Option<(u64, u64)> {
  match item {
    SelectionItem::SketchElement { sketch, element } => Some((*sketch, *element)),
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
      hover_element: hover.as_ref().and_then(element_of),
      selected_elements: selection.iter().filter_map(element_of).collect(),
      sketches: selection
        .iter()
        .filter_map(|item| match item {
          SelectionItem::Sketch { sketch } => Some(*sketch),
          _ => None,
        })
        .collect(),
    }
  }

  fn shows_profiles(&self) -> bool {
    self.pickable || self.hover.is_some() || !self.selected.is_empty() || !self.sketches.is_empty()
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

/// The selected and the hovered entities of the sketch `step`.
fn element_marks(output: &SketchOutput, step: StepId, marks: &ProfileMarks) -> (Vec<EntityId>, Option<EntityId>) {
  let ids = |pairs: &mut dyn Iterator<Item = &(u64, u64)>| -> Vec<EntityId> {
    let wanted: Vec<u64> = pairs.filter(|pair| pair.0 == step.0).map(|pair| pair.1).collect();
    output
      .sketch
      .entities()
      .map(|(id, _)| id)
      .filter(|id| wanted.contains(&(id.index() as u64)))
      .collect()
  };
  let selected = ids(&mut marks.selected_elements.iter());
  let hover = ids(&mut marks.hover_element.iter()).first().copied();
  (selected, hover)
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
        let whole = marks.sketches.contains(&step.0);
        let selected: Vec<u64> = if whole {
          output.profiles.iter().map(|profile| profile.id.value()).collect()
        } else {
          marks.selected.iter().filter_map(of_sketch).collect()
        };
        items.extend(profile_fills(
          &output.profiles,
          frame,
          &selected,
          marks.hover.as_ref().and_then(of_sketch),
        ));
      }
      let (selected, hover) = element_marks(output, step, marks);
      let shown = Marks {
        selected: &selected,
        hover,
        ..Marks::default()
      };
      items.extend(sketch_items(&output.sketch, frame, false, &shown));
      items
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::tools::overlay::Stroke;
  use crate::viewport::demo::build_demo;

  fn layer_with(marks: &ProfileMarks) -> Vec<OverlayItem> {
    let model = build_demo("block").unwrap();
    let view = ViewState::default();
    sketch_layer(model.document(), &model, &view, None, marks)
  }

  fn strokes(items: &[OverlayItem]) -> (usize, usize, usize) {
    let count = |wanted: Stroke| {
      items
        .iter()
        .filter(|item| match item {
          OverlayItem::Curve { stroke, .. } | OverlayItem::Point { stroke, .. } => *stroke == wanted,
          _ => false,
        })
        .count()
    };
    (count(Stroke::Hover), count(Stroke::Selected), items.len())
  }

  #[test]
  fn a_hovered_edge_and_a_selected_vertex_stand_out_and_the_vertex_is_drawn_only_then() {
    let model = build_demo("block").unwrap();
    let (step, output) = model.sketch_outputs().next().unwrap();
    let element_of = |is_point: bool| {
      output
        .sketch
        .entities()
        .find(|(_, entity)| matches!(entity.kind, daidalos_sketch::EntityKind::Point { .. }) == is_point)
        .map(|(id, _)| id.index() as u64)
        .unwrap()
    };
    let plain = strokes(&layer_with(&ProfileMarks::default()));
    assert_eq!((plain.0, plain.1), (0, 0), "nothing stands out");
    let marks = ProfileMarks {
      hover_element: Some((step.0, element_of(false))),
      selected_elements: vec![(step.0, element_of(true))],
      ..ProfileMarks::default()
    };
    let marked = strokes(&layer_with(&marks));
    assert_eq!((marked.0, marked.1), (1, 1), "one hovered edge, one selected vertex");
    assert_eq!(
      marked.2,
      plain.2 + 1,
      "the selected vertex is drawn, the others are not"
    );
    let elsewhere = ProfileMarks {
      hover_element: Some((step.0 + 1, element_of(false))),
      ..ProfileMarks::default()
    };
    assert_eq!(
      strokes(&layer_with(&elsewhere)),
      plain,
      "an element of another sketch marks nothing here"
    );
  }
}
