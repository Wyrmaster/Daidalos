//! Tests of the drawing tools (scripted input on a working sketch) and of sketch mode through the tool controller on a
//! real session: creating a sketch, drawing, undo granularity, finishing, and the rebuild with a profile and a volume.

use std::f64::consts::PI;
use std::rc::Rc;
use std::time::{Duration, Instant};

use daidalos_kernel::Kernel;
use daidalos_model::document::{
  BodyKind, Document, Expression, Extent, ExtrudeStep, Operation, OriginPlane, PlaneRef, ProfileRef, StepId, StepKind,
};
use daidalos_sketch::{Dimension, EntityKind, ProfileOptions};

use super::draw::testing::Rig;
use super::draw::{Drawing, Input, Outcome, arc, circle, ellipse, line, point, polygon, rectangle, spline};
use super::tool::SketchTool;
use crate::session::Session;
use crate::tools::event::{Modifiers, PointerPhase, ToolEvent, ToolKey};
use crate::tools::tool::fake::FakeHost;
use crate::tools::tool::{ToolController, ToolState};

fn near(a: f64, b: f64) -> bool {
  (a - b).abs() < 1e-6
}

fn type_key(rig: &mut Rig, drawing: &mut dyn Drawing, key: ToolKey) {
  assert_eq!(rig.feed(drawing, Input::Key(key)), Ok(Outcome::Handled));
}

// ----- line -----

#[test]
fn a_line_chain_shares_its_points_and_a_nearly_horizontal_segment_becomes_horizontal() {
  let mut rig = Rig::default();
  let mut tool = line::Line::default();
  assert_eq!(rig.click(&mut tool, (0.0, 0.0)), Outcome::Handled);
  assert_eq!(rig.click(&mut tool, (10.0, 0.2)), Outcome::Committed);
  assert_eq!(rig.click(&mut tool, (10.0, 8.0)), Outcome::Committed);
  assert_eq!(
    (rig.lines(), rig.points()),
    (2, 3),
    "the second line starts at the end of the first"
  );
  assert_eq!(
    (rig.horizontals(), rig.verticals()),
    (1, 0),
    "only a free end is made horizontal; the second end is aligned with a point, not constrained"
  );
  assert_eq!(
    rig.sketch.point(rig.entity_ids()[1]).unwrap(),
    (10.0, 0.0),
    "made exactly horizontal"
  );
  assert!(rig.residual() < 1e-9);
  assert!(tool.is_busy());
  assert_eq!(rig.feed(&mut tool, Input::Finish), Ok(Outcome::Handled));
  assert!(!tool.is_busy());
  assert_eq!(
    rig.feed(&mut tool, Input::Back),
    Ok(Outcome::Ignored),
    "nothing to step back from"
  );
}

#[test]
fn a_chain_that_ends_on_its_first_point_closes_and_stops() {
  let mut rig = Rig::default();
  let mut tool = line::Line::default();
  for at in [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)] {
    rig.click(&mut tool, at);
  }
  assert_eq!(rig.click(&mut tool, (0.2, 0.1)), Outcome::Committed);
  assert!(!tool.is_busy(), "the loop is closed");
  assert_eq!((rig.lines(), rig.points()), (3, 3));
  let profiles = rig.sketch.profiles(&ProfileOptions::default()).unwrap();
  assert_eq!(profiles.len(), 1);
  assert!(near(profiles[0].area, 50.0));
}

#[test]
fn a_typed_length_and_angle_place_the_end_and_become_a_dimension() {
  let mut rig = Rig::default();
  let mut tool = line::Line::default();
  rig.click(&mut tool, (0.0, 0.0));
  rig.feed(&mut tool, Input::Move((3.0, 3.0))).unwrap();
  rig.type_text(&mut tool, "12");
  assert_eq!(rig.readout(&tool).as_deref(), Some("Length: 12|   Angle: 45 deg"));
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  let end = rig.sketch.point(rig.entity_ids()[1]).unwrap();
  assert!(
    near(end.0, 12.0 / 2f64.sqrt()) && near(end.1, 12.0 / 2f64.sqrt()),
    "{end:?}"
  );
  assert_eq!(
    rig.constraints_where(
      |c| matches!(c, daidalos_sketch::Constraint::Dimension(Dimension::Length { value, .. }) if near(*value, 12.0))
    ),
    1
  );
  assert!(rig.residual() < 1e-9);
}

#[test]
fn a_typed_angle_with_tab_and_a_wrong_number() {
  let mut rig = Rig::default();
  let mut tool = line::Line::default();
  rig.click(&mut tool, (0.0, 0.0));
  rig.feed(&mut tool, Input::Move((5.0, 0.0))).unwrap();
  type_key(&mut rig, &mut tool, ToolKey::Char('5'));
  type_key(&mut rig, &mut tool, ToolKey::Tab);
  rig.type_text(&mut tool, "90");
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  let end = rig.sketch.point(rig.entity_ids()[1]).unwrap();
  assert!(near(end.0, 0.0) && near(end.1, 5.0), "{end:?}");
  rig.click(&mut tool, (0.0, 20.0));
  rig.type_text(&mut tool, "1 +");
  assert!(
    rig.feed(&mut tool, Input::Accept).is_err(),
    "the text cannot be evaluated"
  );
  assert_eq!(
    rig.feed(&mut tool, Input::Back),
    Ok(Outcome::Handled),
    "Escape clears the typed text first"
  );
}

#[test]
fn drawing_on_an_existing_point_and_curve_binds_it() {
  let mut rig = Rig::default();
  let mut tool = line::Line::default();
  rig.click(&mut tool, (0.0, 0.0));
  rig.click(&mut tool, (10.0, 10.0));
  rig.feed(&mut tool, Input::Finish).unwrap();
  rig.click(&mut tool, (20.0, 0.0));
  rig.click(&mut tool, (3.2, 3.0));
  assert_eq!(rig.lines(), 2);
  assert_eq!(rig.points(), 4);
  assert!(
    rig.constraints_where(|c| matches!(
      c,
      daidalos_sketch::Constraint::Position(daidalos_sketch::Position::Coincident { .. })
    )) >= 1
  );
}

#[test]
fn construction_mode_draws_construction_geometry() {
  let mut rig = Rig {
    construction: true,
    ..Rig::default()
  };
  let mut tool = line::Line::default();
  rig.click(&mut tool, (0.0, 0.0));
  rig.click(&mut tool, (10.0, 0.0));
  let line_entity = rig
    .sketch
    .entities()
    .find(|(_, e)| matches!(e.kind, EntityKind::Line { .. }))
    .unwrap();
  assert!(line_entity.1.construction);
  assert!(rig.sketch.profiles(&ProfileOptions::default()).unwrap().is_empty());
}

// ----- rectangle -----

#[test]
fn a_rectangle_is_four_lines_with_horizontal_and_vertical_constraints() {
  let mut rig = Rig::default();
  let mut tool = rectangle::Rectangle::new(false);
  rig.click(&mut tool, (0.0, 0.0));
  assert_eq!(rig.click(&mut tool, (40.0, 20.0)), Outcome::Committed);
  assert_eq!(
    (rig.lines(), rig.points(), rig.horizontals(), rig.verticals()),
    (4, 4, 2, 2)
  );
  assert!(rig.residual() < 1e-9);
  let profiles = rig.sketch.profiles(&ProfileOptions::default()).unwrap();
  assert!(near(profiles[0].area, 800.0));
  assert!(!tool.is_busy());
}

#[test]
fn a_rectangle_drawn_backwards_and_with_typed_sizes() {
  let mut rig = Rig::default();
  let mut tool = rectangle::Rectangle::new(false);
  rig.click(&mut tool, (10.0, 10.0));
  rig.feed(&mut tool, Input::Move((0.0, 0.0))).unwrap();
  rig.type_text(&mut tool, "30");
  type_key(&mut rig, &mut tool, ToolKey::Tab);
  rig.type_text(&mut tool, "5");
  assert_eq!(rig.readout(&tool).as_deref(), Some("Width: 30   Height: 5|"));
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  let area = rig.sketch.profiles(&ProfileOptions::default()).unwrap()[0].area;
  assert!(near(area, 150.0));
  let xs: Vec<f64> = rig
    .entity_ids()
    .iter()
    .filter_map(|id| rig.sketch.point(*id).ok())
    .map(|p| p.0)
    .collect();
  assert!(
    xs.iter().all(|x| *x <= 10.0 + 1e-9),
    "grew to the left of the first corner: {xs:?}"
  );
  assert_eq!(
    rig.constraints_where(|c| matches!(c, daidalos_sketch::Constraint::Dimension(Dimension::Length { .. }))),
    2
  );
  assert!(rig.residual() < 1e-9);
}

