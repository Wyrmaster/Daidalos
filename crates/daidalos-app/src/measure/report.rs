//! The result card of the measure tool: which numbers belong to which selection, as labelled lines of text.

use glam::DVec3;

use super::format::{format_angle, format_area, format_length, format_point, format_size};
use super::shape::{self, Accuracy, Distance, Shape3};

/// One line of the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
  pub label: String,
  pub value: String,
  /// What the line means, as a tooltip.
  pub hint: Option<String>,
}

impl Line {
  pub fn new(label: &str, value: String) -> Self {
    Self {
      label: label.to_string(),
      value,
      hint: None,
    }
  }

  fn with_hint(mut self, hint: &str) -> Self {
    self.hint = Some(hint.to_string());
    self
  }
}

const ANGLE_HINT: &str = "Two flat faces: the angle of the material between them, from the outward normals (90\u{b0} for \
                          the sides of a box, 0\u{b0} for parallel faces looking away from each other, 180\u{b0} for a flat \
                          continuation). Edges: 0\u{b0} to 90\u{b0}.";

/// What the tool shows for a selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measurement {
  pub lines: Vec<Line>,
  /// The line between the two closest points, for the viewport overlay.
  pub link: Option<(DVec3, DVec3)>,
}

impl Measurement {
  /// The card as text, one `Label: value` per line (what the copy button and Ctrl+C put on the clipboard).
  pub fn text(&self) -> String {
    self
      .lines
      .iter()
      .map(|line| format!("{}: {}\n", line.label, line.value))
      .collect()
  }

  pub fn is_empty(&self) -> bool {
    self.lines.is_empty()
  }
}

/// The text of a distance: exact as it is, `\u{2248}` for measurements on curved tessellation, `at least` for boxes.
pub fn distance_text(distance: &Distance) -> String {
  let length = format_length(distance.closest.distance);
  match distance.accuracy {
    Accuracy::Exact => length,
    Accuracy::Approximate => format!("\u{2248} {length}"),
    Accuracy::AtLeast => format!("at least {length}"),
  }
}

fn distance_lines(distance: &Distance) -> Vec<Line> {
  let delta = (distance.closest.b - distance.closest.a).abs();
  let mut lines = vec![Line::new("Distance", distance_text(distance))];
  lines.push(Line::new("\u{394}X", format_length(delta.x)));
  lines.push(Line::new("\u{394}Y", format_length(delta.y)));
  lines.push(Line::new("\u{394}Z", format_length(delta.z)));
  lines
}

fn radius_lines(shapes: &[Shape3]) -> Vec<Line> {
  let radii: Vec<f64> = shapes.iter().filter_map(Shape3::radius).collect();
  let numbered = radii.len() > 1;
  let mut lines = Vec::new();
  for (index, radius) in radii.iter().enumerate() {
    let suffix = if numbered {
      format!(" {}", index + 1)
    } else {
      String::new()
    };
    lines.push(Line::new(&format!("Radius{suffix}"), format_length(*radius)));
    lines.push(Line::new(&format!("Diameter{suffix}"), format_length(radius * 2.0)));
  }
  lines
}

fn single_lines(shape: &Shape3) -> Vec<Line> {
  let mut lines = Vec::new();
  if let Some(length) = shape.length() {
    lines.push(Line::new("Length", format_length(length)));
  }
  if let Some(area) = shape.area() {
    lines.push(Line::new("Area", format_area(area)));
  }
  if let Some(perimeter) = shape.perimeter() {
    lines.push(Line::new("Perimeter", format_length(perimeter)));
  }
  if let Shape3::Point(point) = shape {
    lines.push(Line::new("Position", format_point(*point)));
  }
  lines
}

fn size_line(shapes: &[Shape3]) -> Option<Line> {
  let (min, max) = shape::union_bounds(shapes)?;
  Some(Line::new("Bounding box", format_size(max - min)))
}

