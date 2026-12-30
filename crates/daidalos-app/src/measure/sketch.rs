//! The measurable form of finished sketch geometry (FR-14, AC-14.3 to AC-14.5): a point, a curve or a closed profile
//! of a sketch as the plain 3D data of the measure tool, in millimetres in world coordinates. The values are the
//! sketch's own (a 40 x 20 rectangle has edges of 40 and 20 and an area of 800), not those of a tessellation.

use daidalos_model::document::StepId;
use daidalos_model::rebuild::{Model, SketchOutput};
use daidalos_sketch::{EntityId, EntityKind, Profile, ProfileLoop, ProfileShape};
use glam::DVec3;

use super::shape::{Curve, Shape3};
use crate::sketching::geom::{Pt, arc_points, distance, round, sample};
use crate::tools::overlay::SketchFrame;
use crate::viewport::selection::SelectionItem;

/// A selected piece of a sketch for the measure tool and the properties panel.
#[derive(Clone, Debug, PartialEq)]
pub struct SketchThing {
  /// What it is, in words: "Line", "Circle", "Arc", "Ellipse", "Spline", "Point" or "Profile".
  pub kind: &'static str,
  pub shape: Shape3,
  /// The step of the sketch it belongs to.
  pub sketch: StepId,
}

/// The measurable form of a sketch element or profile; `None` for any other item and for one that is not (any more) in
/// the built sketch.
pub fn sketch_thing(model: &Model, item: &SelectionItem) -> Option<SketchThing> {
  match *item {
    SelectionItem::SketchElement { sketch, element } => {
      let output = model.sketch_output(StepId(sketch))?;
      let (id, _) = output.sketch.entities().find(|(id, _)| id.index() as u64 == element)?;
      let (kind, shape) = element_shape(output, id)?;
      Some(SketchThing {
        kind,
        shape,
        sketch: StepId(sketch),
      })
    }
    SelectionItem::Profile { sketch, profile } => {
      let output = model.sketch_output(StepId(sketch))?;
      let found = output.profiles.iter().find(|found| found.id.value() == profile)?;
      Some(SketchThing {
        kind: "Profile",
        shape: profile_shape(output, found),
        sketch: StepId(sketch),
      })
    }
    _ => None,
  }
}

fn world(frame: SketchFrame, points: &[Pt]) -> Vec<DVec3> {
  points.iter().map(|(u, v)| frame.to_world(*u, *v)).collect()
}

fn line_shape(frame: SketchFrame, points: &[Pt]) -> Shape3 {
  let points = world(frame, points);
  let length = points.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
  let direction = (points[points.len() - 1] - points[0]).normalize_or_zero();
  Shape3::Edge {
    points,
    curve: Curve::Line { direction },
    length: Some(length),
  }
}

fn round_shape(output: &SketchOutput, frame: SketchFrame, id: EntityId) -> Option<Shape3> {
  let round = round(&output.sketch, id)?;
  let points = arc_points(round.center, round.radius, round.start, round.sweep);
  Some(Shape3::Edge {
    points: world(frame, &points),
    curve: Curve::Circle {
      center: frame.to_world(round.center.0, round.center.1),
      radius: round.radius,
      normal: frame.normal(),
    },
    length: Some(round.radius * round.sweep),
  })
}

/// The kind of an entity in words.
fn kind_name(kind: &EntityKind) -> &'static str {
  match kind {
    EntityKind::Point { .. } => "Point",
    EntityKind::Line { .. } => "Line",
    EntityKind::Circle { .. } => "Circle",
    EntityKind::Arc { .. } => "Arc",
    EntityKind::Ellipse { .. } => "Ellipse",
    EntityKind::Spline { .. } => "Spline",
  }
}