#[test]
fn a_flat_rectangle_is_refused_and_escape_steps_back() {
  let mut rig = Rig::default();
  let mut tool = rectangle::Rectangle::new(false);
  rig.click(&mut tool, (0.0, 0.0));
  rig.feed(&mut tool, Input::Move((10.0, 0.0))).unwrap();
  assert!(rig.feed(&mut tool, Input::Click((10.0, 0.0))).is_err());
  assert_eq!(rig.sketch.entity_count(), 0);
  assert_eq!(rig.feed(&mut tool, Input::Back), Ok(Outcome::Handled));
  assert_eq!(rig.feed(&mut tool, Input::Back), Ok(Outcome::Ignored));
}

#[test]
fn a_center_rectangle_has_a_construction_diagonal_with_the_center_at_its_middle() {
  let mut rig = Rig::default();
  let mut tool = rectangle::Rectangle::new(true);
  rig.click(&mut tool, (5.0, 5.0));
  assert_eq!(rig.click(&mut tool, (15.0, 10.0)), Outcome::Committed);
  assert_eq!(rig.lines(), 5, "four sides and the diagonal");
  let profiles = rig.sketch.profiles(&ProfileOptions::default()).unwrap();
  assert_eq!(profiles.len(), 1);
  assert!(near(profiles[0].area, 20.0 * 10.0), "{}", profiles[0].area);
  assert!(rig.residual() < 1e-9);
  let center = rig
    .entity_ids()
    .into_iter()
    .find(|id| rig.sketch.point(*id) == Ok((5.0, 5.0)));
  assert!(center.is_some());
}

#[test]
fn a_rectangle_on_existing_points_shares_them_and_a_far_corner_on_a_curve_is_bound() {
  let mut rig = Rig::default();
  let mut tool = rectangle::Rectangle::new(false);
  rig.click(&mut tool, (0.0, 0.0));
  rig.click(&mut tool, (10.0, 10.0));
  rig.click(&mut tool, (10.0, 10.0));
  assert_eq!(rig.click(&mut tool, (20.0, 20.0)), Outcome::Committed);
  assert_eq!(rig.points(), 7, "the shared corner is one point");
  let profiles = rig.sketch.profiles(&ProfileOptions::default()).unwrap();
  assert_eq!(profiles.len(), 2);
  assert!(profiles.iter().all(|p| near(p.area, 100.0)));
  assert!(rig.residual() < 1e-9);
  // The far corner lands on the top side of the first square: a coincident constraint binds it.
  let mut other = Rig::default();
  let mut first = rectangle::Rectangle::new(false);
  other.click(&mut first, (0.0, 0.0));
  other.click(&mut first, (10.0, 10.0));
  let mut second = rectangle::Rectangle::new(false);
  other.click(&mut second, (20.0, 5.0));
  assert_eq!(other.click(&mut second, (4.0, 10.0)), Outcome::Committed);
  assert!(
    other.constraints_where(|c| matches!(
      c,
      daidalos_sketch::Constraint::Position(daidalos_sketch::Position::Coincident { .. })
    )) >= 1
  );
}

// ----- circle, arc, ellipse -----

#[test]
fn a_circle_has_its_center_point_and_a_typed_radius_becomes_a_dimension() {
  let mut rig = Rig::default();
  let mut tool = circle::Circle::new(false);
  rig.click(&mut tool, (5.0, 5.0));
  assert_eq!(rig.click(&mut tool, (8.0, 9.0)), Outcome::Committed);
  let id = rig
    .entity_ids()
    .into_iter()
    .find(|id| rig.sketch.radius(*id).is_ok())
    .unwrap();
  assert!(near(rig.sketch.radius(id).unwrap(), 5.0));
  rig.click(&mut tool, (30.0, 5.0));
  rig.feed(&mut tool, Input::Move((33.0, 5.0))).unwrap();
  rig.type_text(&mut tool, "2.5");
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  assert_eq!(
    rig.constraints_where(
      |c| matches!(c, daidalos_sketch::Constraint::Dimension(Dimension::Radius { value, .. }) if near(*value, 2.5))
    ),
    1
  );
  assert!(rig.residual() < 1e-9);
}

#[test]
fn a_three_point_circle_goes_through_the_points_and_collinear_points_are_refused() {
  let mut rig = Rig::default();
  let mut tool = circle::Circle::new(true);
  rig.click(&mut tool, (5.0, 0.0));
  rig.click(&mut tool, (0.0, 5.0));
  assert_eq!(rig.click(&mut tool, (-5.0, 0.0)), Outcome::Committed);
  let id = rig
    .entity_ids()
    .into_iter()
    .find(|id| rig.sketch.radius(*id).is_ok())
    .unwrap();
  assert!(near(rig.sketch.radius(id).unwrap(), 5.0));
  let mut flat = circle::Circle::new(true);
  rig.click(&mut flat, (0.0, 20.0));
  rig.click(&mut flat, (5.0, 20.0));
  rig.feed(&mut flat, Input::Move((10.0, 20.0))).unwrap();
  assert!(rig.feed(&mut flat, Input::Click((10.0, 20.0))).is_err());
}

#[test]
fn a_three_point_arc_runs_the_right_way_round_whichever_way_it_was_picked() {
  for (start, end, mid) in [
    ((5.0, 0.0), (-5.0, 0.0), (0.0, 5.0)),
    ((-5.0, 0.0), (5.0, 0.0), (0.0, 5.0)),
  ] {
    let mut rig = Rig::default();
    let mut tool = arc::Arc::new(false);
    rig.click(&mut tool, start);
    rig.click(&mut tool, end);
    assert_eq!(rig.click(&mut tool, mid), Outcome::Committed);
    let samples = super::geom::sample(
      &rig.sketch,
      rig
        .entity_ids()
        .into_iter()
        .find(|id| rig.sketch.radius(*id).is_ok())
        .unwrap(),
    );
    assert!(samples.iter().any(|p| p.0.abs() < 0.3 && p.1 > 4.9), "{samples:?}");
    assert!(samples.iter().all(|p| p.1 > -1e-9), "the upper half only");
    assert!(rig.residual() < 1e-9);
  }
}

#[test]
fn a_center_arc_with_a_typed_sweep() {
  let mut rig = Rig::default();
  let mut tool = arc::Arc::new(true);
  rig.click(&mut tool, (0.0, 0.0));
  rig.click(&mut tool, (10.0, 0.0));
  rig.feed(&mut tool, Input::Move((0.0, 10.0))).unwrap();
  rig.type_text(&mut tool, "90");
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  let id = rig
    .entity_ids()
    .into_iter()
    .find(|id| rig.sketch.radius(*id).is_ok())
    .unwrap();
  let samples = super::geom::sample(&rig.sketch, id);
  let last = samples.last().unwrap();
  assert!(near(last.0, 0.0) && near(last.1, 10.0), "{last:?}");
  assert!(rig.residual() < 1e-9);
}

