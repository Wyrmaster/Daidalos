//! The pattern tools: select the entities to repeat (click them, or select them before choosing the tool) and press
//! Enter; a circular pattern then asks for its centre. The counts, spacing and angle are fields of a form in the
//! properties panel (expressions, like the feature dialogs) with a live preview in the sketch; OK stores one undo step
//! ("Sketch: Rectangular Pattern"), Cancel or Esc leaves the sketch as it was.

use std::rc::Rc;

use daidalos_model::document::{Document, SketchStep, StepId, StepKind};
use daidalos_sketch::{CircularPattern, EditResult, EntityId, RectangularPattern, Sketch};

use super::preview_items;
use crate::forms::editor::StepEditor;
use crate::forms::expr::{ExprKind, ExprStatus, check_expression, format_number};
use crate::forms::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues};
use crate::forms::preview::OverlayOnly;
use crate::forms::session::{FormMode, FormSession, Request as FormRequest};
use crate::sketching::draw::{Ctx, DrawResult, Drawing, Failure, Input, Outcome, Request};
use crate::sketching::geom::{Pt, sample};
use crate::sketching::pick::nearest;
use crate::sketching::snap::Snapped;
use crate::sketching::work::{Work, solve_checked};
use crate::tools::event::ToolKey;
use crate::tools::overlay::{FieldBox, OverlayItem, SketchFrame, Stroke};
use crate::tools::tool::ToolHost;

pub const RECT_ID: &str = "pattern-rect";
pub const CIRC_ID: &str = "pattern-circ";

const COUNT_X: &str = "count-x";
const SPACING_X: &str = "spacing-x";
const COUNT_Y: &str = "count-y";
const SPACING_Y: &str = "spacing-y";
const COUNT: &str = "count";
const ANGLE: &str = "angle";
const CONSTRAIN: &str = "constrain";

/// What the pick tool waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
  Entities,
  /// A circular pattern: the point it turns about.
  Center,
}

/// Selects the entities of a pattern, then hands over to the panel.
pub struct PatternPick {
  circular: bool,
  phase: Phase,
  pointer: Option<Snapped>,
  request: Option<Request>,
}

impl PatternPick {
  pub fn new(circular: bool) -> Self {
    Self {
      circular,
      phase: Phase::Entities,
      pointer: None,
      request: None,
    }
  }

  fn toggle(ctx: &mut Ctx, p: Pt) -> DrawResult {
    let Some(hit) = nearest(ctx.sketch, p, ctx.tolerance) else {
      return Ok(Outcome::Handled);
    };
    match ctx.selected.iter().position(|known| *known == hit) {
      Some(index) => {
        ctx.selected.remove(index);
      }
      None => ctx.selected.push(hit),
    }
    Ok(Outcome::Handled)
  }

  fn request(&mut self, ctx: &Ctx, center: Pt) {
    self.request = Some(Request::Pattern {
      circular: self.circular,
      entities: ctx.selected.clone(),
      center,
    });
    self.phase = Phase::Entities;
  }

  fn accept(&mut self, ctx: &Ctx) -> DrawResult {
    if ctx.selected.is_empty() {
      return Err(Failure::new("Select the entities to repeat first."));
    }
    if self.circular {
      self.phase = Phase::Center;
    } else {
      self.request(ctx, (0.0, 0.0));
    }
    Ok(Outcome::Handled)
  }

  fn click(&mut self, p: Pt, ctx: &mut Ctx) -> DrawResult {
    if self.phase == Phase::Entities {
      return Self::toggle(ctx, p);
    }
    let center = ctx.snap(p, None).point;
    self.request(ctx, center);
    Ok(Outcome::Handled)
  }
}

