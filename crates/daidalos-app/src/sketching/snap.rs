//! Snapping of the pointer in a sketch (pure). The sources, from the strongest to the weakest (the pointer takes the
//! best one within the snap distance, the nearer of two of the same rank):
//!
//! | rank | source | binds the new point to |
//! |---|---|---|
//! | 0 | endpoint, centre of the sketch | the existing point (shared) |
//! | 1 | midpoint of a line | a `Midpoint` constraint |
//! | 2 | quadrant of a circle or arc (0, 90, 180, 270 degrees) | a `Coincident` with the curve |
//! | 3 | intersection of two curves | a `Coincident` with each |
//! | 4 | perpendicular or tangent foot from the start of what is being drawn | a `Coincident` with the curve |
//! | 5 | corner (vertex) of a body, seen in the sketch plane | nothing (position only) |
//! | 6 | edge of a body, seen in the sketch plane | nothing |
//! | 7 | on a curve | a `Coincident` with the curve |
//! | 8 | horizontal or vertical alignment with a point (a guide line) | nothing |
//! | 9 | grid crossing | nothing |
//!
//! Points, midpoints, intersections and curves of *projected* geometry (edges of bodies in the sketch, T-37) snap like
//! the sketch's own, but bind nothing: the sketch cannot constrain them (they follow the bodies), so the new point only
//! takes their position. Every source can be switched off ([`SnapSources`], the snap popover), and Alt held while
//! moving the pointer switches all of them off (`Ctx::snap`).

use std::cell::RefCell;
use std::rc::Rc;

use daidalos_sketch::{
  EntityId, EntityKind, Position, ProjectedCurve, Sketch, SketchResult, SnapCandidate, SnapKind, SnapQuery,
};

use super::geom::{Pt, angle_of, ccw_sweep, distance, on_circle, segment_distance};
use super::grid::snap_to_grid;

/// What a snapped point is bound to.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
  /// Nothing: the pointer position.
  Free,
  /// A grid crossing.
  Grid,
  /// An existing point: the new geometry shares it (the coincident constraint is the shared point).
  Point(EntityId),
  /// On these curves (one, or two at an intersection): a coincident constraint with each.
  OnCurve(Vec<EntityId>),
  /// The middle of a line.
  Midpoint(EntityId),
  /// Level with and/or above or below other points: placement only, no constraint.
  Align {
    horizontal: Option<EntityId>,
    vertical: Option<EntityId>,
  },
}

/// A snapped position.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapped {
  pub point: Pt,
  pub target: Target,
  /// What the marker says: `Endpoint`, `Midpoint`, `Grid`, empty for none.
  pub label: &'static str,
}

impl Snapped {
  pub fn free(point: Pt) -> Self {
    Self {
      point,
      target: Target::Free,
      label: "",
    }
  }
}

/// The sources the snap popover switches (the grid is the button of its own in the palette).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapSources {
  pub endpoint: bool,
  pub midpoint: bool,
  pub center: bool,
  pub quadrant: bool,
  pub intersection: bool,
  pub on_curve: bool,
  pub perpendicular: bool,
  pub tangent: bool,
  pub align: bool,
  /// Projected geometry (edges of bodies in this sketch).
  pub projected: bool,
  /// Corners and edges of the bodies on screen.
  pub body: bool,
}

impl Default for SnapSources {
  fn default() -> Self {
    Self {
      endpoint: true,
      midpoint: true,
      center: true,
      quadrant: true,
      intersection: true,
      on_curve: true,
      perpendicular: true,
      tangent: true,
      align: true,
      projected: true,
      body: true,
    }
  }
}

/// One source the snap popover switches: its id, its label and where its switch is in `SnapSources`.
pub struct Source {
  pub id: &'static str,
  pub label: &'static str,
  slot: fn(&mut SnapSources) -> &mut bool,
}

