//! `FormSession`: the state of one open feature form (pure, no GTK). It holds the values, checks every field, schedules
//! the live preview on a scratch copy of the document, and turns the values into a `Command` when the user confirms.
//! The widgets (`widgets.rs`) only read `view()` and call the setters; the tool (`tools/feature.rs`) drives `tick`.
//!
//! The real history and document are never touched here: the preview works on a clone with its own engine, and the
//! document changes only when the command is executed by the host.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{BodyId, Document, StepId, StepKind};

use super::editor::StepEditor;
use super::expr::{ExprKind, ExprStatus, check_expression};
use super::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::preview::{PreviewBackend, PreviewController, PreviewStatus};
use crate::tools::command::Command;
use crate::tools::overlay::OverlayItem;

/// Whether the form makes a new step or edits one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormMode {
  Create,
  Edit(StepId),
}

/// What the buttons asked for; the tool takes it on its next tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
  Confirm,
  Cancel,
}

/// The state of one field for the widget.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldStatus {
  /// Nothing to say.
  Fine,
  /// An expression and what it evaluates to (`12.5 mm`).
  Value(String),
  Error {
    message: String,
    span: Option<(usize, usize)>,
  },
  /// Required and empty: the hint tells what to do.
  Missing(String),
}

impl FieldStatus {
  pub fn is_problem(&self) -> bool {
    matches!(self, Self::Error { .. } | Self::Missing(_))
  }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldView {
  pub id: &'static str,
  pub visible: bool,
  pub status: FieldStatus,
  /// A line under the field that depends on the values (`StepEditor::hint`); the descriptor's hint when none.
  pub hint: Option<String>,
}

/// Everything a widget needs to draw the form's state.
#[derive(Clone, Debug, PartialEq)]
pub struct FormView {
  pub fields: Vec<FieldView>,
  pub can_confirm: bool,
  pub preview: PreviewStatus,
  /// A problem that belongs to no field.
  pub problem: Option<String>,
}

struct State {
  values: FormValues,
  initial: FormValues,
  preview: PreviewController,
  now: u64,
  request: Option<Request>,
  closed: bool,
  /// Counts the changes of the values; the checks of a revision are made once.
  revision: u64,
  checked: Option<Checked>,
}

/// The field checks of one revision of the values and the problem of building the step.
type Checked = (u64, Vec<FieldView>, Option<String>);

pub struct FormSession {
  editor: Rc<dyn StepEditor>,
  base: Arc<Document>,
  mode: FormMode,
  descs: Vec<FieldDesc>,
  state: RefCell<State>,
  /// A face or edge field is in select mode: the viewport shows the real model so that picks resolve against it.
  picking: Cell<bool>,
  observers: RefCell<Vec<Rc<dyn Fn()>>>,
}

/// Checks one field.
fn field_status(desc: &FieldDesc, values: &FormValues, document: &Document) -> FieldStatus {
  match &desc.kind {
    FieldKind::Expression(kind) => match check_expression(values.text(desc.id), *kind, document) {
      ExprStatus::Empty => FieldStatus::Missing("Enter a value or an expression.".to_string()),
      ExprStatus::Value(value) => in_range(desc, *kind, value),
      ExprStatus::Error(problem) => FieldStatus::Error {
        message: problem.message,
        span: problem.span,
      },
    },
    FieldKind::Reference { kind, .. } if values.refs(desc.id).is_empty() => {
      FieldStatus::Missing(format!("Select {} {}.", article(kind.noun()), kind.noun()))
    }
    FieldKind::List { kind, min } if values.refs(desc.id).len() < *min => FieldStatus::Missing(format!(
      "Add at least {min} {}s (now {}).",
      kind.noun(),
      values.refs(desc.id).len()
    )),
    _ => FieldStatus::Fine,
  }
}

/// `a` or `an` for the noun.
fn article(noun: &str) -> &'static str {
  if noun.starts_with(['a', 'e', 'i', 'o', 'u']) {
    "an"
  } else {
    "a"
  }
}

