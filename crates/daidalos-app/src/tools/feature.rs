//! `FeatureTool`: a `Tool` that runs a feature dialog. It opens a `FormSession` in the properties panel, shows the
//! live preview in the viewport, and commits the form's command on OK or Enter. Escape or Cancel leaves no trace: the
//! form is closed and the real model is shown again.

use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::StepId;
use daidalos_model::rebuild::Model;
use glam::Vec2;

use super::event::ToolEvent;
use super::overlay::{Anchor, OverlayItem, Stroke};
use super::tool::{Tool, ToolHost, ToolState};
use crate::forms::before;
use crate::forms::editor::StepEditor;
use crate::forms::field::RefKind;
use crate::forms::picker::waiting_hint;
use crate::forms::preview::{PreviewJob, PreviewStatus};
use crate::forms::session::{FormMode, FormSession, Request};
use crate::viewport::controls::ViewportMode;

pub struct FeatureTool {
  id: &'static str,
  editor: Rc<dyn StepEditor>,
  mode: FormMode,
  form: Option<Rc<FormSession>>,
  state: ToolState,
  /// The preview model the viewport shows now.
  shown: Option<Arc<Model>>,
  /// The rebuild of the model before the edited step, until it gives the dialog its base model.
  base_job: Option<Box<dyn PreviewJob>>,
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
      base_job: None,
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

  /// An edited step has no base model until the rebuild before it is done (the arrows wait instead of standing at the
  /// bodies after the step); a new step takes the model on screen.
  fn open_base(&mut self, form: &FormSession, host: &mut dyn ToolHost) {
    match self.mode {
      FormMode::Create => form.set_base_model(host.model()),
      FormMode::Edit(step) => {
        self.base_job = before::start(&host.document(), step, &host.preview_backend());
      }
    }
  }

  fn take_base(&mut self, form: &FormSession) {
    let Some(result) = self.base_job.as_mut().and_then(|job| job.poll()) else {
      return;
    };
    self.base_job = None;
    form.set_base_model(result.model);
  }

  fn run_request(&mut self, request: Request, host: &mut dyn ToolHost) {
    match request {
      Request::Confirm => self.confirm(host),
      Request::Cancel => self.cancel(host),
    }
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
    let waiting = self.form.as_deref().and_then(waiting_hint);
    match waiting {
      Some(pick) => format!("{}: {pick} Enter confirms, Esc cancels.", self.editor.title()),
      None => format!(
        "{}: set the values in the panel on the right. Enter confirms, Esc cancels.",
        self.editor.title()
      ),
    }
  }

  /// The origin plane quads are shown while a field of the dialog asks for a plane (FR-27); the dialog's picker takes
  /// the click.
  fn origin_planes(&self) -> bool {
    self
      .form
      .as_deref()
      .and_then(FormSession::asked)
      .is_some_and(|(_, kind)| kind == RefKind::Plane)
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
        at: Anchor::Screen(Vec2::new(16.0, 64.0)),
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
        self.open_base(&form, host);
        form.take_profiles(&host.selection());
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
    self.take_base(&form);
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
        self.base_job = None;
        form.close();
        host.close_form();
        self.state = ToolState::Committed;
      }
      Err(message) => host.report_error(&message),
    }
  }

  fn cancel(&mut self, host: &mut dyn ToolHost) {
    self.base_job = None;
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