#[test]
fn a_slot_of_two_lines_and_two_center_arcs_closes_one_profile_because_the_ends_are_bound() {
  let mut rig = Rig::default();
  let mut tool = line::Line::default();
  for (from, to) in [((0.0, 0.0), (20.0, 0.0)), ((0.0, 10.0), (20.0, 10.0))] {
    rig.click(&mut tool, from);
    rig.click(&mut tool, to);
    rig.feed(&mut tool, Input::Finish).unwrap();
  }
  let mut arcs = arc::Arc::new(true);
  for (center, start, end) in [
    ((0.0, 5.0), (0.0, 10.0), (0.0, 0.0)),
    ((20.0, 5.0), (20.0, 0.0), (20.0, 10.0)),
  ] {
    rig.click(&mut arcs, center);
    rig.click(&mut arcs, start);
    assert_eq!(rig.click(&mut arcs, end), Outcome::Committed);
  }
  assert_eq!(
    rig.points(),
    4 + 2 + 2,
    "line ends, centers and the two arc ends that are bound by a constraint"
  );
  assert!(rig.residual() < 1e-9);
  let profiles = rig.sketch.profiles(&ProfileOptions::default()).unwrap();
  assert_eq!(profiles.len(), 1);
  assert!(near(profiles[0].area, 200.0 + PI * 25.0), "{}", profiles[0].area);
}

#[test]
fn the_end_of_an_ellipse_axis_on_an_existing_point_shares_it() {
  let mut rig = Rig::default();
  let mut points = point::PointTool::default();
  rig.click(&mut points, (10.0, 0.0));
  let mut tool = ellipse::Ellipse::default();
  rig.click(&mut tool, (0.0, 0.0));
  rig.click(&mut tool, (10.0, 0.0));
  assert_eq!(rig.click(&mut tool, (0.0, 4.0)), Outcome::Committed);
  assert_eq!(rig.points(), 2, "the center and the shared major vertex");
}

#[test]
fn an_ellipse_needs_a_major_axis_and_a_minor_radius() {
  let mut rig = Rig::default();
  let mut tool = ellipse::Ellipse::default();
  rig.click(&mut tool, (0.0, 0.0));
  rig.click(&mut tool, (10.0, 0.0));
  rig.feed(&mut tool, Input::Move((3.0, 4.0))).unwrap();
  assert_eq!(rig.feed(&mut tool, Input::Click((3.0, 4.0))), Ok(Outcome::Committed));
  assert_eq!(rig.count(|k| matches!(k, EntityKind::Ellipse { .. })), 1);
  let minor = rig
    .sketch
    .entities()
    .find_map(|(_, e)| match e.kind {
      EntityKind::Ellipse { minor, .. } => Some(rig.sketch.params()[minor]),
      _ => None,
    })
    .unwrap();
  assert!(near(minor, 4.0));
}

// ----- polygon, point, spline -----

#[test]
fn a_hexagon_has_six_equal_sides_on_a_construction_circle() {
  let mut rig = Rig::default();
  let mut tool = polygon::Polygon::default();
  assert_eq!((tool.sides(), tool.is_inscribed()), (6, true));
  rig.click(&mut tool, (0.0, 0.0));
  assert_eq!(rig.click(&mut tool, (10.0, 0.0)), Outcome::Committed);
  assert_eq!(rig.lines(), 6);
  assert_eq!(rig.count(|k| matches!(k, EntityKind::Circle { .. })), 1);
  assert!(rig.residual() < 1e-9);
  let profiles = rig.sketch.profiles(&ProfileOptions::default()).unwrap();
  assert!(
    near(profiles[0].area, 3.0 * 3f64.sqrt() / 2.0 * 100.0),
    "{}",
    profiles[0].area
  );
  // Dragging a corner keeps the polygon regular because of the constraints.
  let corner = rig
    .entity_ids()
    .into_iter()
    .find(|id| rig.sketch.point(*id).is_ok_and(|p| near(p.0, 10.0) && near(p.1, 0.0)))
    .unwrap();
  rig
    .sketch
    .drag(corner, (14.0, 0.0), &daidalos_sketch::SolveOptions::default())
    .unwrap();
  let after = rig.sketch.profiles(&ProfileOptions::default()).unwrap();
  assert!(after[0].area > profiles[0].area, "the polygon grew");
  let sides: Vec<f64> = after[0]
    .outer
    .curves
    .iter()
    .map(|c| super::geom::distance(c.shape.start(), c.shape.end()))
    .collect();
  assert!(sides.iter().all(|s| near(*s, sides[0])), "still regular: {sides:?}");
}

#[test]
fn polygon_options_sides_and_circumscribed() {
  let mut rig = Rig::default();
  let mut tool = polygon::Polygon::default();
  for key in ['-', '-', 'i'] {
    type_key(&mut rig, &mut tool, ToolKey::Char(key));
  }
  assert_eq!((tool.sides(), tool.is_inscribed()), (4, false));
  rig.click(&mut tool, (0.0, 0.0));
  assert_eq!(rig.click(&mut tool, (5.0, 0.0)), Outcome::Committed);
  assert_eq!(rig.lines(), 4);
  assert!(rig.residual() < 1e-9);
  let area = rig.sketch.profiles(&ProfileOptions::default()).unwrap()[0].area;
  assert!(
    near(area, 100.0),
    "a square whose sides are 5 mm from the center: {area}"
  );
  assert_eq!(
    rig.constraints_where(|c| matches!(
      c,
      daidalos_sketch::Constraint::Orientation(daidalos_sketch::Orientation::Tangent { .. })
    )),
    4
  );
}

#[test]
fn points_are_made_where_clicked_and_not_on_top_of_a_point() {
  let mut rig = Rig::default();
  let mut tool = point::PointTool::default();
  assert_eq!(rig.click(&mut tool, (3.0, 4.0)), Outcome::Committed);
  assert_eq!(
    rig.click(&mut tool, (3.1, 4.1)),
    Outcome::Handled,
    "that is the point already"
  );
  assert_eq!(rig.points(), 1);
}

#[test]
fn a_spline_is_made_of_its_points_and_finishes_with_a_double_click() {
  let mut rig = Rig::default();
  let mut tool = spline::Spline::default();
  for at in [(0.0, 0.0), (10.0, 10.0), (20.0, 0.0)] {
    assert_eq!(rig.click(&mut tool, at), Outcome::Handled);
  }
  assert_eq!(
    rig.feed(&mut tool, Input::DoubleClick((20.0, 0.0))),
    Ok(Outcome::Committed)
  );
  assert_eq!(rig.count(|k| matches!(k, EntityKind::Spline { .. })), 1);
  assert_eq!(rig.points(), 3);
  assert_eq!(tool.kind(), daidalos_sketch::SplineKind::Fit);
  type_key(&mut rig, &mut tool, ToolKey::Char('k'));
  assert_eq!(tool.kind(), daidalos_sketch::SplineKind::Control);
  rig.click(&mut tool, (0.0, 30.0));
  assert_eq!(
    rig.feed(&mut tool, Input::Finish),
    Ok(Outcome::Handled),
    "one point is no spline"
  );
}

// ----- sketch mode through the controller -----

pub(super) struct Mode {
  pub(super) session: Rc<Session>,
  pub(super) host: FakeHost,
  pub(super) controller: ToolController,
}

impl Mode {
  pub(super) fn new() -> Self {
    let session = Session::new();
    let mut host = FakeHost::new(Document::new());
    host.session = Some(Rc::clone(&session));
    Self {
      session,
      host,
      controller: ToolController::new(),
    }
  }

  pub(super) fn on_xy() -> Self {
    let mut mode = Self::new();
    mode.controller.start(
      SketchTool::on_plane(PlaneRef::Origin { plane: OriginPlane::Xy }),
      &mut mode.host,
    );
    mode
  }

  pub(super) fn step(&self) -> StepId {
    self.session.document().timeline()[0].id
  }

  pub(super) fn action(&mut self, name: &str) {
    self.controller.event(&ToolEvent::Action(name.into()), &mut self.host);
  }

  pub(super) fn pointer(&mut self, phase: PointerPhase, button: u32, at: (f64, f64), dragged: bool) {
    let event = ToolEvent::Pointer {
      phase,
      button,
      clicks: 1,
      at: glam::Vec2::new(at.0 as f32 * 10.0, -at.1 as f32 * 10.0),
      sketch: Some(at),
      dragged,
      modifiers: Modifiers::default(),
    };
    self.controller.event(&event, &mut self.host);
  }

  pub(super) fn click(&mut self, at: (f64, f64)) {
    self.pointer(PointerPhase::Move, 0, at, false);
    self.pointer(PointerPhase::Press, 1, at, false);
    self.pointer(PointerPhase::Release, 1, at, false);
  }