/// A value outside the field's range is an error that names the limits.
fn in_range(desc: &FieldDesc, kind: ExprKind, value: super::expr::ExprValue) -> FieldStatus {
  match desc.range {
    Some((low, high)) if value.base < low || value.base > high => FieldStatus::Error {
      message: format!(
        "The value is outside the allowed range ({} to {}).",
        limit_text(kind, low),
        limit_text(kind, high)
      ),
      span: None,
    },
    _ => FieldStatus::Value(value.text),
  }
}

/// A limit of a range for the message: degrees for an angle, mm for a length.
fn limit_text(kind: ExprKind, base: f64) -> String {
  match kind {
    ExprKind::Angle => format!("{} deg", super::expr::format_number(base.to_degrees())),
    ExprKind::Length => format!("{} mm", super::expr::format_number(base)),
    ExprKind::Count | ExprKind::Number => super::expr::format_number(base),
  }
}

impl FormSession {
  /// A form for a new step, or for the existing one; `Err` is the message when the step cannot be edited.
  pub fn new(
    editor: Rc<dyn StepEditor>,
    document: Arc<Document>,
    mode: FormMode,
    backend: Rc<dyn PreviewBackend>,
  ) -> Result<Rc<Self>, String> {
    let values = match mode {
      FormMode::Create => editor.defaults(&document),
      FormMode::Edit(id) => {
        let step = document.step(id).ok_or("The step does not exist any more.")?;
        editor.load(&step.kind, &document)?
      }
    };
    let mut preview = PreviewController::new(backend);
    preview.edited(0);
    Ok(Rc::new(Self {
      descs: editor.fields(),
      editor,
      base: document,
      mode,
      state: RefCell::new(State {
        initial: values.clone(),
        values,
        preview,
        now: 0,
        request: None,
        closed: false,
        revision: 0,
        checked: None,
      }),
      observers: RefCell::default(),
      picking: Cell::new(false),
    }))
  }