/// What to show for the selected things. `exact` replaces the distance of two things when the caller has a better one
/// (the kernel's, for two solid bodies). One thing: its length, area, radius and size. Two: distance with the offsets
/// along the axes, angle, radii, size of both together. More: radii and the size of all of them together.
pub fn measure(shapes: &[Shape3], exact: Option<Distance>, cancelled: &dyn Fn() -> bool) -> Measurement {
  let mut measurement = Measurement::default();
  if let [only] = shapes {
    measurement.lines.extend(single_lines(only));
  }
  if let [first, second] = shapes {
    let found = exact.or_else(|| shape::distance(first, second, cancelled));
    if let Some(found) = found {
      measurement.lines.extend(distance_lines(&found));
      measurement.link = Some((found.closest.a, found.closest.b)).filter(|(a, b)| a.distance(*b) > 1e-9);
    }
    if let Some(angle) = shape::angle(first, second) {
      measurement
        .lines
        .push(Line::new("Angle", format_angle(angle.degrees)).with_hint(ANGLE_HINT));
      if let Some(normals) = angle.normals {
        measurement.lines.push(
          Line::new("Angle of the normals", format_angle(normals))
            .with_hint("The angle between the outward normals of the two faces."),
        );
      }
    }
  }
  measurement.lines.extend(radius_lines(shapes));
  measurement.lines.extend(size_line(shapes));
  measurement
}

#[cfg(test)]
mod tests {
  use glam::DVec3;

  use super::super::geom::Closest;
  use super::super::shape::{Curve, Surface};
  use super::*;

  fn quad(z: f64, size: f64, normal: DVec3) -> Shape3 {
    let p = |x: f64, y: f64| DVec3::new(x, y, z);
    Shape3::Face {
      triangles: vec![
        [p(0.0, 0.0), p(size, 0.0), p(size, size)],
        [p(0.0, 0.0), p(size, size), p(0.0, size)],
      ],
      surface: Surface::Plane { normal },
      area: None,
    }
  }

  fn wall(x: f64, size: f64) -> Shape3 {
    let p = |y: f64, z: f64| DVec3::new(x, y, z);
    Shape3::Face {
      triangles: vec![
        [p(0.0, 0.0), p(size, 0.0), p(size, size)],
        [p(0.0, 0.0), p(size, size), p(0.0, size)],
      ],
      surface: Surface::Plane { normal: DVec3::X },
      area: None,
    }
  }