  pub(super) fn key(&mut self, key: ToolKey) {
    let event = ToolEvent::Key {
      key,
      modifiers: Modifiers::default(),
    };
    self.controller.event(&event, &mut self.host);
  }

  pub(super) fn tick(&mut self) {
    self.controller.tick(0, &mut self.host);
  }

  pub(super) fn wait_idle(&self) {
    let started = Instant::now();
    while self.session.poll() {
      assert!(started.elapsed() < Duration::from_secs(60), "no rebuild");
      std::thread::sleep(Duration::from_millis(5));
    }
  }

  pub(super) fn step_of_last(&self) -> StepId {
    self.session.document().timeline().last().unwrap().id
  }

  pub(super) fn working_entities(&self) -> usize {
    let document = self.session.document();
    super::commit::load(&document, self.step()).unwrap().0.entity_count()
  }
}

#[test]
fn a_new_sketch_turns_the_view_to_its_plane_whatever_auto_fit_says_and_finishing_gives_the_view_back() {
  let mut mode = Mode::on_xy();
  assert_eq!(mode.host.sketch_views.len(), 1, "face-on when the sketch starts");
  assert!(mode.host.sketch_views[0].is_some_and(|frame| frame.normal() == glam::DVec3::Z));
  mode.action("finish");
  assert_eq!(mode.host.sketch_views.len(), 2);
  assert!(mode.host.sketch_views[1].is_none(), "back to the held camera");
}

#[test]
fn escape_and_undo_give_the_view_back_too_and_a_plane_that_is_not_chosen_yet_holds_nothing() {
  let mut mode = Mode::on_xy();
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  assert_eq!(mode.controller.active_id(), None);
  assert_eq!(mode.host.sketch_views.iter().filter(|view| view.is_none()).count(), 1);
  let mut mode = Mode::on_xy();
  mode.session.undo();
  mode.tick();
  assert_eq!(mode.controller.active_id(), None);
  assert_eq!(
    mode.host.sketch_views.iter().filter(|view| view.is_none()).count(),
    1,
    "undoing the New Sketch step ends the sketch and gives the view back"
  );
  let mut waiting = Mode::new();
  waiting.controller.start(SketchTool::create(), &mut waiting.host);
  waiting.controller.cancel(&mut waiting.host);
  assert!(
    waiting.host.sketch_views.is_empty(),
    "no sketch was entered: the camera is not touched"
  );
}

#[test]
fn editing_a_sketch_turns_the_view_the_same_way() {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((10.0, 10.0));
  mode.click((14.0, 10.0));
  let step = mode.step();
  mode.action("finish");
  mode.controller.start(SketchTool::edit(step), &mut mode.host);
  assert_eq!(mode.host.sketch_views.len(), 3, "enter, leave, enter");
  assert!(mode.host.sketch_views[2].is_some());
}

#[test]
fn the_look_at_button_turns_the_view_without_changing_what_is_held() {
  let mut mode = Mode::on_xy();
  mode.action("look-at");
  assert_eq!(mode.host.looked_at.len(), 1);
  assert_eq!(
    mode.host.sketch_views.len(),
    1,
    "only the start entered the sketch view"
  );
}

#[test]
fn the_plane_choice_asks_the_viewport_to_light_planes_and_names_the_item_under_the_pointer() {
  let mut mode = Mode::new();
  mode.controller.start(SketchTool::create(), &mut mode.host);
  assert_eq!(mode.host.plane_choices.last(), Some(&true));
  assert_eq!(
    mode.host.hints.last().map(String::as_str),
    Some("Click a planar face, or choose a plane with the buttons.")
  );
  mode.host.hovered = Some("XY plane".into());
  mode.controller.tick(0, &mut mode.host);
  assert_eq!(
    mode.host.hints.last().map(String::as_str),
    Some("XY plane: click to sketch on it.")
  );
  mode.host.hovered = None;
  mode.controller.tick(30, &mut mode.host);
  assert_eq!(
    mode.host.hints.last().map(String::as_str),
    Some("Click a planar face, or choose a plane with the buttons."),
    "the name goes when the pointer leaves"
  );
  mode.action("plane-xy");
  assert_eq!(mode.host.plane_choices.last(), Some(&false), "the sketch is open");
}

#[test]
fn a_sketch_on_a_known_plane_or_an_edit_never_asks_for_the_plane_choice() {
  let mut mode = Mode::on_xy();
  assert!(!mode.host.plane_choices.contains(&true));
  mode.host.hovered = Some("XY plane".into());
  mode.controller.tick(0, &mut mode.host);
  assert!(!mode.controller.palette().is_none() && mode.host.hints.iter().all(|hint| !hint.contains("XY plane")));
}

#[test]
fn new_sketch_enters_sketch_mode_one_undo_step_and_the_view_stays_where_it_is() {
  let mode = Mode::on_xy();
  assert_eq!(mode.controller.active_id(), Some("sketch"));
  assert_eq!(mode.session.undo_label().as_deref(), Some("New Sketch"));
  assert!(
    mode.host.looked_at.is_empty(),
    "the look-at button was not pressed: only the sketch view entered"
  );
  assert_eq!(
    mode.host.modes.last(),
    Some(&crate::viewport::controls::ViewportMode::Tool)
  );
  assert_eq!(mode.controller.sketch_frame().map(|f| f.normal()), Some(glam::DVec3::Z));
  assert_eq!(mode.controller.active_sketch(), Some(mode.step()));
  let palette = mode.controller.palette().unwrap();
  assert!(palette.buttons().any(|b| b.action == "line") && palette.finish.is_some());
  assert!(
    mode
      .controller
      .overlay()
      .iter()
      .any(|i| matches!(i, crate::tools::overlay::OverlayItem::Veil))
  );
}

#[test]
fn every_completed_drawing_is_one_undo_step_and_undo_works_in_sketch_mode() {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  assert_eq!(mode.working_entities(), 0, "one corner is not a piece yet");
  mode.click((40.0, 20.0));
  assert_eq!(mode.working_entities(), 8);
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Rectangle"));
  mode.action("circle");
  mode.click((20.0, 10.0));
  mode.click((26.0, 10.0));
  assert_eq!(mode.working_entities(), 10);
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Circle"));
  mode.session.undo();
  mode.tick();
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Rectangle"));
  assert_eq!(mode.controller.state(), Some(ToolState::Active));
  let polylines = |mode: &Mode| {
    mode
      .controller
      .backdrop()
      .iter()
      .filter(|i| matches!(i, crate::tools::overlay::OverlayItem::Curve { .. }))
      .count()
  };
  assert_eq!(polylines(&mode), 4, "the circle left the overlay with the undo");
  mode.session.redo();
  mode.tick();
  assert_eq!(polylines(&mode), 5);
  mode.session.undo();
  mode.session.undo();
  mode.tick();
  assert_eq!(mode.working_entities(), 0);
  mode.session.undo();
  mode.tick();
  assert_eq!(
    mode.controller.active_id(),
    None,
    "undoing the New Sketch step ends sketch mode"
  );
}

#[test]
fn escape_steps_back_then_leaves_the_drawing_tool_then_finishes() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 0.0));
  mode.key(ToolKey::Escape);
  assert_eq!(
    mode.controller.state(),
    Some(ToolState::Active),
    "the first point was dropped"
  );
  assert!(mode.controller.palette().unwrap().active().is_some());
  mode.key(ToolKey::Escape);
  assert_eq!(
    mode.controller.palette().unwrap().active(),
    None,
    "the drawing tool is off"
  );
  assert_eq!(mode.controller.state(), Some(ToolState::Active));
  mode.key(ToolKey::Escape);
  assert_eq!(
    mode.controller.state(),
    Some(ToolState::Active),
    "nothing left: Escape only asks"
  );
  assert!(
    mode.host.hints.last().is_some_and(|hint| hint.contains("Esc again")),
    "{:?}",
    mode.host.hints.last()
  );
  mode.key(ToolKey::Escape);
  assert_eq!(mode.controller.last_end(), Some(("sketch", ToolState::Committed)));
  assert_eq!(
    mode.host.modes.last(),
    Some(&crate::viewport::controls::ViewportMode::Select)
  );
}

