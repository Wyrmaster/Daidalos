//! The pieces profiles are made of: segments of lines and arcs in a direction.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::geometry::{Pt, add, cross, on_circle, scaled, sub, unit};

/// A line segment from `p` to `q`, or a counter-clockwise arc from the angle `a0` over `sweep` radians (a full circle
/// has a sweep of 2 pi).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Geo {
  Line { p: Pt, q: Pt },
  Arc { c: Pt, r: f64, a0: f64, sweep: f64 },
}

impl Geo {
  pub(super) fn start(&self) -> Pt {
    match *self {
      Self::Line { p, .. } => p,
      Self::Arc { c, r, a0, .. } => on_circle(c, r, a0),
    }
  }

  pub(super) fn end(&self) -> Pt {
    match *self {
      Self::Line { q, .. } => q,
      Self::Arc { c, r, a0, sweep } => on_circle(c, r, a0 + sweep),
    }
  }

  pub(super) fn midpoint(&self) -> Pt {
    match *self {
      Self::Line { p, q } => scaled(add(p, q), 0.5),
      Self::Arc { c, r, a0, sweep } => on_circle(c, r, a0 + sweep / 2.0),
    }
  }

  /// `true` for a closed circle (a sweep of a full turn).
  pub(super) fn is_loop(&self) -> bool {
    matches!(self, Self::Arc { sweep, .. } if *sweep >= TAU - 1e-9)
  }

  /// The signed area of the closed shape `0.5 * integral(x dy - y dx)` along the segment in its own direction.
  pub(super) fn area_term(&self) -> f64 {
    match *self {
      Self::Line { p, q } => cross(p, q) / 2.0,
      Self::Arc { c, r, a0, sweep } => {
        let a1 = a0 + sweep;
        0.5 * (r * r * sweep + r * (c.0 * (a1.sin() - a0.sin()) - c.1 * (a1.cos() - a0.cos())))
      }
    }
  }

  /// The unit direction and signed curvature (positive: turning left) of the segment as it leaves its start
  /// (`forward`) or its end (travelled backwards).
  pub(super) fn leaving(&self, forward: bool) -> (Pt, f64) {
    match *self {
      Self::Line { p, q } => {
        let direction = unit(sub(q, p));
        (if forward { direction } else { scaled(direction, -1.0) }, 0.0)
      }
      Self::Arc { r, a0, sweep, .. } => {
        if forward {
          ((-a0.sin(), a0.cos()), 1.0 / r)
        } else {
          let a1 = a0 + sweep;
          ((a1.sin(), -a1.cos()), -1.0 / r)
        }
      }
    }
  }
}

/// A segment travelled forwards or backwards.
#[derive(Debug, Clone, Copy)]
pub(super) struct Seg {
  pub geo: Geo,
  pub forward: bool,
}

impl Seg {
  pub(super) fn start(&self) -> Pt {
    if self.forward { self.geo.start() } else { self.geo.end() }
  }

  pub(super) fn end(&self) -> Pt {
    if self.forward { self.geo.end() } else { self.geo.start() }
  }

  pub(super) fn area(&self) -> f64 {
    let area = self.geo.area_term();
    if self.forward { area } else { -area }
  }

  /// The crossings of the segment with the horizontal ray from `p` to the right: +1 for every crossing upwards, -1
  /// for every crossing downwards (the winding number of a closed walk is the sum).
  pub(super) fn crossings(&self, p: Pt) -> i32 {
    match self.geo {
      Geo::Line { .. } => line_crossing(self.start(), self.end(), p),
      Geo::Arc { c, r, a0, sweep } => {
        let (from, signed) = if self.forward {
          (a0, sweep)
        } else {
          (a0 + sweep, -sweep)
        };
        monotone_parts(from, signed)
          .into_iter()
          .map(|(first, last)| arc_crossing(c, r, (first, last), p))
          .sum()
      }
    }
  }
}

fn line_crossing(start: Pt, end: Pt, p: Pt) -> i32 {
  if (start.1 <= p.1) == (end.1 <= p.1) {
    return 0;
  }
  let x = start.0 + (p.1 - start.1) * (end.0 - start.0) / (end.1 - start.1);
  if x <= p.0 {
    return 0;
  }
  if end.1 > start.1 { 1 } else { -1 }
}

/// Splits an arc (start angle, signed sweep) at the points where it stops rising or falling.
fn monotone_parts(from: f64, signed: f64) -> Vec<(f64, f64)> {
  let to = from + signed;
  let (low, high) = (from.min(to), from.max(to));
  let mut cuts = vec![low];
  let mut k = ((low - FRAC_PI_2) / PI).ceil();
  loop {
    let angle = FRAC_PI_2 + k * PI;
    if angle >= high - 1e-12 {
      break;
    }
    if angle > low + 1e-12 {
      cuts.push(angle);
    }
    k += 1.0;
  }
  cuts.push(high);
  if signed < 0.0 {
    cuts.reverse();
  }
  cuts.windows(2).map(|pair| (pair[0], pair[1])).collect()
}

fn arc_crossing(c: Pt, r: f64, angles: (f64, f64), p: Pt) -> i32 {
  let (start, end) = (on_circle(c, r, angles.0), on_circle(c, r, angles.1));
  if (start.1 <= p.1) == (end.1 <= p.1) {
    return 0;
  }
  let side = ((angles.0 + angles.1) / 2.0).cos().signum();
  let height = p.1 - c.1;
  let x = c.0 + side * (r * r - height * height).max(0.0).sqrt();
  if x <= p.0 {
    return 0;
  }
  if end.1 > start.1 { 1 } else { -1 }
}
