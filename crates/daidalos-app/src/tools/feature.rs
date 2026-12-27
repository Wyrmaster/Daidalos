//! `FeatureTool`: a `Tool` that runs a feature dialog. It opens a `FormSession` in the properties panel, shows the
//! live preview in the viewport, and commits the form's command on OK or Enter. Escape or Cancel leaves no trace: the
//! form is closed and the real model is shown again.

use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{ProfileRef, StepId};
use daidalos_model::rebuild::Model;
use glam::Vec2;

use super::event::ToolEvent;
use super::overlay::{Anchor, OverlayItem, Stroke};
use super::tool::{Tool, ToolHost, ToolState};
use crate::forms::editor::StepEditor;
use crate::forms::field::{FieldKind, RefKind, RefValue};
use crate::forms::preview::PreviewStatus;
use crate::forms::session::{FormMode, FormSession, Request};
use crate::viewport::controls::ViewportMode;
use crate::viewport::selection::SelectionItem;

pub struct FeatureTool {
  id: &'static str,
  editor: Rc<dyn StepEditor>,
  mode: FormMode,
  form: Option<Rc<FormSession>>,
  state: ToolState,
  /// The preview model the viewport shows now.
  shown: Option<Arc<Model>>,
}

impl FeatureTool {
  /// A tool that makes a new step.
  pub fn create(id: &'static str, editor: Rc<dyn StepEditor>) -> Box<Self> {
    Box::new(Self::with_mode(id, editor, FormMode::Create))
  }

  /// A tool that edits an existing step.
  pub fn edit(id: &'static str, editor: Rc<dyn StepEditor>, step: StepId) -> Box<Self> {
    Box::new(Self::with_mode(id, editor, FormMode::Edit(step)))
  }

  fn with_mode(id: &'static str, editor: Rc<dyn StepEditor>, mode: FormMode) -> Self {
    Self {
      id,
      editor,
      mode,
      form: None,
      state: ToolState::Idle,
      shown: None,
    }
  }

  /// Keeps the viewport in step with the form's preview model.
  fn follow_preview(&mut self, form: &FormSession, host: &mut dyn ToolHost) {
    // While a face or edge field is in select mode the real model is shown, so that a pick resolves against it.
    let model = if form.is_picking() { None } else { form.preview_model() };
    let same = match (&model, &self.shown) {
      (Some(new), Some(old)) => Arc::ptr_eq(new, old),
      (None, None) => true,
      _ => false,
    };
    if same {
      return;
    }
    host.show_preview(model.clone());
    self.shown = model;
  }

  fn run_request(&mut self, request: Request, host: &mut dyn ToolHost) {
    match request {
      Request::Confirm => self.confirm(host),
      Request::Cancel => self.cancel(host),
    }
  }
}

/// Profiles that are selected in the viewport when a dialog opens are taken by its profile field (a sketch's profile
/// picked in sketch mode, or with the `Profiles` filter).
fn preselect_profiles(form: &FormSession, items: &[SelectionItem]) {
  let picked: Vec<RefValue> = items
    .iter()
    .filter_map(|item| match item {
      SelectionItem::Profile { sketch, profile } => Some(RefValue::Profile(ProfileRef {
        sketch: StepId(*sketch),
        profile: *profile,
      })),
      _ => None,
    })
    .collect();
  if picked.is_empty() {
    return;
  }
  for desc in form.descs() {
    let multiple = match desc.kind {
      FieldKind::Reference {
        kind: RefKind::Profile,
        multiple,
      } => multiple,
      FieldKind::List {
        kind: RefKind::Profile, ..
      } => true,
      _ => continue,
    };
    let take = if multiple { picked.len() } else { 1 };
    form.set_refs(desc.id, picked.iter().take(take).cloned().collect());
  }
}

impl Tool for FeatureTool {
  fn id(&self) -> &'static str {
    self.id
  }

  fn state(&self) -> ToolState {
    match (&self.form, self.state) {
      (Some(form), ToolState::Active) if form.preview_status() == PreviewStatus::Ready => ToolState::Previewing,
      _ => self.state,
    }
  }

  fn hint(&self) -> String {
    format!(
      "{}: set the values in the panel on the right. Enter confirms, Esc cancels.",
      self.editor.title()
    )
  }

  /// A feature dialog keeps picking: faces and edges are chosen in the viewport.
  fn mode(&self) -> ViewportMode {
    ViewportMode::Select
  }

  fn overlay(&self) -> Vec<OverlayItem> {
    let Some(form) = &self.form else {
      return Vec::new();
    };
    let mut items = form.overlay();
    if let PreviewStatus::Failed(message) = form.preview_status() {
      items.push(OverlayItem::Label {
        at: Anchor::Screen(Vec2::new(16.0, 28.0)),
        text: message,
        stroke: Stroke::Error,
      });
    }
    items
  }

  fn activate(&mut self, host: &mut dyn ToolHost) {
    let created = FormSession::new(
      Rc::clone(&self.editor),
      host.document(),
      self.mode,
      host.preview_backend(),
    );
    match created {
      Ok(form) => {
        preselect_profiles(&form, &host.selection());
        host.present_form(Rc::clone(&form));
        self.form = Some(form);
        self.state = ToolState::Active;
      }
      Err(message) => {
        host.report_error(&message);
        self.state = ToolState::Cancelled;
      }
    }
  }

  fn event(&mut self, _: &ToolEvent, _: &mut dyn ToolHost) -> bool {
    false
  }

  fn tick(&mut self, now: u64, host: &mut dyn ToolHost) {
    let Some(form) = self.form.clone() else {
      return;
    };
    if let Some(request) = form.take_request() {
      self.run_request(request, host);
      return;
    }
    form.tick(now);
    self.follow_preview(&form, host);
  }

  fn confirm(&mut self, host: &mut dyn ToolHost) {
    let Some(form) = self.form.clone() else {
      return;
    };
    let result = form.confirm().and_then(|command| host.execute(command));
    match result {
      Ok(_) => {
        form.close();
        host.close_form();
        self.state = ToolState::Committed;
      }
      Err(message) => host.report_error(&message),
    }
  }

  fn cancel(&mut self, host: &mut dyn ToolHost) {
    if let Some(form) = self.form.take() {
      form.close();
      host.close_form();
    }
    if self.shown.take().is_some() {
      host.show_preview(None);
    }
    self.state = ToolState::Cancelled;
  }
}
