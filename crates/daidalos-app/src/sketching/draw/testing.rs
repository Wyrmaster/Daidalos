//! Helpers for the tests of the drawing tools: a working sketch with a context, and scripted input.

use daidalos_model::document::Document;
use daidalos_sketch::{Constraint, ConstraintId, EntityId, EntityKind, Orientation, Sketch, SolveOptions};

use super::{Ctx, Drawing, Failure, Input, Outcome};
use crate::sketching::geom::Pt;
use crate::sketching::snap::SnapEnv;
use crate::tools::event::ToolKey;
use crate::tools::overlay::SketchFrame;

/// A sketch on the XY plane, a document and the snap settings, and a drawing running on them.
pub struct Rig {
  pub sketch: Sketch,
  pub document: Document,
  pub construction: bool,
  pub grid: Option<f64>,
  pub tolerance: f64,
  pub no_inference: bool,
  pub commits: usize,
  /// The expressions the drawings kept with their dimensions.
  pub expressions: Vec<(ConstraintId, String)>,
  pub env: SnapEnv,
  pub selected: Vec<EntityId>,
  /// What the drawings told the user (the toasts).
  pub notes: Vec<String>,
  /// Stands for `Work::rev`: counts the inputs.
  pub rev: u64,
}

impl Default for Rig {
  fn default() -> Self {
    Self {
      sketch: Sketch::new(),
      document: Document::new(),
      construction: false,
      grid: None,
      tolerance: 0.5,
      no_inference: false,
      commits: 0,
      expressions: Vec::new(),
      env: SnapEnv::default(),
      selected: Vec::new(),
      notes: Vec::new(),
      rev: 0,
    }
  }
}

impl Rig {
  pub fn feed(&mut self, drawing: &mut dyn Drawing, input: Input) -> Result<Outcome, Failure> {
    let mut ctx = Ctx {
      sketch: &mut self.sketch,
      document: &self.document,
      frame: SketchFrame::from_plane(&daidalos_kernel::Plane::XY),
      construction: self.construction,
      tolerance: self.tolerance,
      grid: self.grid,
      no_inference: self.no_inference,
      expressions: &mut self.expressions,
      env: &self.env,
      selected: &mut self.selected,
      notes: &mut self.notes,
      rev: self.rev,
    };
    let outcome = drawing.input(input, &mut ctx);
    self.rev += 1;
    if outcome == Ok(Outcome::Committed) {
      self.commits += 1;
    }
    outcome
  }

  /// Moves to the point and clicks.
  pub fn click(&mut self, drawing: &mut dyn Drawing, at: Pt) -> Outcome {
    self.feed(drawing, Input::Move(at)).unwrap();
    self.feed(drawing, Input::Click(at)).unwrap()
  }

  pub fn type_text(&mut self, drawing: &mut dyn Drawing, text: &str) {
    for c in text.chars() {
      assert_eq!(
        self.feed(drawing, Input::Key(ToolKey::Char(c))),
        Ok(Outcome::Handled),
        "{c}"
      );
    }
  }

  pub fn readout(&self, drawing: &dyn Drawing) -> Option<String> {
    let mut unused = Vec::new();
    let ctx = Ctx {
      sketch: &mut self.sketch.clone(),
      document: &self.document,
      frame: SketchFrame::from_plane(&daidalos_kernel::Plane::XY),
      construction: self.construction,
      tolerance: self.tolerance,
      grid: self.grid,
      no_inference: self.no_inference,
      expressions: &mut unused,
      env: &self.env,
      selected: &mut self.selected.clone(),
      notes: &mut Vec::new(),
      rev: self.rev,
    };
    drawing
      .readout(&ctx)
      .map(|boxes| crate::sketching::numeric::text_of(&boxes))
  }

  /// What the drawing draws for the rig's sketch.
  pub fn overlay(&self, drawing: &dyn Drawing) -> Vec<crate::tools::overlay::OverlayItem> {
    let mut unused = Vec::new();
    let ctx = Ctx {
      sketch: &mut self.sketch.clone(),
      document: &self.document,
      frame: SketchFrame::from_plane(&daidalos_kernel::Plane::XY),
      construction: self.construction,
      tolerance: self.tolerance,
      grid: self.grid,
      no_inference: self.no_inference,
      expressions: &mut unused,
      env: &self.env,
      selected: &mut self.selected.clone(),
      notes: &mut Vec::new(),
      rev: self.rev,
    };
    drawing.overlay(&ctx)
  }

  pub fn count(&self, matcher: impl Fn(&EntityKind) -> bool) -> usize {
    self.sketch.entities().filter(|(_, e)| matcher(&e.kind)).count()
  }

  pub fn lines(&self) -> usize {
    self.count(|kind| matches!(kind, EntityKind::Line { .. }))
  }

  pub fn points(&self) -> usize {
    self.count(|kind| matches!(kind, EntityKind::Point { .. }))
  }

  pub fn constraints_where(&self, matcher: impl Fn(&Constraint) -> bool) -> usize {
    self.sketch.constraints().filter(|(_, c)| matcher(c)).count()
  }

  pub fn horizontals(&self) -> usize {
    self.constraints_where(|c| matches!(c, Constraint::Orientation(Orientation::Horizontal { .. })))
  }

  pub fn verticals(&self) -> usize {
    self.constraints_where(|c| matches!(c, Constraint::Orientation(Orientation::Vertical { .. })))
  }

  /// Solves and returns the largest residual: a drawing must leave the sketch consistent.
  pub fn residual(&mut self) -> f64 {
    self.sketch.solve(&SolveOptions::default()).unwrap();
    self.sketch.max_residual()
  }

  pub fn entity_ids(&self) -> Vec<EntityId> {
    self.sketch.entities().map(|(id, _)| id).collect()
  }
}
