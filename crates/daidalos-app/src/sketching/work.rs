//! The state of sketch mode while a sketch is edited: the working sketch, the active drawing tool, the selection,
//! and what happens when a drawing completes a piece (solve, store as one undo step).

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{Document, Step, StepId};
use daidalos_model::rebuild::{Projection, SketchOutput};
use daidalos_sketch::{
  ConstraintId, EntityId, EntityState, Profile, ProfileOptions, Sketch, SketchAnalysis, SolveOptions, SolveStatus,
};

use super::commit::{bindings_of, follow_parameters, load, set_sketch};
use super::constrain::apply::analyse;
use super::constrain::kind::ConstraintTool;
use super::dimension::flow::DimFlow;
use super::draw::{Ctx, DrawResult, Drawing, Input, Outcome, Request, drawing};
use super::geom::Pt;
use super::glyphs::{Placed, place_glyphs};
use super::grid::{GRID_CELLS, grid_spacing, precision};
use super::pick::nearest;
use super::reference::{combine, items as projected_items};
use super::render::{Marks, profile_fills, sketch_items};
use super::snap::{SnapEnv, Target};
use super::status::{entity_states, issue_strokes};
use crate::tools::command::Command;
use crate::tools::overlay::{Anchor, OverlayItem, SketchFrame, Stroke};
use crate::tools::tool::ToolHost;
use crate::viewport::selection::SelectionItem;

/// How far (pixels) the pointer may be from something to snap to it or pick it.
pub const SNAP_PIXELS: f64 = 10.0;

/// A constraint tool that is waiting for entities.
pub struct Picking {
  pub tool: ConstraintTool,
  pub picked: Vec<EntityId>,
}

/// What the cached backdrop was built for.
#[derive(Clone, PartialEq)]
struct BackdropKey {
  rev: u64,
  selected: Vec<EntityId>,
  hover: Option<EntityId>,
  constraints: Vec<ConstraintId>,
  hover_constraint: Option<ConstraintId>,
  picked: Vec<EntityId>,
  show: bool,
  /// The zoom, in steps of about 5 percent (arrow heads and offsets are in pixels).
  zoom: i64,
}

