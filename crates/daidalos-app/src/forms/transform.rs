//! The Move/Copy and Scale dialogs (AC-4.9). Move: bodies, a translation (x, y, z), an optional rotation about an axis
//! (done first, then the translation) and "copy", which leaves the original and makes a new body per copied body (the body
//! records are added and removed with the step, like the operation of an extrusion). Scale: bodies and a uniform factor
//! about a fixed point (body centre, coordinate origin, face centre, point or vertex), with one factor or one per axis.

use daidalos_kernel::{Kernel, MAX_SIZE};
use daidalos_model::document::{
  BodyKind, Document, Expression, MoveStep, RotationSpec, ScaleCentre, ScaleStep, StepId, StepKind, unique_bodies,
};
use daidalos_model::rebuild::Model;
use glam::Vec3;

use super::candidates;
use super::construct::load_point;
use super::editor::StepEditor;
use super::expr::{ExprKind, ExprStatus, check_expression};
use super::field::{FieldDesc, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::{Bounds, HandleContext, axis_line, centre_of, nearest_on, to_vec};
use super::handles::HandleSpec;
use super::helpers::{
  axis_in, bodies_in, choice_field, expression_field, expression_of, flag_field, optional_refs_field,
  point_expressions, point_in, ref_field,
};
use super::operation;
use crate::session::{EditError, EditResult};
use crate::tools::overlay::{Anchor, OverlayItem, Stroke};

pub const BODIES: &str = "bodies";
pub const X: &str = "x";
pub const Y: &str = "y";
pub const Z: &str = "z";
pub const ROTATE: &str = "rotate";
pub const AXIS: &str = "axis";
pub const ANGLE: &str = "angle";
pub const COPY: &str = "copy";
pub const FACTOR: &str = "factor";
pub const ABOUT: &str = "about";
pub const CENTRE_FACE: &str = "centre-face";
pub const CENTRE_POINT: &str = "centre-point";
pub const UNIFORM: &str = "uniform";
pub const FACTOR_X: &str = "factor-x";
pub const FACTOR_Y: &str = "factor-y";
pub const FACTOR_Z: &str = "factor-z";

/// The factors that make sense: a thousandth up to a thousand times.
const MIN_FACTOR: f64 = 1e-3;
const MAX_FACTOR: f64 = 1e3;

pub struct MoveEditor;
pub struct ScaleEditor;

fn bodies_field() -> FieldDesc {
  optional_refs_field(BODIES, "Bodies", "Solid and imported mesh bodies", RefKind::Body)
}

fn all_bodies(document: &Document, kind: RefKind) -> Vec<(String, RefValue)> {
  match kind {
    RefKind::Body => candidates::all_bodies(document),
    _ => Vec::new(),
  }
}

impl StepEditor for MoveEditor {
  fn title(&self) -> &'static str {
    "Move"
  }

  fn icon(&self) -> &'static str {
    "daidalos-move-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let distance = |id, label| expression_field(id, label, "", ExprKind::Length, Some((-MAX_SIZE, MAX_SIZE)));
    vec![
      bodies_field(),
      distance(X, "Move X"),
      distance(Y, "Move Y"),
      distance(Z, "Move Z"),
      flag_field(ROTATE, "Rotate", "Turn about an axis before the move"),
      super::helpers::ref_field(AXIS, "Axis", "The axis to turn about", RefKind::Axis, false),
      expression_field(ANGLE, "Angle", "", ExprKind::Angle, Some((-1e4, 1e4))),
      flag_field(COPY, "Copy", "Leave the original and make a new body"),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(BODIES, FieldValue::Refs(Vec::new()));
    for field in [X, Y, Z] {
      values.set(field, FieldValue::Text("0 mm".to_string()));
    }
    values.set(ROTATE, FieldValue::Bool(false));
    values.set(AXIS, FieldValue::Refs(Vec::new()));
    values.set(ANGLE, FieldValue::Text("90 deg".to_string()));
    values.set(COPY, FieldValue::Bool(false));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Move(step) = kind else {
      return Err("This step is not a move.".to_string());
    };
    let mut values = self.defaults(document);
    values.set(
      BODIES,
      FieldValue::Refs(step.bodies.iter().copied().map(RefValue::Body).collect()),
    );
    for (field, expression) in [X, Y, Z].into_iter().zip(&step.translation) {
      values.set(field, FieldValue::Text(expression.as_str().to_string()));
    }
    if let Some(rotation) = &step.rotation {
      values.set(ROTATE, FieldValue::Bool(true));
      values.set(AXIS, FieldValue::Refs(vec![RefValue::Axis(rotation.axis.clone())]));
      values.set(ANGLE, FieldValue::Text(rotation.angle.as_str().to_string()));
    }
    values.set(COPY, FieldValue::Bool(step.copy));
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    !matches!(field, AXIS | ANGLE) || values.flag(ROTATE)
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Axis => candidates::axes(document),
      other => all_bodies(document, other),
    }
  }

  fn hint(&self, field: &str, values: &FormValues, _: &Document) -> Option<String> {
    (field == COPY).then(|| {
      if values.flag(COPY) {
        "The original stays where it is; every copied body gets a body of its own"
      } else {
        "The bodies move; nothing is added"
      }
      .to_string()
    })
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let bodies = bodies_in(values, BODIES);
    if bodies.is_empty() {
      return Err(FormProblem::on(BODIES, "Select the bodies to move."));
    }
    let rotation = if values.flag(ROTATE) {
      let axis = axis_in(values, AXIS).ok_or_else(|| FormProblem::on(AXIS, "Select the axis to turn about."))?;
      Some(RotationSpec {
        axis,
        angle: expression_of(values, ANGLE)?,
      })
    } else {
      None
    };
    Ok(StepKind::Move(MoveStep {
      bodies,
      translation: [
        expression_of(values, X)?,
        expression_of(values, Y)?,
        expression_of(values, Z)?,
      ],
      rotation,
      copy: values.flag(COPY),
    }))
  }

  /// Three arrows (X, Y, Z), each driving only its own field, and a ring about the chosen axis for the angle, all at the
  /// centre of the bodies as they were (AC-26.3, AC-26.7).
  fn handles(&self, values: &FormValues, document: &Document, context: &HandleContext) -> Vec<HandleSpec> {
    let Some(centre) = context.centre(&bodies_in(values, BODIES)) else {
      return Vec::new();
    };
    let mut specs: Vec<HandleSpec> = [(X, Vec3::X), (Y, Vec3::Y), (Z, Vec3::Z)]
      .into_iter()
      .map(|(field, direction)| HandleSpec::arrow(field, field, (centre, direction), 1.0))
      .collect();
    let axis = axis_in(values, AXIS).and_then(|axis| axis_line(document, &axis, context.latest()));
    if let (true, Some(line)) = (values.flag(ROTATE), axis) {
      specs.push(HandleSpec::ring(ANGLE, ANGLE, (nearest_on(&line, centre), line.1), 1.0));
    }
    specs
  }

  /// A copy makes one body record per copied body, in the order of the bodies.
  fn add(&self, document: &mut Document, kind: StepKind) -> EditResult<StepId> {
    let copies = copies_of(&kind);
    let id = document.add_step(None, kind).map_err(EditError::from)?;
    add_copies(document, id, copies)?;
    Ok(id)
  }

  fn replace(&self, document: &mut Document, id: StepId, kind: StepKind) -> EditResult<()> {
    let copies = copies_of(&kind);
    document
      .edit_step(id, |step| step.kind = kind)
      .map_err(EditError::from)?;
    if document.bodies_created_by(id).len() == copies {
      return Ok(());
    }
    document
      .remove_bodies_created_by(id)
      .map_err(|error| operation::in_use(document, &error))?;
    add_copies(document, id, copies)
  }
}