impl Drawing for PatternPick {
  fn id(&self) -> &'static str {
    if self.circular { CIRC_ID } else { RECT_ID }
  }

  fn hint(&self) -> String {
    match self.phase {
      Phase::Entities => "Pattern: click the entities to repeat, then press Enter. Esc leaves.".into(),
      Phase::Center => "Pattern: click the center to turn about.".into(),
    }
  }

  fn is_busy(&self) -> bool {
    self.phase == Phase::Center
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) => {
        self.pointer = (self.phase == Phase::Center).then(|| ctx.snap(p, None));
        Ok(Outcome::Handled)
      }
      Input::Click(p) => self.click(p, ctx),
      Input::Accept | Input::Finish if self.phase == Phase::Entities => self.accept(ctx),
      Input::Back if self.phase == Phase::Center => {
        self.phase = Phase::Entities;
        Ok(Outcome::Handled)
      }
      Input::Back if !ctx.selected.is_empty() => {
        ctx.selected.clear();
        Ok(Outcome::Handled)
      }
      _ => Ok(Outcome::Ignored),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    self.pointer.iter().map(|snapped| ctx.mark(snapped.point)).collect()
  }

  fn readout(&self, _: &Ctx) -> Option<Vec<FieldBox>> {
    None
  }

  fn pointer(&self) -> Option<&Snapped> {
    self.pointer.as_ref()
  }

  fn reset(&mut self) {
    self.phase = Phase::Entities;
    self.pointer = None;
  }

  fn take_request(&mut self) -> Option<Request> {
    self.request.take()
  }
}

// ----- the form -----

/// The fields of a pattern and what makes it: an editor of the sketch step.
pub struct PatternEditor {
  step: StepId,
  frame: SketchFrame,
  circular: bool,
  entities: Vec<EntityId>,
  center: Pt,
}

fn field(id: &'static str, label: &'static str, hint: &'static str, kind: FieldKind) -> FieldDesc {
  let range = match &kind {
    FieldKind::Expression(ExprKind::Count) => Some((1.0, 1000.0)),
    _ => None,
  };
  FieldDesc {
    id,
    label,
    hint,
    kind,
    range,
  }
}

fn constrain_field() -> FieldDesc {
  field(
    CONSTRAIN,
    "Keep circles equal",
    "Constrain every copied circle to the radius of its original",
    FieldKind::Bool,
  )
}

/// The size of the selected entities (width, height), for a spacing that leaves a gap.
fn extent_of(sketch: &Sketch, entities: &[EntityId]) -> (f64, f64) {
  let points: Vec<Pt> = entities.iter().flat_map(|id| sample(sketch, *id)).collect();
  let spread = |pick: fn(&Pt) -> f64| {
    let (low, high) = points
      .iter()
      .map(pick)
      .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
        (low.min(v), high.max(v))
      });
    if high >= low { high - low } else { 0.0 }
  };
  (spread(|p| p.0), spread(|p| p.1))
}

fn spacing_text(size: f64) -> String {
  let value = if size > 1e-6 {
    (size * 15.0).round() / 10.0
  } else {
    10.0
  };
  format!("{} mm", format_number(value))
}

impl PatternEditor {
  pub fn new(step: StepId, frame: SketchFrame, circular: bool, entities: Vec<EntityId>, center: Pt) -> Self {
    Self {
      step,
      frame,
      circular,
      entities,
      center,
    }
  }

  fn number(values: &FormValues, id: &'static str, kind: ExprKind, document: &Document) -> Result<f64, FormProblem> {
    match check_expression(values.text(id), kind, document) {
      ExprStatus::Value(value) => Ok(value.base),
      _ => Err(FormProblem::on(id, "Enter a value.")),
    }
  }

  fn step_of(&self, document: &Document) -> Result<SketchStep, FormProblem> {
    match document.step(self.step).map(|step| &step.kind) {
      Some(StepKind::Sketch(step)) => Ok(step.clone()),
      _ => Err(FormProblem::general("The sketch is gone.")),
    }
  }

