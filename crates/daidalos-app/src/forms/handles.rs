//! On-canvas handles of a dialog (FR-26): what an editor declares (`HandleSpec`), how the dialog's field text becomes a
//! handle's value and back (pure), and `FormHandles`, the `HandleHost` that gives the viewport the handles of a form.
//! A drag only ever writes a plain number: a field that holds a parameter or a formula locks its handle.

use std::rc::Rc;

use daidalos_model::document::Document;
use daidalos_model::expr::{NodeKind, parse};
use glam::Vec3;

use super::expr::{ExprKind, ExprStatus, check_expression, shown};
use super::session::FormSession;
use crate::viewport::handle_core::HandleHost;
use crate::viewport::handles::{HandleId, HandleModel, HandleShape, HandleUnit, snap};

/// Why a handle cannot be dragged.
pub const LOCKED_BY_FORMULA: &str =
  "This value is a parameter or a formula. Change it in the field; a handle only sets plain numbers.";

/// A handle the editor puts on the viewport for one of its fields.
#[derive(Clone, Debug, PartialEq)]
pub struct HandleSpec {
  /// Names the handle within the dialog.
  pub id: HandleId,
  /// The expression field the handle drives.
  pub field: &'static str,
  /// What the field holds (a length or an angle).
  pub kind: ExprKind,
  /// Where the handle sits.
  pub shape: HandleShape,
  /// World value = field value (mm or radians) times `factor`: negative when the dialog flips the direction, one half
  /// when the field is the whole extent and the handle sits at half of it.
  pub factor: f64,
}

impl HandleSpec {
  /// An arrow along `direction` from `origin` that drives a length field.
  pub fn arrow(id: HandleId, field: &'static str, (origin, direction): (Vec3, Vec3), factor: f64) -> Self {
    Self {
      id,
      field,
      kind: ExprKind::Length,
      shape: HandleShape::Arrow {
        origin,
        direction: direction.normalize_or_zero(),
      },
      factor,
    }
  }

  /// A ring about `axis` through `center` that drives an angle field.
  pub fn ring(id: HandleId, field: &'static str, (center, axis): (Vec3, Vec3), factor: f64) -> Self {
    Self {
      id,
      field,
      kind: ExprKind::Angle,
      shape: HandleShape::Ring {
        center,
        axis: axis.normalize_or_zero(),
      },
      factor,
    }
  }

  /// A factor field (Scale): the arrow shows `factor * reference` from its origin, so the drag sets the factor. The
  /// reference is the length the factor 1 stands for (the body's extent from the fixed point along the line).
  pub fn factor(id: HandleId, field: &'static str, (origin, direction): (Vec3, Vec3), reference: f64) -> Self {
    Self {
      kind: ExprKind::Number,
      ..Self::arrow(id, field, (origin, direction), reference)
    }
  }

  fn unit(&self) -> HandleUnit {
    match self.kind {
      ExprKind::Angle => HandleUnit::Angle,
      _ => HandleUnit::Length,
    }
  }
}

/// Whether the text is one plain number, optionally negative and with a unit (`12`, `-3.5 mm`, `30 deg`), and so something
/// a drag may overwrite. A parameter name, a sum or a function call is not.
pub fn is_plain_number(text: &str) -> bool {
  parse(text).is_ok_and(|node| match node.kind {
    NodeKind::Number(_) => true,
    NodeKind::Negate(inner) => matches!(inner.kind, NodeKind::Number(_)),
    _ => false,
  })
}

/// The handle for a spec and the field text, or `None` while the text has no value (empty or wrong: there is nothing to
/// place). A formula gives a handle at its value that is locked.
pub fn model_of(spec: &HandleSpec, text: &str, document: &Document) -> Option<HandleModel> {
  let ExprStatus::Value(value) = check_expression(text, spec.kind, document) else {
    return None;
  };
  Some(HandleModel {
    id: spec.id,
    shape: spec.shape,
    unit: spec.unit(),
    value: value.base * spec.factor,
    locked: (!is_plain_number(text)).then(|| LOCKED_BY_FORMULA.to_string()),
  })
}

/// The text a drag writes for a handle value: the field's number in its unit (`12.5 mm`, `45 deg`); `None` when the handle
/// has no scale or the value is not a number.
/// The value is clamped to the field's `range` (base units) after the snapping, so a drag through zero stays at the nearest
/// value the field accepts instead of writing one the preview rejects.
pub fn text_for(spec: &HandleSpec, world: f64, range: Option<(f64, f64)>) -> Option<String> {
  (spec.factor != 0.0 && world.is_finite()).then(|| {
    let base = world / spec.factor;
    // A factor goes in hundredths; the grid of a length means nothing for it.
    let base = if spec.kind == ExprKind::Number {
      snap(base, 0.01)
    } else {
      base
    };
    shown(spec.kind, range.map_or(base, |(low, high)| base.clamp(low, high)))
  })
}

