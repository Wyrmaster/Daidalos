//! What the properties panel says about the selection, as plain data: no GTK. `describe` turns the selection (or the
//! focused browser row) into a title and labelled sections; the numbers of a body come from the kernel through a fact
//! the panel computes off the UI thread.

use std::sync::Arc;

use daidalos_model::document::{BodyId, HoleDepth};
use daidalos_model::document::{BodyKind, Document, Extent, GeometryKind, Operation, StepId, StepKind, StepState};
use daidalos_model::rebuild::BodyMeasure;

use crate::measure::extract::shape_of;
use crate::measure::format::{
  format_area, format_length, format_point, format_size, format_value, format_volume, trim_number,
};
use crate::measure::report::Line;
use crate::measure::shape::Shape3;
use crate::measure::sketch::{SketchThing, sketch_thing};
use crate::session::{RowKey, Snapshot};
use crate::viewport::geometry::{BodyGeometry, Mark};
use crate::viewport::selection::{ItemKind, SelectionItem};

/// What the panel knows about the numbers of a body.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyFact {
  /// Being calculated.
  Pending,
  Ready(BodyMeasure),
  Failed(String),
}

/// What the panel shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Properties {
  pub icon: &'static str,
  pub title: String,
  pub subtitle: Option<String>,
  pub sections: Vec<Section>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
  pub title: Option<String>,
  pub lines: Vec<Line>,
}

/// What the panel describes.
#[derive(Clone, Debug, PartialEq)]
pub enum Subject {
  Nothing,
  Items(Vec<SelectionItem>),
  Row(RowKey),
}

/// Where the descriptions get the tessellation and the numbers of bodies from.
pub struct Sources<'a> {
  pub geometry: &'a dyn Fn(BodyId) -> Option<Arc<BodyGeometry>>,
  pub fact: &'a dyn Fn(BodyId) -> Option<BodyFact>,
}

fn line(label: &str, value: impl Into<String>) -> Line {
  Line::new(label, value.into())
}

fn section(title: &str, lines: Vec<Line>) -> Section {
  Section {
    title: Some(title.to_string()),
    lines,
  }
}

fn name_of_body(document: &Document, id: BodyId) -> String {
  document
    .body(id)
    .map_or_else(|| format!("body {id}"), |body| body.name.clone())
}

fn state_text(state: &StepState) -> String {
  match state {
    StepState::Ok => "Built".to_string(),
    StepState::Suppressed => "Suppressed".to_string(),
    StepState::Error(message) => format!("Error: {message}"),
    StepState::Stale => "Out of date".to_string(),
  }
}

// ----- bodies -----

fn measure_lines(measure: &BodyMeasure) -> Vec<Line> {
  let bounds = measure.bounds;
  let (min, max) = (glam::DVec3::from_array(bounds.min), glam::DVec3::from_array(bounds.max));
  let volume = measure
    .volume
    .map_or_else(|| "not known: the mesh is not closed".to_string(), format_volume);
  let mut lines = vec![
    line("Volume", volume),
    line("Surface area", format_area(measure.area)),
    line("Size", format_size(max - min)),
    line("Minimum", format_point(min)),
    line("Maximum", format_point(max)),
  ];
  if let Some(mesh) = measure.mesh {
    let text = if mesh.is_oriented() {
      "closed".to_string()
    } else {
      format!(
        "{} open, {} non-manifold, {} flipped edges",
        mesh.open_edges, mesh.non_manifold_edges, mesh.inconsistent_edges
      )
    };
    lines.push(line("Mesh edges", text));
  }
  lines
}

fn body_properties(snapshot: &Snapshot, id: BodyId, sources: &Sources) -> Option<Properties> {
  let body = snapshot.document.body(id)?;
  let (kind, icon) = match &body.kind {
    BodyKind::Solid { .. } => ("Solid body (B-rep)", "package-x-generic-symbolic"),
    BodyKind::Mesh { mesh } => (
      if mesh.triangles > 0 { "Imported mesh" } else { "Mesh" },
      "package-x-generic-symbolic",
    ),
  };
  let numbers = match (sources.fact)(id) {
    Some(BodyFact::Ready(measure)) => measure_lines(&measure),
    Some(BodyFact::Failed(message)) => vec![line("Not available", message)],
    Some(BodyFact::Pending) | None => vec![line("Calculating", "\u{2026}")],
  };
  let mut sections = vec![section("Measures", numbers)];
  if let BodyKind::Solid { created_by } = &body.kind
    && let Some(step) = snapshot.document.step(*created_by)
  {
    sections.push(section(
      "Made by",
      vec![line("Step", step.name.clone()), line("State", state_text(&step.state))],
    ));
  }
  let visible = snapshot.is_visible(&RowKey::Body(id));
  sections.push(section(
    "Display",
    vec![line("Visible", if visible { "yes" } else { "no" })],
  ));
  Some(Properties {
    icon,
    title: body.name.clone(),
    subtitle: Some(kind.to_string()),
    sections,
  })
}

