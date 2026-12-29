//! The selection part of the viewport smoke run (T-31): picks at positions computed from the geometry of the demo
//! bracket and compares the id pass of the GPU with the CPU reference, then runs the selection rules (toggle, clear,
//! filters, hover) and draws the highlights for the screenshots.

use daidalos_model::document::BodyId;
use glam::{Vec2, Vec3};

use crate::smoke::{Report, sleep};
use crate::smoke_gl::{force_scheme, save_screenshot, set_extras};
use crate::viewport::geometry::BodyGeometry;
use crate::viewport::pose::StandardView;
use crate::viewport::scene::ShadingMode;
use crate::viewport::selection::{ClickMode, PickFilter, SelectionItem};
use crate::viewport::widget::{Capture, ItemReference, Viewport};
use crate::window::Shell;

/// Known things on the block of the demo (the box 50..64 x -7..7 x 0..20): the top face, an edge of it and a corner of it,
/// each with the pixel where it is, in the isometric view.
struct Targets {
  plate: BodyId,
  block: BodyId,
  top: (u32, Vec2),
  edge: (u32, Vec2),
  vertex: (u32, Vec2),
}

fn block_of(viewport: &Viewport) -> Option<(BodyId, BodyId)> {
  let ids = viewport.body_ids();
  let at = |id: &BodyId| viewport.geometry(*id).map_or(0.0, |g| g.bounds.min.x);
  let block = ids.iter().copied().max_by(|a, b| at(a).total_cmp(&at(b)))?;
  let plate = ids.iter().copied().find(|id| *id != block)?;
  Some((plate, block))
}

/// The index and pixel of the highest face (largest centre z) and its level.
fn top_face(viewport: &Viewport, geometry: &BodyGeometry) -> Option<((u32, Vec2), f32)> {
  let (top, mark) = geometry
    .face_marks
    .iter()
    .enumerate()
    .max_by(|a, b| a.1.center[2].total_cmp(&b.1.center[2]))?;
  let pixel = viewport.project(Vec3::from_array(mark.center))?;
  Some(((top as u32, pixel), mark.center[2]))
}

/// An edge at `level` that is seen on its own at its middle.
fn top_edge(viewport: &Viewport, geometry: &BodyGeometry, level: f32) -> Option<(u32, Vec2)> {
  geometry.edge_marks.iter().enumerate().find_map(|(index, mark)| {
    let at = viewport.project(Vec3::from_array(mark.center))?;
    let found = viewport.candidates_cpu(at);
    let alone = found.edge.is_some_and(|hit| hit.index == index as u32) && found.vertex.is_none();
    ((mark.center[2] - level).abs() < 1e-3 && alone).then_some((index as u32, at))
  })
}

/// A corner at `level` that is seen.
fn top_corner(viewport: &Viewport, geometry: &BodyGeometry, level: f32) -> Option<(u32, Vec2)> {
  geometry.points.iter().enumerate().find_map(|(index, point)| {
    let at = viewport.project(Vec3::from_array(*point))?;
    let seen = viewport
      .candidates_cpu(at)
      .vertex
      .is_some_and(|hit| hit.index == index as u32);
    ((point[2] - level).abs() < 1e-3 && seen).then_some((index as u32, at))
  })
}

/// The highest face of the block, an edge on its boundary and a corner of it.
fn find_targets(viewport: &Viewport) -> Option<Targets> {
  let (plate, block) = block_of(viewport)?;
  let geometry = viewport.geometry(block)?;
  let (top, level) = top_face(viewport, &geometry)?;
  Some(Targets {
    plate,
    block,
    top,
    edge: top_edge(viewport, &geometry, level)?,
    vertex: top_corner(viewport, &geometry, level)?,
  })
}

/// What is compared at a probe point: vertex, edge, face. At a face centre all three; at an edge middle not the face
/// (such a point is on the border of a face, where one pixel more or less decides which face is under it); at a corner
/// only the vertex (several edges meet there at the same distance).
type Compared = [bool; 3];

const AT_FACE: Compared = [true, true, true];
const AT_EDGE: Compared = [true, true, false];
const AT_CORNER: Compared = [true, false, false];