#[test]
fn enter_with_nothing_in_progress_and_the_finish_button_end_the_sketch() {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  mode.key(ToolKey::Enter);
  assert_eq!(
    mode.controller.state(),
    Some(ToolState::Active),
    "Enter with a corner placed does not finish"
  );
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Enter);
  assert_eq!(mode.controller.last_end(), Some(("sketch", ToolState::Committed)));
  let mut other = Mode::on_xy();
  other.action("finish");
  assert_eq!(other.controller.last_end(), Some(("sketch", ToolState::Committed)));
}

#[test]
fn selecting_and_deleting_entities_is_one_undo_step_and_removes_the_loose_end_points() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 0.0));
  mode.click((20.0, 0.0));
  mode.key(ToolKey::Escape);
  mode.key(ToolKey::Escape);
  assert_eq!(mode.working_entities(), 3);
  mode.click((10.0, 0.0));
  assert_eq!(
    mode.host.selected.len(),
    1,
    "the line is selected and mirrored into the viewport selection"
  );
  mode.key(ToolKey::Delete);
  assert_eq!(mode.working_entities(), 0);
  assert_eq!(mode.session.undo_label().as_deref(), Some("Sketch: Delete"));
  assert!(mode.host.selected.is_empty());
  mode.session.undo();
  mode.tick();
  assert_eq!(mode.working_entities(), 3);
}

#[test]
fn escape_clears_a_selection_first_and_a_click_in_empty_space_does_too() {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((10.0, 10.0));
  mode.click((14.0, 10.0));
  mode.key(ToolKey::Escape);
  mode.click((14.0, 10.0));
  assert_eq!(mode.host.selected.len(), 1);
  mode.key(ToolKey::Escape);
  assert!(mode.host.selected.is_empty());
  assert_eq!(mode.controller.state(), Some(ToolState::Active));
  mode.click((14.0, 10.0));
  mode.click((60.0, 60.0));
  assert!(mode.host.selected.is_empty());
}

#[test]
fn a_drag_from_the_first_to_the_second_corner_draws_the_rectangle() {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.pointer(PointerPhase::Move, 0, (0.0, 0.0), false);
  mode.pointer(PointerPhase::Press, 1, (0.0, 0.0), false);
  mode.pointer(PointerPhase::Move, 0, (10.0, 6.0), false);
  mode.pointer(PointerPhase::Release, 1, (10.0, 6.0), true);
  assert_eq!(mode.working_entities(), 8);
}

#[test]
fn the_plane_buttons_make_the_sketch_on_that_plane() {
  let mut mode = Mode::new();
  mode.controller.start(SketchTool::create(), &mut mode.host);
  assert_eq!(mode.controller.active_id(), Some("sketch"));
  assert_eq!(mode.controller.palette().unwrap().buttons().count(), 3);
  assert!(mode.session.document().timeline().is_empty());
  mode.action("plane-xz");
  assert_eq!(
    mode.controller.sketch_frame().map(|f| f.normal()),
    Some(glam::DVec3::new(0.0, -1.0, 0.0))
  );
  let document = mode.session.document();
  let StepKind::Sketch(step) = &document.timeline()[0].kind else {
    panic!("a sketch step");
  };
  assert_eq!(step.plane, PlaneRef::Origin { plane: OriginPlane::Xz });
}

#[test]
fn the_origin_quads_show_only_while_the_new_sketch_waits_for_its_plane() {
  let mut mode = Mode::new();
  mode.controller.start(SketchTool::create(), &mut mode.host);
  assert_eq!(mode.host.origin_planes.last(), Some(&true), "waiting for the plane");
  assert_eq!(super::tool::plane_action(OriginPlane::Xy), "plane-xy");
  assert_eq!(super::tool::plane_action(OriginPlane::Xz), "plane-xz");
  assert_eq!(super::tool::plane_action(OriginPlane::Yz), "plane-yz");
  mode.action("plane-yz");
  assert_eq!(mode.host.origin_planes.last(), Some(&false), "the sketch is open");
  assert!(mode.controller.sketch_frame().is_some());
  mode.action("finish");
  assert_eq!(
    mode.host.origin_planes.last(),
    Some(&false),
    "nothing is shown afterwards"
  );
}

#[test]
fn a_sketch_on_a_plane_or_an_edited_one_never_shows_the_origin_quads() {
  let mode = Mode::on_xy();
  assert!(!mode.host.origin_planes.contains(&true));
  let mut mode = mode;
  let step = mode.step();
  mode.action("finish");
  mode.controller.start(SketchTool::edit(step), &mut mode.host);
  assert!(mode.controller.sketch_frame().is_some() || mode.controller.active_id().is_none());
  assert!(!mode.host.origin_planes.contains(&true));
}

#[test]
fn cancelling_or_replacing_the_sketch_while_it_waits_ends_with_no_quads() {
  let mut mode = Mode::new();
  mode.controller.start(SketchTool::create(), &mut mode.host);
  assert_eq!(mode.host.origin_planes.last(), Some(&true));
  mode.controller.cancel(&mut mode.host);
  assert_eq!(mode.host.origin_planes.last(), Some(&false), "cancelled");
  mode.controller.start(SketchTool::create(), &mut mode.host);
  assert_eq!(mode.host.origin_planes.last(), Some(&true));
  mode.controller.start(
    SketchTool::on_plane(PlaneRef::Origin { plane: OriginPlane::Xy }),
    &mut mode.host,
  );
  assert_eq!(
    mode.host.origin_planes.last(),
    Some(&false),
    "replaced by another sketch tool"
  );
}

#[test]
fn a_preselected_face_starts_the_sketch_without_ever_showing_the_quads() {
  let (mut mode, body) = plate_mode();
  let index = face_towards(&mode, body, 1.0);
  mode.host.selected = vec![SelectionItem::Face { body, index }];
  mode.controller.start(SketchTool::create(), &mut mode.host);
  assert!(mode.controller.sketch_frame().is_some());
  assert!(!mode.host.origin_planes.contains(&true));
}

#[test]
fn a_face_selected_while_the_quads_show_starts_the_sketch_and_hides_them() {
  let (mut mode, body) = plate_mode();
  let index = face_towards(&mode, body, 1.0);
  mode.controller.start(SketchTool::create(), &mut mode.host);
  assert_eq!(mode.host.origin_planes.last(), Some(&true));
  mode.host.selected = vec![SelectionItem::Face { body, index }];
  mode.controller.event(&ToolEvent::SelectionChanged, &mut mode.host);
  assert!(mode.controller.sketch_frame().is_some());
  assert_eq!(mode.host.origin_planes.last(), Some(&false));
}

#[test]
fn a_sketch_is_edited_again_and_a_missing_one_cannot_be() {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((10.0, 10.0));
  mode.click((14.0, 10.0));
  let step = mode.step();
  mode.action("finish");
  assert!(mode.controller.active_id().is_none());
  mode.controller.start(SketchTool::edit(step), &mut mode.host);
  assert_eq!(mode.controller.active_id(), Some("sketch"));
  assert_eq!(mode.working_entities(), 2);
  mode.controller.start(SketchTool::edit(StepId(99)), &mut mode.host);
  assert!(!mode.host.errors.is_empty());
  assert_eq!(mode.controller.active_id(), None);
}

#[test]
fn a_failing_store_restores_the_sketch_and_reports() {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.host.fail_commands = true;
  mode.click((10.0, 10.0));
  mode.click((14.0, 10.0));
  assert_eq!(mode.host.errors, vec!["refused"]);
  assert_eq!(mode.working_entities(), 0);
  mode.host.fail_commands = false;
  mode.click((10.0, 10.0));
  mode.click((14.0, 10.0));
  assert_eq!(mode.working_entities(), 2);
}

#[test]
fn keys_with_ctrl_belong_to_the_application() {
  let mut mode = Mode::on_xy();
  let event = ToolEvent::Key {
    key: ToolKey::Char('l'),
    modifiers: Modifiers {
      ctrl: true,
      ..Modifiers::default()
    },
  };
  assert!(!mode.controller.event(&event, &mut mode.host));
  assert_eq!(mode.controller.palette().unwrap().active(), None);
  mode.key(ToolKey::Char('l'));
  assert_eq!(mode.controller.palette().unwrap().active().as_deref(), Some("line"));
  mode.key(ToolKey::Char('x'));
  assert!(mode.controller.palette().unwrap().is_on("construction"));
}