pub struct Work {
  pub step: StepId,
  pub frame: SketchFrame,
  pub sketch: Sketch,
  /// The step as the document had it when the sketch was last loaded or stored: another one means undo, redo or an
  /// edit from elsewhere.
  pub seen: Arc<Step>,
  pub profiles: Vec<Profile>,
  pub drawing: Option<Box<dyn Drawing>>,
  pub selected: Vec<EntityId>,
  pub hover: Option<EntityId>,
  /// The constraints (glyphs and dimensions) that are selected or under the pointer.
  pub selected_constraints: Vec<ConstraintId>,
  pub hover_constraint: Option<ConstraintId>,
  /// A constraint tool or the dimension tool is active instead of a drawing.
  pub constrain: Option<Picking>,
  pub dimension: Option<DimFlow>,
  /// The glyph symbols are shown (the dimensions always are).
  pub show_constraints: bool,
  /// The analysis of the solved sketch and what is derived from it for drawing.
  pub analysis: Option<SketchAnalysis>,
  pub states: HashMap<EntityId, EntityState>,
  pub issues: HashMap<ConstraintId, Stroke>,
  pub glyphs: Vec<Placed>,
  /// The expressions of the dimensions (constraint index to text): the working copy, and what the document has.
  pub bindings: BTreeMap<usize, String>,
  pub stored: BTreeMap<usize, String>,
  /// Where the labels of dimensions were put (see `dimension::layout`); not stored in the file.
  pub offsets: BTreeMap<usize, f64>,
  /// A drag of geometry that is in progress.
  pub grab: Option<super::drag::Grab>,
  /// Where a press happened in select mode and what it hit, for a drag that starts later.
  pub pressed: Option<(Pt, Option<EntityId>)>,
  /// A drag was cancelled with Escape: the release that ends the press is ignored.
  pub swallow_release: bool,
  /// The reason constraints were refused, shown as the hint until the next click or key.
  pub notice: Option<String>,
  /// Millimetres per pixel.
  pub pixel_size: f64,
  pub construction: bool,
  pub grid_snap: bool,
  /// Alt was held at the last pointer event.
  pub no_inference: bool,
  pub tolerance: f64,
  /// The distance of the drawn grid lines (a multiple of the precision); snapping uses `precision()`.
  pub spacing: f64,
  /// The pointer in sketch coordinates and in pixels.
  pub raw: Option<Pt>,
  pub pixel: Option<glam::Vec2>,
  /// A press started the shape that is in progress, so a drag that ends elsewhere completes it.
  pub armed: bool,
  /// Escape was pressed with nothing to step back from: a second one finishes the sketch.
  pub leave_armed: bool,
  /// What the snapping looks at besides the sketch (T-37): the switches of the sources, the projected curves and the
  /// bodies on screen.
  pub env: SnapEnv,
  /// The projected edges of the model's result for this sketch, and the result they came from.
  pub projections: Vec<Projection>,
  pub output: Option<Arc<SketchOutput>>,
  /// The projected edge that is selected or under the pointer (its position in the step's list).
  pub lit_projection: Option<(usize, bool)>,
  /// The key of the selected projected edge as the document has it, so a stale position is never removed.
  pub projection_key: Option<String>,
  /// What the body geometry the corner lines were made from looked like.
  pub bodies_seen: Vec<(usize, u64)>,
  /// The part of a body the Project tool would take (highlight), and the pixel it was picked at.
  pub project_hover: Vec<OverlayItem>,
  pub project_pixel: Option<glam::Vec2>,
  /// The profiles that are selected (by id) and the one under the pointer (T-37, AC-3.9).
  pub profile_selected: Vec<u64>,
  pub profile_hover: Option<u64>,
  /// The pattern panel that is open.
  pub panel: Option<super::edit::pattern::Panel>,
  /// The text boxes of the selected circle, line or rectangle (`element.rs`).
  pub element: Option<super::element::ElementEntry>,
  /// The cursor of the text boxes is on in this half of its blink (set by the clock tick).
  pub blink: bool,
  /// Counts the changes of the sketch (the cache of the backdrop looks at it).
  rev: u64,
  /// Counts the changes of the sketch only (not of selections and hovers): what the dimension shapes are built for.
  pub geo_rev: u64,
  /// The laid out dimensions, kept while the sketch and the zoom stay (see `modes.rs`).
  pub shapes: std::cell::RefCell<super::modes::ShapeCache>,
  #[cfg(test)]
  pub layout_builds: std::cell::Cell<u32>,
  backdrop: Rc<Vec<OverlayItem>>,
  backdrop_key: Option<BackdropKey>,
  #[cfg(test)]
  pub backdrop_builds: u32,
}

/// What a drawing did with an input.
struct Fed {
  result: DrawResult,
  expressions: Vec<(ConstraintId, String)>,
  notes: Vec<String>,
  request: Option<Request>,
}

/// Solves the sketch after an edit; a sketch that does not converge is refused.
pub fn solve_checked(sketch: &mut Sketch) -> Result<(), String> {
  match sketch.solve(&SolveOptions::default()) {
    Ok(report) if report.status == SolveStatus::Converged => Ok(()),
    Ok(_) => Err("The constraints of the sketch cannot all be met.".into()),
    Err(error) => Err(error.to_string()),
  }
}

impl Work {
  pub fn new(step: StepId, frame: SketchFrame, sketch: Sketch, seen: Arc<Step>) -> Self {
    let mut work = Self {
      step,
      frame,
      sketch,
      seen,
      profiles: Vec::new(),
      drawing: None,
      selected: Vec::new(),
      hover: None,
      selected_constraints: Vec::new(),
      hover_constraint: None,
      constrain: None,
      dimension: None,
      show_constraints: true,
      analysis: None,
      states: HashMap::new(),
      issues: HashMap::new(),
      glyphs: Vec::new(),
      bindings: BTreeMap::new(),
      stored: BTreeMap::new(),
      offsets: BTreeMap::new(),
      grab: None,
      pressed: None,
      swallow_release: false,
      notice: None,
      pixel_size: 1.0,
      construction: false,
      grid_snap: true,
      no_inference: false,
      tolerance: 1.0,
      spacing: 1.0,
      raw: None,
      pixel: None,
      armed: false,
      leave_armed: false,
      env: SnapEnv::remembered(),
      projections: Vec::new(),
      output: None,
      lit_projection: None,
      projection_key: None,
      bodies_seen: Vec::new(),
      project_hover: Vec::new(),
      project_pixel: None,
      profile_selected: Vec::new(),
      profile_hover: None,
      panel: None,
      element: None,
      blink: true,
      rev: 0,
      geo_rev: 0,
      shapes: std::cell::RefCell::default(),
      #[cfg(test)]
      layout_builds: std::cell::Cell::new(0),
      backdrop: Rc::default(),
      backdrop_key: None,
      #[cfg(test)]
      backdrop_builds: 0,
    };
    work.refresh_profiles();
    work
  }