/// The sources in the order of the popover.
pub const SOURCES: [Source; 11] = [
  Source {
    id: "endpoint",
    label: "Endpoints",
    slot: |sources| &mut sources.endpoint,
  },
  Source {
    id: "midpoint",
    label: "Midpoints",
    slot: |sources| &mut sources.midpoint,
  },
  Source {
    id: "center",
    label: "Centres",
    slot: |sources| &mut sources.center,
  },
  Source {
    id: "quadrant",
    label: "Quadrants",
    slot: |sources| &mut sources.quadrant,
  },
  Source {
    id: "intersection",
    label: "Intersections",
    slot: |sources| &mut sources.intersection,
  },
  Source {
    id: "on-curve",
    label: "On curve",
    slot: |sources| &mut sources.on_curve,
  },
  Source {
    id: "perpendicular",
    label: "Perpendicular",
    slot: |sources| &mut sources.perpendicular,
  },
  Source {
    id: "tangent",
    label: "Tangent",
    slot: |sources| &mut sources.tangent,
  },
  Source {
    id: "align",
    label: "Alignment guides",
    slot: |sources| &mut sources.align,
  },
  Source {
    id: "projected",
    label: "Projected geometry",
    slot: |sources| &mut sources.projected,
  },
  Source {
    id: "body",
    label: "Body edges and corners",
    slot: |sources| &mut sources.body,
  },
];

impl SnapSources {
  /// Whether the source is on; false for an unknown id.
  pub fn is_on(&self, id: &str) -> bool {
    let mut copy = *self;
    SOURCES
      .iter()
      .find(|source| source.id == id)
      .is_some_and(|source| *(source.slot)(&mut copy))
  }

  /// Switches the source; false for an unknown id.
  pub fn toggle(&mut self, id: &str) -> bool {
    let Some(source) = SOURCES.iter().find(|source| source.id == id) else {
      return false;
    };
    let slot = (source.slot)(self);
    *slot = !*slot;
    true
  }

  fn allows(&self, kind: SnapKind) -> bool {
    match kind {
      SnapKind::Endpoint => self.endpoint,
      SnapKind::Center => self.center,
      SnapKind::Midpoint => self.midpoint,
      SnapKind::Intersection => self.intersection,
      SnapKind::Perpendicular => self.perpendicular,
      SnapKind::Tangent => self.tangent,
      SnapKind::OnCurve => self.on_curve,
      SnapKind::AlignHorizontal | SnapKind::AlignVertical => self.align,
    }
  }
}

/// The edges and corners of the bodies on screen, in the plane of the sketch (millimetres of the sketch).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyLines {
  pub points: Vec<Pt>,
  pub segments: Vec<(Pt, Pt)>,
}

/// What the snapping looks at besides the sketch itself; kept by the sketch tool, read by every drawing.
#[derive(Clone, Debug, Default)]
pub struct SnapEnv {
  pub sources: SnapSources,
  /// The sketch with the projected curves added, for the sketch it was made from (see `with_projected`).
  merged: RefCell<Option<(u64, Rc<Sketch>)>>,
  /// The curves of the projected edges of the sketch, by edge.
  pub projected: Vec<Vec<ProjectedCurve>>,
  pub body: BodyLines,
}

thread_local! {
  /// The switches as the user last set them, for the next sketch that is opened (kept while the application runs; they
  /// are not saved in the settings).
  static REMEMBERED: std::cell::Cell<SnapSources> = std::cell::Cell::new(SnapSources::default());
}

/// The switches of the snap sources as the user left them.
pub fn remembered() -> SnapSources {
  REMEMBERED.with(std::cell::Cell::get)
}

/// Keeps the switches for the next sketch.
pub fn remember(sources: SnapSources) {
  REMEMBERED.with(|known| known.set(sources));
}

impl SnapEnv {
  /// An environment with the remembered switches.
  pub fn remembered() -> Self {
    Self {
      sources: remembered(),
      ..Self::default()
    }
  }

  /// Takes new projected curves (and forgets the merged sketch made from the old ones).
  pub fn set_projected(&mut self, projected: Vec<Vec<ProjectedCurve>>) {
    self.projected = projected;
    *self.merged.borrow_mut() = None;
  }
}

