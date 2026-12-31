//! The Ellipse tool: centre, the end of the major axis, then the minor radius. Typed numbers: the major radius (and
//! its angle with Tab), then the minor radius.

use super::{Ctx, DrawResult, Drawing, Failure, Input, MIN_LENGTH, Outcome, clear_typing, degrees, mm, typed_key};
use crate::forms::expr::ExprKind;
use crate::sketching::geom::{Pt, add, angle_of, distance, ellipse_ring, perp, scale, sub, unit};
use crate::sketching::numeric::{Field, NumericInput};
use crate::sketching::snap::{Snapped, realize};
use crate::tools::overlay::{FieldBox, OverlayItem};

pub const ID: &str = "ellipse";

const MAJOR: [Field; 2] = [
  Field {
    label: "Major radius",
    kind: ExprKind::Length,
  },
  Field {
    label: "Angle",
    kind: ExprKind::Angle,
  },
];
const MINOR: [Field; 1] = [Field {
  label: "Minor radius",
  kind: ExprKind::Length,
}];

pub struct Ellipse {
  center: Option<Snapped>,
  major: Option<Pt>,
  /// What the end of the major axis snapped to (free when its length or angle was typed).
  major_bind: Option<Snapped>,
  pointer: Option<Snapped>,
  raw: Pt,
  numeric: NumericInput,
}

impl Default for Ellipse {
  fn default() -> Self {
    Self {
      center: None,
      major: None,
      major_bind: None,
      pointer: None,
      raw: (0.0, 0.0),
      numeric: NumericInput::new(&MAJOR),
    }
  }
}

impl Ellipse {
  /// The end of the major axis for the pointer, or typed.
  fn major_end(&self, ctx: &Ctx) -> Option<Pt> {
    let center = self.center.as_ref()?.point;
    let pointed = ctx.snap(self.raw, Some(center)).point;
    let d = sub(pointed, center);
    let length = self
      .numeric
      .value(0, ctx.document)
      .map_or_else(|| d.0.hypot(d.1), f64::abs);
    let angle = self.numeric.value(1, ctx.document).unwrap_or_else(|| d.1.atan2(d.0));
    Some(add(center, scale((angle.cos(), angle.sin()), length)))
  }

  fn minor(&self, ctx: &Ctx) -> Option<f64> {
    let (center, major) = (self.center.as_ref()?.point, self.major?);
    if let Some(typed) = self.numeric.value(0, ctx.document) {
      return Some(typed.abs());
    }
    let pointed = ctx.snap(self.raw, Some(center)).point;
    let (d, normal) = (sub(pointed, center), perp(unit(sub(major, center))));
    Some((d.0 * normal.0 + d.1 * normal.1).abs())
  }

  fn place(&mut self, ctx: &mut Ctx) -> DrawResult {
    let (Some(center), Some(major), Some(minor)) = (self.center.clone(), self.major, self.minor(ctx)) else {
      return Ok(Outcome::Ignored);
    };
    if minor < MIN_LENGTH {
      return Err(Failure::new("The ellipse needs a minor radius."));
    }
    let c = realize(ctx.sketch, &center)?;
    let m = match &self.major_bind {
      Some(bind) => realize(ctx.sketch, bind)?,
      None => ctx.sketch.add_point(major.0, major.1)?,
    };
    let ellipse = ctx.sketch.add_ellipse(c, m, minor)?;
    ctx.finish(ellipse)?;
    self.reset();
    Ok(Outcome::Committed)
  }

  fn set_major(&mut self, ctx: &Ctx) -> Result<(), Failure> {
    let (center, end) = (self.center.as_ref().map(|c| c.point), self.major_end(ctx));
    let (Some(center), Some(end)) = (center, end) else {
      return Ok(());
    };
    if distance(center, end) < MIN_LENGTH {
      return Err(Failure::new("The major axis needs a length."));
    }
    self.major_bind = (!self.numeric.is_typing()).then(|| ctx.snap(self.raw, Some(center)));
    self.major = Some(end);
    self.numeric = NumericInput::new(&MINOR);
    Ok(())
  }
}

impl Ellipse {
  fn pointed(&mut self, input: Input, p: Pt, ctx: &mut Ctx) -> DrawResult {
    self.raw = p;
    if matches!(input, Input::Move(_)) {
      self.pointer = Some(ctx.snap(p, self.center.as_ref().map(|s| s.point)));
      return Ok(Outcome::Handled);
    }
    if self.center.is_none() {
      self.center = Some(ctx.snap(p, None));
      return Ok(Outcome::Handled);
    }
    self.advance(ctx)
  }

  fn control(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Accept if self.center.is_some() => {
        if self.numeric.has_error(ctx.document) {
          return Err(Failure::new("The number cannot be evaluated."));
        }
        self.advance(ctx)
      }
      Input::Back if clear_typing(&mut self.numeric) => Ok(Outcome::Handled),
      Input::Back | Input::Finish if self.is_busy() => {
        self.reset();
        Ok(Outcome::Handled)
      }
      Input::Key(key) if self.is_busy() => Ok(typed_key(&mut self.numeric, key)),
      _ => Ok(Outcome::Ignored),
    }
  }
}

impl Drawing for Ellipse {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    match (self.center.is_some(), self.major.is_some()) {
      (false, _) => "Click the center of the ellipse.".into(),
      (true, false) => "Click the end of the major axis, or type its length (Tab: angle).".into(),
      (true, true) => "Click to set the minor radius, or type it.".into(),
    }
  }

  fn is_busy(&self) -> bool {
    self.center.is_some()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) | Input::Click(p) => self.pointed(input, p, ctx),
      _ => self.control(input, ctx),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let Some(center) = self.center.as_ref() else {
      return Vec::new();
    };
    match (self.major, self.minor(ctx)) {
      (Some(major), Some(minor)) => vec![
        ctx.band(&ellipse_ring(center.point, major, minor)),
        ctx.mark(center.point),
      ],
      _ => self
        .major_end(ctx)
        .map(|end| vec![ctx.band(&[center.point, end]), ctx.mark(center.point)])
        .unwrap_or_default(),
    }
  }

  fn readout(&self, ctx: &Ctx) -> Option<Vec<FieldBox>> {
    let center = self.center.as_ref()?.point;
    if self.major.is_some() {
      return Some(self.numeric.boxes(&[mm(self.minor(ctx)?)], ctx.document));
    }
    let end = self.major_end(ctx)?;
    let live = [mm(distance(center, end)), degrees(angle_of(center, end))];
    Some(self.numeric.boxes(&live, ctx.document))
  }

  fn pointer(&self) -> Option<&Snapped> {
    self.pointer.as_ref()
  }

  fn reset(&mut self) {
    self.center = None;
    self.major = None;
    self.major_bind = None;
    self.numeric = NumericInput::new(&MAJOR);
  }
}

impl Ellipse {
  fn advance(&mut self, ctx: &mut Ctx) -> DrawResult {
    if self.major.is_none() {
      self.set_major(ctx)?;
      return Ok(Outcome::Handled);
    }
    self.place(ctx)
  }
}
