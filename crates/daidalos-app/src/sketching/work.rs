//! The state of sketch mode while a sketch is edited: the working sketch, the active drawing tool, the selection,
//! and what happens when a drawing completes a piece (solve, store as one undo step).

use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{Document, Step, StepId};
use daidalos_sketch::{EntityId, Profile, ProfileOptions, Sketch, SolveOptions, SolveStatus};

use super::commit::{load, set_sketch_data};
use super::draw::{Ctx, DrawResult, Drawing, Input, Outcome, drawing};
use super::geom::Pt;
use super::grid::{GRID_CELLS, grid_spacing};
use super::pick::nearest;
use super::render::{Marks, profile_fills, sketch_items};
use super::snap::Target;
use crate::tools::command::Command;
use crate::tools::overlay::{Anchor, OverlayItem, SketchFrame, Stroke};
use crate::tools::tool::ToolHost;
use crate::viewport::selection::SelectionItem;

/// How far (pixels) the pointer may be from something to snap to it or pick it.
pub const SNAP_PIXELS: f64 = 10.0;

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
  pub construction: bool,
  pub grid_snap: bool,
  /// Alt was held at the last pointer event.
  pub no_inference: bool,
  pub tolerance: f64,
  pub spacing: f64,
  /// The pointer in sketch coordinates and in pixels.
  pub raw: Option<Pt>,
  pub pixel: Option<glam::Vec2>,
  /// A press started the shape that is in progress, so a drag that ends elsewhere completes it.
  pub armed: bool,
  /// Escape was pressed with nothing to step back from: a second one finishes the sketch.
  pub leave_armed: bool,
  /// Counts the changes of the sketch (the cache of the backdrop looks at it).
  rev: u64,
  backdrop: Rc<Vec<OverlayItem>>,
  backdrop_key: Option<(u64, Vec<EntityId>, Option<EntityId>)>,
  #[cfg(test)]
  pub backdrop_builds: u32,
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
      construction: false,
      grid_snap: true,
      no_inference: false,
      tolerance: 1.0,
      spacing: 1.0,
      raw: None,
      pixel: None,
      armed: false,
      leave_armed: false,
      rev: 0,
      backdrop: Rc::default(),
      backdrop_key: None,
      #[cfg(test)]
      backdrop_builds: 0,
    };
    work.refresh_profiles();
    work
  }

  /// The sketch (or what is derived from it) changed.
  fn touch(&mut self) {
    self.rev += 1;
  }

  pub fn refresh_profiles(&mut self) {
    self.touch();
    self.profiles = self.sketch.profiles(&ProfileOptions::default()).unwrap_or_default();
  }

  /// Takes the zoom into account: the snap distance and the grid.
  pub fn scale(&mut self, pixel_size: f64) {
    let pixel_size = if pixel_size.is_finite() && pixel_size > 0.0 {
      pixel_size
    } else {
      1.0
    };
    self.tolerance = pixel_size * SNAP_PIXELS;
    self.spacing = grid_spacing(pixel_size);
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
    if let Some(drawing) = self.drawing.as_mut() {
      drawing.reset();
    }
    self.refresh_profiles();
    Ok(true)
  }

  pub fn select_drawing(&mut self, id: &str) {
    self.drawing = drawing(id);
    self.selected.clear();
    self.armed = false;
  }

  fn feed(&mut self, document: &Document, input: Input) -> Option<DrawResult> {
    let Self {
      sketch,
      drawing,
      frame,
      construction,
      tolerance,
      spacing,
      grid_snap,
      no_inference,
      ..
    } = self;
    let drawing = drawing.as_mut()?;
    let mut ctx = Ctx {
      sketch,
      document,
      frame: *frame,
      construction: *construction,
      tolerance: *tolerance,
      grid: grid_snap.then_some(*spacing),
      no_inference: *no_inference,
    };
    Some(drawing.input(input, &mut ctx))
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
    let document = host.document();
    match self.feed(&document, input) {
      None | Some(Ok(Outcome::Ignored)) => false,
      Some(Ok(Outcome::Handled)) => true,
      Some(Ok(Outcome::Committed)) => {
        let label = self.drawing.as_ref().map_or("Sketch", |d| super::draw::name_of(d.id()));
        self.store(host, backup, label);
        true
      }
      Some(Err(failure)) => {
        self.undo_attempt(backup);
        host.report_error(&failure.0);
        true
      }
    }
  }

  fn undo_attempt(&mut self, backup: Sketch) {
    self.sketch = backup;
    self.touch();
    if let Some(drawing) = self.drawing.as_mut() {
      drawing.reset();
    }
  }

  /// Solves, then stores the working sketch with the label of the drawing: one undo step.
  pub fn store(&mut self, host: &mut dyn ToolHost, backup: Sketch, label: &str) {
    if let Err(message) = solve_checked(&mut self.sketch) {
      self.undo_attempt(backup);
      host.report_error(&message);
      return;
    }
    let (step, data) = (self.step, self.sketch.to_data());
    let command = Command::new(format!("Sketch: {label}"), move |document| {
      set_sketch_data(document, step, data).map(|()| Some(step))
    });
    match host.execute(command) {
      Ok(_) => {
        if let Some(found) = host.document().step(self.step) {
          self.seen = Arc::clone(found);
        }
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
    let had = !self.selected.is_empty();
    self.selected.clear();
    if had {
      self.mirror_selection(host);
    }
    had
  }

  /// Shows the selected entities in the viewport's selection (the properties panel and later tools read it there).
  pub fn mirror_selection(&self, host: &mut dyn ToolHost) {
    let items = self
      .selected
      .iter()
      .map(|id| SelectionItem::SketchElement {
        sketch: self.step.0,
        element: id.index() as u64,
      })
      .collect();
    host.set_selection(items);
  }

  /// Deletes the selected entities with everything that depends on them, and the end points nothing else uses.
  pub fn delete_selected(&mut self, host: &mut dyn ToolHost) -> bool {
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
    let key = (self.rev, self.selected.clone(), self.hover);
    if self.backdrop_key.as_ref() != Some(&key) {
      let marks = Marks {
        selected: &self.selected,
        hover: self.hover,
      };
      let mut items = profile_fills(&self.profiles, self.frame);
      items.extend(sketch_items(&self.sketch, self.frame, true, &marks));
      self.backdrop = Rc::new(items);
      self.backdrop_key = Some(key);
      #[cfg(test)]
      {
        self.backdrop_builds += 1;
      }
    }
    Rc::clone(&self.backdrop)
  }

  /// What changes with the pointer: the veil, the grid, the rubber band, the snap marker and the readout.
  pub fn overlay(&mut self, document: &Document, bounds: Option<(f64, f64, f64, f64)>) -> Vec<OverlayItem> {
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
    items
  }

  fn drawing_items(&mut self, document: &Document) -> Vec<OverlayItem> {
    let Self {
      sketch,
      drawing,
      frame,
      construction,
      tolerance,
      spacing,
      grid_snap,
      pixel,
      no_inference,
      ..
    } = self;
    let Some(drawing) = drawing.as_ref() else {
      return Vec::new();
    };
    let ctx = Ctx {
      sketch,
      document,
      frame: *frame,
      construction: *construction,
      tolerance: *tolerance,
      grid: grid_snap.then_some(*spacing),
      no_inference: *no_inference,
    };
    let mut items = drawing.overlay(&ctx);
    items.extend(marker_items(drawing.as_ref(), &ctx));
    if let (Some(text), Some(at)) = (drawing.readout(&ctx), pixel) {
      items.push(OverlayItem::Label {
        at: Anchor::Screen(*at + glam::Vec2::new(14.0, 34.0)),
        text,
        stroke: Stroke::Normal,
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