  /// The sketch (or what is derived from it) changed.
  pub fn touch(&mut self) {
    self.rev += 1;
    self.geo_rev += 1;
  }

  /// Something that is drawn changed (a selection, a hover, a tool's picks): the backdrop is built again.
  pub fn touch_view(&mut self) {
    self.rev += 1;
  }

  pub fn refresh_profiles(&mut self) {
    self.touch();
    self.profiles = combine(&self.sketch, &self.projections)
      .profiles(&ProfileOptions::default())
      .unwrap_or_default();
    self.refresh_analysis();
  }

  /// The degrees of freedom, the states of the entities and the constraints that conflict, and the glyphs.
  pub fn refresh_analysis(&mut self) {
    self.analysis = analyse(&self.sketch);
    self.states = self.analysis.as_ref().map(entity_states).unwrap_or_default();
    self.issues = self.analysis.as_ref().map(issue_strokes).unwrap_or_default();
    self.glyphs = place_glyphs(&self.sketch);
  }

  /// Takes the expressions of the dimensions from the document and gives the dimensions the values they have with the
  /// current parameters.
  pub fn adopt_bindings(&mut self, document: &Document) {
    self.bindings = bindings_of(document, self.step);
    self.stored = self.bindings.clone();
    self.follow(document);
  }

  /// Solves again when a parameter changed the value of a bound dimension.
  pub fn follow(&mut self, document: &Document) -> bool {
    if self.bindings.is_empty() || !follow_parameters(&mut self.sketch, &self.bindings, document) {
      return false;
    }
    let _ = solve_checked(&mut self.sketch);
    self.refresh_profiles();
    true
  }

  /// Takes the zoom into account: the snap distance and the grid.
  pub fn scale(&mut self, pixel_size: f64) {
    let pixel_size = if pixel_size.is_finite() && pixel_size > 0.0 {
      pixel_size
    } else {
      1.0
    };
    self.pixel_size = pixel_size;
    self.tolerance = pixel_size * SNAP_PIXELS;
    self.spacing = grid_spacing(pixel_size, precision());
  }

  /// Reloads from the document when its step is not the one this sketch came from. `Err` when the sketch is gone.
  pub fn sync(&mut self, document: &Document) -> Result<bool, ()> {
    let Some(found) = document.step(self.step) else {
      return Err(());
    };
    if Arc::ptr_eq(found, &self.seen) {
      return Ok(false);
    }
    let (sketch, _) = load(document, self.step).ok_or(())?;
    self.sketch = sketch;
    self.seen = Arc::clone(found);
    self.selected.clear();
    self.hover = None;
    self.armed = false;
    self.reset_modes();
    if let Some(drawing) = self.drawing.as_mut() {
      drawing.reset();
    }
    self.adopt_bindings(document);
    self.refresh_profiles();
    Ok(true)
  }

  pub fn select_drawing(&mut self, id: &str) {
    self.leave_modes();
    self.drawing = drawing(id);
    // The edit tools (mirror, offset, patterns) work on the entities that are selected when they start.
    if !super::edit::is_edit_tool(id) {
      self.selected.clear();
    }
    self.lit_projection = None;
    self.armed = false;
  }