/// How many bodies the step makes.
fn copies_of(kind: &StepKind) -> usize {
  match kind {
    StepKind::Move(step) if step.copy => unique_bodies(&step.bodies).len(),
    _ => 0,
  }
}

fn add_copies(document: &mut Document, step: StepId, copies: usize) -> EditResult<()> {
  for _ in 0..copies {
    document
      .add_body(None, BodyKind::Solid { created_by: step })
      .map_err(EditError::from)?;
  }
  Ok(())
}

/// The "Scale about" choices, in the order of the choice field.
const ABOUT_NAMES: [&str; 4] = [
  "Body centre",
  "Coordinate origin",
  "Selected face",
  "Selected point or vertex",
];
const ABOUT_BODY_CENTRE: usize = 0;
const ABOUT_ORIGIN: usize = 1;
const ABOUT_FACE: usize = 2;
const ABOUT_POINT: usize = 3;

impl ScaleEditor {
  /// Whether the three factors differ: by value when they all evaluate, else by their text (`2`, `1+1` and `2.0` are
  /// the same factor).
  pub(super) fn factors_differ(values: &FormValues, document: &Document) -> bool {
    let fields = [FACTOR_X, FACTOR_Y, FACTOR_Z];
    let numbers = fields.map(
      |id| match check_expression(values.text(id), ExprKind::Number, document) {
        ExprStatus::Value(value) => Some(value.base),
        _ => None,
      },
    );
    if numbers.iter().all(Option::is_some) {
      return numbers.iter().any(|number| number != &numbers[0]);
    }
    let texts = fields.map(|id| values.text(id).trim().to_string());
    texts.iter().any(|text| *text != texts[0])
  }