/// What the snapping may use.
#[derive(Clone, Copy)]
pub struct SnapSettings<'a> {
  /// How far (mm) the pointer may be from a candidate.
  pub tolerance: f64,
  /// The grid spacing, when the grid snaps.
  pub grid: Option<f64>,
  /// The start of the line being drawn (perpendicular and tangent hints).
  pub from: Option<Pt>,
  pub env: &'a SnapEnv,
}

/// A way to snap, with how strong it is (see the table above) and how far it was from the pointer.
struct Choice {
  rank: u8,
  distance: f64,
  snapped: Snapped,
}

const RANK_QUADRANT: u8 = 2;
const RANK_BODY_VERTEX: u8 = 5;
const RANK_BODY_EDGE: u8 = 6;

fn rank_of(kind: SnapKind) -> u8 {
  match kind {
    SnapKind::Endpoint | SnapKind::Center => 0,
    SnapKind::Midpoint => 1,
    SnapKind::Intersection => 3,
    SnapKind::Perpendicular | SnapKind::Tangent => 4,
    SnapKind::OnCurve => 7,
    SnapKind::AlignHorizontal | SnapKind::AlignVertical => 8,
  }
}

fn label_of(kind: SnapKind, projected: bool) -> &'static str {
  if projected {
    return projected_label(kind);
  }
  match kind {
    SnapKind::Endpoint => "Endpoint",
    SnapKind::Center => "Center",
    SnapKind::Midpoint => "Midpoint",
    SnapKind::Intersection => "Intersection",
    SnapKind::Perpendicular => "Perpendicular",
    SnapKind::Tangent => "Tangent",
    SnapKind::OnCurve => "On curve",
    SnapKind::AlignHorizontal | SnapKind::AlignVertical => "Aligned",
  }
}

fn projected_label(kind: SnapKind) -> &'static str {
  match kind {
    SnapKind::Endpoint | SnapKind::Center => "Projected point",
    SnapKind::Midpoint => "Projected midpoint",
    SnapKind::Intersection => "Projected intersection",
    SnapKind::Perpendicular | SnapKind::Tangent | SnapKind::OnCurve => "Projected curve",
    SnapKind::AlignHorizontal | SnapKind::AlignVertical => "Aligned",
  }
}

fn is_line(sketch: &Sketch, id: EntityId) -> bool {
  sketch
    .entity(id)
    .is_ok_and(|entity| matches!(entity.kind, EntityKind::Line { .. }))
}

fn target_of(sketch: &Sketch, candidate: &SnapCandidate, own: &dyn Fn(EntityId) -> bool) -> Target {
  let first = candidate.entities.first().copied();
  let curves: Vec<EntityId> = candidate.entities.iter().copied().filter(|id| own(*id)).collect();
  match (candidate.kind, first) {
    (SnapKind::Endpoint | SnapKind::Center, Some(point)) if own(point) => Target::Point(point),
    (SnapKind::Midpoint, Some(line)) if own(line) && is_line(sketch, line) => Target::Midpoint(line),
    (SnapKind::Endpoint | SnapKind::Center | SnapKind::Midpoint, _) => Target::Free,
    _ if curves.is_empty() => Target::Free,
    _ => Target::OnCurve(curves),
  }
}

fn is_alignment(kind: SnapKind) -> bool {
  matches!(kind, SnapKind::AlignHorizontal | SnapKind::AlignVertical)
}

/// The alignments combine: level with one point and above another gives the crossing of both lines.
fn aligned(cursor: Pt, candidates: &[SnapCandidate], grid: Option<f64>) -> Option<Snapped> {
  let horizontal = candidates.iter().find(|c| c.kind == SnapKind::AlignHorizontal);
  let vertical = candidates.iter().find(|c| c.kind == SnapKind::AlignVertical);
  if horizontal.is_none() && vertical.is_none() {
    return None;
  }
  let loose = grid.map_or(cursor, |spacing| snap_to_grid(cursor, spacing));
  let x = vertical.map_or(loose.0, |c| c.point.0);
  let y = horizontal.map_or(loose.1, |c| c.point.1);
  Some(Snapped {
    point: (x, y),
    target: Target::Align {
      horizontal: horizontal.and_then(|c| c.entities.first().copied()),
      vertical: vertical.and_then(|c| c.entities.first().copied()),
    },
    label: "Aligned",
  })
}

