//! `FormSession`: the state of one open feature form (pure, no GTK). It holds the values, checks every field, schedules
//! the live preview on a scratch copy of the document, and turns the values into a `Command` when the user confirms.
//! The widgets (`widgets.rs`) only read `view()` and call the setters; the tool (`tools/feature.rs`) drives `tick`.
//!
//! The real history and document are never touched here: the preview works on a clone with its own engine, and the
//! document changes only when the command is executed by the host.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Weak};

use daidalos_model::document::{BodyId, Document, StepId, StepKind};
use daidalos_model::rebuild::Model;

use super::editor::StepEditor;
use super::expr::{ExprKind, ExprStatus, check_expression};
use super::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::HandleContext;
use super::handles::{self, HandleSpec};
use super::preview::{PreviewBackend, PreviewController, PreviewStatus};
use super::route::Target;
use crate::tools::command::Command;
use crate::tools::overlay::OverlayItem;
use crate::viewport::handles::HandleModel;
use crate::viewport::selection::SelectionItem;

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
  /// What the last pick for the field said (an item that did not fit, a sketch without a closed profile); it stays
  /// until the next pick of the field.
  pub note: Option<String>,
}

/// Everything a widget needs to draw the form's state.
#[derive(Clone, Debug, PartialEq)]
pub struct FormView {
  pub fields: Vec<FieldView>,
  pub can_confirm: bool,
  pub preview: PreviewStatus,
  /// A problem that belongs to no field.
  pub problem: Option<String>,
  /// What the last pick for no field in particular said (items that fit no field).
  pub note: Option<String>,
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
  /// What picks said, per field (`None`: the form).
  notes: Vec<(Option<&'static str>, String)>,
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
  /// The reference field whose "Select" toggle is on (set by the picker).
  selecting: Cell<Option<(&'static str, RefKind)>>,
  observers: RefCell<Vec<Rc<dyn Fn()>>>,
  base_model: RefCell<Option<Arc<Model>>>,
  bounds_cache: super::handle_geometry::BoundsCache,
  /// The last document that passed the deep comparison of [`FormSession::is_based_on`] (a weak handle keeps its address
  /// from being reused), so each new document is compared once.
  accepted: RefCell<Weak<Document>>,
}

fn note_of(notes: &[(Option<&'static str>, String)], field: Option<&'static str>) -> Option<String> {
  notes.iter().find(|(id, _)| *id == field).map(|(_, text)| text.clone())
}

fn profile_value(item: &SelectionItem) -> Option<RefValue> {
  match item {
    SelectionItem::Profile { sketch, profile } => Some(RefValue::Profile(daidalos_model::document::ProfileRef {
      sketch: StepId(*sketch),
      profile: *profile,
    })),
    _ => None,
  }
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
        notes: Vec::new(),
      }),
      observers: RefCell::default(),
      picking: Cell::new(false),
      selecting: Cell::new(None),
      base_model: RefCell::default(),
      bounds_cache: RefCell::default(),
      accepted: RefCell::new(Weak::new()),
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

  /// What a pick said for a field (`None`: for the form); an empty text takes the note away.
  pub fn set_note(&self, field: Option<&'static str>, text: &str) {
    {
      let mut state = self.state.borrow_mut();
      let before = note_of(&state.notes, field);
      let after = (!text.is_empty()).then(|| text.to_string());
      if state.closed || before == after {
        return;
      }
      state.notes.retain(|(id, _)| *id != field);
      state.notes.extend(after.map(|text| (field, text)));
      state.revision += 1;
    }
    self.notify();
  }

  /// The reference fields a pick can fill now: visible, not fixed, with the pick rules for the current values.
  pub fn pick_targets(&self) -> Vec<Target> {
    let values = self.values();
    self
      .descs
      .iter()
      .filter(|desc| self.visible(desc, &values) && self.locked(desc.id).is_none())
      .filter_map(|desc| {
        let (kind, multiple) = match desc.kind {
          FieldKind::Reference { kind, multiple } => (kind, multiple),
          FieldKind::OptionalRefs(kind) | FieldKind::List { kind, .. } => (kind, true),
          _ => return None,
        };
        Some(Target {
          id: desc.id,
          kind,
          rules: self.editor.pick_rules(desc.id, &values),
          multiple,
          filled: !values.refs(desc.id).is_empty(),
        })
      })
      .collect()
  }

  /// The first required reference field that is still empty and can be picked in the viewport: what the form waits for.
  pub fn waiting(&self) -> Option<(&'static str, RefKind)> {
    let values = self.values();
    self.descs.iter().find_map(|desc| {
      let kind = match desc.kind {
        FieldKind::Reference { kind, .. } | FieldKind::List { kind, .. } => kind,
        _ => return None,
      };
      let open = self.visible(desc, &values) && values.refs(desc.id).is_empty();
      (open && super::capture::filter_for(kind).is_some()).then_some((desc.id, kind))
    })
  }

  /// What the form takes more of while nothing is waited for: the first field that holds something and takes several (a
  /// list of sections, the tools of a combine). Its pick filter stays on, so the next click is a pick of that kind too.
  pub fn collecting(&self) -> Option<(&'static str, RefKind)> {
    let values = self.values();
    self.descs.iter().find_map(|desc| {
      let kind = match desc.kind {
        FieldKind::Reference { kind, multiple: true }
        | FieldKind::List { kind, .. }
        | FieldKind::OptionalRefs(kind) => kind,
        _ => return None,
      };
      let taking = self.visible(desc, &values) && !values.refs(desc.id).is_empty();
      (taking && super::capture::filter_for(kind).is_some()).then_some((desc.id, kind))
    })
  }

  /// Whether a plain click toggles the item (a form that takes several): an empty click then changes nothing.
  pub fn wants_additive(&self) -> bool {
    self.descs.iter().any(|desc| {
      matches!(
        desc.kind,
        FieldKind::Reference { multiple: true, .. } | FieldKind::OptionalRefs(_) | FieldKind::List { .. }
      )
    })
  }

  /// Takes the sketches and profiles of a selection made before the form opened into its profile fields (a sketch stands
  /// for its closed profiles; the note of the field says why a sketch gave none). The widgets' picker does the same for
  /// every kind of field once the panel is shown; this is what the tool does without it.
  pub fn take_profiles(&self, items: &[SelectionItem]) {
    let (picked, problem) = self.profiles_of_items(items);
    for desc in &self.descs {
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
      if picked.is_empty() {
        self.set_note(Some(desc.id), problem.as_deref().unwrap_or_default());
      } else {
        let take = if multiple { picked.len() } else { 1 };
        self.set_refs(desc.id, picked.iter().take(take).cloned().collect());
      }
    }
  }

  /// The profiles the sketches and profiles of the items stand for, and the first reason a sketch gave none.
  fn profiles_of_items(&self, items: &[SelectionItem]) -> (Vec<RefValue>, Option<String>) {
    let mut picked: Vec<RefValue> = Vec::new();
    let mut problem = None;
    for item in items.iter().filter(|item| item.sketch().is_some()) {
      let expanded = match item {
        SelectionItem::Profile { .. } => Ok(vec![*item]),
        other => other
          .sketch()
          .map_or(Ok(Vec::new()), |sketch| self.sketch_profiles(sketch)),
      };
      match expanded {
        Ok(profiles) => picked.extend(profiles.iter().filter_map(profile_value)),
        Err(message) => problem = problem.or(Some(message)),
      }
    }
    (picked, problem)
  }

  /// The path through the curve of a sketch (a sweep's path); the message says why a pick is none.
  pub fn path_through(&self, sketch: u64, element: u64) -> Result<daidalos_model::document::PathRef, String> {
    super::candidates::path_through(&self.base, StepId(sketch), element as usize)
      .ok_or_else(|| "That is not a curve that a path can follow (pick a line, an arc or a circle).".to_string())
  }

  /// The closed profiles of a sketch of the document, as selection items; the message says why there are none.
  pub fn sketch_profiles(&self, sketch: u64) -> Result<Vec<SelectionItem>, String> {
    let found = super::profiles::profiles_of_step(&self.base, StepId(sketch));
    if found.is_empty() {
      return Err("That sketch has no closed profile, so there is nothing to use.".to_string());
    }
    Ok(
      found
        .iter()
        .map(|info| SelectionItem::Profile {
          sketch,
          profile: info.reference.profile,
        })
        .collect(),
    )
  }

  /// Select mode of a face or edge field: while it is on the viewport shows the real model instead of the preview.
  pub fn set_picking(&self, on: bool) {
    if self.picking.replace(on) != on {
      self.notify();
    }
  }

  /// The field whose "Select" toggle is on, or none (the picker says).
  pub fn set_selecting(&self, field: Option<(&'static str, RefKind)>) {
    self.selecting.set(field);
  }

  /// The reference field that asks for a pick now: the one in select mode, else the first required one that is still
  /// empty (`waiting`). The origin axes and planes are pickable for an axis or plane field (FR-27).
  pub fn asked(&self) -> Option<(&'static str, RefKind)> {
    self.selecting.get().or_else(|| self.waiting())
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

  /// Whether the form was made from this document (an undo or another edit makes it stale). Showing or hiding a body
  /// does not: the dialog stays open and keeps asking (AC-27.8).
  pub fn is_based_on(&self, document: &Arc<Document>) -> bool {
    if Arc::ptr_eq(&self.base, document) || std::ptr::eq(self.accepted.borrow().as_ptr(), Arc::as_ptr(document)) {
      return true;
    }
    let same = self.base.same_except_visibility(document);
    if same {
      *self.accepted.borrow_mut() = Arc::downgrade(document);
    }
    same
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
      for field in &mut fields {
        field.note = note_of(&state.notes, Some(field.id));
      }
      let problem = self.find_problems(&state.values, &mut fields);
      state.checked = Some((state.revision, fields, problem));
    }
    let (_, fields, problem) = state.checked.clone().unwrap_or_default();
    let failed = matches!(state.preview.status(), PreviewStatus::Failed(_));
    FormView {
      note: note_of(&state.notes, None),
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
          note: None,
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

  /// Calls `read` with the model of the last good preview and the id of the step the form makes or edits.
  fn with_preview<R>(&self, read: impl FnOnce(Option<(&Model, StepId)>) -> R) -> R {
    let model = self.preview_model();
    let step = match self.mode {
      FormMode::Edit(id) => Some(id),
      FormMode::Create => model
        .as_ref()
        .and_then(|model| model.document().timeline().last().map(|step| step.id)),
    };
    read(model.as_deref().zip(step))
  }

  /// What the editor draws over the viewport.
  pub fn overlay(&self) -> Vec<OverlayItem> {
    let values = self.values();
    self.with_preview(|preview| self.editor.overlay_with(&values, &self.base, preview))
  }

  // ----- handles (FR-26) -----

  /// The model that is on screen when the dialog opens: handles of Move, Scale and the like sit on the bodies as they were.
  pub fn set_base_model(&self, model: Option<Arc<Model>>) {
    *self.base_model.borrow_mut() = model;
    self.notify();
  }

  fn handle_specs(&self) -> Vec<HandleSpec> {
    let values = self.values();
    let base = self.base_model.borrow().clone();
    self.with_preview(|preview| {
      let context = HandleContext {
        preview,
        base: base.as_deref(),
        cache: &self.bounds_cache,
      };
      self.editor.handles(&values, &self.base, &context)
    })
  }

  /// The handles for the viewport, from the field texts now (a handle follows what is typed in the field).
  pub fn handle_models(&self) -> Vec<HandleModel> {
    let values = self.values();
    self
      .handle_specs()
      .iter()
      .filter_map(|spec| handles::model_of(spec, values.text(spec.field), &self.base))
      .collect()
  }

  /// The text of the field handle `id` drives.
  pub fn handle_field_text(&self, id: &str) -> Option<String> {
    let field = self.handle_specs().into_iter().find(|spec| spec.id == id)?.field;
    Some(self.values().text(field).to_string())
  }

  /// Puts back the text a cancelled drag started from.
  pub fn restore_handle_text(&self, id: &str, text: &str) {
    if let Some(spec) = self.handle_specs().into_iter().find(|spec| spec.id == id) {
      self.set_text(spec.field, text);
    }
  }

  /// A drag gives handle `id` the value `world`: the field gets the number as text. A field that holds anything but a plain
  /// number is left alone (the handle is locked, but the text may have changed since it was asked for).
  pub fn set_handle_value(&self, id: &str, world: f64) {
    let values = self.values();
    let written = self
      .handle_specs()
      .into_iter()
      .find(|spec| spec.id == id && handles::is_plain_number(values.text(spec.field)))
      .and_then(|spec| {
        let range = self
          .descs()
          .iter()
          .find(|desc| desc.id == spec.field)
          .and_then(|desc| desc.range);
        handles::text_for(&spec, world, range).map(|text| (spec.field, text))
      });
    if let Some((field, text)) = written {
      self.set_text(field, &text);
    }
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