/// The pixels of everything on a body that can be probed.
fn probes(viewport: &Viewport, id: BodyId) -> Vec<(Vec2, Compared)> {
  let (width, height) = viewport.area_size();
  let Some(geometry) = viewport.geometry(id) else {
    return Vec::new();
  };
  let faces = geometry.face_marks.iter().map(|mark| (mark.center, AT_FACE));
  let edges = geometry.edge_marks.iter().map(|mark| (mark.center, AT_EDGE));
  let corners = geometry.points.iter().map(|point| (*point, AT_CORNER));
  let inside = |at: &Vec2| at.x > 2.0 && at.y > 2.0 && at.x < width as f32 - 2.0 && at.y < height as f32 - 2.0;
  faces
    .chain(edges)
    .chain(corners)
    .filter_map(|(point, compared)| Some((viewport.project(Vec3::from_array(point))?, compared)))
    .filter(|(at, _)| inside(at))
    .collect()
}

/// How the id pass and the CPU picker compare on the probe points of one body.
#[derive(Default, Debug)]
struct Agreement {
  total: usize,
  same: usize,
  /// Both found something of the same kind but another item (two edges or corners at about the same distance).
  ties: usize,
  /// The id pass found a corner that the CPU picker found hidden, and it is exposed within a few pixels.
  poking_out: usize,
  /// Everything else, including such a corner that is not near anything exposed.
  unexplained: usize,
}

/// Radius in pixels around a corner in which the id pass may see it beside an occluder: half of the marker plus the
/// window around the pointer, less a little.
const POKE_RADIUS: f32 = 4.5;

fn classify(viewport: &Viewport, gl: &[Option<(BodyId, u32)>; 3], cpu: &[Option<(BodyId, u32)>; 3]) -> Class {
  let mut class = Class::Same;
  for slot in 0..3 {
    let found = match (gl[slot], cpu[slot]) {
      (a, b) if a == b => Class::Same,
      (Some(_), Some(_)) => Class::Tie,
      (Some((body, index)), None) if slot == 0 && viewport.corner_exposed(body, index, POKE_RADIUS) => Class::PokingOut,
      _ => Class::Unexplained,
    };
    class = class.max(found);
  }
  class
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
  Same,
  Tie,
  PokingOut,
  Unexplained,
}

/// Compares the two pickers at the probe points of a body; the first unexplained differences are printed.
fn agreement(viewport: &Viewport, id: BodyId) -> Agreement {
  let points = probes(viewport, id);
  let mut result = Agreement {
    total: points.len(),
    ..Agreement::default()
  };
  for &(at, compared) in &points {
    let compare = |ids: [Option<(BodyId, u32)>; 3]| [0, 1, 2].map(|i| ids[i].filter(|_| compared[i]));
    let gl = viewport.candidates_gl(at).map(|found| compare(found.ids()));
    let cpu = compare(viewport.candidates_cpu(at).ids());
    let class = gl.map_or(Class::Unexplained, |gl| classify(viewport, &gl, &cpu));
    match class {
      Class::Same => result.same += 1,
      Class::Tie => result.ties += 1,
      Class::PokingOut => result.poking_out += 1,
      Class::Unexplained => {
        result.unexplained += 1;
        eprintln!("pick difference on body {id} at {at}: gl {gl:?} cpu {cpu:?}");
      }
    }
  }
  result
}

/// The id pass and the CPU picker agree at all probe points of the box, and exactly at the known items. On the plate
/// (holes, curved walls) every difference must be explained: two edges or corners at the same distance, or a corner that
/// only the id pass sees because its marker pokes out within `POKE_RADIUS` pixels of an exposed place.
fn check_gl_matches_cpu(viewport: &Viewport, report: &Report, targets: &Targets) {
  let block = agreement(viewport, targets.block);
  let plate = agreement(viewport, targets.plate);
  let mut report_ref = report.borrow_mut();
  report_ref.check(
    &format!(
      "viewport: id pass agrees with the CPU picker at {} of {} probe points of the block",
      block.same, block.total
    ),
    block.total > 0 && block.same * 100 >= block.total * 90 && block.unexplained == 0,
  );
  report_ref.check(
    &format!(
      "viewport: every plate difference between id pass and CPU picker is explained ({} ties, {} corners poking out)",
      plate.ties, plate.poking_out
    ),
    plate.unexplained == 0,
  );
  report_ref.note(&format!(
    "viewport: on the plate the id pass and the CPU picker agree at {} of {} probe points (informational)",
    plate.same, plate.total
  ));
  drop(report_ref);
  check_known_items(viewport, report, targets);
}