  #[cfg(test)]
  pub fn title(&self) -> &'static str {
    self.editor.title()
  }

  /// The title over the form: `Extrude`, `Edit Extrude`.
  pub fn heading(&self) -> String {
    self.editor.heading(self.mode)
  }

  pub fn icon(&self) -> &'static str {
    self.editor.icon()
  }

  pub fn descs(&self) -> &[FieldDesc] {
    &self.descs
  }

  pub fn values(&self) -> FormValues {
    self.state.borrow().values.clone()
  }

  /// Whether the user changed anything since the form opened.
  pub fn is_dirty(&self) -> bool {
    let state = self.state.borrow();
    state.values != state.initial
  }

  /// Calls `observer` after every change of the form's state (values, checks, preview status).
  pub fn connect(&self, observer: impl Fn() + 'static) {
    self.observers.borrow_mut().push(Rc::new(observer));
  }

  fn notify(&self) {
    let observers: Vec<Rc<dyn Fn()>> = self.observers.borrow().clone();
    for observer in observers {
      observer();
    }
  }

  // ----- values -----

  fn set(&self, id: &'static str, value: FieldValue) {
    {
      let mut state = self.state.borrow_mut();
      if state.closed || state.values.get(id) == Some(&value) {
        return;
      }
      state.values.set(id, value);
      state.revision += 1;
      let now = state.now;
      state.preview.edited(now);
    }
    self.notify();
  }

  pub fn set_text(&self, id: &'static str, text: &str) {
    self.set(id, FieldValue::Text(text.to_string()));
  }

  pub fn set_bool(&self, id: &'static str, value: bool) {
    self.set(id, FieldValue::Bool(value));
  }

  pub fn set_choice(&self, id: &'static str, index: usize) {
    self.set(id, FieldValue::Choice(index));
  }

  pub fn set_refs(&self, id: &'static str, refs: Vec<RefValue>) {
    self.set(id, FieldValue::Refs(refs));
  }

  /// Select mode of a face or edge field: while it is on the viewport shows the real model instead of the preview.
  pub fn set_picking(&self, on: bool) {
    if self.picking.replace(on) != on {
      self.notify();
    }
  }

  pub fn is_picking(&self) -> bool {
    self.picking.get()
  }

  /// What a pick in the field stands for besides itself, for the current values.
  pub fn pick_rules(&self, field: &str) -> super::capture::PickRules {
    self.editor.pick_rules(field, &self.values())
  }

  /// What a list picker offers for a reference field.
  pub fn candidates(&self, field: &str, kind: RefKind) -> Vec<(String, RefValue)> {
    let values = self.values();
    let mut found = self.editor.candidates(field, kind, &values, &self.base);
    found.retain(|(_, value)| self.is_available(value));
    found
  }

  /// Whether the reference can be used by this form: an edited step can only use what comes before it, and a body that an
  /// earlier combine used up (without keeping its tools) is gone.
  pub fn is_available(&self, value: &RefValue) -> bool {
    let own = match self.mode {
      FormMode::Create => self.base.timeline().len(),
      FormMode::Edit(id) => self.base.step_index(id).unwrap_or(0),
    };
    let from = value.made_by(&self.base).and_then(|step| self.base.step_index(step));
    let before = matches!(self.mode, FormMode::Create) || from.is_none_or(|from| from < own);
    before && !matches!(value, RefValue::Body(id) if self.consumed_before(*id, own))
  }

  fn consumed_before(&self, body: BodyId, position: usize) -> bool {
    self.base.timeline().iter().take(position).any(
      |step| matches!(&step.kind, StepKind::Combine(combine) if !combine.keep_tools && combine.tools.contains(&body)),
    )
  }

  /// Why the field is fixed in this mode, if it is.
  pub fn locked(&self, field: &str) -> Option<&'static str> {
    self.editor.locked(field, self.mode)
  }

  /// Whether the form was made from exactly this document (an undo or another edit makes it stale).
  pub fn is_based_on(&self, document: &Arc<Document>) -> bool {
    Arc::ptr_eq(&self.base, document)
  }

  /// The text of a chip.
  pub fn chip_label(&self, value: &RefValue) -> String {
    value.label(&self.base)
  }

  // ----- checks -----

  fn visible(&self, desc: &FieldDesc, values: &FormValues) -> bool {
    self.editor.is_visible(desc.id, values)
  }

  /// The state of every field and of the form. The checks are made once per change of the values.
  pub fn view(&self) -> FormView {
    let mut guard = self.state.borrow_mut();
    let state = &mut *guard;
    let stale = state
      .checked
      .as_ref()
      .is_none_or(|(revision, ..)| *revision != state.revision);
    if stale {
      let mut fields = self.check_fields(&state.values);
      let problem = self.find_problems(&state.values, &mut fields);
      state.checked = Some((state.revision, fields, problem));
    }
    let (_, fields, problem) = state.checked.clone().unwrap_or_default();
    let failed = matches!(state.preview.status(), PreviewStatus::Failed(_));
    FormView {
      can_confirm: !state.closed
        && !failed
        && problem.is_none()
        && fields.iter().all(|field| !field.status.is_problem()),
      problem,
      preview: state.preview.status().clone(),
      fields,
    }
  }

  fn check_fields(&self, values: &FormValues) -> Vec<FieldView> {
    self
      .descs
      .iter()
      .map(|desc| {
        let visible = self.visible(desc, values);
        FieldView {
          id: desc.id,
          visible,
          status: if visible {
            field_status(desc, values, &self.base)
          } else {
            FieldStatus::Fine
          },
          hint: self.editor.hint(desc.id, values, &self.base),
        }
      })
      .collect()
  }

  /// The problems that no field check caught: the editor's cross-field checks and the failure of making the step in a
  /// copy of the document (only looked for when every field is fine). A problem that names a visible field is shown on
  /// it; the first one that does not is returned for the form.
  fn find_problems(&self, values: &FormValues, fields: &mut [FieldView]) -> Option<String> {
    if fields.iter().any(|field| field.status.is_problem()) {
      return None;
    }
    let mut problems = self.editor.validate(values, &self.base);
    if problems.is_empty() {
      problems.extend(self.scratch(values).err());
    }
    let mut general = None;
    for problem in problems {
      let field = problem
        .field
        .and_then(|id| fields.iter_mut().find(|field| field.id == id && field.visible));
      match field {
        Some(field) => {
          field.status = FieldStatus::Error {
            message: problem.message,
            span: None,
          }
        }
        None => general = general.or(Some(problem.message)),
      }
    }
    general
  }

  // ----- the preview -----

  /// The document with the step as the form would make it, and the step's id.
  fn scratch(&self, values: &FormValues) -> Result<(Document, StepId), FormProblem> {
    let kind = self.editor.build(values, &self.base)?;
    let mut document = Document::clone(&self.base);
    let id = match self.mode {
      FormMode::Create => self.editor.add(&mut document, kind),
      FormMode::Edit(id) => self.editor.replace(&mut document, id, kind).map(|()| id),
    }
    .map_err(|error| FormProblem::general(error.0))?;
    Ok((document, id))
  }

  fn form_is_valid(&self, values: &FormValues) -> bool {
    self
      .descs
      .iter()
      .filter(|desc| self.visible(desc, values))
      .all(|desc| !field_status(desc, values, &self.base).is_problem())
  }

  fn start_preview(&self, state: &mut State) {
    if !self.form_is_valid(&state.values) {
      state.preview.invalid();
      return;
    }
    match self.scratch(&state.values) {
      Ok((document, id)) => state.preview.start(Arc::new(document), id),
      Err(_) => state.preview.invalid(),
    }
  }

  /// The clock: collects a finished preview and starts the one that is due. Returns whether anything changed.
  pub fn tick(&self, now: u64) -> bool {
    let changed = {
      let mut guard = self.state.borrow_mut();
      let state = &mut *guard;
      state.now = now;
      if state.closed {
        return false;
      }
      let mut changed = state.preview.poll();
      if state.preview.take_due(now) {
        self.start_preview(state);
        changed = true;
      }
      changed
    };
    if changed {
      self.notify();
    }
    changed
  }

  pub fn preview_status(&self) -> PreviewStatus {
    self.state.borrow().preview.status().clone()
  }

  /// The model of the last good preview.
  pub fn preview_model(&self) -> Option<Arc<daidalos_model::rebuild::Model>> {
    self.state.borrow().preview.model().cloned()
  }

  /// How many preview rebuilds started and how many were superseded (tests and the smoke run).
  pub fn preview_counts(&self) -> (u32, u32) {
    self.state.borrow().preview.counts()
  }

  /// What the editor draws over the viewport.
  pub fn overlay(&self) -> Vec<OverlayItem> {
    let values = self.values();
    let model = self.preview_model();
    let step = match self.mode {
      FormMode::Edit(id) => Some(id),
      FormMode::Create => model
        .as_ref()
        .and_then(|model| model.document().timeline().last().map(|step| step.id)),
    };
    let preview = model.as_deref().zip(step);
    self.editor.overlay_with(&values, &self.base, preview)
  }

  // ----- buttons and closing -----

  pub fn request(&self, request: Request) {
    self.state.borrow_mut().request = Some(request);
  }

  pub fn take_request(&self) -> Option<Request> {
    self.state.borrow_mut().request.take()
  }

  /// Stops the preview; the form accepts no more changes.
  pub fn close(&self) {
    {
      let mut state = self.state.borrow_mut();
      state.closed = true;
      state.preview.close();
    }
    self.notify();
  }

  /// The label of the first field that has a problem.
  fn problem_label(&self, view: &FormView) -> Option<&'static str> {
    let field = view.fields.iter().find(|field| field.status.is_problem())?;
    Some(
      self
        .descs
        .iter()
        .find(|desc| desc.id == field.id)
        .map_or("A field", |desc| desc.label),
    )
  }

  /// The command that makes or edits the step; `Err` is the message when the form is not valid.
  pub fn confirm(&self) -> Result<Command, String> {
    let values = self.values();
    let view = self.view();
    if let Some(label) = self.problem_label(&view) {
      return Err(format!("{label} needs attention."));
    }
    let kind = self
      .editor
      .build(&values, &self.base)
      .map_err(|problem| problem.message)?;
    let editor = Rc::clone(&self.editor);
    let label = self.editor.undo_label(self.mode);
    Ok(match self.mode {
      FormMode::Create => Command::new(label, move |document| editor.add(document, kind).map(Some)),
      FormMode::Edit(id) => Command::new(label, move |document| {
        editor.replace(document, id, kind).map(|()| Some(id))
      }),
    })
  }
}