// ----- faces, edges, vertices -----

fn kind_text(kind: Option<GeometryKind>, flat: bool) -> &'static str {
  match (kind, flat) {
    (Some(GeometryKind::Plane), _) | (None, true) => "Plane",
    (Some(GeometryKind::Cylinder), _) => "Cylinder",
    (Some(GeometryKind::Cone), _) => "Cone",
    (Some(GeometryKind::Sphere), _) => "Sphere",
    (Some(GeometryKind::Torus), _) => "Torus",
    (Some(GeometryKind::Line), _) => "Straight edge",
    (Some(GeometryKind::Curve), _) => "Curved edge",
    (Some(GeometryKind::Surface), _) | (None, false) => "Free-form surface",
  }
}

fn point(values: [f32; 3]) -> glam::DVec3 {
  glam::Vec3::from_array(values).as_dvec3()
}

fn face_lines(mark: &Mark, radius: Option<f64>) -> Vec<Line> {
  let mut lines = vec![
    line("Surface", kind_text(mark.kind, mark.normal.is_some())),
    line("Area", format_area(f64::from(mark.size))),
    line("Centre", format_point(point(mark.center))),
  ];
  if let Some(normal) = mark.normal {
    lines.push(line("Normal", direction_text(point(normal))));
  }
  if let Some(radius) = radius {
    lines.push(line("Radius", format_length(radius)));
    lines.push(line("Diameter", format_length(radius * 2.0)));
  }
  lines
}

fn direction_text(direction: glam::DVec3) -> String {
  format!(
    "({}, {}, {})",
    trim_number(direction.x, 3),
    trim_number(direction.y, 3),
    trim_number(direction.z, 3)
  )
}

fn edge_lines(mark: &Mark, radius: Option<f64>) -> Vec<Line> {
  let name = match (&mark.kind, radius) {
    (_, Some(_)) => "Circle or arc",
    (kind, None) => kind_text(*kind, false),
  };
  let mut lines = vec![
    line("Curve", name),
    line("Length", format_length(f64::from(mark.size))),
    line("Centre", format_point(point(mark.center))),
  ];
  if let Some(radius) = radius {
    lines.push(line("Radius", format_length(radius)));
    lines.push(line("Diameter", format_length(radius * 2.0)));
  }
  lines
}

/// Title and lines of a face, edge or vertex of a body; `None` for an index that does not exist.
fn item_lines(item: &SelectionItem, geometry: &BodyGeometry) -> Option<(String, Vec<Line>)> {
  match *item {
    SelectionItem::Face { index, .. } => {
      let mark = geometry.face_marks.get(index as usize)?;
      let radius = shape_of(item, geometry).and_then(|shape| shape.radius());
      Some((format!("Face {}", index + 1), face_lines(mark, radius)))
    }
    SelectionItem::Edge { index, .. } => {
      let mark = geometry.edge_marks.get(index as usize)?;
      let radius = shape_of(item, geometry).and_then(|shape| shape.radius());
      Some((format!("Edge {}", index + 1), edge_lines(mark, radius)))
    }
    SelectionItem::Vertex { index, .. } => {
      let position = geometry.points.get(index as usize)?;
      Some((
        format!("Vertex {}", index + 1),
        vec![line("Position", format_point(point(*position)))],
      ))
    }
    _ => None,
  }
}

fn item_properties(snapshot: &Snapshot, item: &SelectionItem, sources: &Sources) -> Option<Properties> {
  let body = item.body()?;
  let geometry = (sources.geometry)(body)?;
  let owner = name_of_body(&snapshot.document, body);
  let (title, lines) = item_lines(item, &geometry)?;
  Some(Properties {
    icon: "find-location-symbolic",
    title,
    subtitle: Some(format!("of {owner}")),
    sections: vec![Section { title: None, lines }],
  })
}