  /// The pattern applied to the stored sketch with the values of the form.
  fn made(&self, values: &FormValues, document: &Document) -> Result<(SketchStep, Sketch, EditResult), FormProblem> {
    let step = self.step_of(document)?;
    let mut sketch = Sketch::from_data(&step.sketch).map_err(|error| FormProblem::general(error.to_string()))?;
    let constrain = values.flag(CONSTRAIN);
    let result = if self.circular {
      self.circular_pattern(&mut sketch, values, document, constrain)?
    } else {
      self.rectangular_pattern(&mut sketch, values, document, constrain)?
    };
    Ok((step, sketch, result))
  }

  fn rectangular_pattern(
    &self,
    sketch: &mut Sketch,
    values: &FormValues,
    document: &Document,
    constrain: bool,
  ) -> Result<EditResult, FormProblem> {
    let count = |id| Self::number(values, id, ExprKind::Count, document);
    let spacing = |id| Self::number(values, id, ExprKind::Length, document);
    let pattern = RectangularPattern {
      x_count: count(COUNT_X)? as usize,
      x_step: (spacing(SPACING_X)?, 0.0),
      y_count: count(COUNT_Y)? as usize,
      y_step: (0.0, spacing(SPACING_Y)?),
    };
    sketch
      .rectangular_pattern(&self.entities, &pattern, constrain)
      .map_err(|error| FormProblem::general(error.to_string()))
  }

  fn circular_pattern(
    &self,
    sketch: &mut Sketch,
    values: &FormValues,
    document: &Document,
    constrain: bool,
  ) -> Result<EditResult, FormProblem> {
    let pattern = CircularPattern {
      center: self.center,
      count: Self::number(values, COUNT, ExprKind::Count, document)? as usize,
      angle: Self::number(values, ANGLE, ExprKind::Angle, document)?,
    };
    sketch
      .circular_pattern(&self.entities, &pattern, constrain)
      .map_err(|error| FormProblem::general(error.to_string()))
  }
}

impl StepEditor for PatternEditor {
  fn title(&self) -> &'static str {
    if self.circular {
      "Circular Pattern"
    } else {
      "Rectangular Pattern"
    }
  }

  fn icon(&self) -> &'static str {
    if self.circular {
      "daidalos-sketch-pattern-circ-symbolic"
    } else {
      "daidalos-sketch-pattern-rect-symbolic"
    }
  }

  fn heading(&self, _: FormMode) -> String {
    self.title().to_string()
  }

  fn undo_label(&self, _: FormMode) -> String {
    format!("Sketch: {}", self.title())
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let count = FieldKind::Expression(ExprKind::Count);
    let length = FieldKind::Expression(ExprKind::Length);
    if self.circular {
      let mut count = field(COUNT, "Count", "Instances, the original included (at most 1001)", count);
      count.range = Some((2.0, 1001.0));
      return vec![
        count,
        field(
          ANGLE,
          "Angle",
          "360 deg spreads them evenly around",
          FieldKind::Expression(ExprKind::Angle),
        ),
        constrain_field(),
      ];
    }
    vec![
      field(
        COUNT_X,
        "Count along x",
        "Instances, the original included (x times y at most 1001)",
        count.clone(),
      ),
      field(
        SPACING_X,
        "Spacing along x",
        "A length or an expression",
        length.clone(),
      ),
      field(
        COUNT_Y,
        "Count along y",
        "Instances, the original included (x times y at most 1001)",
        count,
      ),
      field(SPACING_Y, "Spacing along y", "A length or an expression", length),
      constrain_field(),
    ]
  }

  fn defaults(&self, document: &Document) -> FormValues {
    let mut values = FormValues::default();
    let size = self
      .step_of(document)
      .ok()
      .and_then(|step| Sketch::from_data(&step.sketch).ok())
      .map_or((0.0, 0.0), |sketch| extent_of(&sketch, &self.entities));
    if self.circular {
      values.set(COUNT, FieldValue::Text("6".into()));
      values.set(ANGLE, FieldValue::Text("360 deg".into()));
    } else {
      values.set(COUNT_X, FieldValue::Text("3".into()));
      values.set(SPACING_X, FieldValue::Text(spacing_text(size.0)));
      values.set(COUNT_Y, FieldValue::Text("2".into()));
      values.set(SPACING_Y, FieldValue::Text(spacing_text(size.1)));
    }
    values.set(CONSTRAIN, FieldValue::Bool(true));
    values
  }

  fn load(&self, _: &StepKind, document: &Document) -> Result<FormValues, String> {
    Ok(self.defaults(document))
  }

  fn build(&self, values: &FormValues, document: &Document) -> Result<StepKind, FormProblem> {
    let (step, mut sketch, _) = self.made(values, document)?;
    solve_checked(&mut sketch).map_err(FormProblem::general)?;
    Ok(StepKind::Sketch(SketchStep {
      sketch: sketch.to_data(),
      ..step
    }))
  }

  fn overlay(&self, values: &FormValues, document: &Document) -> Vec<OverlayItem> {
    match self.made(values, document) {
      Ok((_, sketch, result)) => preview_items(&sketch, &result.created_entities, self.frame, Stroke::Preview),
      Err(_) => Vec::new(),
    }
  }
}