  fn line_of<'a>(measurement: &'a Measurement, label: &str) -> Option<&'a str> {
    measurement
      .lines
      .iter()
      .find(|line| line.label == label)
      .map(|line| line.value.as_str())
  }

  #[test]
  fn two_parallel_faces_are_apart_by_their_spacing_with_offsets_and_a_link() {
    let result = measure(&[quad(0.0, 10.0, -DVec3::Z), quad(4.0, 10.0, DVec3::Z)], None, &|| {
      false
    });
    assert_eq!(line_of(&result, "Distance"), Some("4 mm"));
    assert_eq!(line_of(&result, "\u{394}Z"), Some("4 mm"));
    assert_eq!(line_of(&result, "\u{394}X"), Some("0 mm"));
    assert_eq!(
      line_of(&result, "Angle"),
      Some("0\u{b0}"),
      "parallel faces looking away from each other"
    );
    assert_eq!(line_of(&result, "Angle of the normals"), Some("180\u{b0}"));
    assert_eq!(line_of(&result, "Bounding box"), Some("10 \u{d7} 10 \u{d7} 4 mm"));
    let (a, b) = result.link.unwrap();
    assert!((a.z - 0.0).abs() < 1e-9 && (b.z - 4.0).abs() < 1e-9);
  }

  #[test]
  fn adjacent_faces_of_a_box_meet_at_ninety_degrees_and_touch() {
    let result = measure(&[quad(0.0, 10.0, -DVec3::Z), wall(0.0, 10.0)], None, &|| false);
    assert_eq!(line_of(&result, "Angle"), Some("90\u{b0}"));
    assert_eq!(line_of(&result, "Distance"), Some("0 mm"));
    assert!(result.link.is_none(), "touching things need no line");
  }

  #[test]
  fn a_cylinder_and_a_circle_report_radius_and_diameter() {
    let bore = Shape3::Face {
      triangles: Vec::new(),
      surface: Surface::Cylinder {
        radius: 3.5,
        axis: DVec3::Z,
      },
      area: None,
    };
    let result = measure(&[bore], None, &|| false);
    assert_eq!(line_of(&result, "Radius"), Some("3.5 mm"));
    assert_eq!(line_of(&result, "Diameter"), Some("7 mm"));
    let circle = |radius: f64| Shape3::Edge {
      points: vec![DVec3::ZERO],
      curve: Curve::Circle {
        center: DVec3::ZERO,
        radius,
        normal: DVec3::Z,
      },
      length: None,
    };
    let two = measure(&[circle(2.0), circle(5.0)], None, &|| false);
    assert_eq!(line_of(&two, "Radius 2"), Some("5 mm"));
    assert_eq!(line_of(&two, "Diameter 1"), Some("4 mm"));
  }

  #[test]
  fn one_edge_one_face_and_one_point_have_their_own_numbers() {
    let edge = Shape3::Edge {
      points: vec![DVec3::ZERO, DVec3::new(3.0, 4.0, 0.0)],
      curve: Curve::Line {
        direction: DVec3::new(0.6, 0.8, 0.0),
      },
      length: None,
    };
    assert_eq!(line_of(&measure(&[edge], None, &|| false), "Length"), Some("5 mm"));
    assert_eq!(
      line_of(&measure(&[quad(0.0, 10.0, DVec3::Z)], None, &|| false), "Area"),
      Some("100 mm\u{b2}")
    );
    let point = measure(&[Shape3::Point(DVec3::new(1.0, 2.0, 3.0))], None, &|| false);
    assert_eq!(line_of(&point, "Position"), Some("(1, 2, 3) mm"));
  }

  #[test]
  fn a_better_distance_replaces_the_mesh_distance_and_boxes_say_at_least() {
    let body = |x: f64| Shape3::Body {
      min: DVec3::new(x, 0.0, 0.0),
      max: DVec3::new(x + 2.0, 2.0, 2.0),
      triangles: Vec::new(),
    };
    let result = measure(&[body(0.0), body(5.0)], None, &|| false);
    assert_eq!(line_of(&result, "Distance"), Some("at least 3 mm"));
    let kernel = Distance {
      closest: Closest {
        distance: 3.25,
        a: DVec3::new(2.0, 1.0, 1.0),
        b: DVec3::new(5.25, 1.0, 1.0),
      },
      accuracy: Accuracy::Exact,
    };
    let result = measure(&[body(0.0), body(5.0)], Some(kernel), &|| false);
    assert_eq!(line_of(&result, "Distance"), Some("3.25 mm"));
    assert_eq!(line_of(&result, "\u{394}X"), Some("3.25 mm"));
  }

  #[test]
  fn nothing_selected_measures_nothing_and_the_text_is_one_line_per_number() {
    assert!(measure(&[], None, &|| false).is_empty());
    let text = measure(&[quad(0.0, 2.0, DVec3::Z)], None, &|| false).text();
    assert_eq!(text, "Area: 4 mm\u{b2}\nBounding box: 2 \u{d7} 2 \u{d7} 0 mm\n");
  }

  #[test]
  fn curved_things_are_marked_approximate() {
    let arc = Shape3::Edge {
      points: vec![DVec3::new(0.0, 0.0, 0.0), DVec3::new(1.0, 1.0, 0.0)],
      curve: Curve::Other,
      length: None,
    };
    let result = measure(&[arc, Shape3::Point(DVec3::new(5.0, 1.0, 0.0))], None, &|| false);
    assert!(line_of(&result, "Distance").is_some_and(|text| text.starts_with('\u{2248}')));
  }
}