/// The numbers of a piece of a finished sketch (FR-14, AC-14.5): its type and size, from the sketch's own geometry.
fn sketch_lines_of(thing: &SketchThing) -> Vec<Line> {
  let shape = &thing.shape;
  let mut lines = vec![line("Type", thing.kind)];
  if let Shape3::Point(position) = shape {
    lines.push(line("Position", format_point(*position)));
  }
  if let Some(length) = shape.length() {
    lines.push(line("Length", format_length(length)));
  }
  if let Some(radius) = shape.radius() {
    lines.push(line("Radius", format_length(radius)));
    lines.push(line("Diameter", format_length(radius * 2.0)));
  }
  if let Some(area) = shape.area() {
    lines.push(line("Area", format_area(area)));
  }
  if let Some(perimeter) = shape.perimeter() {
    lines.push(line("Perimeter", format_length(perimeter)));
  }
  lines
}

fn sketch_item_properties(snapshot: &Snapshot, item: &SelectionItem) -> Option<Properties> {
  let thing = sketch_thing(snapshot.model.as_deref()?, item)?;
  let sketch = snapshot.document.step(thing.sketch).map(|step| step.name.clone());
  Some(Properties {
    icon: "find-location-symbolic",
    title: thing.kind.to_string(),
    subtitle: sketch.map(|name| format!("of {name}")),
    sections: vec![Section {
      title: None,
      lines: sketch_lines_of(&thing),
    }],
  })
}

fn count_text(items: &[SelectionItem]) -> Vec<Line> {
  [
    (ItemKind::Body, "Bodies"),
    (ItemKind::Face, "Faces"),
    (ItemKind::Edge, "Edges"),
    (ItemKind::Vertex, "Vertices"),
    (ItemKind::SketchElement, "Sketch elements"),
    (ItemKind::Profile, "Profiles"),
    (ItemKind::Sketch, "Sketches"),
  ]
  .into_iter()
  .filter_map(|(kind, label)| {
    let count = items.iter().filter(|item| item.kind() == kind).count();
    (count > 0).then(|| line(label, count.to_string()))
  })
  .collect()
}

fn items_properties(snapshot: &Snapshot, items: &[SelectionItem], sources: &Sources) -> Option<Properties> {
  match items {
    [] => None,
    [SelectionItem::Body(id)] => body_properties(snapshot, *id, sources),
    [item @ (SelectionItem::SketchElement { .. } | SelectionItem::Profile { .. })] => {
      sketch_item_properties(snapshot, item)
    }
    [item] => item_properties(snapshot, item, sources),
    many => Some(Properties {
      icon: "view-list-symbolic",
      title: format!("{} items selected", many.len()),
      subtitle: Some("Press M (viewport) or Ctrl+M to measure them".to_string()),
      sections: vec![Section {
        title: None,
        lines: count_text(many),
      }],
    }),
  }
}

// ----- steps and parameters -----

fn extent_text(extent: &Extent) -> String {
  match extent {
    Extent::Distance { distance } => distance.as_str().to_string(),
    Extent::ThroughAll => "through all".to_string(),
    Extent::ToObject { .. } => "up to an object".to_string(),
  }
}

fn operation_text(operation: &Operation) -> &'static str {
  match operation {
    Operation::NewBody => "new body",
    Operation::Join { .. } => "join",
    Operation::Cut { .. } => "cut",
    Operation::Intersect { .. } => "intersect",
  }
}

/// What a sketch says about its constraints: how many there are, how many dimensions are expressions, the degrees of
/// freedom that are left and whether it is fully constrained.
fn sketch_lines(step: &daidalos_model::document::SketchStep) -> Vec<Line> {
  let analysis = daidalos_sketch::Sketch::from_data(&step.sketch)
    .and_then(|sketch| sketch.analyze(&daidalos_sketch::AnalysisOptions::default()));
  let mut lines = vec![
    line(
      "Constraints",
      step.sketch.constraints.iter().flatten().count().to_string(),
    ),
    line("Dimensions with expressions", step.bindings.len().to_string()),
  ];
  if let Ok(analysis) = analysis {
    lines.push(line("Degrees of freedom", analysis.dof.to_string()));
    let state = match analysis.status {
      daidalos_sketch::SketchStatus::FullyConstrained => "fully constrained",
      daidalos_sketch::SketchStatus::UnderConstrained => "under-constrained",
      daidalos_sketch::SketchStatus::OverConstrained => "redundant constraints",
      daidalos_sketch::SketchStatus::Conflicting => "conflicting constraints",
    };
    lines.push(line("Constraint state", state));
  }
  lines
}