  /// The factors of the step: `None` for a uniform scale.
  fn per_axis(values: &FormValues) -> Result<Option<[Expression; 3]>, FormProblem> {
    if values.flag(UNIFORM) {
      return Ok(None);
    }
    Ok(Some([
      expression_of(values, FACTOR_X)?,
      expression_of(values, FACTOR_Y)?,
      expression_of(values, FACTOR_Z)?,
    ]))
  }

  fn centre(values: &FormValues) -> Result<ScaleCentre, FormProblem> {
    match values.choice(ABOUT) {
      ABOUT_ORIGIN => Ok(ScaleCentre::Origin),
      ABOUT_FACE => match values.refs(CENTRE_FACE).first() {
        Some(RefValue::Face(face)) => Ok(ScaleCentre::Face { face: face.clone() }),
        _ => Err(FormProblem::on(CENTRE_FACE, "Select the face to scale about.")),
      },
      ABOUT_POINT => point_in(values, CENTRE_POINT)
        .map(|point| ScaleCentre::Point {
          point: point_expressions(point),
        })
        .ok_or_else(|| FormProblem::on(CENTRE_POINT, "Select the point or vertex to scale about.")),
      _ => Ok(ScaleCentre::BodyCentre),
    }
  }

  /// Where the fixed point is for these bounds of the bodies.
  fn fixed_in(values: &FormValues, bounds: &Bounds) -> Option<Vec3> {
    Some(match values.choice(ABOUT) {
      ABOUT_ORIGIN => Vec3::ZERO,
      ABOUT_FACE => to_vec(face_centre(values)?),
      ABOUT_POINT => to_vec(point_in(values, CENTRE_POINT)?),
      _ => centre_of(bounds),
    })
  }

  /// Where the fixed point is, for the marker in the viewport.
  fn fixed_point(values: &FormValues, preview: Option<&Model>) -> Option<[f32; 3]> {
    let point = match values.choice(ABOUT) {
      ABOUT_ORIGIN => [0.0; 3],
      ABOUT_FACE => face_centre(values)?,
      ABOUT_POINT => point_in(values, CENTRE_POINT)?,
      _ => body_centre(&bodies_in(values, BODIES), preview?)?,
    };
    Some(point.map(|value| value as f32))
  }
}

