//! The constraint tools, the dimension tool, glyph selection and dragging of sketch mode (T-36): the parts of `Work` that
//! belong to them. Everything that changes the sketch goes through `Work::store_as`, one undo step each.

use std::collections::HashMap;
use std::rc::Rc;

use daidalos_model::document::Document;
use daidalos_sketch::{Constraint, ConstraintId, Dimension, EntityId, EntityState, Sketch};
use glam::Vec2;

use super::constrain::apply::{Refusal, apply, revalue};
use super::constrain::describe::{kind_name, value_text};
use super::constrain::kind::ConstraintTool;
use super::constrain::plan::{Plan, plan};
use super::dimension::flow::{Commit, DimFlow, Reaction};
use super::dimension::items::dimension_items;
use super::dimension::layout::{Layout, default_offset, layout};
use super::dimension::plan::DimTool;
use super::drag::Grab;
use super::geom::Pt;
use super::glyphs::{GlyphMarks, glyph_items, nearest as nearest_glyph};
use super::pick::{nearest, nearest_of};
use super::profile::profile_at;
use super::status::{offenders, status_line};
use super::work::SNAP_PIXELS;
use super::work::{Picking, Work};
use crate::tools::event::ToolKey;
use crate::tools::overlay::{OverlayItem, Stroke};
use crate::tools::tool::{ToolHost, ToolStatus};

/// Whether a click may find points for this tool: tools that work on lines and circles only leave them out.
fn wants_points(tool: ConstraintTool) -> bool {
  !matches!(
    tool,
    ConstraintTool::Parallel | ConstraintTool::Perpendicular | ConstraintTool::Tangent | ConstraintTool::Equal
  )
}

/// The laid out dimensions of the sketch being edited, for one state of the sketch and one zoom.
#[derive(Default)]
pub struct ShapeCache {
  pub key: Option<(u64, i64)>,
  pub shapes: HashMap<usize, Option<Rc<Layout>>>,
}

/// Whether any number of the sketch moved by more than a tenth of a micrometre (the solver's own accuracy is about 1e-6).
fn moved_anything(before: &Sketch, after: &Sketch) -> bool {
  before.params().len() != after.params().len()
    || before
      .params()
      .iter()
      .zip(after.params())
      .any(|(a, b)| (a - b).abs() > 1e-4)
}

impl Work {
  // ----- which tool is active -----

  /// Ends whatever drawing, constraint or dimension tool is active.
  pub fn leave_modes(&mut self) {
    self.drawing = None;
    self.constrain = None;
    self.dimension = None;
    self.selected_constraints.clear();
    self.hover_constraint = None;
    self.touch_view();
  }

  /// The document changed under the tools: they start again.
  pub fn reset_modes(&mut self) {
    self.selected_constraints.clear();
    self.hover_constraint = None;
    self.grab = None;
    self.pressed = None;
    if let Some(picking) = self.constrain.as_mut() {
      picking.picked.clear();
    }
    self.dimension = self.dimension.take().map(|flow| DimFlow::new(flow.tool()));
  }