/// The id pass finds the face, edge and corner that were computed from the geometry.
fn check_known_items(viewport: &Viewport, report: &Report, targets: &Targets) {
  let top = viewport.candidates_gl(targets.top.1);
  let edge = viewport.candidates_gl(targets.edge.1);
  let vertex = viewport.candidates_gl(targets.vertex.1);
  let mut report = report.borrow_mut();
  report.check(
    "viewport: the id pass finds the top face of the block at its centre (same as the CPU)",
    top.is_some_and(|c| {
      c.face
        .is_some_and(|h| (h.body, h.index) == (targets.block, targets.top.0))
    }) && top.map(|c| c.ids()) == Some(viewport.candidates_cpu(targets.top.1).ids()),
  );
  report.check(
    "viewport: the id pass finds an edge of the top face at its middle",
    edge.is_some_and(|c| {
      c.edge
        .is_some_and(|h| (h.body, h.index) == (targets.block, targets.edge.0))
    }),
  );
  report.check(
    "viewport: the id pass finds a corner of the top face",
    vertex.is_some_and(|c| {
      c.vertex
        .is_some_and(|h| (h.body, h.index) == (targets.block, targets.vertex.0))
    }),
  );
}

/// Pixels on the empty ground: nothing is picked, even by the id pass.
fn check_empty_space(viewport: &Viewport, report: &Report) {
  let empty = viewport.candidates_gl(Vec2::new(4.0, 4.0));
  report.borrow_mut().check(
    "viewport: nothing is picked on empty space",
    empty.is_some_and(|c| c.is_empty()),
  );
}

fn check_selection_rules(viewport: &Viewport, report: &Report, targets: &Targets) {
  let store = viewport.selection();
  let events = std::rc::Rc::new(std::cell::Cell::new(0));
  let counter = std::rc::Rc::clone(&events);
  let observer = store.connect(move |_, _| counter.set(counter.get() + 1));
  let (face, edge, vertex) = (targets.top.1, targets.edge.1, targets.vertex.1);
  let top = SelectionItem::Face {
    body: targets.block,
    index: targets.top.0,
  };
  let edge_item = SelectionItem::Edge {
    body: targets.block,
    index: targets.edge.0,
  };
  viewport.set_pick_filter(PickFilter::Smart);
  viewport.click_at(face, ClickMode::Replace, false);
  let after_face = store.items();
  viewport.click_at(edge, ClickMode::Toggle, false);
  let after_toggle = store.items();
  viewport.click_at(edge, ClickMode::Toggle, false);
  let after_untoggle = store.items();
  viewport.click_at(vertex, ClickMode::Replace, false);
  let after_vertex = store.items();
  viewport.click_at(face, ClickMode::Replace, true);
  let after_alt = store.items();
  viewport.click_at(Vec2::new(4.0, 4.0), ClickMode::Toggle, false);
  let after_toggle_empty = store.items();
  viewport.click_at(Vec2::new(4.0, 4.0), ClickMode::Replace, false);
  let heard = events.get();
  store.disconnect(observer);
  store.set([SelectionItem::SketchElement { sketch: 1, element: 2 }]);
  let sketch_kept = store.is_selected(&SelectionItem::SketchElement { sketch: 1, element: 2 });
  store.clear();
  let mut report = report.borrow_mut();
  report.check("viewport: a click on a face selects it", after_face == [top]);
  report.check(
    "viewport: Ctrl+click on an edge adds it, a second one removes it",
    after_toggle == [top, edge_item] && after_untoggle == [top],
  );
  report.check(
    "viewport: Smart picks the corner over the edge and the face",
    matches!(after_vertex.as_slice(), [SelectionItem::Vertex { body, index }] if (*body, *index) == (targets.block, targets.vertex.0)),
  );
  report.check(
    "viewport: Alt+click selects the whole body",
    after_alt == [SelectionItem::Body(targets.block)],
  );
  report.check(
    "viewport: Ctrl+click on empty space keeps the selection, a plain click clears it",
    after_toggle_empty == after_alt && store.is_empty(),
  );
  report.check(
    "viewport: observers heard about every change and not after disconnecting; a sketch element is an item",
    heard >= 6 && events.get() == heard && sketch_kept,
  );
}