pub(super) fn extrude_ring(mode: &Mode, profile: u64) -> daidalos_model::document::BodyId {
  let sketch = mode.step();
  let mut made = None;
  mode
    .session
    .edit("Extrude", |document| {
      let step = document.add_step(
        None,
        StepKind::Extrude(ExtrudeStep {
          profiles: vec![ProfileRef { sketch, profile }],
          extent: Extent::Distance {
            distance: Expression::new("5 mm").unwrap(),
          },
          symmetric: false,
          reverse: false,
          operation: Operation::NewBody,
        }),
      )?;
      made = Some(document.add_body(None, BodyKind::Solid { created_by: step })?);
      Ok(())
    })
    .unwrap();
  made.unwrap()
}

#[test]
fn a_sketch_made_with_the_tools_rebuilds_with_its_profiles_and_extrudes_to_the_expected_volume() {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  mode.click((40.0, 20.0));
  mode.action("circle");
  mode.click((20.0, 10.0));
  mode.click((26.0, 10.0));
  mode.action("finish");
  mode.wait_idle();
  let model = mode.session.model().unwrap();
  let output = model.sketch_output(mode.step()).expect("the sketch was built");
  assert_eq!(output.profiles.len(), 2, "the ring and the disk in it");
  let ring = output.profiles.iter().find(|p| !p.holes.is_empty()).unwrap();
  assert!(near(ring.area, 800.0 - PI * 36.0));
  let body = extrude_ring(&mode, ring.id.value());
  mode.wait_idle();
  let model = mode.session.model().unwrap();
  assert!(model.is_complete(), "{:?}", model.reports());
  let volume = model.measure(&Kernel::lock(), body).unwrap().volume.unwrap();
  assert!((volume - (800.0 - PI * 36.0) * 5.0).abs() < 1e-3, "{volume}");
}

#[test]
fn the_layer_shows_finished_sketches_unless_hidden_or_being_edited() {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((10.0, 10.0));
  mode.click((14.0, 10.0));
  mode.action("finish");
  mode.wait_idle();
  let marks = super::layer::ProfileMarks::default();
  let snapshot = mode.session.snapshot();
  let model = snapshot.model.clone().unwrap();
  let items = super::layer::sketch_layer(&snapshot.document, &model, &snapshot.view, None, &marks);
  assert_eq!(items.len(), 1);
  assert!(super::layer::sketch_layer(&snapshot.document, &model, &snapshot.view, Some(mode.step()), &marks).is_empty());
  mode
    .session
    .set_visible(&crate::session::RowKey::Step(mode.step()), false);
  let hidden = mode.session.snapshot();
  assert!(super::layer::sketch_layer(&hidden.document, &model, &hidden.view, None, &marks).is_empty());
}

// ----- sketches on faces (AC-3.1) -----

use crate::tools::tool::ToolHost;
use crate::viewport::demo::build_demo_with_engine;
use crate::viewport::selection::SelectionItem;

/// A session with the built block demo (a plate with its body) and a host on it.
pub(super) fn plate_mode() -> (Mode, daidalos_model::document::BodyId) {
  let (model, engine) = build_demo_with_engine("block").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let mut host = FakeHost::new(Document::new());
  host.session = Some(Rc::clone(&session));
  let body = *session.model().unwrap().bodies().keys().next().unwrap();
  (
    Mode {
      session,
      host,
      controller: ToolController::new(),
    },
    body,
  )
}

/// The index of the planar face of the body whose normal points along `sign` * z and that is furthest that way.
fn face_towards(mode: &Mode, body: daidalos_model::document::BodyId, sign: f64) -> u32 {
  let model = mode.session.model().unwrap();
  let mut best: Option<(u32, f64)> = None;
  for index in 0..64u32 {
    let Some(plane) = model.face_plane(body, index as usize) else {
      continue;
    };
    if plane.normal[2] * sign > 0.99 && best.is_none_or(|(_, z)| plane.origin[2] * sign > z) {
      best = Some((index, plane.origin[2] * sign));
    }
  }
  best.expect("a face that way").0
}

fn sketch_on_face(sign: f64) {
  let (mut mode, body) = plate_mode();
  let index = face_towards(&mode, body, sign);
  mode.host.selected = vec![SelectionItem::Face { body, index }];
  mode.controller.start(SketchTool::create(), &mut mode.host);
  assert_eq!(mode.controller.active_id(), Some("sketch"), "{:?}", mode.host.errors);
  let frame = mode.controller.sketch_frame().expect("the tool has a frame");
  assert!(
    (frame.normal().z * sign - 1.0).abs() < 1e-9,
    "the frame looks out of the face"
  );
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  mode.click((10.0, 6.0));
  mode.action("finish");
  mode.wait_idle();
  let step = mode.session.document().timeline().last().unwrap().id;
  let model = mode.session.model().unwrap();
  assert!(model.is_complete(), "{:?}", model.reports());
  let output = model.sketch_output(step).expect("the face sketch was built");
  let rebuilt = crate::tools::overlay::SketchFrame::from_plane(&output.plane);
  for (a, b) in [
    (rebuilt.origin, frame.origin),
    (rebuilt.x, frame.x),
    (rebuilt.y, frame.y),
  ] {
    assert!(
      (a - b).length() < 1e-6,
      "the rebuilt plane is the frame the tool used: {a:?} {b:?}"
    );
  }
  assert_eq!(output.profiles.len(), 1);
  assert!(near(output.profiles[0].area, 60.0));
  let document = mode.session.document();
  let StepKind::Sketch(made) = &document.step(step).unwrap().kind else {
    panic!("a sketch");
  };
  assert!(matches!(made.plane, PlaneRef::Face { .. }));
}

#[test]
fn a_sketch_on_the_top_face_is_drawn_in_the_frame_the_rebuild_uses() {
  sketch_on_face(1.0);
}

#[test]
fn a_sketch_on_the_bottom_face_is_drawn_in_the_frame_the_rebuild_uses() {
  sketch_on_face(-1.0);
}

#[test]
fn a_selected_face_that_is_not_planar_or_not_there_is_refused_with_a_message() {
  let (mut mode, body) = plate_mode();
  mode.host.selected = vec![SelectionItem::Face { body, index: 999 }];
  mode.controller.start(SketchTool::create(), &mut mode.host);
  assert_eq!(
    mode.controller.state(),
    Some(ToolState::Active),
    "still choosing a plane"
  );
  assert_eq!(mode.host.errors, vec!["A sketch needs a planar face."]);
  assert!(mode.host.selected.is_empty());
}

#[test]
fn editing_a_sketch_whose_face_disappeared_says_so_and_a_pending_rebuild_says_that() {
  let (mut mode, body) = plate_mode();
  let index = face_towards(&mode, body, 1.0);
  mode.host.selected = vec![SelectionItem::Face { body, index }];
  mode.controller.start(SketchTool::create(), &mut mode.host);
  mode.action("circle");
  mode.click((0.0, 0.0));
  mode.click((3.0, 0.0));
  mode.action("finish");
  mode.wait_idle();
  let sketch = mode.step_of_last();
  // The extrusion that made the face is switched off: the face is gone and the sketch step fails.
  let extrude = mode
    .session
    .document()
    .timeline()
    .iter()
    .find(|step| matches!(step.kind, StepKind::Extrude(_)))
    .unwrap()
    .id;
  mode
    .session
    .set_suppressed(&crate::session::RowKey::Step(extrude), true)
    .unwrap();
  mode.wait_idle();
  mode.controller.start(SketchTool::edit(sketch), &mut mode.host);
  let message = mode.host.errors.last().cloned().unwrap_or_default();
  assert!(message.starts_with("The sketch plane no longer exists"), "{message}");
  assert_eq!(mode.controller.active_id(), None);
  // A rebuild that has not caught up with the edit is another message.
  mode
    .session
    .set_suppressed(&crate::session::RowKey::Step(extrude), false)
    .unwrap();
  mode.controller.start(SketchTool::edit(sketch), &mut mode.host);
  let message = mode.host.errors.last().cloned().unwrap_or_default();
  assert!(
    message.starts_with("The model is still being rebuilt") || message.contains("no longer exists"),
    "{message}"
  );
  mode.wait_idle();
  mode.controller.start(SketchTool::edit(sketch), &mut mode.host);
  assert_eq!(
    mode.controller.active_id(),
    Some("sketch"),
    "after the rebuild the sketch opens again"
  );
  let _ = mode.host.model();
}

