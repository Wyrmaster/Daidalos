//! `StepEditor`: what a feature dialog is made of. The form framework (`session.rs`, `widgets.rs`) knows nothing about
//! a particular feature; an editor lists the fields, builds a `StepKind` from the values, loads an existing step for
//! editing, and says how the step is added to or replaced in a document.

use daidalos_model::document::{Document, StepId, StepKind};
use daidalos_model::rebuild::Model;

use super::capture::PickRules;
use super::field::{FieldDesc, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::HandleContext;
use super::handles::HandleSpec;
use super::session::FormMode;
use crate::session::{EditError, EditResult};
use crate::tools::overlay::OverlayItem;

pub trait StepEditor {
  /// The title of the dialog and the name of the undo entry: `Extrude`.
  fn title(&self) -> &'static str;
  /// A symbolic icon name for the dialog's header.
  fn icon(&self) -> &'static str;
  fn fields(&self) -> Vec<FieldDesc>;
  /// The values of a new step (a profile is preselected when there is only one).
  fn defaults(&self, document: &Document) -> FormValues;
  /// The values of an existing step; the message when the dialog cannot edit it.
  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String>;
  /// Whether the field is shown (and checked) for these values.
  fn is_visible(&self, _field: &str, _values: &FormValues) -> bool {
    true
  }
  /// The things a list picker offers for a reference field (the label with the reference). The field and the current
  /// values are given so a list can depend on another field (the tools are not the target).
  fn candidates(
    &self,
    _field: &str,
    _kind: RefKind,
    _values: &FormValues,
    _document: &Document,
  ) -> Vec<(String, RefValue)> {
    Vec::new()
  }
  /// What a pick in a face or edge field stands for besides itself (the tangent chain of an edge, the edges of a face).
  fn pick_rules(&self, _field: &str, _values: &FormValues) -> PickRules {
    PickRules::default()
  }
  /// A line under the field that depends on the values (the unit a distance is in, what the extent reaches); `None`
  /// keeps the descriptor's hint.
  fn hint(&self, _field: &str, _values: &FormValues, _document: &Document) -> Option<String> {
    None
  }
  /// Why a field cannot be changed in this mode (shown under it, the field is disabled); `None` when it can.
  fn locked(&self, _field: &str, _mode: FormMode) -> Option<&'static str> {
    None
  }
  /// Checks that involve several fields (a hole deeper than the plate); the problems are shown in the form.
  fn validate(&self, _values: &FormValues, _document: &Document) -> Vec<FormProblem> {
    Vec::new()
  }
  /// Builds the step from values that passed the field checks; problems are shown in the form.
  fn build(&self, values: &FormValues, document: &Document) -> Result<StepKind, FormProblem>;
  /// The title over the form's fields.
  fn heading(&self, mode: FormMode) -> String {
    match mode {
      FormMode::Create => self.title().to_string(),
      FormMode::Edit(_) => format!("Edit {}", self.title()),
    }
  }
  /// The name of the undo entry the form's command makes.
  fn undo_label(&self, mode: FormMode) -> String {
    match mode {
      FormMode::Create => self.title().to_string(),
      FormMode::Edit(_) => format!("Edit {}", self.title()),
    }
  }
  /// Adds the step (and what goes with it, such as the body it makes) to the document.
  fn add(&self, document: &mut Document, kind: StepKind) -> EditResult<StepId> {
    document.add_step(None, kind).map_err(EditError::from)
  }
  /// Replaces the inputs of an existing step.
  fn replace(&self, document: &mut Document, id: StepId, kind: StepKind) -> EditResult<()> {
    document.edit_step(id, |step| step.kind = kind).map_err(EditError::from)
  }
  /// What to draw over the viewport for these values (an arrow with the distance, for example).
  fn overlay(&self, _values: &FormValues, _document: &Document) -> Vec<OverlayItem> {
    Vec::new()
  }
  /// The same with the model of the last good preview and the id of the step the form makes or edits, for what only the
  /// rebuild knows (where a construction plane or axis ended up).
  fn overlay_with(
    &self,
    values: &FormValues,
    document: &Document,
    _preview: Option<(&Model, StepId)>,
  ) -> Vec<OverlayItem> {
    self.overlay(values, document)
  }
  /// The handles to drag in the viewport for these values (FR-26): each drives one expression field. The model of the last
  /// good preview, the model that was on screen when the dialog opened and a cache come in the `HandleContext`.
  fn handles(&self, _values: &FormValues, _document: &Document, _context: &HandleContext) -> Vec<HandleSpec> {
    Vec::new()
  }
}
