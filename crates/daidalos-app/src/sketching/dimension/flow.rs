//! The dimension tool as a state machine (pure): pick the entities, move the pointer to place the label, click, type the value
//! as an expression (`12`, `width / 2`, `2 * r`), Enter. An existing dimension is edited by starting at the last step.

use daidalos_model::document::Document;
use daidalos_sketch::{ConstraintId, Dimension, EntityId, Sketch};

use super::layout::{default_offset, offset_for};
use super::plan::{DimTool, Step, expr_kind, field_name, plan};
use crate::forms::expr::{ExprStatus, check_expression};
use crate::sketching::constrain::describe::value_text;
use crate::sketching::geom::Pt;
use crate::sketching::numeric::{Field, NumericInput};
use crate::tools::event::ToolKey;

/// A dimension that is ready to be added (or changed).
#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
  /// With the value the user gave.
  pub dimension: Dimension,
  /// The text the value was typed as, when it is an expression and not just a number.
  pub expression: Option<String>,
  /// Where the label was put (see `layout`).
  pub offset: f64,
  /// The constraint that is edited; `None` adds a new one.
  pub editing: Option<ConstraintId>,
}

/// What a click or key did.
#[derive(Clone, Debug, PartialEq)]
pub enum Reaction {
  Used,
  Commit(Commit),
  /// A problem to tell the user about; the flow goes on.
  Failed(String),
}

#[derive(Clone, Debug)]
enum Stage {
  /// Entities are being picked.
  Pick,
  /// The dimension is known and its label follows the pointer.
  Place(Dimension),
  /// The label is fixed and the value is typed.
  Enter {
    dimension: Dimension,
    offset: f64,
    editing: Option<ConstraintId>,
  },
}

pub struct DimFlow {
  tool: DimTool,
  picked: Vec<EntityId>,
  stage: Stage,
  pointer: Pt,
  numeric: NumericInput,
}

/// What the overlay shows of the flow.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
  pub dimension: Dimension,
  pub offset: f64,
  pub text: String,
}

fn entry(dimension: &Dimension) -> NumericInput {
  NumericInput::free(&[Field {
    label: field_name(dimension),
    kind: expr_kind(dimension),
  }])
}

impl DimFlow {
  pub fn new(tool: DimTool) -> Self {
    Self {
      tool,
      picked: Vec::new(),
      stage: Stage::Pick,
      pointer: (0.0, 0.0),
      numeric: NumericInput::new(&[]),
    }
  }

  /// Starts with entities that are selected already: straight to placing the label when they make a dimension.
  pub fn with_picks(sketch: &Sketch, tool: DimTool, picks: &[EntityId]) -> Self {
    let mut flow = Self::new(tool);
    if let Ok(Step::Ready(dimension) | Step::Maybe(dimension)) = plan(sketch, tool, picks) {
      flow.picked = picks.to_vec();
      flow.stage = Stage::Place(dimension);
    }
    flow
  }

  /// Edits a dimension that is in the sketch: the value is typed, `expression` is what it was typed as before.
  pub fn edit(sketch: &Sketch, id: ConstraintId, expression: Option<&str>, offset: f64) -> Option<Self> {
    let daidalos_sketch::Constraint::Dimension(dimension) = *sketch.constraint(id).ok()? else {
      return None;
    };
    let mut flow = Self::new(DimTool::Smart);
    flow.numeric = entry(&dimension);
    if let Some(text) = expression {
      flow.numeric.set_text(0, text);
    }
    flow.stage = Stage::Enter {
      dimension,
      offset,
      editing: Some(id),
    };
    Some(flow)
  }

  pub fn tool(&self) -> DimTool {
    self.tool
  }

  /// The entities picked so far (they are highlighted).
  pub fn picked(&self) -> &[EntityId] {
    &self.picked
  }

  pub fn is_entering(&self) -> bool {
    matches!(self.stage, Stage::Enter { .. })
  }

  pub fn hint(&self) -> String {
    match &self.stage {
      Stage::Pick => format!("{}: click the entities to dimension; Esc leaves.", self.tool.label()),
      Stage::Place(_) => "Move the pointer to place the label and click; Enter takes the default place.".into(),
      Stage::Enter { .. } => "Type the value (10 mm, width / 2, a parameter) and press Enter; Esc goes back.".into(),
    }
  }

  pub fn moved(&mut self, p: Pt) {
    self.pointer = p;
  }

  /// A click on `entity` (the nearest one) or on empty space.
  pub fn click(&mut self, sketch: &Sketch, entity: Option<EntityId>, p: Pt) -> Reaction {
    self.pointer = p;
    match self.stage.clone() {
      Stage::Pick => self.pick(sketch, entity),
      Stage::Place(dimension) => {
        self.fix_label(sketch, dimension);
        Reaction::Used
      }
      Stage::Enter { .. } => Reaction::Used,
    }
  }