/// The sketch the snapping looks at: the sketch itself, or (with projected curves) a merged copy that is kept until the
/// sketch changes, so a pointer move copies nothing.
enum Merged<'a> {
  Own(&'a Sketch),
  Shared(Rc<Sketch>),
}

impl std::ops::Deref for Merged<'_> {
  type Target = Sketch;

  fn deref(&self) -> &Sketch {
    match self {
      Self::Own(sketch) => sketch,
      Self::Shared(sketch) => sketch,
    }
  }
}

/// What a sketch looks like to the snapping: its entities and numbers (a cheap fingerprint, constraints do not matter).
fn fingerprint(sketch: &Sketch) -> u64 {
  use std::hash::{Hash, Hasher};
  let mut hasher = std::collections::hash_map::DefaultHasher::new();
  sketch.entities().for_each(|(id, entity)| {
    id.index().hash(&mut hasher);
    std::mem::discriminant(&entity.kind).hash(&mut hasher);
  });
  sketch
    .params()
    .iter()
    .for_each(|value| value.to_bits().hash(&mut hasher));
  hasher.finish()
}

/// The sketch with the projected curves of the environment added (the sketch itself, not copied, when there are none),
/// and the first entity id that belongs to the projected geometry.
fn with_projected<'a>(sketch: &'a Sketch, env: &SnapEnv) -> (Merged<'a>, usize) {
  let first = sketch
    .entities()
    .map(|(id, _)| id.index() + 1)
    .max()
    .unwrap_or(0)
    .max(daidalos_sketch::PROJECTED_BASE);
  if !env.sources.projected || env.projected.is_empty() {
    return (Merged::Own(sketch), first);
  }
  let key = fingerprint(sketch);
  if let Some((known, merged)) = env.merged.borrow().as_ref()
    && *known == key
  {
    return (Merged::Shared(Rc::clone(merged)), first);
  }
  let mut combined = sketch.clone();
  for curves in &env.projected {
    // A curve that cannot be added (the entity limit) is simply not snapped to.
    let _ = combined.add_projected(curves);
  }
  let merged = Rc::new(combined);
  *env.merged.borrow_mut() = Some((key, Rc::clone(&merged)));
  (Merged::Shared(merged), first)
}

/// Quadrant points of the circles and arcs of the sketch (and of the projected ones): the points at 0, 90, 180 and 270
/// degrees that lie on the arc.
fn quadrants(sketch: &Sketch, first_projected: usize) -> Vec<(Pt, EntityId)> {
  let mut found = Vec::new();
  for (id, entity) in sketch.entities() {
    let (center, range) = match &entity.kind {
      EntityKind::Circle { center, .. } => (*center, None),
      EntityKind::Arc { center, start, end, .. } => {
        let (Ok(c), Ok(s), Ok(e)) = (sketch.point(*center), sketch.point(*start), sketch.point(*end)) else {
          continue;
        };
        let from = angle_of(c, s);
        (*center, Some((from, ccw_sweep(from, angle_of(c, e)))))
      }
      _ => continue,
    };
    let (Ok(c), Ok(radius)) = (sketch.point(center), sketch.radius(id)) else {
      continue;
    };
    for quarter in 0..4 {
      let angle = f64::from(quarter) * std::f64::consts::FRAC_PI_2;
      if range.is_none_or(|(from, sweep)| ccw_sweep(from, angle) <= sweep + 1e-9) {
        found.push((on_circle(c, radius, angle), id));
      }
    }
  }
  found.retain(|(_, id)| id.index() < first_projected);
  found
}