/// The few numbers of a step that are worth a line (read only; the dialogs of T-38 and T-39 edit them).
fn step_lines(kind: &StepKind) -> Vec<Line> {
  match kind {
    StepKind::Sketch(sketch) => sketch_lines(sketch),
    StepKind::Extrude(extrude) => vec![
      line("Distance", extent_text(&extrude.extent)),
      line("Operation", operation_text(&extrude.operation)),
      line("Symmetric", if extrude.symmetric { "yes" } else { "no" }),
    ],
    StepKind::Fillet(dress) | StepKind::Chamfer(dress) => vec![
      line("Size", dress.size.as_str()),
      line("Edges", dress.edges.len().to_string()),
    ],
    StepKind::Hole(hole) => vec![
      line("Diameter", hole.diameter.as_str()),
      line("Holes", hole.centers.len().to_string()),
      line(
        "Depth",
        match &hole.depth {
          HoleDepth::Distance { depth } => depth.as_str().to_string(),
          HoleDepth::Through => "through".to_string(),
        },
      ),
    ],
    _ => Vec::new(),
  }
}

fn step_properties(snapshot: &Snapshot, id: StepId) -> Option<Properties> {
  let document = &snapshot.document;
  let step = document.step(id)?;
  let position = document.step_index(id)? + 1;
  let mut state = vec![
    line("Type", step.kind.default_name()),
    line("State", state_text(&step.state)),
    line("Position", format!("{position} of {}", document.timeline().len())),
  ];
  if let Some(report) = snapshot.model.as_ref().and_then(|model| model.report(id)) {
    state.extend(report.warnings.iter().map(|warning| line("Warning", warning.clone())));
  }
  let mut sections = vec![section("Step", state)];
  let numbers = step_lines(&step.kind);
  if !numbers.is_empty() {
    sections.push(section("Parameters", numbers));
  }
  Some(Properties {
    icon: "document-properties-symbolic",
    title: step.name.clone(),
    subtitle: Some(step.kind.default_name().to_string()),
    sections,
  })
}

fn parameter_properties(snapshot: &Snapshot, name: &str) -> Option<Properties> {
  let parameter = snapshot
    .document
    .parameters()
    .iter()
    .find(|parameter| parameter.name == name)?;
  let table = snapshot.document.parameter_table();
  let value = match table.value(name)? {
    Ok(base) => format_value(parameter.unit.from_base(base), parameter.unit.name()),
    Err(error) => format!("Error: {error}"),
  };
  let mut lines = vec![
    line("Expression", parameter.expression.clone()),
    line("Value", value),
    line(
      "Unit",
      if parameter.unit.name().is_empty() {
        "none"
      } else {
        parameter.unit.name()
      },
    ),
  ];
  let used_by = table.dependents(name);
  if !used_by.is_empty() {
    lines.push(line("Used by", used_by.join(", ")));
  }
  if !parameter.comment.is_empty() {
    lines.push(line("Comment", parameter.comment.clone()));
  }
  Some(Properties {
    icon: "accessories-calculator-symbolic",
    title: parameter.name.clone(),
    subtitle: Some("Parameter".to_string()),
    sections: vec![Section { title: None, lines }],
  })
}

/// What to show for `subject`; `None` for nothing (the panel shows its empty state).
pub fn describe(subject: &Subject, snapshot: &Snapshot, sources: &Sources) -> Option<Properties> {
  match subject {
    Subject::Nothing => None,
    Subject::Items(items) => items_properties(snapshot, items, sources),
    Subject::Row(RowKey::Body(id)) => body_properties(snapshot, *id, sources),
    Subject::Row(RowKey::Step(id)) => step_properties(snapshot, *id),
    Subject::Row(RowKey::Parameter(name)) => parameter_properties(snapshot, name),
    Subject::Row(RowKey::Group(_) | RowKey::UserGroup(_)) => None,
  }
}