  fn pick(&mut self, sketch: &Sketch, entity: Option<EntityId>) -> Reaction {
    let Some(id) = entity else {
      return self.settle(sketch);
    };
    if self.picked.contains(&id) {
      return Reaction::Used;
    }
    self.picked.push(id);
    match plan(sketch, self.tool, &self.picked) {
      Ok(Step::Ready(dimension)) => {
        self.stage = Stage::Place(dimension);
        Reaction::Used
      }
      Ok(_) => Reaction::Used,
      Err(message) => {
        self.picked.pop();
        Reaction::Failed(message)
      }
    }
  }

  /// A click on nothing (or Enter) with one line picked takes the dimension that line alone makes.
  fn settle(&mut self, sketch: &Sketch) -> Reaction {
    if let Ok(Step::Maybe(dimension)) = plan(sketch, self.tool, &self.picked) {
      self.stage = Stage::Place(dimension);
    }
    Reaction::Used
  }

  fn fix_label(&mut self, sketch: &Sketch, dimension: Dimension) {
    let offset = offset_for(sketch, &dimension, self.pointer).unwrap_or_else(|| default_offset(sketch, &dimension));
    self.numeric = entry(&dimension);
    self.stage = Stage::Enter {
      dimension,
      offset,
      editing: None,
    };
  }

  /// The label is where the pointer is: for the overlay while it is placed, and the offset that is kept.
  fn current_offset(&self, sketch: &Sketch, dimension: &Dimension, fixed: Option<f64>) -> f64 {
    fixed
      .or_else(|| offset_for(sketch, dimension, self.pointer))
      .unwrap_or_else(|| default_offset(sketch, dimension))
  }

  /// What the overlay draws: the dimension with the label at the pointer or where it was put, and its text.
  pub fn preview(&self, sketch: &Sketch, document: &Document) -> Option<Preview> {
    match &self.stage {
      Stage::Pick => None,
      Stage::Place(dimension) => Some(Preview {
        dimension: *dimension,
        offset: self.current_offset(sketch, dimension, None),
        text: value_text(dimension),
      }),
      Stage::Enter { dimension, offset, .. } => Some(Preview {
        dimension: *dimension,
        offset: *offset,
        text: self.entry_text(dimension, document),
      }),
    }
  }

  /// `Length: width / 2| = 10 mm`, or the problem with the text.
  fn entry_text(&self, dimension: &Dimension, document: &Document) -> String {
    let shown = self.numeric.display(&[value_text(dimension)], document);
    let text = self.numeric.text(0).replace(',', ".");
    if text.is_empty() {
      return shown;
    }
    match check_expression(&text, expr_kind(dimension), document) {
      ExprStatus::Value(value) if self.numeric.expression(0, document).is_some() => format!("{shown} = {}", value.text),
      ExprStatus::Error(problem) => format!("{shown}  ({})", problem.message),
      _ => shown,
    }
  }

  /// Escape: one step back; false when there is nothing to go back from (the tool ends).
  pub fn back(&mut self) -> bool {
    if self.numeric.is_typing() {
      self.numeric.clear();
      return true;
    }
    match self.stage.clone() {
      Stage::Enter { editing: Some(_), .. } => false,
      Stage::Enter { dimension, .. } => {
        self.stage = Stage::Place(dimension);
        true
      }
      Stage::Place(_) => {
        self.picked.clear();
        self.stage = Stage::Pick;
        true
      }
      Stage::Pick => {
        let had = !self.picked.is_empty();
        self.picked.clear();
        had
      }
    }
  }

  /// Enter: place the label where the pointer is, or commit the value.
  pub fn accept(&mut self, sketch: &Sketch, document: &Document) -> Reaction {
    match self.stage.clone() {
      Stage::Pick => self.settle(sketch),
      Stage::Place(dimension) => {
        self.fix_label(sketch, dimension);
        Reaction::Used
      }
      Stage::Enter {
        dimension,
        offset,
        editing,
      } => self.commit(dimension, (offset, editing), document),
    }
  }

  fn commit(
    &mut self,
    dimension: Dimension,
    (offset, editing): (f64, Option<ConstraintId>),
    document: &Document,
  ) -> Reaction {
    if self.numeric.has_error(document) {
      return Reaction::Failed("The value cannot be evaluated.".into());
    }
    let value = self.numeric.value(0, document);
    let made = value.map_or(dimension, |value| dimension.with_value(value));
    if let Some(problem) = value_problem(&made) {
      return Reaction::Failed(problem);
    }
    Reaction::Commit(Commit {
      dimension: made,
      expression: self.numeric.expression(0, document),
      offset,
      editing,
    })
  }

  /// A key while the value is typed.
  pub fn key(&mut self, key: ToolKey) -> bool {
    self.is_entering() && self.numeric.key(key)
  }
}

/// What is wrong with the value of a dimension, if anything: sizes must be greater than zero.
fn value_problem(dimension: &Dimension) -> Option<String> {
  let positive = match *dimension {
    Dimension::Length { value, .. } | Dimension::Radius { value, .. } | Dimension::Diameter { value, .. } => {
      value > 0.0
    }
    Dimension::Distance { value, .. } => value >= 0.0,
    Dimension::Angle { value, .. } => value.is_finite(),
  };
  (!positive).then(|| format!("{} must be greater than zero.", field_name(dimension)))
}
