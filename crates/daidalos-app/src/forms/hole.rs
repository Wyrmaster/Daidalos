//! The Hole dialog (AC-4.5): where (a point on a face given as offsets from its middle, or the points and circle centres of a
//! sketch that lies on a face: one hole per point), the type (simple, counterbore, countersink) with the fields of that type, the
//! diameter and the depth (a distance or through all).
//!
//! The payload holds the face and the centres in the plane of the face, measured from the centroid of the face along its x
//! direction and its y direction (the sketch on a face has the same frame, so a sketch's coordinates are the centres).

use std::f64::consts::PI;

use daidalos_model::document::{Document, FaceRef, HoleDepth, HoleKind, HoleStep, PlaneRef, StepKind};
use daidalos_sketch::Sketch;

use super::candidates::{self, drill_points};
use super::editor::StepEditor;
use super::expr::ExprKind;
use super::field::{FieldDesc, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::{HandleContext, face_anchor};
use super::handles::HandleSpec;
use super::helpers::{choice_field, expression_field, expression_of, length_expression, ref_field};
use daidalos_kernel::MAX_SIZE;

pub const POSITION: &str = "position";
pub const FACE: &str = "face";
pub const CENTER_X: &str = "center_x";
pub const CENTER_Y: &str = "center_y";
pub const SKETCH: &str = "sketch";
pub const DIAMETER: &str = "diameter";
pub const TYPE: &str = "type";
pub const HEAD_DIAMETER: &str = "head_diameter";
pub const HEAD_DEPTH: &str = "head_depth";
pub const ANGLE: &str = "angle";
pub const DEPTH_MODE: &str = "depth_mode";
pub const DEPTH: &str = "depth";

const POSITIONS: [&str; 2] = ["On a face", "At the points of a sketch"];
const ON_FACE: usize = 0;
const TYPES: [&str; 3] = ["Simple", "Counterbore", "Countersink"];
const SIMPLE: usize = 0;
const COUNTERBORE: usize = 1;
const COUNTERSINK: usize = 2;
const DEPTHS: [&str; 2] = ["Distance", "Through all"];
const THROUGH: usize = 1;

/// The countersink angle that is allowed (radians): a sliver or a flat disc is no countersink.
const MIN_ANGLE: f64 = 0.0175;
const MAX_ANGLE: f64 = PI - 0.0175;
const MIN_LENGTH: f64 = 1e-3;

pub struct HoleEditor;

fn face_in(values: &FormValues) -> Option<FaceRef> {
  match values.refs(FACE).first() {
    Some(RefValue::Face(face)) => Some(face.clone()),
    _ => None,
  }
}

fn sketch_in(values: &FormValues) -> Option<daidalos_model::document::StepId> {
  match values.refs(SKETCH).first() {
    Some(RefValue::Sketch(step)) => Some(*step),
    _ => None,
  }
}

/// The face a sketch lies on, and the points of the sketch where holes go.
fn sketch_holes(
  document: &Document,
  step: daidalos_model::document::StepId,
) -> Result<(FaceRef, Vec<(f64, f64)>), String> {
  let Some(found) = document.step(step) else {
    return Err("The sketch does not exist any more.".to_string());
  };
  let StepKind::Sketch(data) = &found.kind else {
    return Err("That is not a sketch.".to_string());
  };
  let PlaneRef::Face { face } = &data.plane else {
    return Err("The sketch has to lie on a face of the body.".to_string());
  };
  let sketch = Sketch::from_data(&data.sketch).map_err(|error| error.to_string())?;
  let points = drill_points(&sketch);
  if points.is_empty() {
    return Err("The sketch has no points or circles to put holes at.".to_string());
  }
  Ok((face.clone(), points))
}

impl HoleEditor {
  fn head(values: &FormValues) -> Result<HoleKind, FormProblem> {
    Ok(match values.choice(TYPE) {
      COUNTERBORE => HoleKind::Counterbore {
        head_diameter: expression_of(values, HEAD_DIAMETER)?,
        head_depth: expression_of(values, HEAD_DEPTH)?,
      },
      COUNTERSINK => HoleKind::Countersink {
        head_diameter: expression_of(values, HEAD_DIAMETER)?,
        angle: expression_of(values, ANGLE)?,
      },
      _ => HoleKind::Simple,
    })
  }

  fn depth(values: &FormValues) -> Result<HoleDepth, FormProblem> {
    if values.choice(DEPTH_MODE) == THROUGH {
      return Ok(HoleDepth::Through);
    }
    Ok(HoleDepth::Distance {
      depth: expression_of(values, DEPTH)?,
    })
  }

  /// The face and the centres the position fields describe.
  fn place(
    values: &FormValues,
    document: &Document,
  ) -> Result<(FaceRef, Vec<[daidalos_model::document::Expression; 2]>), FormProblem> {
    if values.choice(POSITION) == ON_FACE {
      let face = face_in(values).ok_or_else(|| FormProblem::on(FACE, "Select the face to drill into."))?;
      let centre = [expression_of(values, CENTER_X)?, expression_of(values, CENTER_Y)?];
      return Ok((face, vec![centre]));
    }
    let step =
      sketch_in(values).ok_or_else(|| FormProblem::on(SKETCH, "Select the sketch with the hole positions."))?;
    let (face, points) = sketch_holes(document, step).map_err(|message| FormProblem::on(SKETCH, message))?;
    let centres = points
      .into_iter()
      .map(|(x, y)| [length_expression(x), length_expression(y)])
      .collect();
    Ok((face, centres))
  }
}

impl StepEditor for HoleEditor {
  fn title(&self) -> &'static str {
    "Hole"
  }

  fn icon(&self) -> &'static str {
    "daidalos-hole-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let length = |id, label, hint| expression_field(id, label, hint, ExprKind::Length, Some((MIN_LENGTH, MAX_SIZE)));
    vec![
      choice_field(POSITION, "Position", "", &POSITIONS),
      ref_field(FACE, "Face", "The face the hole starts on", RefKind::Face, false),
      expression_field(
        CENTER_X,
        "Offset X",
        "From the middle of the face along its x direction",
        ExprKind::Length,
        Some((-MAX_SIZE, MAX_SIZE)),
      ),
      expression_field(
        CENTER_Y,
        "Offset Y",
        "From the middle of the face along its y direction",
        ExprKind::Length,
        Some((-MAX_SIZE, MAX_SIZE)),
      ),
      ref_field(
        SKETCH,
        "Sketch",
        "A sketch on the face: every point and every circle centre gets a hole",
        RefKind::Sketch,
        false,
      ),
      length(DIAMETER, "Diameter", "The diameter of the hole"),
      choice_field(TYPE, "Type", "", &TYPES),
      length(
        HEAD_DIAMETER,
        "Head diameter",
        "The diameter of the counterbore or the countersink at the surface",
      ),
      length(HEAD_DEPTH, "Head depth", "How deep the counterbore goes"),
      expression_field(
        ANGLE,
        "Countersink angle",
        "The full angle of the cone",
        ExprKind::Angle,
        Some((MIN_ANGLE, MAX_ANGLE)),
      ),
      choice_field(DEPTH_MODE, "Depth", "", &DEPTHS),
      length(DEPTH, "Depth distance", "From the surface of the face"),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(POSITION, FieldValue::Choice(ON_FACE));
    values.set(FACE, FieldValue::Refs(Vec::new()));
    values.set(CENTER_X, FieldValue::Text("0 mm".to_string()));
    values.set(CENTER_Y, FieldValue::Text("0 mm".to_string()));
    values.set(SKETCH, FieldValue::Refs(Vec::new()));
    values.set(DIAMETER, FieldValue::Text("5 mm".to_string()));
    values.set(TYPE, FieldValue::Choice(SIMPLE));
    values.set(HEAD_DIAMETER, FieldValue::Text("9 mm".to_string()));
    values.set(HEAD_DEPTH, FieldValue::Text("3 mm".to_string()));
    values.set(ANGLE, FieldValue::Text("90 deg".to_string()));
    values.set(DEPTH_MODE, FieldValue::Choice(0));
    values.set(DEPTH, FieldValue::Text("10 mm".to_string()));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Hole(step) = kind else {
      return Err("This step is not a hole.".to_string());
    };
    // The dialog edits one position; the positions of a sketch are copied into the step as numbers.
    let [centre] = step.centers.as_slice() else {
      return Err(
        "This hole step has several positions: delete it and make the holes again to change them.".to_string(),
      );
    };
    let mut values = self.defaults(document);
    values.set(FACE, FieldValue::Refs(vec![RefValue::Face(step.face.clone())]));
    values.set(CENTER_X, FieldValue::Text(centre[0].as_str().to_string()));
    values.set(CENTER_Y, FieldValue::Text(centre[1].as_str().to_string()));
    values.set(DIAMETER, FieldValue::Text(step.diameter.as_str().to_string()));
    match &step.head {
      HoleKind::Simple => {}
      HoleKind::Counterbore {
        head_diameter,
        head_depth,
      } => {
        values.set(TYPE, FieldValue::Choice(COUNTERBORE));
        values.set(HEAD_DIAMETER, FieldValue::Text(head_diameter.as_str().to_string()));
        values.set(HEAD_DEPTH, FieldValue::Text(head_depth.as_str().to_string()));
      }
      HoleKind::Countersink { head_diameter, angle } => {
        values.set(TYPE, FieldValue::Choice(COUNTERSINK));
        values.set(HEAD_DIAMETER, FieldValue::Text(head_diameter.as_str().to_string()));
        values.set(ANGLE, FieldValue::Text(angle.as_str().to_string()));
      }
    }
    match &step.depth {
      HoleDepth::Through => values.set(DEPTH_MODE, FieldValue::Choice(THROUGH)),
      HoleDepth::Distance { depth } => values.set(DEPTH, FieldValue::Text(depth.as_str().to_string())),
    }
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    let on_face = values.choice(POSITION) == ON_FACE;
    match field {
      FACE | CENTER_X | CENTER_Y => on_face,
      SKETCH => !on_face,
      HEAD_DIAMETER => values.choice(TYPE) != SIMPLE,
      HEAD_DEPTH => values.choice(TYPE) == COUNTERBORE,
      ANGLE => values.choice(TYPE) == COUNTERSINK,
      DEPTH => values.choice(DEPTH_MODE) != THROUGH,
      _ => true,
    }
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Sketch => candidates::sketches(document),
      _ => Vec::new(),
    }
  }

  fn hint(&self, field: &str, values: &FormValues, document: &Document) -> Option<String> {
    if field != SKETCH {
      return None;
    }
    let step = sketch_in(values)?;
    Some(match sketch_holes(document, step) {
      Ok((_, points)) => format!(
        "{} hole{} at the points of the sketch",
        points.len(),
        if points.len() == 1 { "" } else { "s" }
      ),
      Err(message) => message,
    })
  }

  fn validate(&self, values: &FormValues, document: &Document) -> Vec<FormProblem> {
    if values.choice(POSITION) == ON_FACE {
      return Vec::new();
    }
    let Some(step) = sketch_in(values) else {
      return Vec::new();
    };
    sketch_holes(document, step)
      .err()
      .map(|message| FormProblem::on(SKETCH, message))
      .into_iter()
      .collect()
  }

  /// One arrow into the body from the middle of the face drives the depth (AC-26.4). The offsets of the hole are not
  /// followed: the arrow stands at the middle of the face.
  fn handles(&self, values: &FormValues, document: &Document, _: &HandleContext) -> Vec<HandleSpec> {
    if values.choice(DEPTH_MODE) == THROUGH {
      return Vec::new();
    }
    let face = match values.choice(POSITION) {
      ON_FACE => face_in(values),
      _ => sketch_in(values).and_then(|step| sketch_holes(document, step).ok().map(|(face, _)| face)),
    };
    match face.as_ref().and_then(face_anchor) {
      Some((at, normal)) if normal != glam::Vec3::ZERO => vec![HandleSpec::arrow(DEPTH, DEPTH, (at, -normal), 1.0)],
      _ => Vec::new(),
    }
  }

  fn build(&self, values: &FormValues, document: &Document) -> Result<StepKind, FormProblem> {
    let (face, centers) = Self::place(values, document)?;
    let Some(body) = face.body else {
      return Err(FormProblem::on(FACE, "The face does not say which body it belongs to."));
    };
    Ok(StepKind::Hole(HoleStep {
      body,
      face,
      centers,
      diameter: expression_of(values, DIAMETER)?,
      head: Self::head(values)?,
      depth: Self::depth(values)?,
    }))
  }
}