/// The handles of a form for the viewport.
pub struct FormHandles {
  form: Rc<FormSession>,
}

impl FormHandles {
  pub fn host(form: &Rc<FormSession>) -> Rc<dyn HandleHost> {
    Rc::new(Self { form: Rc::clone(form) })
  }
}

impl HandleHost for FormHandles {
  fn handles(&self) -> Vec<HandleModel> {
    self.form.handle_models()
  }

  fn set_value(&self, id: HandleId, value: f64) {
    self.form.set_handle_value(id, value);
  }

  fn field_text(&self, id: HandleId) -> Option<String> {
    self.form.handle_field_text(id)
  }

  fn restore_text(&self, id: HandleId, text: &str) {
    self.form.restore_handle_text(id, text);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn spec(factor: f64) -> HandleSpec {
    HandleSpec::arrow("distance", "distance", (Vec3::ZERO, Vec3::Z), factor)
  }

  #[test]
  fn only_a_plain_number_is_a_plain_number() {
    for text in ["12", "12.5 mm", "-3", "-3.5 mm", " 30 deg ", "1 in", "0", "(12)"] {
      assert!(is_plain_number(text), "{text}");
    }
    for text in [
      "width",
      "width / 2",
      "10 + 5",
      "-width",
      "sqrt(4)",
      "2 * 3",
      "",
      "12 mm mm",
    ] {
      assert!(!is_plain_number(text), "{text}");
    }
  }

  #[test]
  fn odd_spellings_of_numbers_are_judged_as_the_parser_reads_them() {
    for text in ["1e3", ".5", "+5", "-0", "5 mm", "5mm"] {
      assert!(is_plain_number(text), "{text}");
    }
    // A parameter that is named like a unit is a name, not a number.
    for text in ["mm", "m", "in", "deg"] {
      assert!(!is_plain_number(text), "{text}");
    }
  }

  #[test]
  fn a_plain_field_gives_a_free_handle_and_a_formula_a_locked_one() {
    let document = Document::new();
    let free = model_of(&spec(1.0), "12.5 mm", &document).unwrap();
    assert_eq!((free.value, free.locked), (12.5, None));
    let flipped = model_of(&spec(-0.5), "10", &document).unwrap();
    assert_eq!(flipped.value, -5.0, "flipped and symmetric: minus half of the distance");
    let formula = model_of(&spec(1.0), "2 * 6", &document).unwrap();
    assert_eq!(formula.value, 12.0);
    assert_eq!(formula.locked.as_deref(), Some(LOCKED_BY_FORMULA));
  }

  #[test]
  fn a_field_without_a_value_has_no_handle() {
    let document = Document::new();
    assert!(model_of(&spec(1.0), "", &document).is_none());
    assert!(model_of(&spec(1.0), "1 +", &document).is_none());
    assert!(model_of(&spec(1.0), "nosuchparameter", &document).is_none());
  }

  #[test]
  fn the_text_a_drag_writes_is_the_field_value_in_its_unit() {
    assert_eq!(text_for(&spec(1.0), 12.5, None).as_deref(), Some("12.5 mm"));
    assert_eq!(text_for(&spec(-0.5), 5.0, None).as_deref(), Some("-10 mm"));
    assert_eq!(text_for(&spec(1.0), 0.0, None).as_deref(), Some("0 mm"));
    assert_eq!(
      text_for(&spec(1.0), -3.0, Some((0.001, 100.0))).as_deref(),
      Some("0.001 mm")
    );
    assert_eq!(
      text_for(&spec(1.0), 300.0, Some((0.001, 100.0))).as_deref(),
      Some("100 mm")
    );
    assert_eq!(
      text_for(&spec(1.0), -3.0, Some((-100.0, 100.0))).as_deref(),
      Some("-3 mm")
    );
    assert_eq!(text_for(&spec(0.0), 5.0, None), None);
    assert_eq!(text_for(&spec(1.0), f64::NAN, None), None);
    let ring = HandleSpec::ring("angle", "angle", (Vec3::ZERO, Vec3::Z), 1.0);
    assert_eq!(
      text_for(&ring, std::f64::consts::FRAC_PI_2, None).as_deref(),
      Some("90 deg")
    );
    assert_eq!(ring.unit(), HandleUnit::Angle);
  }
}