/// A curve that is neither straight nor round: its polyline. Its length is the polyline's (`Shape3::length`), which is
/// within the tessellation tolerance of the sketch renderer, a fraction of a percent below the true length.
fn free_curve(output: &SketchOutput, frame: SketchFrame, id: EntityId) -> Option<Shape3> {
  let points = world(frame, &sample(&output.sketch, id));
  (points.len() >= 2).then_some(Shape3::Edge {
    points,
    curve: Curve::Other,
    length: None,
  })
}

/// The kind in words and the shape of one entity.
fn element_shape(output: &SketchOutput, id: EntityId) -> Option<(&'static str, Shape3)> {
  let frame = SketchFrame::from_plane(&output.plane);
  let kind = &output.sketch.entity(id).ok()?.kind;
  let shape = match kind {
    EntityKind::Point { .. } => {
      let (u, v) = output.sketch.point(id).ok()?;
      Some(Shape3::Point(frame.to_world(u, v)))
    }
    EntityKind::Line { .. } => Some(line_shape(frame, &sample(&output.sketch, id))),
    EntityKind::Circle { .. } | EntityKind::Arc { .. } => round_shape(output, frame, id),
    EntityKind::Ellipse { .. } | EntityKind::Spline { .. } => free_curve(output, frame, id),
  };
  shape.map(|shape| (kind_name(kind), shape))
}

fn curve_length(shape: &ProfileShape) -> f64 {
  match *shape {
    ProfileShape::Line { start, end } => distance(start, end),
    ProfileShape::Arc { radius, sweep, .. } => radius * sweep.abs(),
  }
}

fn loop_length(outline: &ProfileLoop) -> f64 {
  outline.curves.iter().map(|curve| curve_length(&curve.shape)).sum()
}

/// Every loop of the profile as points (the outline of its outer loop is what bounds it).
fn outline_points(profile: &Profile) -> Vec<Pt> {
  crate::sketching::render::loop_points(&profile.outer)
}