/// The centre of the picked face, as far as its reference remembers it.
fn face_centre(values: &FormValues) -> Option<[f64; 3]> {
  match values.refs(CENTRE_FACE).first() {
    Some(RefValue::Face(face)) => Some(face.hint.as_ref()?.centroid),
    _ => None,
  }
}

/// The centre of the common bounding box of the bodies in the model of the preview (it does not change by scaling).
fn body_centre(bodies: &[daidalos_model::document::BodyId], model: &Model) -> Option<[f64; 3]> {
  // never wait for the rebuild on the UI thread: without the kernel the marker is left out until the next refresh
  let kernel = Kernel::try_lock()?;
  let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
  for body in bodies {
    let bounds = match (model.body(*body), model.meshes().get(body)) {
      (Some(shape), _) => kernel.bounding_box(shape).ok()?,
      (None, Some(mesh)) => mesh.bounds(),
      (None, None) => return None,
    };
    for axis in 0..3 {
      min[axis] = min[axis].min(bounds.min[axis]);
      max[axis] = max[axis].max(bounds.max[axis]);
    }
  }
  min[0]
    .is_finite()
    .then(|| std::array::from_fn(|axis| (min[axis] + max[axis]) / 2.0))
}

/// The corner of the box that is farthest from `from`.
fn far_corner(bounds: &Bounds, from: Vec3) -> Vec3 {
  Vec3::from_array(std::array::from_fn(|axis| {
    let (low, high) = (bounds.0[axis] as f32, bounds.1[axis] as f32);
    if (high - from[axis]).abs() >= (low - from[axis]).abs() {
      high
    } else {
      low
    }
  }))
}