  fn feed(&mut self, document: &Document, input: Input) -> Option<Fed> {
    let Self {
      sketch,
      drawing,
      frame,
      construction,
      tolerance,
      grid_snap,
      no_inference,
      env,
      selected,
      rev,
      ..
    } = self;
    let drawing = drawing.as_mut()?;
    let (mut expressions, mut notes) = (Vec::new(), Vec::new());
    let mut ctx = Ctx {
      sketch,
      document,
      frame: *frame,
      construction: *construction,
      tolerance: *tolerance,
      grid: grid_snap.then(precision),
      no_inference: *no_inference,
      expressions: &mut expressions,
      env,
      selected,
      notes: &mut notes,
      rev: *rev,
    };
    let result = drawing.input(input, &mut ctx);
    Some(Fed {
      result,
      expressions,
      notes,
      request: drawing.take_request(),
    })
  }

  pub fn is_drawing_busy(&self) -> bool {
    self.drawing.as_ref().is_some_and(|d| d.is_busy())
  }

  /// Gives the input to the active drawing; returns whether it was used. A completed piece is stored.
  pub fn drive(&mut self, input: Input, host: &mut dyn ToolHost) -> bool {
    // Only an input that can complete a piece needs a copy to go back to.
    let may_change = matches!(
      input,
      Input::Click(_) | Input::DoubleClick(_) | Input::Finish | Input::Accept
    );
    let backup = if may_change { self.sketch.clone() } else { Sketch::new() };
    let selection = self.selected.clone();
    let document = host.document();
    let Some(fed) = self.feed(&document, input) else {
      return false;
    };
    if self.selected != selection {
      self.mirror_selection(host);
      self.touch_view();
    }
    if let Some(request) = fed.request {
      self.open_panel(request, host);
    }
    self.conclude(fed.result, (fed.expressions, fed.notes), backup, host)
  }

  /// What follows an input: store a completed piece, take back a refused one.
  fn conclude(
    &mut self,
    result: DrawResult,
    (expressions, notes): (Vec<(ConstraintId, String)>, Vec<String>),
    backup: Sketch,
    host: &mut dyn ToolHost,
  ) -> bool {
    match result {
      Ok(Outcome::Ignored) => false,
      Ok(Outcome::Handled) => true,
      Ok(Outcome::Committed) => {
        let label = self.drawing.as_ref().map_or("Sketch", |d| super::draw::name_of(d.id()));
        self
          .bindings
          .extend(expressions.into_iter().map(|(id, text)| (id.index(), text)));
        self.store(host, backup, label);
        notes.iter().for_each(|note| host.report_error(note));
        true
      }
      Err(failure) => {
        self.undo_attempt(backup);
        host.report_error(&failure.0);
        true
      }
    }
  }

  pub fn undo_attempt(&mut self, backup: Sketch) {
    self.sketch = backup;
    self.bindings = self.stored.clone();
    self.touch();
    if let Some(drawing) = self.drawing.as_mut() {
      drawing.reset();
    }
  }

  /// Solves, then stores the working sketch with the label of the drawing: one undo step.
  pub fn store(&mut self, host: &mut dyn ToolHost, backup: Sketch, label: &str) {
    self.store_as(host, backup, format!("Sketch: {label}"));
  }

  /// Solves, then stores the working sketch and the expressions of its dimensions as one undo step with this label. On a
  /// problem the sketch goes back to `backup` and the user is told.
  pub fn store_as(&mut self, host: &mut dyn ToolHost, backup: Sketch, label: String) {
    if let Err(message) = solve_checked(&mut self.sketch) {
      self.undo_attempt(backup);
      host.report_error(&message);
      return;
    }
    let (step, data, bindings) = (self.step, self.sketch.to_data(), self.bindings.clone());
    let command = Command::new(label, move |document| {
      set_sketch(document, step, data, &bindings).map(|()| Some(step))
    });
    match host.execute(command) {
      Ok(_) => {
        if let Some(found) = host.document().step(self.step) {
          self.seen = Arc::clone(found);
        }
        self.stored = bindings_of(&host.document(), self.step);
        self.bindings = self.stored.clone();
        self.refresh_profiles();
      }
      Err(message) => {
        self.undo_attempt(backup);
        host.report_error(&message);
      }
    }
  }

  // ----- selection -----