// ----- the panel in the sketch tool -----

/// The open pattern panel of a sketch tool.
pub struct Panel {
  pub form: Rc<FormSession>,
}

impl Work {
  /// A drawing asked for something the sketch tool does.
  pub fn open_panel(&mut self, request: Request, host: &mut dyn ToolHost) {
    let Request::Pattern {
      circular,
      entities,
      center,
    } = request;
    let editor = Rc::new(PatternEditor::new(self.step, self.frame, circular, entities, center));
    let made = FormSession::new(editor, host.document(), FormMode::Edit(self.step), Rc::new(OverlayOnly));
    match made {
      Ok(form) => {
        host.present_form(Rc::clone(&form));
        self.panel = Some(Panel { form });
        self.touch_view();
      }
      Err(message) => host.report_error(&message),
    }
  }

  /// Takes what the panel's buttons asked for, and closes it when the document changed under it.
  pub fn panel_tick(&mut self, host: &mut dyn ToolHost, now: Option<u64>) {
    let Some(form) = self.panel.as_ref().map(|panel| Rc::clone(&panel.form)) else {
      return;
    };
    if !form.is_based_on(&host.document()) {
      return self.close_panel(host);
    }
    if let Some(now) = now {
      form.tick(now);
    }
    match form.take_request() {
      Some(FormRequest::Confirm) => self.confirm_panel(&form, host),
      Some(FormRequest::Cancel) => self.close_panel(host),
      None => {}
    }
  }

  fn confirm_panel(&mut self, form: &FormSession, host: &mut dyn ToolHost) {
    match form.confirm().and_then(|command| host.execute(command)) {
      Ok(_) => self.close_panel(host),
      Err(message) => host.report_error(&message),
    }
  }

  pub fn close_panel(&mut self, host: &mut dyn ToolHost) {
    if let Some(panel) = self.panel.take() {
      panel.form.close();
      host.close_form();
      self.selected.clear();
      self.drawing = None;
      self.mirror_selection(host);
      self.touch_view();
    }
  }

  /// Escape and Enter while the panel is open; false when the panel is not.
  pub fn panel_key(&mut self, key: ToolKey) -> bool {
    let Some(panel) = self.panel.as_ref() else {
      return false;
    };
    match key {
      ToolKey::Escape => panel.form.request(FormRequest::Cancel),
      ToolKey::Enter => panel.form.request(FormRequest::Confirm),
      _ => {}
    }
    true
  }

  /// What the panel's form draws.
  pub fn panel_items(&self) -> Vec<OverlayItem> {
    self
      .panel
      .as_ref()
      .map(|panel| panel.form.overlay())
      .unwrap_or_default()
  }
}
