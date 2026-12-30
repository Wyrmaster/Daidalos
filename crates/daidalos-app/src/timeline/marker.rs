//! The rollback marker: a bar between two chips that the user drags along the strip. While it is dragged it moves
//! between the chips; on release the model is rolled back to the step before it (one undo entry).

use std::rc::Rc;

use adw::prelude::*;
use gtk::gdk;

use super::Timeline;
use super::items;

/// The marker widget (not yet in the strip).
pub fn build() -> gtk::Box {
  let marker = gtk::Box::new(gtk::Orientation::Vertical, 0);
  marker.add_css_class("daidalos-marker");
  marker.set_tooltip_text(Some("Rollback marker: drag it to show the model at an earlier step"));
  marker.set_cursor_from_name(Some("ew-resize"));
  marker.set_accessible_role(gtk::AccessibleRole::Img);
  marker.update_property(&[gtk::accessible::Property::Label("Rollback marker")]);
  marker
}

/// Connects the drag on the strip: it starts only on the marker, a press anywhere else goes to the chips.
pub fn connect(timeline: &Rc<Timeline>) {
  let drag = gtk::GestureDrag::new();
  drag.set_propagation_phase(gtk::PropagationPhase::Capture);
  drag.set_button(gdk::BUTTON_PRIMARY);
  let start = Rc::new(std::cell::Cell::new(0.0));
  let weak = timeline.weak();
  drag.connect_drag_begin({
    let start = Rc::clone(&start);
    let weak = weak.clone();
    move |gesture, x, y| {
      let on_marker = weak.upgrade().is_some_and(|timeline| timeline.begin_marker_drag(x, y));
      if on_marker {
        start.set(x);
        gesture.set_state(gtk::EventSequenceState::Claimed);
      } else {
        gesture.set_state(gtk::EventSequenceState::Denied);
      }
    }
  });
  drag.connect_drag_update({
    let (start, weak) = (Rc::clone(&start), weak.clone());
    move |_, offset, _| {
      weak
        .upgrade()
        .inspect(|timeline| timeline.drag_marker_to_x(start.get() + offset));
    }
  });
  drag.connect_drag_end({
    let weak = weak.clone();
    move |_, _, _| {
      weak.upgrade().inspect(|timeline| timeline.end_marker_drag());
    }
  });
  drag.connect_cancel(move |_, _| {
    weak.upgrade().inspect(|timeline| timeline.cancel_marker_drag());
  });
  timeline.strip.add_controller(drag);
}

impl Timeline {
  /// Whether the point (`x`, `y`) of the strip is on the marker; then a drag starts.
  fn begin_marker_drag(&self, x: f64, y: f64) -> bool {
    let Some(hit) = self.strip.pick(x, y, gtk::PickFlags::DEFAULT) else {
      return false;
    };
    let on_marker = hit == self.marker || hit.is_ancestor(&self.marker);
    if on_marker {
      self.dragging.set(true);
    }
    on_marker
  }

  /// The place of the marker among the chips: how many steps lie before it.
  pub fn marker_position(&self) -> usize {
    std::iter::successors(self.marker.prev_sibling(), |widget| widget.prev_sibling()).count()
  }

  /// The horizontal centres of the chips as if the marker were not there (the chips after it are shifted by its width).
  fn centres(&self) -> Vec<f64> {
    let position = self.marker_position();
    let width = f64::from(self.marker.width() + self.strip.spacing());
    self
      .chips
      .borrow()
      .iter()
      .enumerate()
      .filter_map(|(index, chip)| {
        let bounds = chip.compute_bounds(&self.strip)?;
        let shift = if index >= position { width } else { 0.0 };
        Some(f64::from(bounds.x() + bounds.width() / 2.0) - shift)
      })
      .collect()
  }

  fn drag_marker_to_x(&self, x: f64) {
    self.place_marker(items::gap_at(x, &self.centres()));
  }

  /// Moves the marker between the chips so that `gap` steps lie before it (nothing else changes yet).
  pub fn place_marker(&self, gap: usize) {
    let chips = self.chips.borrow();
    let gap = gap.clamp(1.min(chips.len()), chips.len());
    if gap == self.marker_position() || chips.is_empty() {
      return;
    }
    self.strip.reorder_child_after(&self.marker, chips.get(gap - 1));
  }

  /// The drag was cancelled (the grab was lost, Escape): the marker goes back where the document has it.
  fn cancel_marker_drag(&self) {
    self.dragging.set(false);
    self.refresh_after_drag();
  }

  /// The press ended. Only a drag that started on the marker rolls the model back: a click on a chip also ends a drag
  /// gesture of the strip, and committing then rebuilt the chips under the click, so a double click on a chip never
  /// reached its step.
  fn end_marker_drag(&self) {
    if self.dragging.replace(false) {
      self.commit_marker();
    }
  }

  /// Rolls the model back to the step before the marker (or forward to the end).
  pub fn commit_marker(&self) {
    let document = self.session.document();
    let marker = items::rollback_for(&document, self.marker_position());
    if let Err(error) = self.session.set_rollback(marker) {
      self.tell(&error.0);
    }
    self.refresh_after_drag();
  }

  /// Puts the marker where the document has it (after a drag that changed nothing or failed) and shows what came in
  /// meanwhile.
  fn refresh_after_drag(&self) {
    self.shown_gap.set(usize::MAX);
    self.refresh();
  }

  /// What the smoke run does: drags the marker to `gap` and lets go.
  pub fn drag_marker(&self, gap: usize) {
    self.dragging.set(true);
    self.place_marker(gap);
    self.end_marker_drag();
  }
}
