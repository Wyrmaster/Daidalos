//! One small sketch per constraint kind, built so that the constraint holds exactly.

use std::f64::consts::{FRAC_PI_4, PI};

use super::support::{circle, line, points};
use crate::{Dimension, Orientation, Position, Sketch};

type Case = (&'static str, Sketch);

/// A sketch with `a` and `b` as the first two entities' constraint targets, built by `build`.
fn with(build: impl FnOnce(&mut Sketch)) -> Sketch {
  let mut sketch = Sketch::new();
  build(&mut sketch);
  sketch
}

fn coincident_cases() -> Vec<Case> {
  vec![
    (
      "coincident points",
      with(|s| {
        let p = points(s, &[(1.0, 2.0), (1.0, 2.0)]);
        s.add_constraint(Position::Coincident { a: p[0], b: p[1] }).unwrap();
      }),
    ),
    (
      "point on line",
      with(|s| {
        let l = line(s, (0.0, 0.0), (4.0, 2.0));
        let p = points(s, &[(2.0, 1.0)])[0];
        s.add_constraint(Position::Coincident { a: p, b: l }).unwrap();
      }),
    ),
    (
      "point on circle",
      with(|s| {
        let c = circle(s, (1.0, 1.0), 2.0);
        let p = points(s, &[(3.0, 1.0)])[0];
        s.add_constraint(Position::Coincident { a: c, b: p }).unwrap();
      }),
    ),
    (
      "concentric",
      with(|s| {
        let a = circle(s, (1.0, 1.0), 2.0);
        let center = points(s, &[(1.0, 1.0), (3.0, 1.0), (1.0, 3.0)]);
        let b = s.add_arc(center[0], center[1], center[2]).unwrap();
        s.add_constraint(Position::Concentric { a, b }).unwrap();
      }),
    ),
    (
      "point on arc circle",
      with(|s| {
        let p = points(s, &[(0.0, 0.0), (2.0, 0.0), (0.0, 2.0), (2f64.sqrt(), 2f64.sqrt())]);
        let arc = s.add_arc(p[0], p[1], p[2]).unwrap();
        s.add_constraint(Position::Coincident { a: p[3], b: arc }).unwrap();
      }),
    ),
    (
      "concentric with a point",
      with(|s| {
        let a = circle(s, (1.0, 1.0), 2.0);
        let p = points(s, &[(1.0, 1.0)])[0];
        s.add_constraint(Position::Concentric { a: p, b: a }).unwrap();
      }),
    ),
    (
      "midpoint",
      with(|s| {
        let l = line(s, (0.0, 0.0), (4.0, 2.0));
        let p = points(s, &[(2.0, 1.0)])[0];
        s.add_constraint(Position::Midpoint { point: p, line: l }).unwrap();
      }),
    ),
    (
      "symmetric",
      with(|s| {
        let axis = line(s, (0.0, 0.0), (2.0, 2.0));
        let p = points(s, &[(1.0, 0.0), (0.0, 1.0)]);
        s.add_constraint(Position::Symmetric { a: p[0], b: p[1], axis })
          .unwrap();
      }),
    ),
    (
      "fix",
      with(|s| {
        let p = points(s, &[(3.0, 4.0)])[0];
        s.add_constraint(Position::Fix {
          point: p,
          x: 3.0,
          y: 4.0,
        })
        .unwrap();
      }),
    ),
    (
      "arc ends",
      with(|s| {
        let p = points(s, &[(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)]);
        s.add_arc(p[0], p[1], p[2]).unwrap();
      }),
    ),
  ]
}

fn orientation_cases() -> Vec<Case> {
  vec![
    (
      "horizontal line",
      with(|s| {
        let l = line(s, (0.0, 1.0), (5.0, 1.0));
        s.add_constraint(Orientation::Horizontal { a: l, b: None }).unwrap();
      }),
    ),
    (
      "vertical points",
      with(|s| {
        let p = points(s, &[(2.0, 0.0), (2.0, 7.0)]);
        s.add_constraint(Orientation::Vertical { a: p[0], b: Some(p[1]) })
          .unwrap();
      }),
    ),
    (
      "parallel",
      with(|s| {
        let a = line(s, (0.0, 0.0), (4.0, 2.0));
        let b = line(s, (0.0, 1.0), (2.0, 2.0));
        s.add_constraint(Orientation::Parallel { a, b }).unwrap();
      }),
    ),
    (
      "perpendicular",
      with(|s| {
        let a = line(s, (0.0, 0.0), (4.0, 2.0));
        let b = line(s, (1.0, 0.0), (0.0, 2.0));
        s.add_constraint(Orientation::Perpendicular { a, b }).unwrap();
      }),
    ),
    (
      "tangent line circle",
      with(|s| {
        let l = line(s, (-3.0, 0.0), (3.0, 0.0));
        let c = circle(s, (1.0, 2.0), 2.0);
        s.add_constraint(Orientation::Tangent { a: l, b: c }).unwrap();
      }),
    ),
    (
      "tangent line arc",
      with(|s| {
        let l = line(s, (-3.0, 0.0), (5.0, 0.0));
        let p = points(s, &[(1.0, 2.0), (3.0, 2.0), (1.0, 4.0)]);
        let arc = s.add_arc(p[0], p[1], p[2]).unwrap();
        s.add_constraint(Orientation::Tangent { a: arc, b: l }).unwrap();
      }),
    ),
    (
      "tangent circles outside",
      with(|s| {
        let a = circle(s, (0.0, 0.0), 1.0);
        let b = circle(s, (3.0, 0.0), 2.0);
        s.add_constraint(Orientation::Tangent { a, b }).unwrap();
      }),
    ),
    (
      "tangent circles inside",
      with(|s| {
        let a = circle(s, (0.0, 0.0), 3.0);
        let b = circle(s, (1.0, 0.0), 2.0);
        s.add_constraint(Orientation::Tangent { a, b }).unwrap();
      }),
    ),
    (
      "equal lines",
      with(|s| {
        let a = line(s, (0.0, 0.0), (3.0, 4.0));
        let b = line(s, (1.0, 1.0), (6.0, 1.0));
        s.add_constraint(Orientation::Equal { a, b }).unwrap();
      }),
    ),
    (
      "equal circles",
      with(|s| {
        let a = circle(s, (0.0, 0.0), 2.0);
        let b = circle(s, (5.0, 0.0), 2.0);
        s.add_constraint(Orientation::Equal { a, b }).unwrap();
      }),
    ),
  ]
}

fn dimension_cases() -> Vec<Case> {
  vec![
    (
      "length",
      with(|s| {
        let l = line(s, (0.0, 0.0), (3.0, 4.0));
        s.add_constraint(Dimension::Length { line: l, value: 5.0 }).unwrap();
      }),
    ),
    (
      "distance of points",
      with(|s| {
        let p = points(s, &[(0.0, 0.0), (6.0, 8.0)]);
        s.add_constraint(Dimension::Distance {
          a: p[0],
          b: p[1],
          value: 10.0,
        })
        .unwrap();
      }),
    ),
    (
      "distance zero to line",
      with(|s| {
        let l = line(s, (0.0, 0.0), (4.0, 2.0));
        let p = points(s, &[(2.0, 1.0)])[0];
        s.add_constraint(Dimension::Distance { a: p, b: l, value: 0.0 })
          .unwrap();
      }),
    ),
    (
      "distance to line",
      with(|s| {
        let l = line(s, (0.0, 0.0), (4.0, 0.0));
        let p = points(s, &[(1.0, 3.0)])[0];
        s.add_constraint(Dimension::Distance { a: p, b: l, value: 3.0 })
          .unwrap();
      }),
    ),
    (
      "radius",
      with(|s| {
        let c = circle(s, (0.0, 0.0), 2.0);
        s.add_constraint(Dimension::Radius { circle: c, value: 2.0 }).unwrap();
      }),
    ),
    (
      "diameter",
      with(|s| {
        let c = circle(s, (0.0, 0.0), 2.0);
        s.add_constraint(Dimension::Diameter { circle: c, value: 4.0 }).unwrap();
      }),
    ),
    (
      "angle",
      with(|s| {
        let a = line(s, (0.0, 0.0), (1.0, 0.0));
        let b = line(s, (0.0, 0.0), (1.0, 1.0));
        s.add_constraint(Dimension::Angle { a, b, value: FRAC_PI_4 }).unwrap();
      }),
    ),
    (
      "angle modulo a turn",
      with(|s| {
        let a = line(s, (0.0, 0.0), (1.0, 0.0));
        let b = line(s, (0.0, 0.0), (-1.0, 0.0));
        s.add_constraint(Dimension::Angle { a, b, value: -PI }).unwrap();
      }),
    ),
  ]
}

/// Every constraint kind with a geometry that satisfies it.
pub(super) fn all_cases() -> Vec<Case> {
  let mut cases = coincident_cases();
  cases.extend(orientation_cases());
  cases.extend(dimension_cases());
  cases
}