  pub fn click_select(&mut self, at: Pt, toggle: bool, host: &mut dyn ToolHost) {
    let found = nearest(&self.sketch, at, self.tolerance);
    match (found, toggle) {
      (Some(id), true) => match self.selected.iter().position(|s| *s == id) {
        Some(index) => {
          self.selected.remove(index);
        }
        None => self.selected.push(id),
      },
      (Some(id), false) => self.selected = vec![id],
      (None, false) => self.selected.clear(),
      (None, true) => {}
    }
    self.mirror_selection(host);
  }

  pub fn clear_selection(&mut self, host: &mut dyn ToolHost) -> bool {
    let had = !self.selected.is_empty() || !self.profile_selected.is_empty();
    self.selected.clear();
    self.profile_selected.clear();
    if had {
      self.mirror_selection(host);
      self.touch_view();
    }
    had
  }

  /// Shows the selected entities in the viewport's selection (the properties panel and later tools read it there).
  pub fn mirror_selection(&self, host: &mut dyn ToolHost) {
    let entities = self.selected.iter().map(|id| SelectionItem::SketchElement {
      sketch: self.step.0,
      element: id.index() as u64,
    });
    let profiles = self.profile_selected.iter().map(|profile| SelectionItem::Profile {
      sketch: self.step.0,
      profile: *profile,
    });
    host.set_selection(entities.chain(profiles).collect());
  }

  /// Deletes the selected entities with everything that depends on them, and the end points nothing else uses.
  pub fn delete_selected(&mut self, host: &mut dyn ToolHost) -> bool {
    if !self.selected_constraints.is_empty() {
      return self.delete_constraints(host);
    }
    if self.selected.is_empty() {
      return false;
    }
    let backup = self.sketch.clone();
    let doomed = std::mem::take(&mut self.selected);
    let ends = self.ends_of(&doomed);
    for id in doomed {
      let _ = self.sketch.remove_entity(id);
    }
    self.remove_orphans(&ends);
    self.hover = None;
    self.mirror_selection(host);
    self.store(host, backup, "Delete");
    true
  }

  fn ends_of(&self, doomed: &[EntityId]) -> Vec<EntityId> {
    doomed
      .iter()
      .filter_map(|id| self.sketch.entity(*id).ok())
      .flat_map(|entity| entity.kind.references())
      .collect()
  }

  fn remove_orphans(&mut self, ends: &[EntityId]) {
    for end in ends {
      let used = self
        .sketch
        .entities()
        .any(|(_, entity)| entity.kind.references().contains(end));
      if !used && self.sketch.entity(*end).is_ok() {
        let _ = self.sketch.remove_entity(*end);
      }
    }
  }

  // ----- what is drawn -----

  /// The curves and profiles of the sketch, shared: built again only when the sketch, the selection or the hover changed,
  /// not while the pointer moves over empty space.
  pub fn backdrop(&mut self) -> Rc<Vec<OverlayItem>> {
    let key = self.backdrop_key();
    if self.backdrop_key.as_ref() != Some(&key) {
      self.backdrop = Rc::new(self.backdrop_items());
      self.backdrop_key = Some(key);
      #[cfg(test)]
      {
        self.backdrop_builds += 1;
      }
    }
    Rc::clone(&self.backdrop)
  }

  fn backdrop_key(&self) -> BackdropKey {
    BackdropKey {
      rev: self.rev,
      selected: self.selected.clone(),
      hover: self.hover,
      constraints: self.selected_constraints.clone(),
      hover_constraint: self.hover_constraint,
      picked: self.picked_entities(),
      show: self.show_constraints,
      zoom: self.zoom_key(),
    }
  }

  /// The entities that the active constraint or dimension tool has picked.
  pub fn picked_entities(&self) -> Vec<EntityId> {
    match (&self.constrain, &self.dimension) {
      (Some(picking), _) => picking.picked.clone(),
      (_, Some(flow)) => flow.picked().to_vec(),
      _ => Vec::new(),
    }
  }

  /// The zoom in steps of about 5 percent: arrow heads and label gaps are in pixels, so shapes depend on it.
  pub fn zoom_key(&self) -> i64 {
    (self.pixel_size.max(1e-9).ln() * 20.0).round() as i64
  }