fn nearest_quadrant(sketch: &Sketch, cursor: Pt, settings: &SnapSettings, first: usize) -> Option<Choice> {
  quadrants(sketch, first)
    .into_iter()
    .map(|(point, curve)| (distance(point, cursor), point, curve))
    .filter(|(d, ..)| *d <= settings.tolerance)
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(distance, point, curve)| Choice {
      rank: RANK_QUADRANT,
      distance,
      snapped: Snapped {
        point,
        target: Target::OnCurve(vec![curve]),
        label: "Quadrant",
      },
    })
}

/// The corner of a body, or the nearest point of an edge of a body, within the tolerance.
fn body_choices(cursor: Pt, settings: &SnapSettings) -> Vec<Choice> {
  let body = &settings.env.body;
  let vertex = body
    .points
    .iter()
    .map(|p| (distance(*p, cursor), *p))
    .filter(|(d, _)| *d <= settings.tolerance)
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(distance, point)| Choice {
      rank: RANK_BODY_VERTEX,
      distance,
      snapped: Snapped {
        point,
        target: Target::Free,
        label: "Body corner",
      },
    });
  let edge = body
    .segments
    .iter()
    .map(|(a, b)| (segment_distance(cursor, *a, *b), foot(cursor, *a, *b)))
    .filter(|(d, _)| *d <= settings.tolerance)
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(distance, point)| Choice {
      rank: RANK_BODY_EDGE,
      distance,
      snapped: Snapped {
        point,
        target: Target::Free,
        label: "Body edge",
      },
    });
  vertex.into_iter().chain(edge).collect()
}

/// The point of the segment `a`-`b` nearest to `p`.
fn foot(p: Pt, a: Pt, b: Pt) -> Pt {
  let ab = (b.0 - a.0, b.1 - a.1);
  let squared = ab.0 * ab.0 + ab.1 * ab.1;
  if squared < 1e-18 {
    return a;
  }
  let t = (((p.0 - a.0) * ab.0 + (p.1 - a.1) * ab.1) / squared).clamp(0.0, 1.0);
  (a.0 + ab.0 * t, a.1 + ab.1 * t)
}

fn sketch_choices(combined: &Sketch, candidates: &[SnapCandidate], cursor: Pt, first_projected: usize) -> Vec<Choice> {
  let own = |id: EntityId| id.index() < first_projected;
  candidates
    .iter()
    .filter(|candidate| !is_alignment(candidate.kind))
    .map(|candidate| {
      let projected = candidate.entities.iter().all(|id| !own(*id));
      Choice {
        rank: rank_of(candidate.kind),
        distance: distance(candidate.point, cursor),
        snapped: Snapped {
          point: candidate.point,
          target: target_of(combined, candidate, &own),
          label: label_of(candidate.kind, projected),
        },
      }
    })
    .collect()
}

/// Where the pointer at `cursor` snaps to.
pub fn resolve(sketch: &Sketch, cursor: Pt, settings: &SnapSettings) -> Snapped {
  let (combined, first_projected) = with_projected(sketch, settings.env);
  let query = SnapQuery {
    cursor,
    tolerance: settings.tolerance,
    from: settings.from,
  };
  let sources = settings.env.sources;
  let candidates: Vec<SnapCandidate> = combined
    .snap(&query)
    .unwrap_or_default()
    .into_iter()
    .filter(|candidate| sources.allows(candidate.kind))
    .collect();
  let mut choices = sketch_choices(&combined, &candidates, cursor, first_projected);
  if sources.quadrant {
    choices.extend(nearest_quadrant(&combined, cursor, settings, first_projected));
  }
  if sources.body {
    choices.extend(body_choices(cursor, settings));
  }
  let best = choices.into_iter().min_by(|a, b| {
    (a.rank, a.distance)
      .partial_cmp(&(b.rank, b.distance))
      .unwrap_or(std::cmp::Ordering::Equal)
  });
  if let Some(best) = best {
    return best.snapped;
  }
  fallback(cursor, &candidates, settings)
}