impl StepEditor for ScaleEditor {
  fn title(&self) -> &'static str {
    "Scale"
  }

  fn icon(&self) -> &'static str {
    "daidalos-scale-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let factor = |id, label, hint| expression_field(id, label, hint, ExprKind::Number, Some((MIN_FACTOR, MAX_FACTOR)));
    vec![
      bodies_field(),
      choice_field(ABOUT, "Scale about", "The point that stays where it is", &ABOUT_NAMES),
      ref_field(
        CENTRE_FACE,
        "Face",
        "The centroid of this face stays where it is",
        RefKind::Face,
        false,
      ),
      ref_field(
        CENTRE_POINT,
        "Point",
        "This point or vertex stays where it is",
        RefKind::Point,
        false,
      ),
      flag_field(UNIFORM, "Uniform", "The same factor in every direction"),
      factor(FACTOR, "Factor", "2 doubles every size"),
      factor(FACTOR_X, "Factor X", "Along the X direction of the model"),
      factor(FACTOR_Y, "Factor Y", "Along the Y direction of the model"),
      factor(FACTOR_Z, "Factor Z", "Along the Z direction of the model"),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(BODIES, FieldValue::Refs(Vec::new()));
    values.set(ABOUT, FieldValue::Choice(ABOUT_BODY_CENTRE));
    values.set(CENTRE_FACE, FieldValue::Refs(Vec::new()));
    values.set(CENTRE_POINT, FieldValue::Refs(Vec::new()));
    values.set(UNIFORM, FieldValue::Bool(true));
    values.set(FACTOR, FieldValue::Text("2".to_string()));
    for field in [FACTOR_X, FACTOR_Y, FACTOR_Z] {
      values.set(field, FieldValue::Text("1".to_string()));
    }
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Scale(step) = kind else {
      return Err("This step is not a scale.".to_string());
    };
    let mut values = self.defaults(document);
    values.set(
      BODIES,
      FieldValue::Refs(step.bodies.iter().copied().map(RefValue::Body).collect()),
    );
    values.set(FACTOR, FieldValue::Text(step.factor.as_str().to_string()));
    if let Some(factors) = &step.factors {
      values.set(UNIFORM, FieldValue::Bool(false));
      for (field, factor) in [FACTOR_X, FACTOR_Y, FACTOR_Z].into_iter().zip(factors) {
        values.set(field, FieldValue::Text(factor.as_str().to_string()));
      }
    }
    match &step.centre {
      ScaleCentre::Origin => values.set(ABOUT, FieldValue::Choice(ABOUT_ORIGIN)),
      ScaleCentre::BodyCentre => {}
      ScaleCentre::Face { face } => {
        values.set(ABOUT, FieldValue::Choice(ABOUT_FACE));
        values.set(CENTRE_FACE, FieldValue::Refs(vec![RefValue::Face(face.clone())]));
      }
      ScaleCentre::Point { point } => {
        values.set(ABOUT, FieldValue::Choice(ABOUT_POINT));
        values.set(CENTRE_POINT, FieldValue::Refs(vec![load_point(point, document)?]));
      }
    }
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    match field {
      CENTRE_FACE => values.choice(ABOUT) == ABOUT_FACE,
      CENTRE_POINT => values.choice(ABOUT) == ABOUT_POINT,
      FACTOR => values.flag(UNIFORM),
      FACTOR_X | FACTOR_Y | FACTOR_Z => !values.flag(UNIFORM),
      _ => true,
    }
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Point => candidates::origin_point(),
      other => all_bodies(document, other),
    }
  }

  fn hint(&self, field: &str, values: &FormValues, document: &Document) -> Option<String> {
    let differ = Self::factors_differ(values, document);
    (field == UNIFORM && !values.flag(UNIFORM) && differ).then(|| {
      "Different factors turn curved faces into approximated surfaces (a circle becomes an ellipse)".to_string()
    })
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let bodies = bodies_in(values, BODIES);
    if bodies.is_empty() {
      return Err(FormProblem::on(BODIES, "Select the bodies to scale."));
    }
    let factors = Self::per_axis(values)?;
    let factor = if factors.is_some() {
      Expression::new("1").expect("1 is a short expression")
    } else {
      expression_of(values, FACTOR)?
    };
    Ok(StepKind::Scale(ScaleStep {
      bodies,
      factor,
      centre: Self::centre(values)?,
      factors,
    }))
  }

  /// Arrows from the fixed point drive the factor: one towards the far corner of the bodies for a uniform scale, three along
  /// the axes otherwise. Factor 1 is where the far corner (or side) is now (AC-26.4).
  fn handles(&self, values: &FormValues, _: &Document, context: &HandleContext) -> Vec<HandleSpec> {
    let Some(bounds) = context.bounds(&bodies_in(values, BODIES)) else {
      return Vec::new();
    };
    let Some(fixed) = Self::fixed_in(values, &bounds) else {
      return Vec::new();
    };
    // The corner of the box farthest from the fixed point: the reference does not collapse when the fixed point is a
    // corner or the origin.
    let reach = far_corner(&bounds, fixed) - fixed;
    if values.flag(UNIFORM) {
      let length = reach.length();
      let (direction, reference) = if length > 1e-6 {
        (reach / length, f64::from(length))
      } else {
        (Vec3::ONE.normalize(), 1.0)
      };
      return vec![HandleSpec::factor(FACTOR, FACTOR, (fixed, direction), reference)];
    }
    [(FACTOR_X, Vec3::X), (FACTOR_Y, Vec3::Y), (FACTOR_Z, Vec3::Z)]
      .into_iter()
      .map(|(field, axis)| {
        let along = reach.dot(axis);
        let reference = if along.abs() > 1e-6 { along } else { 1.0 };
        HandleSpec::factor(field, field, (fixed, axis), f64::from(reference))
      })
      .collect()
  }

  fn overlay_with(&self, values: &FormValues, _: &Document, preview: Option<(&Model, StepId)>) -> Vec<OverlayItem> {
    let Some(at) = Self::fixed_point(values, preview.map(|(model, _)| model)) else {
      return Vec::new();
    };
    vec![
      OverlayItem::Point {
        at: Anchor::World(Vec3::from(at)),
        stroke: Stroke::Construction,
      },
      OverlayItem::Label {
        at: Anchor::World(Vec3::from(at)),
        text: "Fixed point".to_string(),
        stroke: Stroke::Construction,
      },
    ]
  }
}