  fn backdrop_items(&self) -> Vec<OverlayItem> {
    let mut shown = self.selected.clone();
    shown.extend(self.picked_entities());
    let highlight = self.highlighted_entities();
    let marks = Marks {
      selected: &shown,
      hover: self.hover,
      highlight: &highlight,
      states: Some(&self.states),
    };
    let mut items = profile_fills(&self.profiles, self.frame, &self.profile_selected, self.profile_hover);
    items.extend(sketch_items(&self.sketch, self.frame, true, &marks));
    let lit = self
      .lit_projection
      .map(|(source, selected)| (source, if selected { Stroke::Selected } else { Stroke::Hover }));
    items.extend(projected_items(&self.projections, self.frame, lit));
    items.extend(self.constraint_items());
    items
  }

  /// The entities of the constraints that are selected or under the pointer.
  fn highlighted_entities(&self) -> Vec<EntityId> {
    self
      .selected_constraints
      .iter()
      .copied()
      .chain(self.hover_constraint)
      .filter_map(|id| self.sketch.constraint(id).ok())
      .flat_map(|constraint| constraint.entities())
      .collect()
  }

  /// What changes with the pointer: the veil, the grid, the rubber band, the snap marker and the readout.
  pub fn overlay(&mut self, document: &Document, bounds: Option<(f64, f64, f64, f64)>) -> Vec<OverlayItem> {
    self.spacing = grid_spacing(self.pixel_size, precision());
    let reach = self.spacing * f64::from(GRID_CELLS);
    let mut items = vec![
      OverlayItem::Veil,
      OverlayItem::Grid {
        frame: self.frame,
        spacing: self.spacing,
        bounds: bounds.unwrap_or((-reach, -reach, reach, reach)),
      },
    ];
    items.extend(self.drawing_items(document));
    items.extend(self.dimension_preview(document));
    items.extend(self.element_items(document));
    items.extend(self.panel_items());
    if self.is_project() {
      items.extend(self.project_hover.iter().cloned());
    }
    items
  }

  fn drawing_items(&mut self, document: &Document) -> Vec<OverlayItem> {
    let Self {
      sketch,
      drawing,
      frame,
      construction,
      tolerance,
      grid_snap,
      pixel,
      no_inference,
      env,
      selected,
      rev,
      blink,
      ..
    } = self;
    let Some(drawing) = drawing.as_ref() else {
      return Vec::new();
    };
    let mut unused = Vec::new();
    let ctx = Ctx {
      sketch,
      document,
      frame: *frame,
      construction: *construction,
      tolerance: *tolerance,
      grid: grid_snap.then(precision),
      no_inference: *no_inference,
      expressions: &mut unused,
      env,
      selected: &mut selected.clone(),
      notes: &mut Vec::new(),
      rev: *rev,
    };
    let mut items = drawing.overlay(&ctx);
    items.extend(marker_items(drawing.as_ref(), &ctx));
    if let (Some(boxes), Some(at)) = (drawing.readout(&ctx), pixel) {
      items.push(OverlayItem::Fields {
        at: Anchor::Screen(*at + glam::Vec2::new(16.0, 22.0)),
        boxes,
        cursor: *blink,
      });
    }
    items
  }
}

/// The ring where the pointer snapped to, its name, and the guide line of an alignment.
fn marker_items(drawing: &dyn Drawing, ctx: &Ctx) -> Vec<OverlayItem> {
  let Some(snapped) = drawing.pointer().filter(|s| !s.label.is_empty() && s.label != "Grid") else {
    return Vec::new();
  };
  let mut items = vec![
    OverlayItem::Circle {
      at: ctx.anchor(snapped.point),
      radius: 7.0,
      stroke: Stroke::Normal,
    },
    OverlayItem::Label {
      at: ctx.anchor(snapped.point),
      text: snapped.label.to_string(),
      stroke: Stroke::Normal,
    },
  ];
  if let Target::Align { horizontal, vertical } = &snapped.target {
    for other in [horizontal, vertical].into_iter().flatten() {
      if let Ok(from) = ctx.sketch.point(*other) {
        items.push(OverlayItem::Polyline {
          points: vec![ctx.anchor(from), ctx.anchor(snapped.point)],
          closed: false,
          stroke: Stroke::Guide,
        });
      }
    }
  }
  items
}