fn profile_shape(output: &SketchOutput, profile: &Profile) -> Shape3 {
  let frame = SketchFrame::from_plane(&output.plane);
  let corners = world(frame, &outline_points(profile));
  let min = corners.iter().copied().reduce(DVec3::min).unwrap_or(DVec3::ZERO);
  let max = corners.iter().copied().reduce(DVec3::max).unwrap_or(DVec3::ZERO);
  Shape3::Region {
    normal: frame.normal(),
    area: profile.area,
    perimeter: loop_length(&profile.outer) + profile.holes.iter().map(loop_length).sum::<f64>(),
    min,
    max,
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::measure::extract::measure_selection;
  use crate::viewport::demo::build_demo;

  fn entity_of(output: &SketchOutput, wanted: impl Fn(&EntityKind) -> bool) -> Vec<u64> {
    output
      .sketch
      .entities()
      .filter(|(_, entity)| wanted(&entity.kind))
      .map(|(id, _)| id.index() as u64)
      .collect()
  }

  /// The demo "block" is a 40 x 20 rectangle sketch.
  fn block() -> (std::sync::Arc<Model>, u64) {
    let model = build_demo("block").unwrap();
    let step = model.sketch_outputs().next().unwrap().0.0;
    (model, step)
  }

  fn lines_of(model: &Model, items: &[SelectionItem]) -> Vec<(String, String)> {
    measure_selection(items, |_| None, Some(model), &|| false)
      .lines
      .into_iter()
      .map(|line| (line.label, line.value))
      .collect()
  }

  fn value(lines: &[(String, String)], label: &str) -> Option<String> {
    lines
      .iter()
      .find(|(name, _)| name == label)
      .map(|(_, value)| value.clone())
  }

  #[test]
  fn the_edges_of_the_rectangle_measure_as_its_dimensions() {
    let (model, step) = block();
    let output = model.sketch_output(StepId(step)).unwrap();
    let lines = entity_of(output, |kind| matches!(kind, EntityKind::Line { .. }));
    assert_eq!(lines.len(), 4);
    let mut lengths: Vec<String> = lines
      .iter()
      .map(|element| {
        let item = SelectionItem::SketchElement {
          sketch: step,
          element: *element,
        };
        value(&lines_of(&model, &[item]), "Length").unwrap()
      })
      .collect();
    lengths.sort();
    assert_eq!(lengths, ["20 mm", "20 mm", "40 mm", "40 mm"]);
  }

  #[test]
  fn the_profile_of_the_rectangle_has_the_area_and_the_perimeter() {
    let (model, step) = block();
    let output = model.sketch_output(StepId(step)).unwrap();
    let profile = output.profiles[0].id.value();
    let lines = lines_of(&model, &[SelectionItem::Profile { sketch: step, profile }]);
    assert_eq!(value(&lines, "Area").as_deref(), Some("800 mm\u{b2}"));
    assert_eq!(value(&lines, "Perimeter").as_deref(), Some("120 mm"));
    assert_eq!(
      value(&lines, "Bounding box").as_deref(),
      Some("40 \u{d7} 20 \u{d7} 0 mm")
    );
  }

  #[test]
  fn two_vertices_have_a_distance_and_a_vertex_and_an_edge_too() {
    let (model, step) = block();
    let output = model.sketch_output(StepId(step)).unwrap();
    let points = entity_of(output, |kind| matches!(kind, EntityKind::Point { .. }));
    let element = |element| SelectionItem::SketchElement { sketch: step, element };
    let corner_distances: Vec<String> = points
      .iter()
      .skip(1)
      .filter_map(|other| value(&lines_of(&model, &[element(points[0]), element(*other)]), "Distance"))
      .collect();
    assert!(corner_distances.contains(&"40 mm".to_string()), "{corner_distances:?}");
    assert!(corner_distances.contains(&"20 mm".to_string()), "{corner_distances:?}");
    let edge = entity_of(output, |kind| matches!(kind, EntityKind::Line { .. }))[0];
    let to_edge = lines_of(&model, &[element(points[0]), element(edge)]);
    assert!(value(&to_edge, "Distance").is_some(), "{to_edge:?}");
  }

  #[test]
  fn two_edges_of_the_rectangle_make_a_right_angle_or_none() {
    let (model, step) = block();
    let output = model.sketch_output(StepId(step)).unwrap();
    let lines = entity_of(output, |kind| matches!(kind, EntityKind::Line { .. }));
    let element = |element| SelectionItem::SketchElement { sketch: step, element };
    let angles: Vec<String> = lines
      .iter()
      .skip(1)
      .filter_map(|other| value(&lines_of(&model, &[element(lines[0]), element(*other)]), "Angle"))
      .collect();
    assert_eq!(angles.len(), 3);
    assert!(angles.contains(&"90\u{b0}".to_string()), "{angles:?}");
    assert!(angles.contains(&"0\u{b0}".to_string()), "{angles:?}");
  }

  #[test]
  fn a_circle_has_radius_diameter_length_and_its_profile_area_and_perimeter() {
    let model = build_demo("solids").unwrap();
    let (step, output) = model
      .sketch_outputs()
      .find(|(_, output)| {
        output
          .sketch
          .entities()
          .any(|(_, entity)| matches!(entity.kind, EntityKind::Circle { .. }))
      })
      .unwrap();
    let circle = entity_of(output, |kind| matches!(kind, EntityKind::Circle { .. }))[0];
    let radius = output.sketch.radius(
      output
        .sketch
        .entities()
        .find(|(id, _)| id.index() as u64 == circle)
        .unwrap()
        .0,
    );
    let radius = radius.unwrap();
    let edge = lines_of(
      &model,
      &[SelectionItem::SketchElement {
        sketch: step.0,
        element: circle,
      }],
    );
    let mm = |value: f64| crate::measure::format::format_length(value);
    assert_eq!(value(&edge, "Radius"), Some(mm(radius)));
    assert_eq!(value(&edge, "Diameter"), Some(mm(radius * 2.0)));
    assert_eq!(value(&edge, "Length"), Some(mm(std::f64::consts::TAU * radius)));
    let profile = output.profiles[0].id.value();
    let region = lines_of(
      &model,
      &[SelectionItem::Profile {
        sketch: step.0,
        profile,
      }],
    );
    assert_eq!(
      value(&region, "Area"),
      Some(crate::measure::format::format_area(
        std::f64::consts::PI * radius * radius
      ))
    );
    assert_eq!(value(&region, "Perimeter"), Some(mm(std::f64::consts::TAU * radius)));
  }

  #[test]
  fn a_quarter_arc_has_radius_diameter_and_length() {
    use daidalos_kernel::Plane;
    let mut sketch = daidalos_sketch::Sketch::new();
    let center = sketch.add_point(0.0, 0.0).unwrap();
    let start = sketch.add_point(10.0, 0.0).unwrap();
    let end = sketch.add_point(0.0, 10.0).unwrap();
    let arc = sketch.add_arc(center, start, end).unwrap();
    let output = SketchOutput {
      plane: Plane::XY,
      sketch,
      profiles: Vec::new(),
      projections: Vec::new(),
    };
    let (kind, shape) = element_shape(&output, arc).unwrap();
    assert_eq!(kind, "Arc");
    assert!((shape.radius().unwrap() - 10.0).abs() < 1e-9);
    assert!((shape.length().unwrap() - 5.0 * std::f64::consts::PI).abs() < 1e-9);
    let (kind, point) = element_shape(&output, center).unwrap();
    assert_eq!((kind, point), ("Point", Shape3::Point(DVec3::ZERO)));
  }

  fn output_of(sketch: daidalos_sketch::Sketch) -> SketchOutput {
    let profiles = sketch.profiles(&daidalos_sketch::ProfileOptions::default()).unwrap();
    SketchOutput {
      plane: daidalos_kernel::Plane::XY,
      sketch,
      profiles,
      projections: Vec::new(),
    }
  }

  #[test]
  fn an_ellipse_has_a_length_close_to_its_circumference() {
    let mut sketch = daidalos_sketch::Sketch::new();
    let center = sketch.add_point(0.0, 0.0).unwrap();
    let major = sketch.add_point(10.0, 0.0).unwrap();
    let ellipse = sketch.add_ellipse(center, major, 5.0).unwrap();
    let output = output_of(sketch);
    let (kind, shape) = element_shape(&output, ellipse).unwrap();
    assert_eq!(kind, "Ellipse");
    let (a, b): (f64, f64) = (10.0, 5.0);
    let h = ((a - b) / (a + b)).powi(2);
    let circumference = std::f64::consts::PI * (a + b) * (1.0 + 3.0 * h / (10.0 + (4.0 - 3.0 * h).sqrt()));
    let length = shape.length().unwrap();
    assert!(
      (length - circumference).abs() < circumference * 0.005,
      "{length} vs {circumference}"
    );
  }

  #[test]
  fn a_ring_profile_subtracts_the_hole_from_the_area_and_adds_its_edge_to_the_perimeter() {
    let mut sketch = daidalos_sketch::Sketch::new();
    let corners: Vec<_> = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
      .iter()
      .map(|c| sketch.add_point(c.0, c.1).unwrap())
      .collect();
    for index in 0..4 {
      sketch.add_line(corners[index], corners[(index + 1) % 4]).unwrap();
    }
    let center = sketch.add_point(5.0, 5.0).unwrap();
    sketch.add_circle(center, 2.0).unwrap();
    let output = output_of(sketch);
    let ring = output
      .profiles
      .iter()
      .find(|profile| !profile.holes.is_empty())
      .unwrap();
    let Shape3::Region { area, perimeter, .. } = profile_shape(&output, ring) else {
      panic!("a region");
    };
    assert!((area - (100.0 - std::f64::consts::PI * 4.0)).abs() < 1e-6, "{area}");
    assert!(
      (perimeter - (40.0 + std::f64::consts::TAU * 2.0)).abs() < 1e-6,
      "{perimeter}"
    );
  }
}