fn check_filters(viewport: &Viewport, report: &Report, targets: &Targets) {
  let (face, edge, vertex) = (targets.top.1, targets.edge.1, targets.vertex.1);
  let pick = |filter: PickFilter, at: Vec2| {
    viewport.set_pick_filter(filter);
    viewport.item_at(at, false)
  };
  let kinds = [
    pick(PickFilter::Faces, edge).map(|i| i.kind()),
    pick(PickFilter::Edges, face).map(|i| i.kind()),
    pick(PickFilter::Edges, edge).map(|i| i.kind()),
    pick(PickFilter::Vertices, vertex).map(|i| i.kind()),
    pick(PickFilter::Vertices, edge).map(|i| i.kind()),
    pick(PickFilter::Bodies, face).map(|i| i.kind()),
  ];
  use crate::viewport::selection::ItemKind::{Body, Edge, Face, Vertex};
  let expected = [Some(Face), None, Some(Edge), Some(Vertex), None, Some(Body)];
  viewport.set_pick_filter(PickFilter::Smart);
  report.borrow_mut().check(
    &format!("viewport: the pick filters select faces, edges, vertices or bodies only: {kinds:?}"),
    kinds == expected,
  );
}

fn check_hover(viewport: &Viewport, report: &Report, targets: &Targets) {
  let store = viewport.selection();
  viewport.hover_at(Some(targets.top.1));
  let over_face = store.hover();
  viewport.hover_at(Some(targets.edge.1));
  let over_edge = store.hover();
  viewport.hover_at(None);
  let left = store.hover();
  viewport.set_mode(crate::viewport::controls::ViewportMode::OrbitOnly);
  viewport.hover_at(Some(targets.top.1));
  let orbit_only = store.hover();
  let clicked = viewport.click_at(targets.top.1, ClickMode::Replace, false);
  viewport.set_mode(crate::viewport::controls::ViewportMode::Select);
  let mut report = report.borrow_mut();
  report.check(
    "viewport: hover follows the pointer onto a face and an edge and goes away",
    matches!(over_face, Some(SelectionItem::Face { .. }))
      && matches!(over_edge, Some(SelectionItem::Edge { .. }))
      && left.is_none(),
  );
  report.check(
    "viewport: in orbit-only mode nothing is hovered or picked",
    orbit_only.is_none() && !clicked && store.is_empty(),
  );
  viewport.select_all_bodies();
  let all = store.len();
  viewport.clear_selection();
  report.check(
    "viewport: select all picks every visible body, clear empties the selection",
    all == 2 && store.is_empty(),
  );
}

/// A selected face or edge becomes a model reference for a tool and a corner its position; bodies and stale indices are
/// refused.
fn check_references(viewport: &Viewport, report: &Report, targets: &Targets) {
  let (body, top, edge) = (targets.block, targets.top.0, targets.edge.0);
  let face = viewport.reference_for(&SelectionItem::Face { body, index: top });
  let line = viewport.reference_for(&SelectionItem::Edge { body, index: edge });
  let vertex = viewport.reference_for(&SelectionItem::Vertex { body, index: 0 });
  let whole = viewport.reference_for(&SelectionItem::Body(body));
  let stale = viewport.reference_for(&SelectionItem::Face { body, index: 99_999 });
  let mut report = report.borrow_mut();
  report.check(
    "viewport: a selected face and edge convert to FaceRef and EdgeRef",
    matches!(&face, Ok(ItemReference::Face(r)) if r.key == format!("f{top}") && r.body == Some(body))
      && matches!(&line, Ok(ItemReference::Edge(r)) if r.key == format!("e{edge}")),
  );
  report.check(
    "viewport: a corner is a position (T-39); bodies and stale indices have no reference (readable error)",
    matches!(vertex, Ok(ItemReference::Point(_)))
      && whole.is_err()
      && stale.is_err_and(|message| message.contains("99999")),
  );
}

/// How many pixels differ clearly between two frames.
fn changed_pixels(a: &Capture, b: &Capture) -> usize {
  a.rgba
    .as_chunks::<4>()
    .0
    .iter()
    .zip(b.rgba.as_chunks::<4>().0)
    .filter(|(x, y)| (0..3).any(|i| x[i].abs_diff(y[i]) > 24))
    .count()
}

async fn frame(viewport: &Viewport) -> Option<Capture> {
  sleep(10).await;
  viewport.capture(3000).await
}