#[test]
fn a_second_escape_is_needed_to_finish_and_anything_else_takes_the_first_one_back() {
  let mut mode = Mode::on_xy();
  mode.key(ToolKey::Escape);
  assert_eq!(mode.controller.state(), Some(ToolState::Active));
  mode.action("grid");
  mode.key(ToolKey::Escape);
  assert_eq!(
    mode.controller.state(),
    Some(ToolState::Active),
    "the action took the first Escape back"
  );
  mode.pointer(PointerPhase::Move, 0, (3.0, 3.0), false);
  mode.key(ToolKey::Escape);
  assert_eq!(
    mode.controller.last_end(),
    Some(("sketch", ToolState::Committed)),
    "moving the pointer does not"
  );
}

// ----- the cheap overlay while the pointer moves -----

#[test]
fn moving_the_pointer_over_a_big_sketch_does_not_build_the_curves_again() {
  let mut mode = Mode::on_xy();
  let step = mode.step();
  let mut sketch = daidalos_sketch::Sketch::new();
  for index in 0..500 {
    let y = f64::from(index);
    let (a, b) = (
      sketch.add_point(0.0, y).unwrap(),
      sketch.add_point(100.0, y + 0.5).unwrap(),
    );
    sketch.add_line(a, b).unwrap();
  }
  let data = sketch.to_data();
  mode
    .session
    .edit("Big sketch", move |document| {
      super::commit::set_sketch_data(document, step, data).map(|()| Some(step))
    })
    .unwrap();
  mode.action("line");
  mode.tick();
  let builds = mode.controller.backdrop_builds();
  let before = mode.controller.backdrop();
  assert!(before.len() >= 500);
  let started = Instant::now();
  for index in 0..200 {
    mode.pointer(PointerPhase::Move, 0, (f64::from(index % 90), 600.0), false);
    mode.tick();
  }
  assert_eq!(
    mode.controller.backdrop_builds(),
    builds,
    "the static layer was not rebuilt on a move"
  );
  assert!(
    Rc::ptr_eq(&before, &mode.controller.backdrop()),
    "and is shared, not copied"
  );
  assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
  mode.click((0.0, 600.0));
  mode.click((50.0, 600.0));
  assert_ne!(
    mode.controller.backdrop_builds(),
    builds,
    "a stored piece is built again"
  );
}

// ----- more drawing cases -----

#[test]
fn alt_and_a_grid_end_leave_a_nearly_horizontal_line_as_drawn_and_the_marker_names_the_guide() {
  let mut rig = Rig::default();
  let mut tool = line::Line::default();
  rig.click(&mut tool, (0.0, 0.0));
  rig.feed(&mut tool, Input::Move((10.0, 0.2))).unwrap();
  assert_eq!(tool.pointer().map(|p| p.label), Some("Horizontal"));
  rig.feed(&mut tool, Input::Back).unwrap();
  let mut alt = Rig {
    no_inference: true,
    ..Rig::default()
  };
  let mut tool = line::Line::default();
  alt.click(&mut tool, (0.0, 0.0));
  assert_eq!(alt.click(&mut tool, (10.0, 0.2)), Outcome::Committed);
  assert_eq!(alt.horizontals(), 0, "Alt suppresses the inference");
  assert_eq!(alt.sketch.point(alt.entity_ids()[1]).unwrap(), (10.0, 0.2));
  let mut on_grid = Rig {
    grid: Some(1.0),
    ..Rig::default()
  };
  let mut tool = line::Line::default();
  on_grid.click(&mut tool, (0.0, 0.0));
  on_grid.click(&mut tool, (10.0, 0.0));
  assert_eq!(on_grid.horizontals(), 0, "a grid end is not a free end");
}

#[test]
fn a_free_vertical_end_is_made_vertical() {
  let mut rig = Rig {
    tolerance: 0.1,
    ..Rig::default()
  };
  let mut tool = line::Line::default();
  rig.click(&mut tool, (0.0, 0.0));
  assert_eq!(rig.click(&mut tool, (0.3, 30.0)), Outcome::Committed);
  assert_eq!(rig.verticals(), 1);
}

#[test]
fn a_negative_typed_length_turns_the_line_round_and_a_zero_one_is_an_error() {
  let mut rig = Rig::default();
  let mut tool = line::Line::default();
  rig.click(&mut tool, (0.0, 0.0));
  rig.feed(&mut tool, Input::Move((10.0, 0.0))).unwrap();
  rig.type_text(&mut tool, "-4");
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  let end = rig.sketch.point(rig.entity_ids()[1]).unwrap();
  assert!(near(end.0, -4.0) && near(end.1, 0.0), "{end:?}");
  assert_eq!(
    rig.constraints_where(
      |c| matches!(c, daidalos_sketch::Constraint::Dimension(Dimension::Length { value, .. }) if near(*value, 4.0))
    ),
    1,
    "the dimension is the size"
  );
  assert!(rig.residual() < 1e-9);
  let mut zero = line::Line::default();
  rig.click(&mut zero, (0.0, 20.0));
  rig.feed(&mut zero, Input::Move((10.0, 20.0))).unwrap();
  rig.type_text(&mut zero, "0");
  let error = rig.feed(&mut zero, Input::Accept).unwrap_err();
  assert!(error.0.contains("length"), "{}", error.0);
}

#[test]
fn arcs_of_more_than_half_a_turn_go_the_long_way_whichever_way_they_were_picked() {
  for (start, end) in [((5.0, 0.0), (0.0, -5.0)), ((0.0, -5.0), (5.0, 0.0))] {
    let mut rig = Rig::default();
    let mut tool = arc::Arc::new(false);
    rig.click(&mut tool, start);
    rig.click(&mut tool, end);
    assert_eq!(rig.click(&mut tool, (-5.0, 0.0)), Outcome::Committed);
    let id = rig
      .entity_ids()
      .into_iter()
      .find(|id| rig.sketch.radius(*id).is_ok())
      .unwrap();
    let samples = super::geom::sample(&rig.sketch, id);
    assert!(
      samples.iter().any(|p| near(p.0, -5.0) && near(p.1, 0.0)),
      "passes through the picked middle point"
    );
    assert!(
      samples.iter().all(|p| !(p.0 > 0.5 && p.1 < -0.5)),
      "the missing quarter is the lower right one"
    );
    assert!(rig.residual() < 1e-9);
  }
}

#[test]
fn a_center_arc_with_a_typed_sweep_of_270_degrees() {
  let mut rig = Rig::default();
  let mut tool = arc::Arc::new(true);
  rig.click(&mut tool, (0.0, 0.0));
  rig.click(&mut tool, (10.0, 0.0));
  rig.feed(&mut tool, Input::Move((0.0, 10.0))).unwrap();
  rig.type_text(&mut tool, "270");
  assert_eq!(rig.feed(&mut tool, Input::Accept), Ok(Outcome::Committed));
  let id = rig
    .entity_ids()
    .into_iter()
    .find(|id| rig.sketch.radius(*id).is_ok())
    .unwrap();
  let samples = super::geom::sample(&rig.sketch, id);
  let last = samples.last().unwrap();
  assert!(near(last.0, 0.0) && near(last.1, -10.0), "{last:?}");
  assert!(samples.iter().any(|p| near(p.0, -10.0) && near(p.1, 0.0)));
}