/// The subject: what the viewport has selected, or else the focused row.
pub fn subject_of(items: Vec<SelectionItem>, focus: Option<RowKey>) -> Subject {
  if let [SelectionItem::Sketch { sketch }] = items.as_slice() {
    return Subject::Row(RowKey::Step(StepId(*sketch)));
  }
  match (items.is_empty(), focus) {
    (false, _) => Subject::Items(items),
    (true, Some(key)) => Subject::Row(key),
    (true, None) => Subject::Nothing,
  }
}

/// The bodies whose numbers the subject needs.
pub fn bodies_needed(subject: &Subject) -> Vec<BodyId> {
  match subject {
    Subject::Items(items) => match items.as_slice() {
      [SelectionItem::Body(id)] => vec![*id],
      _ => Vec::new(),
    },
    Subject::Row(RowKey::Body(id)) => vec![*id],
    _ => Vec::new(),
  }
}

#[cfg(test)]
mod tests {
  use std::sync::atomic::AtomicU64;
  use std::sync::{Mutex, RwLock};

  use daidalos_kernel::{BoundingBox, MeshQuality};
  use daidalos_model::rebuild::Model;

  use super::*;
  use crate::session::ViewState;
  use crate::viewport::demo::build_demo;
  use crate::viewport::job::{GeometryCache, body_geometry};

  const FIRST: BodyId = BodyId(1);

  struct Fixture {
    snapshot: Snapshot,
    geometry: Option<Arc<BodyGeometry>>,
    fact: RwLock<Option<BodyFact>>,
  }

  impl Fixture {
    fn new(demo: &str) -> Self {
      let model: Arc<Model> = build_demo(demo).unwrap();
      let geometry = body_geometry(
        &model,
        FIRST,
        MeshQuality::Normal,
        &Mutex::new(GeometryCache::default()),
        &AtomicU64::new(0),
        1,
      )
      .unwrap();
      Self {
        snapshot: Snapshot {
          document: Arc::clone(model.document()),
          model: Some(model),
          view: ViewState::default(),
        },
        geometry: Some(geometry),
        fact: RwLock::new(None),
      }
    }

    fn describe(&self, subject: &Subject) -> Option<Properties> {
      let geometry = |_: BodyId| self.geometry.clone();
      let fact = |_: BodyId| self.fact.read().unwrap().clone();
      describe(
        subject,
        &self.snapshot,
        &Sources {
          geometry: &geometry,
          fact: &fact,
        },
      )
    }
  }

  fn lines(properties: &Properties) -> Vec<(&str, &str)> {
    properties
      .sections
      .iter()
      .flat_map(|section| &section.lines)
      .map(|line| (line.label.as_str(), line.value.as_str()))
      .collect()
  }