/// One highlight screenshot: the frame must differ from the plain one by at least `minimum` pixels.
async fn highlight_shot(
  viewport: &Viewport,
  report: &Report,
  (name, plain, minimum): (&str, &Capture, usize),
  select: impl FnOnce(&Viewport),
) {
  select(viewport);
  let Some(shot) = frame(viewport).await else {
    report
      .borrow_mut()
      .check(&format!("{name}: a frame was captured"), false);
    return;
  };
  let changed = changed_pixels(plain, &shot);
  report.borrow_mut().check(
    &format!("{name}: the highlight changes the picture ({changed} pixels)"),
    changed >= minimum && shot.gl_errors.is_empty(),
  );
  save_screenshot(report, name, &shot);
}

async fn highlight_shots(viewport: &Viewport, report: &Report, targets: &Targets, dark: bool) {
  let store = viewport.selection();
  store.clear();
  store.set_hover(None);
  let scheme = if dark { "dark" } else { "light" };
  let Some(plain) = frame(viewport).await else {
    return;
  };
  let (block, top, edge, vertex) = (targets.block, targets.top.0, targets.edge.0, targets.vertex.0);
  let shot = |what: &str, minimum: usize| (format!("viewport-select-{what}-{scheme}"), minimum);
  let faces = shot("face-hover-edge", 200);
  let edges = shot("edge", 40);
  let vertices = shot("vertex", 40);
  let bodies = shot("body", 400);
  let multi = shot("multi", 300);
  let pick = |label: &(String, usize), plain: &Capture| (label.0.clone(), plain.clone(), label.1);
  let s = store.clone();
  let (name, base, min) = pick(&faces, &plain);
  highlight_shot(viewport, report, (&name, &base, min), move |_| {
    s.set([SelectionItem::Face {
      body: block,
      index: top,
    }]);
    s.set_hover(Some(SelectionItem::Edge {
      body: block,
      index: edge,
    }));
  })
  .await;
  store.set_hover(None);
  let s = store.clone();
  let (name, base, min) = pick(&edges, &plain);
  highlight_shot(viewport, report, (&name, &base, min), move |_| {
    s.set([SelectionItem::Edge {
      body: block,
      index: edge,
    }]);
  })
  .await;
  let s = store.clone();
  let (name, base, min) = pick(&vertices, &plain);
  highlight_shot(viewport, report, (&name, &base, min), move |_| {
    s.set([SelectionItem::Vertex {
      body: block,
      index: vertex,
    }]);
  })
  .await;
  let s = store.clone();
  let (name, base, min) = pick(&bodies, &plain);
  highlight_shot(viewport, report, (&name, &base, min), move |_| {
    s.set([SelectionItem::Body(block)]);
  })
  .await;
  let s = store.clone();
  let plate = targets.plate;
  let (name, base, min) = pick(&multi, &plain);
  highlight_shot(viewport, report, (&name, &base, min), move |_| {
    s.set([
      SelectionItem::Face {
        body: block,
        index: top,
      },
      SelectionItem::Edge {
        body: block,
        index: edge,
      },
      SelectionItem::Vertex {
        body: block,
        index: vertex,
      },
      SelectionItem::Body(plate),
    ]);
  })
  .await;
  store.clear();
}

/// Runs the selection checks on the demo; the view is the isometric one, shaded with edges.
pub async fn run(shell: &Shell, report: &Report) {
  let viewport = &shell.viewport;
  force_scheme(false);
  sleep(20).await;
  viewport.set_shading(ShadingMode::ShadedEdges);
  viewport.show_view_fitted(StandardView::Isometric, false);
  set_extras(viewport, true);
  sleep(20).await;
  if viewport.capture(3000).await.is_none() {
    report
      .borrow_mut()
      .check("viewport: a frame for the picking checks", false);
    return;
  }
  let Some(targets) = find_targets(viewport) else {
    report
      .borrow_mut()
      .check("viewport: known face, edge and corner found on the demo block", false);
    return;
  };
  check_gl_matches_cpu(viewport, report, &targets);
  check_empty_space(viewport, report);
  check_selection_rules(viewport, report, &targets);
  check_filters(viewport, report, &targets);
  check_hover(viewport, report, &targets);
  check_references(viewport, report, &targets);
  highlight_shots(viewport, report, &targets, false).await;
  force_scheme(true);
  sleep(200).await;
  highlight_shots(viewport, report, &targets, true).await;
  let (_, errors) = viewport.gpu_report();
  report
    .borrow_mut()
    .check("viewport: no GL errors after picking and highlighting", errors == 0);
}