#[test]
fn a_three_point_circle_through_existing_points_is_bound_to_them() {
  let mut rig = Rig::default();
  let mut points = point::PointTool::default();
  for at in [(5.0, 0.0), (0.0, 5.0)] {
    rig.click(&mut points, at);
  }
  let mut tool = circle::Circle::new(true);
  rig.click(&mut tool, (5.0, 0.0));
  rig.click(&mut tool, (0.0, 5.0));
  assert_eq!(rig.click(&mut tool, (-5.0, 0.0)), Outcome::Committed);
  assert_eq!(
    rig.constraints_where(|c| matches!(
      c,
      daidalos_sketch::Constraint::Position(daidalos_sketch::Position::Coincident { .. })
    )),
    2,
    "the two picked points lie on the circle"
  );
  assert!(rig.residual() < 1e-9);
}

#[test]
fn a_sketch_whose_constraints_cannot_be_met_is_refused() {
  let mut sketch = daidalos_sketch::Sketch::new();
  let (a, b) = (
    sketch.add_point(0.0, 0.0).unwrap(),
    sketch.add_point(10.0, 0.0).unwrap(),
  );
  let line = sketch.add_line(a, b).unwrap();
  sketch.add_constraint(Dimension::Length { line, value: 10.0 }).unwrap();
  sketch.add_constraint(Dimension::Length { line, value: 25.0 }).unwrap();
  assert!(super::work::solve_checked(&mut sketch).is_err());
  let mut fine = daidalos_sketch::Sketch::new();
  let (a, b) = (fine.add_point(0.0, 0.0).unwrap(), fine.add_point(10.0, 0.0).unwrap());
  let line = fine.add_line(a, b).unwrap();
  fine.add_constraint(Dimension::Length { line, value: 12.0 }).unwrap();
  assert!(super::work::solve_checked(&mut fine).is_ok());
}

#[test]
fn undo_while_a_chain_is_in_progress_drops_the_chain_but_the_own_commit_does_not() {
  let mut mode = Mode::on_xy();
  mode.action("line");
  mode.click((0.0, 0.0));
  mode.click((20.0, 0.0));
  assert!(
    mode
      .host
      .hints
      .last()
      .is_some_and(|hint| hint.starts_with("Click the end")),
    "the own commit keeps the chain"
  );
  mode.click((20.0, 20.0));
  assert_eq!(mode.working_entities(), 5);
  mode.session.undo();
  mode.tick();
  assert_eq!(mode.working_entities(), 3);
  assert!(
    mode
      .host
      .hints
      .last()
      .is_some_and(|hint| hint.starts_with("Click the start")),
    "{:?}",
    mode.host.hints.last()
  );
  mode.session.redo();
  mode.tick();
  assert_eq!(mode.working_entities(), 5, "redo brings the second line back");
  mode.click((50.0, 50.0));
  mode.click((60.0, 50.0));
  assert_eq!(mode.working_entities(), 8, "and drawing goes on from there");
}

#[test]
fn finishing_a_new_sketch_with_nothing_drawn_removes_its_step_and_says_so() {
  let mut mode = Mode::on_xy();
  assert_eq!(mode.session.document().timeline().len(), 1, "New Sketch made the step");
  mode.action("finish");
  assert_eq!(mode.controller.last_end(), Some(("sketch", ToolState::Committed)));
  assert!(
    mode.session.document().timeline().is_empty(),
    "an empty sketch is not kept (AC-13.5)"
  );
  assert_eq!(mode.host.errors, vec!["Nothing was drawn, so no sketch was added."]);
}

#[test]
fn a_re_edited_sketch_that_became_empty_is_removed_with_a_note() {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((10.0, 10.0));
  mode.click((14.0, 10.0));
  let step = mode.step();
  mode.action("finish");
  assert_eq!(mode.session.document().timeline().len(), 1);
  mode.controller.start(SketchTool::edit(step), &mut mode.host);
  mode.session.undo();
  mode.tick();
  assert_eq!(
    mode.working_entities(),
    0,
    "the circle is undone while the sketch is open"
  );
  mode.action("finish");
  assert_eq!(mode.controller.last_end(), Some(("sketch", ToolState::Committed)));
  assert!(mode.session.document().timeline().is_empty(), "no empty step stays");
  assert_eq!(
    mode.host.errors.last().map(String::as_str),
    Some("Nothing is left in the sketch, so it was removed.")
  );
}

#[test]
fn a_sketch_with_only_projected_edges_is_not_empty() {
  use daidalos_model::document::EdgeRef;
  let mut mode = Mode::new();
  let plane = || PlaneRef::Origin { plane: OriginPlane::Xy };
  let earlier = mode
    .session
    .edit("Earlier sketch", move |document| {
      super::commit::add_sketch(document, plane())
    })
    .unwrap();
  mode.controller.start(
    SketchTool::on_plane(PlaneRef::Origin { plane: OriginPlane::Xy }),
    &mut mode.host,
  );
  let step = mode.step_of_last();
  let edge = EdgeRef {
    step: earlier,
    key: "e1".into(),
    body: None,
    hint: None,
  };
  mode
    .session
    .edit("Project", move |document| {
      super::commit::add_projected_edges(document, step, vec![edge]).map(|()| Some(step))
    })
    .unwrap();
  mode.tick();
  mode.action("finish");
  assert_eq!(
    mode.session.document().timeline().len(),
    2,
    "projected edges make the sketch"
  );
  assert!(mode.host.errors.is_empty(), "{:?}", mode.host.errors);
}

#[test]
fn a_sketch_with_only_a_point_or_only_construction_geometry_is_kept() {
  let mut mode = Mode::on_xy();
  mode.action("construction");
  mode.action("line");
  mode.click((0.0, 0.0));
  mode.click((20.0, 0.0));
  mode.action("finish");
  assert_eq!(
    mode.session.document().timeline().len(),
    1,
    "a construction line is geometry"
  );
  assert!(mode.host.errors.is_empty(), "{:?}", mode.host.errors);
}

#[test]
fn finishing_a_sketch_with_a_drawing_keeps_its_step_and_adds_no_note() {
  let mut mode = Mode::on_xy();
  mode.action("rectangle");
  mode.click((0.0, 0.0));
  mode.click((40.0, 20.0));
  mode.action("finish");
  assert_eq!(mode.controller.last_end(), Some(("sketch", ToolState::Committed)));
  assert_eq!(mode.session.document().timeline().len(), 1);
  assert!(mode.host.errors.is_empty(), "{:?}", mode.host.errors);
}

#[test]
fn a_finish_that_is_refused_says_why_and_the_sketch_stays_open() {
  let mut mode = Mode::on_xy();
  mode.host.fail_commands = true;
  mode.action("finish");
  assert_eq!(
    mode.controller.state(),
    Some(ToolState::Active),
    "the sketch stays open (AC-13.4)"
  );
  assert_eq!(mode.host.errors, vec!["The sketch could not be finished: refused"]);
  assert_eq!(mode.session.document().timeline().len(), 1);
}

#[test]
fn an_emptied_re_edited_sketch_with_an_extrusion_on_it_keeps_its_step_and_says_why() {
  let mut mode = Mode::on_xy();
  mode.action("circle");
  mode.click((10.0, 10.0));
  mode.click((14.0, 10.0));
  mode.action("finish");
  mode.wait_idle();
  let model = mode.session.model().unwrap();
  let profile = model.sketch_output(mode.step()).unwrap().profiles[0].id.value();
  extrude_ring(&mode, profile);
  mode.wait_idle();
  let sketch = mode.step();
  mode.controller.start(SketchTool::edit(sketch), &mut mode.host);
  mode.action("select");
  mode.click((14.0, 10.0));
  mode.key(ToolKey::Delete);
  assert_eq!(mode.working_entities(), 0);
  mode.host.errors.clear();
  mode.action("finish");
  assert_eq!(
    mode.controller.state(),
    Some(ToolState::Active),
    "the sketch stays open"
  );
  assert_eq!(
    mode.host.errors,
    vec![
      "The sketch could not be finished: other steps use this sketch. Draw something in it, or delete those steps first"
    ]
  );
  let document = mode.session.document();
  assert!(document.step(sketch).is_some(), "the step is not removed");
  assert!(
    document
      .timeline()
      .iter()
      .all(|step| !matches!(step.state, daidalos_model::document::StepState::Error(_))),
    "nothing was broken"
  );
}