  fn value<'a>(properties: &'a Properties, label: &str) -> Option<&'a str> {
    lines(properties)
      .into_iter()
      .find(|(name, _)| *name == label)
      .map(|(_, value)| value)
  }

  #[test]
  fn a_body_shows_volume_area_and_box_once_the_numbers_are_there() {
    let fixture = Fixture::new("block");
    let subject = Subject::Items(vec![SelectionItem::Body(FIRST)]);
    let waiting = fixture.describe(&subject).unwrap();
    assert_eq!(value(&waiting, "Calculating"), Some("\u{2026}"));
    assert_eq!(
      (waiting.title.as_str(), waiting.subtitle.as_deref()),
      ("Block", Some("Solid body (B-rep)"))
    );
    *fixture.fact.write().unwrap() = Some(BodyFact::Ready(BodyMeasure {
      bounds: BoundingBox {
        min: [-20.0, -10.0, 0.0],
        max: [20.0, 10.0, 5.0],
      },
      area: 1400.0,
      volume: Some(4000.0),
      mesh: None,
    }));
    let ready = fixture.describe(&subject).unwrap();
    assert_eq!(value(&ready, "Volume"), Some("4000 mm\u{b3} (4 cm\u{b3})"));
    assert_eq!(value(&ready, "Surface area"), Some("1400 mm\u{b2}"));
    assert_eq!(value(&ready, "Size"), Some("40 \u{d7} 20 \u{d7} 5 mm"));
    assert_eq!(value(&ready, "Minimum"), Some("(-20, -10, 0) mm"));
    assert_eq!(value(&ready, "Maximum"), Some("(20, 10, 5) mm"));
    assert_eq!(value(&ready, "Step"), Some("Block extrude"));
    assert_eq!(value(&ready, "Visible"), Some("yes"));
    *fixture.fact.write().unwrap() = Some(BodyFact::Failed("kernel said no".into()));
    assert_eq!(
      value(&fixture.describe(&subject).unwrap(), "Not available"),
      Some("kernel said no")
    );
  }

  #[test]
  fn a_sketch_edge_and_a_profile_show_their_type_and_size() {
    let fixture = Fixture::new("block");
    let model = fixture.snapshot.model.clone().unwrap();
    let (step, output) = model.sketch_outputs().next().unwrap();
    let profile = SelectionItem::Profile {
      sketch: step.0,
      profile: output.profiles[0].id.value(),
    };
    let shown = fixture.describe(&Subject::Items(vec![profile])).unwrap();
    assert_eq!(shown.title, "Profile");
    assert_eq!(value(&shown, "Type"), Some("Profile"));
    assert_eq!(value(&shown, "Area"), Some("800 mm\u{b2}"));
    assert_eq!(value(&shown, "Perimeter"), Some("120 mm"));
    let (id, _) = output
      .sketch
      .entities()
      .find(|(_, entity)| matches!(entity.kind, daidalos_sketch::EntityKind::Line { .. }))
      .unwrap();
    let edge = SelectionItem::SketchElement {
      sketch: step.0,
      element: id.index() as u64,
    };
    let shown = fixture.describe(&Subject::Items(vec![edge])).unwrap();
    assert_eq!(value(&shown, "Type"), Some("Line"));
    assert!(matches!(value(&shown, "Length"), Some("40 mm" | "20 mm")), "{shown:?}");
    let two = fixture.describe(&Subject::Items(vec![edge, profile])).unwrap();
    assert_eq!(value(&two, "Sketch elements"), Some("1"));
    assert_eq!(value(&two, "Profiles"), Some("1"));
  }

  #[test]
  fn a_face_and_an_edge_show_their_kind_size_and_position() {
    let fixture = Fixture::new("block");
    let geometry = fixture.geometry.clone().unwrap();
    let top = geometry
      .face_marks
      .iter()
      .position(|mark| mark.normal.is_some_and(|n| n[2] > 0.99))
      .unwrap() as u32;
    let face = fixture
      .describe(&Subject::Items(vec![SelectionItem::Face {
        body: FIRST,
        index: top,
      }]))
      .unwrap();
    assert_eq!(value(&face, "Surface"), Some("Plane"));
    assert_eq!(value(&face, "Area"), Some("800 mm\u{b2}"));
    assert_eq!(value(&face, "Centre"), Some("(0, 0, 5) mm"));
    assert_eq!(value(&face, "Normal"), Some("(0, 0, 1)"));
    assert_eq!(face.subtitle.as_deref(), Some("of Block"));
    let long = (0..geometry.edge_marks.len())
      .find(|index| (geometry.edge_marks[*index].size - 40.0).abs() < 1e-3)
      .unwrap() as u32;
    let edge = fixture
      .describe(&Subject::Items(vec![SelectionItem::Edge {
        body: FIRST,
        index: long,
      }]))
      .unwrap();
    assert_eq!(value(&edge, "Length"), Some("40 mm"));
    assert_eq!(value(&edge, "Radius"), None);
    let vertex = fixture
      .describe(&Subject::Items(vec![SelectionItem::Vertex { body: FIRST, index: 0 }]))
      .unwrap();
    assert!(value(&vertex, "Position").is_some());
    assert!(
      fixture
        .describe(&Subject::Items(vec![SelectionItem::Face { body: FIRST, index: 99 }]))
        .is_none()
    );
  }

  #[test]
  fn a_bore_shows_radius_and_diameter() {
    let fixture = Fixture::new("bracket");
    let geometry = fixture.geometry.clone().unwrap();
    let bore = (0..geometry.face_marks.len() as u32)
      .find(|index| {
        let item = SelectionItem::Face {
          body: FIRST,
          index: *index,
        };
        fixture
          .describe(&Subject::Items(vec![item]))
          .is_some_and(|p| value(&p, "Radius") == Some("3.5 mm"))
      })
      .expect("a face with radius 3.5 mm");
    let properties = fixture
      .describe(&Subject::Items(vec![SelectionItem::Face {
        body: FIRST,
        index: bore,
      }]))
      .unwrap();
    assert_eq!(value(&properties, "Diameter"), Some("7 mm"));
  }

  #[test]
  fn steps_and_parameters_have_their_own_pages() {
    let fixture = Fixture::new("block");
    let extrude = fixture.snapshot.document.timeline()[1].id;
    let step = fixture.describe(&Subject::Row(RowKey::Step(extrude))).unwrap();
    assert_eq!(step.title, "Block extrude");
    assert_eq!(value(&step, "Type"), Some("Extrude"));
    assert_eq!(value(&step, "State"), Some("Built"));
    assert_eq!(value(&step, "Position"), Some("2 of 2"));
    assert_eq!(value(&step, "Distance"), Some("height"));
    assert_eq!(value(&step, "Operation"), Some("new body"));
    let parameter = fixture
      .describe(&Subject::Row(RowKey::Parameter("height".into())))
      .unwrap();
    assert_eq!(value(&parameter, "Expression"), Some("5 mm"));
    assert_eq!(value(&parameter, "Value"), Some("5 mm"));
    assert_eq!(value(&parameter, "Unit"), Some("mm"));
    assert!(
      fixture
        .describe(&Subject::Row(RowKey::Parameter("nope".into())))
        .is_none()
    );
    assert!(
      fixture
        .describe(&Subject::Row(RowKey::Group(crate::session::Group::Bodies)))
        .is_none()
    );
  }

  #[test]
  fn several_items_are_counted_and_nothing_has_no_page() {
    let fixture = Fixture::new("block");
    let items = vec![
      SelectionItem::Body(FIRST),
      SelectionItem::Face { body: FIRST, index: 0 },
      SelectionItem::Face { body: FIRST, index: 1 },
    ];
    let many = fixture.describe(&Subject::Items(items)).unwrap();
    assert_eq!(many.title, "3 items selected");
    assert_eq!((value(&many, "Bodies"), value(&many, "Faces")), (Some("1"), Some("2")));
    assert!(fixture.describe(&Subject::Nothing).is_none());
    assert!(fixture.describe(&Subject::Items(Vec::new())).is_none());
  }

  #[test]
  fn the_selection_wins_over_the_focused_row() {
    let focus = Some(RowKey::Parameter("a".into()));
    assert_eq!(
      subject_of(Vec::new(), focus.clone()),
      Subject::Row(RowKey::Parameter("a".into()))
    );
    assert_eq!(
      subject_of(vec![SelectionItem::Body(FIRST)], focus),
      Subject::Items(vec![SelectionItem::Body(FIRST)])
    );
    assert_eq!(subject_of(Vec::new(), None), Subject::Nothing);
    assert_eq!(
      bodies_needed(&Subject::Items(vec![SelectionItem::Body(FIRST)])),
      vec![FIRST]
    );
    assert!(bodies_needed(&Subject::Nothing).is_empty());
  }

  #[test]
  fn a_step_with_an_error_says_so() {
    let mut fixture = Fixture::new("block");
    let mut document = Document::clone(&fixture.snapshot.document);
    let extrude = document.timeline()[1].id;
    document
      .set_step_state(extrude, StepState::Error("no profile".into()))
      .unwrap();
    fixture.snapshot.document = Arc::new(document);
    let step = fixture.describe(&Subject::Row(RowKey::Step(extrude))).unwrap();
    assert_eq!(value(&step, "State"), Some("Error: no profile"));
  }

  #[test]
  fn a_sketch_row_shows_constraints_expressions_and_the_degrees_of_freedom() {
    let fixture = Fixture::new("block");
    let sketch = fixture
      .snapshot
      .document
      .timeline()
      .iter()
      .find(|step| matches!(step.kind, StepKind::Sketch(_)))
      .map(|step| step.id)
      .expect("the demo has a sketch");
    let found = fixture.describe(&Subject::Row(RowKey::Step(sketch))).unwrap();
    assert!(value(&found, "Constraints").is_some_and(|count| count.parse::<usize>().unwrap() > 0));
    assert_eq!(value(&found, "Dimensions with expressions"), Some("2"));
    assert!(value(&found, "Degrees of freedom").is_some());
    assert_eq!(value(&found, "Degrees of freedom"), Some("0"));
    assert_eq!(
      value(&found, "Constraint state"),
      Some("fully constrained"),
      "the demo rectangle is pinned and sized"
    );
  }
}