  /// The tool that is active, by the id of its palette button.
  pub fn active_id(&self) -> Option<&'static str> {
    match (&self.drawing, &self.constrain, &self.dimension) {
      (Some(drawing), _, _) => Some(drawing.id()),
      (_, Some(picking), _) => Some(picking.tool.id()),
      (_, _, Some(flow)) => Some(flow.tool().id()),
      _ => None,
    }
  }

  /// Whether a tool of any kind is active (a click then does not select).
  pub fn has_tool(&self) -> bool {
    self.drawing.is_some() || self.constrain.is_some() || self.dimension.is_some()
  }

  /// The palette button or key of a constraint or dimension tool; false for anything else.
  pub fn start_tool(&mut self, id: &str, host: &mut dyn ToolHost) -> bool {
    if let Some(tool) = ConstraintTool::from_id(id) {
      self.start_constraint(tool, host);
      return true;
    }
    if let Some(tool) = DimTool::from_id(id) {
      self.start_dimension(tool);
      return true;
    }
    false
  }

  // ----- constraints -----

  /// Presses a constraint tool: applies it to the selection when that fits, otherwise waits for entities to be picked.
  pub fn start_constraint(&mut self, tool: ConstraintTool, host: &mut dyn ToolHost) {
    let picks = std::mem::take(&mut self.selected);
    self.leave_modes();
    if picks.is_empty() {
      self.constrain = Some(Picking {
        tool,
        picked: Vec::new(),
      });
      return;
    }
    match plan(&self.sketch, tool, &picks) {
      Ok(Plan::Ready(constraints)) => {
        self.mirror_selection(host);
        self.apply_constraints(tool, &constraints, host);
      }
      Ok(Plan::More(_)) => self.constrain = Some(Picking { tool, picked: picks }),
      Err(message) => {
        self.selected = picks;
        host.report_error(&message);
      }
    }
  }

  /// Adds the constraints as one undo step; a conflict or a redundancy refuses them and says which ones.
  pub fn apply_constraints(
    &mut self,
    tool: ConstraintTool,
    constraints: &[Constraint],
    host: &mut dyn ToolHost,
  ) -> bool {
    let backup = self.sketch.clone();
    match apply(&mut self.sketch, constraints) {
      Ok(_) => {
        self.store_as(host, backup, format!("Constrain: {}", tool.label()));
        true
      }
      Err(refusal) => {
        self.refuse(&refusal, host);
        false
      }
    }
  }

  /// Tells the user why constraints were refused: a toast, the constraints involved selected, and the text as the hint until
  /// the next click or key.
  fn refuse(&mut self, refusal: &Refusal, host: &mut dyn ToolHost) {
    host.report_error(&refusal.message);
    self.selected.clear();
    self.selected_constraints = refusal
      .offenders
      .iter()
      .copied()
      .filter(|id| self.sketch.constraint(*id).is_ok())
      .collect();
    self.notice = Some(refusal.message.clone());
    self.touch_view();
  }

  /// A click while a constraint tool waits for entities.
  fn constrain_click(&mut self, p: Pt, host: &mut dyn ToolHost) {
    let Some(tool) = self.constrain.as_ref().map(|picking| picking.tool) else {
      return;
    };
    let Some(id) = nearest_of(&self.sketch, p, self.tolerance, wants_points(tool)) else {
      return;
    };
    let mut picked = self
      .constrain
      .as_ref()
      .map(|picking| picking.picked.clone())
      .unwrap_or_default();
    if picked.contains(&id) {
      return;
    }
    picked.push(id);
    match plan(&self.sketch, tool, &picked) {
      Ok(Plan::Ready(constraints)) => {
        self.set_picked(Vec::new());
        self.apply_constraints(tool, &constraints, host);
      }
      Ok(Plan::More(_)) => self.set_picked(picked),
      Err(message) => host.report_error(&message),
    }
  }

  fn set_picked(&mut self, picked: Vec<EntityId>) {
    if let Some(picking) = self.constrain.as_mut() {
      picking.picked = picked;
    }
    self.touch_view();
  }

  /// The hint of a constraint tool.
  pub fn constrain_hint(&self) -> Option<String> {
    let picking = self.constrain.as_ref()?;
    let next = match plan(&self.sketch, picking.tool, &picking.picked) {
      Ok(Plan::More(text)) => text,
      _ => format!("Pick {}.", picking.tool.needs()),
    };
    Some(format!("{}: {next} Esc leaves.", picking.tool.label()))
  }

  /// Removes the selected constraints (glyphs and dimensions) as one undo step.
  pub fn delete_constraints(&mut self, host: &mut dyn ToolHost) -> bool {
    let backup = self.sketch.clone();
    let doomed = std::mem::take(&mut self.selected_constraints);
    let mut removed = 0;
    for id in doomed {
      removed += usize::from(self.sketch.remove_constraint(id).is_ok());
    }
    self.hover_constraint = None;
    if removed == 0 {
      return false;
    }
    self.store_as(host, backup, "Sketch: Delete constraint".into());
    true
  }

  // ----- selecting constraints -----

  /// The pixel of a point of the sketch plane in the current view.
  fn screen_of(&self, host: &dyn ToolHost, p: Pt) -> Option<Vec2> {
    host.project(self.frame.to_world(p.0, p.1).as_vec3())
  }

  /// The constraint under the pointer: its glyph first, then a dimension's lines or label. The test is in pixels, with the
  /// glyphs and lines where they are drawn, so it works in an orbited, tilted or mirrored view.
  pub fn constraint_at(&self, host: &dyn ToolHost) -> Option<ConstraintId> {
    let pixel = self.pixel?;
    let project = |p: Pt| self.screen_of(host, p);
    let glyph = if self.show_constraints {
      nearest_glyph(&self.glyphs, pixel, &project)
    } else {
      None
    };
    glyph.or_else(|| self.dimension_at(pixel, &project))
  }

  fn dimension_at(&self, pixel: Vec2, project: &dyn Fn(Pt) -> Option<Vec2>) -> Option<ConstraintId> {
    self
      .sketch
      .constraints()
      .filter_map(|(id, constraint)| match constraint {
        Constraint::Dimension(dimension) => Some((id, *dimension)),
        _ => None,
      })
      .filter_map(|(id, dimension)| {
        let shape = self.shape_of(id, &dimension)?;
        Some((shape.screen_distance(pixel, project), id))
      })
      .filter(|(distance, _)| *distance <= SNAP_PIXELS * 0.5)
      .min_by(|a, b| a.0.total_cmp(&b.0))
      .map(|(_, id)| id)
  }

  /// The laid out dimension: built once for a state of the sketch and a zoom, then kept (pointer moves, hovers and
  /// selections do not change either).
  fn shape_of(&self, id: ConstraintId, dimension: &Dimension) -> Option<Rc<Layout>> {
    let key = (self.geo_rev, self.zoom_key());
    let mut cache = self.shapes.borrow_mut();
    if cache.key != Some(key) {
      cache.shapes.clear();
      cache.key = Some(key);
    }
    cache
      .shapes
      .entry(id.index())
      .or_insert_with(|| {
        #[cfg(test)]
        self.layout_builds.set(self.layout_builds.get() + 1);
        let at = self.offset_of(id, dimension);
        layout(&self.sketch, dimension, at, self.pixel_size).map(Rc::new)
      })
      .clone()
  }

  /// Where the label of a dimension is: where the user put it, or the default place.
  pub fn offset_of(&self, id: ConstraintId, dimension: &Dimension) -> f64 {
    self
      .offsets
      .get(&id.index())
      .copied()
      .unwrap_or_else(|| default_offset(&self.sketch, dimension))
  }

  fn select_constraint(&mut self, id: ConstraintId, toggle: bool) {
    self.selected.clear();
    match (toggle, self.selected_constraints.iter().position(|known| *known == id)) {
      (true, Some(index)) => {
        self.selected_constraints.remove(index);
      }
      (true, None) => self.selected_constraints.push(id),
      (false, _) => self.selected_constraints = vec![id],
    }
    self.touch_view();
  }

  /// A press with no tool active: a glyph or dimension is selected (a double click edits a dimension), else geometry is
  /// selected and may be dragged.
  pub fn press_select(&mut self, at: (Pt, u32, bool), host: &mut dyn ToolHost) {
    let (p, clicks, toggle) = at;
    self.pressed = None;
    if let Some(entity) = nearest(&self.sketch, p, self.tolerance) {
      self.selected_constraints.clear();
      self.lit_projection = None;
      if !toggle {
        self.profile_selected.clear();
      }
      self.click_select(p, toggle, host);
      self.pressed = Some((p, Some(entity)));
      return;
    }
    if self.select_projection(p, &host.document()) {
      return;
    }
    match self.constraint_at(&*host) {
      Some(id) if clicks >= 2 && self.edit_dimension(id) => self.mirror_selection(host),
      Some(id) => {
        self.select_constraint(id, toggle);
        self.mirror_selection(host);
      }
      None => {
        self.selected_constraints.clear();
        self.select_profile_or_clear(p, toggle, host);
      }
    }
  }

  /// The profile (closed region) the point is in; the ring is one profile, an island in its hole another.
  pub fn profile_hit(&self, p: Pt) -> Option<u64> {
    profile_at(&self.profiles, p).map(|profile| profile.id.value())
  }

  /// A click on empty space: inside a shaded region it selects that profile (Ctrl toggles, so several can be taken for a
  /// feature that accepts them), outside it clears the selection.
  fn select_profile_or_clear(&mut self, p: Pt, toggle: bool, host: &mut dyn ToolHost) {
    let Some(id) = self.profile_hit(p) else {
      if !toggle {
        self.profile_selected.clear();
      }
      return self.click_select(p, toggle, host);
    };
    if !toggle {
      self.selected.clear();
    }
    match self.profile_selected.iter().position(|known| *known == id) {
      Some(index) if toggle => {
        self.profile_selected.remove(index);
      }
      Some(_) => self.profile_selected = vec![id],
      None if toggle => self.profile_selected.push(id),
      None => self.profile_selected = vec![id],
    }
    self.touch_view();
    self.mirror_selection(host);
  }

  /// Hover with no tool active (and while a constraint or dimension tool picks): the entity or constraint under the pointer.
  pub fn hover_at(&mut self, p: Pt, host: &dyn ToolHost) {
    let hover = nearest(&self.sketch, p, self.tolerance);
    let constraint = if hover.is_none() {
      self.constraint_at(host)
    } else {
      None
    };
    if hover.is_none() && constraint.is_none() {
      self.hover_projection(p);
    }
    let region = if hover.is_none() && constraint.is_none() {
      self.profile_hit(p)
    } else {
      None
    };
    if region != self.profile_hover {
      self.profile_hover = region;
      self.touch_view();
    }
    if (hover, constraint) != (self.hover, self.hover_constraint) {
      self.hover = hover;
      self.hover_constraint = constraint;
      self.touch_view();
    }
  }

  // ----- dimensions -----

  /// Presses a dimension tool: with entities selected that make a dimension the label is placed straight away.
  pub fn start_dimension(&mut self, tool: DimTool) {
    let picks = std::mem::take(&mut self.selected);
    self.leave_modes();
    self.dimension = Some(DimFlow::with_picks(&self.sketch, tool, &picks));
  }

  /// Starts editing a dimension (double click on it, or Enter with it selected); false when `id` is not a dimension.
  pub fn edit_dimension(&mut self, id: ConstraintId) -> bool {
    let Ok(Constraint::Dimension(dimension)) = self.sketch.constraint(id).copied() else {
      return false;
    };
    let offset = self.offset_of(id, &dimension);
    let expression = self.bindings.get(&id.index()).map(String::as_str);
    let Some(flow) = DimFlow::edit(&self.sketch, id, expression, offset) else {
      return false;
    };
    self.drawing = None;
    self.constrain = None;
    self.dimension = Some(flow);
    self.touch_view();
    true
  }

  /// Enter with a dimension selected edits it.
  pub fn edit_selected_dimension(&mut self) -> bool {
    match self.selected_constraints.as_slice() {
      [id] => self.edit_dimension(*id),
      _ => false,
    }
  }

  fn dimension_click(&mut self, p: Pt, host: &mut dyn ToolHost) {
    let entity = nearest(&self.sketch, p, self.tolerance);
    let Some(flow) = self.dimension.as_mut() else {
      return;
    };
    let reaction = flow.click(&self.sketch, entity, p);
    self.dimension_reaction(reaction, host);
  }

  fn dimension_reaction(&mut self, reaction: Reaction, host: &mut dyn ToolHost) -> bool {
    self.touch_view();
    match reaction {
      Reaction::Used => true,
      Reaction::Failed(message) => {
        host.report_error(&message);
        true
      }
      Reaction::Commit(commit) => {
        self.commit_dimension(commit, host);
        true
      }
    }
  }

  /// Adds the dimension (or changes the value of the one that is edited), with its expression, as one undo step.
  fn commit_dimension(&mut self, commit: Commit, host: &mut dyn ToolHost) {
    let backup = self.sketch.clone();
    let value = self.sketch_value(&commit);
    let done = match commit.editing {
      Some(id) => revalue(&mut self.sketch, id, value).map(|()| id),
      None => apply(&mut self.sketch, &[commit.dimension.into()]).map(|ids| ids[0]),
    };
    let id = match done {
      Ok(id) => id,
      Err(refusal) => {
        self.refuse(&refusal, host);
        return;
      }
    };
    match commit.expression {
      Some(text) => self.bindings.insert(id.index(), text),
      None => self.bindings.remove(&id.index()),
    };
    self.offsets.insert(id.index(), commit.offset);
    let label = format!("Dimension: {}", kind_name(&Constraint::Dimension(commit.dimension)));
    self.store_as(host, backup, label);
    self.finish_dimension(commit.editing.is_some());
  }

  fn sketch_value(&self, commit: &Commit) -> f64 {
    match commit.dimension {
      Dimension::Length { value, .. }
      | Dimension::Distance { value, .. }
      | Dimension::Radius { value, .. }
      | Dimension::Diameter { value, .. }
      | Dimension::Angle { value, .. } => value,
    }
  }

  /// After a dimension was made the tool is ready for the next one; after an edit it ends.
  fn finish_dimension(&mut self, edited: bool) {
    let tool = self.dimension.as_ref().map(DimFlow::tool);
    self.dimension = match (tool, edited) {
      (Some(tool), false) => Some(DimFlow::new(tool)),
      _ => None,
    };
    self.touch_view();
  }

  /// The hint of the dimension tool.
  pub fn dimension_hint(&self) -> Option<String> {
    self.dimension.as_ref().map(DimFlow::hint)
  }

  /// What a left click does while a constraint or dimension tool is active; false when no such tool is.
  pub fn tool_click(&mut self, p: Pt, host: &mut dyn ToolHost) -> bool {
    if self.constrain.is_some() {
      self.constrain_click(p, host);
      return true;
    }
    if self.dimension.is_some() {
      self.dimension_click(p, host);
      return true;
    }
    false
  }

  /// The pointer moved while a constraint or dimension tool is active.
  pub fn tool_move(&mut self, p: Pt, host: &dyn ToolHost) {
    self.hover_at(p, host);
    if let Some(flow) = self.dimension.as_mut() {
      flow.moved(p);
    }
  }

  /// Enter, Escape and typing for the dimension tool; `None` when the dimension tool is not active.
  pub fn dimension_key(&mut self, key: ToolKey, document: &Document, host: &mut dyn ToolHost) -> Option<bool> {
    let flow = self.dimension.as_mut()?;
    let used = match key {
      ToolKey::Enter => {
        let reaction = flow.accept(&self.sketch, document);
        self.dimension_reaction(reaction, host)
      }
      ToolKey::Escape => self.dimension_back(),
      other => flow.key(other),
    };
    self.touch_view();
    Some(used)
  }

  /// Escape in the dimension tool: a step back, and at the start the tool ends.
  fn dimension_back(&mut self) -> bool {
    let stepped = self.dimension.as_mut().is_some_and(|flow| flow.back());
    if !stepped {
      self.dimension = None;
    }
    true
  }

  /// The dimension that is being placed or typed, as overlay items.
  pub fn dimension_preview(&self, document: &Document) -> Vec<OverlayItem> {
    let Some(preview) = self
      .dimension
      .as_ref()
      .and_then(|flow| flow.preview(&self.sketch, document))
    else {
      return Vec::new();
    };
    match layout(&self.sketch, &preview.dimension, preview.offset, self.pixel_size) {
      Some(shape) => dimension_items(&shape, self.frame, preview.text, Stroke::Normal),
      None => Vec::new(),
    }
  }

  /// The glyphs of the constraints and the lines and labels of the dimensions.
  pub fn constraint_items(&self) -> Vec<OverlayItem> {
    let marks = GlyphMarks {
      selected: &self.selected_constraints,
      hover: self.hover_constraint,
      issues: &self.issues,
    };
    let mut items = if self.show_constraints {
      glyph_items(&self.glyphs, self.frame, &marks)
    } else {
      Vec::new()
    };
    for (id, constraint) in self.sketch.constraints() {
      if let Constraint::Dimension(dimension) = constraint {
        items.extend(self.one_dimension(id, dimension, &marks));
      }
    }
    items
  }

  fn one_dimension(&self, id: ConstraintId, dimension: &Dimension, marks: &GlyphMarks) -> Vec<OverlayItem> {
    let Some(shape) = self.shape_of(id, dimension) else {
      return Vec::new();
    };
    let bound = if self.bindings.contains_key(&id.index()) {
      "fx "
    } else {
      ""
    };
    dimension_items(
      &shape,
      self.frame,
      format!("{bound}{}", value_text(dimension)),
      marks.stroke(id),
    )
  }

  // ----- dragging -----

  /// The pointer moved with the button down in select mode: starts a drag of what was pressed and follows the pointer.
  pub fn drag_to(&mut self, p: Pt) -> bool {
    if self.grab.is_none() {
      let Some((from, Some(entity))) = self.pressed else {
        return false;
      };
      self.grab = Grab::begin(&self.sketch, entity, from);
    }
    let Some(grab) = self.grab.as_mut() else {
      return false;
    };
    grab.to(&mut self.sketch, p);
    let conflicting = if grab.conflict { grab.touched() } else { Vec::new() };
    self.touch();
    // The analysis and the glyph places wait for the release; a drag that cannot keep the constraints shows its entities red.
    for id in conflicting {
      self.states.insert(id, EntityState::Conflicting);
    }
    true
  }

  /// Escape during a drag: the sketch goes back to what it was and the release that follows is ignored.
  pub fn cancel_drag(&mut self) -> bool {
    let Some(grab) = self.grab.take() else {
      return false;
    };
    self.undo_attempt(grab.backup);
    self.refresh_profiles();
    self.pressed = None;
    self.swallow_release = true;
    true
  }

  /// The button was released: a drag that moved something is stored as one undo step; one that cannot be is undone.
  pub fn end_drag(&mut self, host: &mut dyn ToolHost) -> bool {
    self.pressed = None;
    if std::mem::take(&mut self.swallow_release) {
      return true;
    }
    let Some(grab) = self.grab.take() else {
      return false;
    };
    if grab.moved && grab.conflict {
      self.undo_attempt(grab.backup);
      self.refresh_profiles();
      host.report_error("That position would break the constraints; the sketch stays as it was.");
    } else if grab.moved && moved_anything(&grab.backup, &self.sketch) {
      self.store_as(host, grab.backup, "Sketch: Drag".into());
    } else if grab.moved {
      self.undo_attempt(grab.backup);
      self.refresh_profiles();
    }
    true
  }

  // ----- the status line -----

  pub fn status(&self) -> Option<ToolStatus> {
    let analysis = self.analysis.as_ref()?;
    Some(status_line(&self.sketch, analysis))
  }

  /// A click on the status line selects the constraints that conflict.
  pub fn select_offenders(&mut self, host: &mut dyn ToolHost) -> bool {
    let ids = self.analysis.as_ref().map(offenders).unwrap_or_default();
    if ids.is_empty() {
      return false;
    }
    self.leave_modes();
    self.selected.clear();
    self.selected_constraints = ids;
    self.mirror_selection(host);
    true
  }
}
