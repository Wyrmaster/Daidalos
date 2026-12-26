use super::*;

fn sample() -> Sketch {
  let mut sketch = Sketch::new();
  let a = sketch.add_point(0.0, 0.0).unwrap();
  let b = sketch.add_point(9.0, 1.0).unwrap();
  let line = sketch.add_line(a, b).unwrap();
  let stray = sketch.add_point(5.0, 5.0).unwrap();
  sketch.remove_entity(stray).unwrap();
  sketch
    .add_constraint(Position::Fix {
      point: a,
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  sketch.add_constraint(Dimension::Length { line, value: 10.0 }).unwrap();
  sketch
}

#[test]
fn data_round_trip_keeps_ids_and_gaps() {
  let sketch = sample();
  let data = sketch.to_data();
  let json = serde_json::to_string(&data).unwrap();
  let back: SketchData = serde_json::from_str(&json).unwrap();
  let loaded = Sketch::from_data(&back).unwrap();
  assert_eq!(loaded.to_data(), data);
  assert_eq!(loaded.entity_count(), sketch.entity_count());
  assert_eq!(loaded.constraint_count(), 2);
  assert_eq!(loaded.residuals().len(), sketch.residuals().len());
}

#[test]
fn hostile_data_is_rejected() {
  let mut data = sample().to_data();
  data.params[0] = f64::NAN;
  assert!(Sketch::from_data(&data).is_err());

  let mut data = sample().to_data();
  data.params.truncate(1);
  assert!(Sketch::from_data(&data).is_err());

  let mut data = sample().to_data();
  data.constraints.push(Some(Constraint::Dimension(Dimension::Radius {
    circle: EntityId(0),
    value: 1.0,
  })));
  assert!(Sketch::from_data(&data).is_err());

  let mut data = sample().to_data();
  data.entities[2] = Some(Entity {
    kind: EntityKind::Line {
      a: EntityId(0),
      b: EntityId(99),
    },
    construction: false,
  });
  assert!(Sketch::from_data(&data).is_err());
}

fn rich() -> Sketch {
  let mut sketch = Sketch::new();
  let c = sketch.add_point(0.0, 0.0).unwrap();
  let s = sketch.add_point(5.0, 0.0).unwrap();
  let e = sketch.add_point(0.0, 5.0).unwrap();
  sketch.add_arc(c, s, e).unwrap();
  sketch.add_circle(c, 2.0).unwrap();
  sketch.add_ellipse(c, s, 1.0).unwrap();
  sketch.add_line(s, e).unwrap();
  sketch.add_spline(SplineKind::Fit, &[c, s, e], 2).unwrap();
  sketch
}

fn entity_index(data: &SketchData, wanted: fn(&EntityKind) -> bool) -> usize {
  data
    .entities
    .iter()
    .position(|entity| entity.as_ref().is_some_and(|e| wanted(&e.kind)))
    .unwrap()
}

#[test]
fn a_rich_sketch_round_trips() {
  let data = rich().to_data();
  assert_eq!(Sketch::from_data(&data).unwrap().to_data(), data);
}

fn without_error(data: &SketchData) -> bool {
  Sketch::from_data(data).is_ok()
}

#[test]
fn splines_need_a_valid_degree_and_enough_points() {
  let base = rich().to_data();
  let spline = entity_index(&base, |k| matches!(k, EntityKind::Spline { .. }));
  for degree in [0, 8] {
    let mut data = base.clone();
    if let Some(Entity {
      kind: EntityKind::Spline { degree: d, .. },
      ..
    }) = &mut data.entities[spline]
    {
      *d = degree;
    }
    assert!(!without_error(&data), "degree {degree}");
  }
  let mut data = base.clone();
  if let Some(Entity {
    kind: EntityKind::Spline { kind, points, degree },
    ..
  }) = &mut data.entities[spline]
  {
    *kind = SplineKind::Control;
    *degree = 3;
    points.truncate(3);
  }
  assert!(!without_error(&data), "too few control points");
}

#[test]
fn radii_must_be_positive() {
  let base = rich().to_data();
  for wanted in [
    (|k: &EntityKind| matches!(k, EntityKind::Circle { .. })) as fn(&EntityKind) -> bool,
    |k: &EntityKind| matches!(k, EntityKind::Ellipse { .. }),
    |k: &EntityKind| matches!(k, EntityKind::Arc { .. }),
  ] {
    let index = entity_index(&base, wanted);
    let slot = match base.entities[index].as_ref().unwrap().kind {
      EntityKind::Circle { radius, .. } | EntityKind::Arc { radius, .. } => radius,
      EntityKind::Ellipse { minor, .. } => minor,
      _ => unreachable!(),
    };
    for value in [0.0, -1.0] {
      let mut data = base.clone();
      data.params[slot] = value;
      assert!(!without_error(&data), "radius {value}");
    }
  }
}

#[test]
fn lines_slots_and_arcs_follow_the_editing_api() {
  let base = rich().to_data();
  let line = entity_index(&base, |k| matches!(k, EntityKind::Line { .. }));
  let mut data = base.clone();
  if let Some(Entity {
    kind: EntityKind::Line { a, b },
    ..
  }) = &mut data.entities[line]
  {
    *b = *a;
  }
  assert!(!without_error(&data), "line from a point to itself");

  let mut data = base.clone();
  let slots: Vec<usize> = data
    .entities
    .iter()
    .flatten()
    .filter_map(|e| match e.kind {
      EntityKind::Point { x } => Some(x),
      _ => None,
    })
    .collect();
  for entity in data.entities.iter_mut().flatten() {
    if entity.kind == (EntityKind::Point { x: slots[1] }) {
      entity.kind = EntityKind::Point { x: slots[0] };
    }
  }
  assert!(!without_error(&data), "two points on the same slots");

  let mut data = base.clone();
  let tied = data
    .constraints
    .iter()
    .position(|c| matches!(c, Some(Constraint::Position(Position::ArcEnds { .. }))))
    .unwrap();
  data.constraints[tied] = None;
  assert!(!without_error(&data), "an arc without its ends constraint");
}

#[test]
fn hostile_coordinates_are_refused_without_panic() {
  for value in [1e300, -1e300, 1.5e9, f64::MAX] {
    let mut data = rich().to_data();
    data.params[0] = value;
    data.params[1] = -value;
    assert!(Sketch::from_data(&data).is_err());
  }
  let mut data = rich().to_data();
  data.params[0] = 1e9;
  assert!(Sketch::from_data(&data).is_ok());
}

#[test]
fn the_profile_finder_survives_extreme_coordinates() {
  let mut sketch = Sketch::new();
  let a = sketch.add_point(0.0, 0.0).unwrap();
  let b = sketch.add_point(1e300, 0.0).unwrap();
  let c = sketch.add_point(0.0, -1e300).unwrap();
  sketch.add_line(a, b).unwrap();
  sketch.add_line(b, c).unwrap();
  sketch.add_line(c, a).unwrap();
  let _ = sketch.profiles(&ProfileOptions::default());
}

#[test]
fn an_enormous_spline_degree_is_refused_without_overflow() {
  let base = rich().to_data();
  let spline = entity_index(&base, |k| matches!(k, EntityKind::Spline { .. }));
  for spline_kind in [SplineKind::Fit, SplineKind::Control] {
    let mut data = base.clone();
    if let Some(Entity {
      kind: EntityKind::Spline { kind, degree, .. },
      ..
    }) = &mut data.entities[spline]
    {
      *kind = spline_kind;
      *degree = usize::MAX;
    }
    assert!(Sketch::from_data(&data).is_err());
  }
}