/// No point or curve is near: an alignment, else the grid, else the pointer itself.
fn fallback(cursor: Pt, candidates: &[SnapCandidate], settings: &SnapSettings) -> Snapped {
  if let Some(found) = aligned(cursor, candidates, settings.grid) {
    return found;
  }
  match settings.grid {
    Some(spacing) => Snapped {
      point: snap_to_grid(cursor, spacing),
      target: Target::Grid,
      label: "Grid",
    },
    None => Snapped::free(cursor),
  }
}

/// Makes the point a snapped position stands for: the existing point, or a new one with the constraints that bind it.
pub fn realize(sketch: &mut Sketch, snapped: &Snapped) -> SketchResult<EntityId> {
  if let Target::Point(point) = snapped.target {
    return Ok(point);
  }
  let point = sketch.add_point(snapped.point.0, snapped.point.1)?;
  match &snapped.target {
    Target::OnCurve(curves) => {
      for curve in curves {
        sketch.add_constraint(Position::Coincident { a: point, b: *curve })?;
      }
    }
    Target::Midpoint(line) => {
      sketch.add_constraint(Position::Midpoint { point, line: *line })?;
    }
    _ => {}
  }
  Ok(point)
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_sketch::ProjectedCurve;

  fn sketch() -> (Sketch, EntityId, EntityId, EntityId) {
    let mut sketch = Sketch::new();
    let a = sketch.add_point(0.0, 0.0).unwrap();
    let b = sketch.add_point(10.0, 0.0).unwrap();
    let line = sketch.add_line(a, b).unwrap();
    (sketch, a, b, line)
  }

  fn go(sketch: &Sketch, cursor: Pt, grid: Option<f64>) -> Snapped {
    with_env(sketch, cursor, grid, &SnapEnv::default())
  }

  fn with_env(sketch: &Sketch, cursor: Pt, grid: Option<f64>, env: &SnapEnv) -> Snapped {
    let settings = SnapSettings {
      tolerance: 0.5,
      grid,
      from: None,
      env,
    };
    resolve(sketch, cursor, &settings)
  }

  #[test]
  fn endpoints_win_over_the_curve_and_share_the_existing_point() {
    let (mut sketch, a, _, _) = sketch();
    let snapped = go(&sketch, (0.2, 0.1), None);
    assert_eq!((snapped.point, snapped.label), ((0.0, 0.0), "Endpoint"));
    assert_eq!(snapped.target, Target::Point(a));
    let before = sketch.entity_count();
    assert_eq!(realize(&mut sketch, &snapped).unwrap(), a);
    assert_eq!(sketch.entity_count(), before);
  }

  #[test]
  fn the_middle_of_a_line_makes_a_point_with_a_midpoint_constraint() {
    let (mut sketch, _, _, line) = sketch();
    let snapped = go(&sketch, (5.1, 0.2), None);
    assert_eq!(snapped.target, Target::Midpoint(line));
    let point = realize(&mut sketch, &snapped).unwrap();
    assert_eq!(sketch.point(point).unwrap(), (5.0, 0.0));
    assert!(sketch.constraints().any(|(_, c)| matches!(
      c,
      daidalos_sketch::Constraint::Position(Position::Midpoint { point: p, line: l }) if *p == point && *l == line
    )));
  }

  #[test]
  fn a_point_on_a_curve_is_bound_with_a_coincident_constraint() {
    let (mut sketch, _, _, line) = sketch();
    let snapped = go(&sketch, (2.0, 0.3), None);
    assert_eq!((snapped.label, snapped.point), ("On curve", (2.0, 0.0)));
    assert_eq!(snapped.target, Target::OnCurve(vec![line]));
    let point = realize(&mut sketch, &snapped).unwrap();
    assert!(sketch.constraints().any(|(_, c)| matches!(
      c,
      daidalos_sketch::Constraint::Position(Position::Coincident { a, b }) if *a == point && *b == line
    )));
  }

  #[test]
  fn the_pointer_aligns_with_points_horizontally_and_vertically_and_both_combine() {
    let (sketch, a, b, _) = sketch();
    let level = go(&sketch, (20.0, 0.2), None);
    assert_eq!(level.point, (20.0, 0.0));
    assert!(matches!(
      level.target,
      Target::Align {
        horizontal: Some(_),
        vertical: None
      }
    ));
    let mut other = sketch.clone();
    let c = other.add_point(30.0, 20.0).unwrap();
    let both = go(&other, (30.2, 0.3), None);
    assert_eq!(both.point, (30.0, 0.0));
    assert!(matches!(
      both.target,
      Target::Align { horizontal: Some(h), vertical: Some(v) } if (h == a || h == b) && v == c
    ));
  }

  #[test]
  fn the_grid_is_the_fallback_and_free_when_it_is_off() {
    let (sketch, ..) = sketch();
    let on_grid = go(&sketch, (23.4, 41.2), Some(2.0));
    assert_eq!(
      (on_grid.point, on_grid.target.clone(), on_grid.label),
      ((24.0, 42.0), Target::Grid, "Grid")
    );
    let free = go(&sketch, (23.4, 41.2), None);
    assert_eq!(free, Snapped::free((23.4, 41.2)));
  }

  #[test]
  fn endpoints_midpoints_and_projected_geometry_win_over_the_grid() {
    let (sketch, a, _, line) = sketch();
    // The grid point nearest to the pointer is (0, 0) in each case with 0.25 mm, but the snap source is closer in rank.
    let end = go(&sketch, (0.12, 0.05), Some(0.25));
    assert_eq!((end.label, end.target), ("Endpoint", Target::Point(a)));
    let middle = go(&sketch, (5.1, 0.05), Some(0.25));
    assert_eq!(
      (middle.label, middle.point, middle.target),
      ("Midpoint", (5.0, 0.0), Target::Midpoint(line))
    );
    let mut env = SnapEnv::default();
    env.projected.push(vec![ProjectedCurve::Line {
      a: (20.1, 0.0),
      b: (20.1, 10.1),
    }]);
    let projected = with_env(&sketch, (20.2, 10.0), Some(0.25), &env);
    assert_eq!((projected.label, projected.point), ("Projected point", (20.1, 10.1)));
    let away = go(&sketch, (3.37, 4.81), Some(0.25));
    assert_eq!((away.label, away.point), ("Grid", (3.25, 4.75)));
  }

  #[test]
  fn an_alignment_keeps_the_other_coordinate_on_the_grid() {
    let (sketch, ..) = sketch();
    let level = go(&sketch, (23.4, 0.2), Some(2.0));
    assert_eq!(level.point, (24.0, 0.0));
  }

  #[test]
  fn intersections_bind_to_both_curves() {
    let (mut sketch, ..) = sketch();
    let (c, d) = (
      sketch.add_point(3.0, -2.0).unwrap(),
      sketch.add_point(3.0, 8.0).unwrap(),
    );
    let cross = sketch.add_line(c, d).unwrap();
    let snapped = go(&sketch, (3.1, 0.1), None);
    assert_eq!(snapped.label, "Intersection");
    let Target::OnCurve(curves) = &snapped.target else {
      panic!("{snapped:?}");
    };
    assert_eq!(curves.len(), 2);
    assert!(curves.contains(&cross));
  }

  #[test]
  fn the_quadrants_of_a_circle_snap_and_bind_to_the_curve() {
    let (mut sketch, ..) = sketch();
    let center = sketch.add_point(0.0, 20.0).unwrap();
    let circle = sketch.add_circle(center, 5.0).unwrap();
    let snapped = go(&sketch, (5.2, 20.1), None);
    assert_eq!((snapped.label, snapped.point), ("Quadrant", (5.0, 20.0)));
    assert_eq!(snapped.target, Target::OnCurve(vec![circle]));
    let top = go(&sketch, (0.1, 24.8), None);
    assert_eq!(top.label, "Quadrant");
  }

  #[test]
  fn only_the_quadrants_on_an_arc_snap() {
    let mut sketch = Sketch::new();
    let center = sketch.add_point(0.0, 0.0).unwrap();
    let start = sketch.add_point(5.0, 0.0).unwrap();
    let end = sketch.add_point(0.0, 5.0).unwrap();
    sketch.add_arc(center, start, end).unwrap();
    assert!(
      quadrants(&sketch, usize::MAX)
        .iter()
        .all(|(p, _)| p.0 >= -1e-9 && p.1 >= -1e-9)
    );
    assert_eq!(quadrants(&sketch, usize::MAX).len(), 2);
  }

  #[test]
  fn a_source_that_is_switched_off_does_not_snap() {
    let (sketch, ..) = sketch();
    let mut env = SnapEnv::default();
    env.sources.toggle("endpoint");
    let snapped = with_env(&sketch, (0.2, 0.1), None, &env);
    assert_eq!(
      snapped.label, "On curve",
      "the end point is off, the line under it is not"
    );
    env.sources.toggle("on-curve");
    env.sources.toggle("align");
    assert_eq!(with_env(&sketch, (0.2, 0.1), None, &env), Snapped::free((0.2, 0.1)));
    assert!(!env.sources.is_on("on-curve") && env.sources.is_on("midpoint"));
    assert!(!env.sources.toggle("nonsense"));
  }

  #[test]
  fn the_sources_rank_endpoint_midpoint_quadrant_intersection_body_oncurve() {
    let (sketch, ..) = sketch();
    let mut env = SnapEnv::default();
    env.body.points.push((2.0, 0.1));
    env.body.segments.push(((0.0, 0.2), (10.0, 0.2)));
    let near_mid = with_env(&sketch, (5.0, 0.1), None, &env);
    assert_eq!(near_mid.label, "Midpoint", "a midpoint beats a body corner next to it");
    let corner = with_env(&sketch, (2.3, 0.1), None, &env);
    assert_eq!(corner.label, "Body corner", "a body corner beats the curve under it");
    assert_eq!(corner.target, Target::Free);
    let edge = with_env(&sketch, (8.0, 0.3), None, &env);
    assert_eq!(edge.label, "Body edge");
    assert_eq!(edge.point, (8.0, 0.2));
    env.sources.toggle("body");
    assert_eq!(with_env(&sketch, (2.3, 0.1), None, &env).label, "On curve");
  }

  #[test]
  fn projected_geometry_snaps_but_binds_nothing() {
    let (sketch, ..) = sketch();
    let mut env = SnapEnv::default();
    env.projected.push(vec![ProjectedCurve::Line {
      a: (20.0, 0.0),
      b: (20.0, 10.0),
    }]);
    let end = with_env(&sketch, (20.1, 10.1), None, &env);
    assert_eq!(
      (end.label, end.point, end.target),
      ("Projected point", (20.0, 10.0), Target::Free)
    );
    let middle = with_env(&sketch, (20.1, 5.1), None, &env);
    assert_eq!((middle.label, middle.target), ("Projected midpoint", Target::Free));
    let along = with_env(&sketch, (20.2, 7.0), None, &env);
    assert_eq!((along.label, along.point), ("Projected curve", (20.0, 7.0)));
    env.sources.toggle("projected");
    assert_eq!(with_env(&sketch, (20.1, 10.1), None, &env).label, "");
  }

  #[test]
  fn an_intersection_of_own_and_projected_geometry_binds_to_the_own_curve() {
    let (sketch, _, _, line) = sketch();
    let mut env = SnapEnv::default();
    env.projected.push(vec![ProjectedCurve::Line {
      a: (3.0, -5.0),
      b: (3.0, 8.0),
    }]);
    let snapped = with_env(&sketch, (3.1, 0.1), None, &env);
    assert_eq!((snapped.label, snapped.point), ("Intersection", (3.0, 0.0)));
    assert_eq!(snapped.target, Target::OnCurve(vec![line]));
  }
}
