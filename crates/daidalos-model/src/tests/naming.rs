//! T-15: stable references to faces and edges, with real kernel shapes.

use daidalos_kernel::{HoleDepth, HoleKind, HoleParams, Kernel, Shape};

use crate::document::{EdgeRef, FaceRef, GeometryHint, GeometryKind, StepId, from_json, to_json};
use crate::naming::{BodyTopology, NamingError};

const STEP: StepId = StepId(2);

fn cuboid(kernel: &Kernel, x: f64, y: f64, z: f64) -> Shape {
  kernel.make_box(x, y, z).unwrap()
}

/// Index of the planar face with this normal.
fn face_facing(topology: &BodyTopology, normal: [f64; 3]) -> usize {
  topology
    .faces()
    .unwrap()
    .iter()
    .position(|hint| hint.normal.is_some_and(|n| n == normal))
    .unwrap()
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
  (0..3).all(|axis| (a[axis] - b[axis]).abs() < 1e-6)
}

fn face_at(topology: &BodyTopology, centroid: [f64; 3]) -> Option<usize> {
  topology
    .faces()
    .unwrap()
    .iter()
    .position(|hint| near(hint.centroid, centroid))
}

#[test]
fn a_reference_finds_its_face_again_in_the_same_shape() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 20.0, 30.0);
  let topology = BodyTopology::new(&kernel, &shape);
  for index in 0..6 {
    let reference = topology.face_ref(STEP, None, index).unwrap();
    assert_eq!(reference.key, format!("f{index}"));
    assert_eq!(topology.resolve_face(&reference).unwrap(), index);
  }
  for index in 0..12 {
    let reference = topology.edge_ref(STEP, None, index).unwrap();
    assert_eq!(topology.resolve_edge(&reference).unwrap(), index);
  }
}

#[test]
fn the_signature_describes_kind_size_and_direction() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 20.0, 30.0);
  let topology = BodyTopology::new(&kernel, &shape);
  let top = topology
    .face_ref(STEP, None, face_facing(&topology, [0.0, 0.0, 1.0]))
    .unwrap();
  let hint = top.hint.unwrap();
  assert_eq!(hint.kind, Some(GeometryKind::Plane));
  assert!((hint.measure - 200.0).abs() < 1e-9);
  assert!(near(hint.centroid, [5.0, 10.0, 30.0]));
  let edges = topology.edges().unwrap();
  assert!(
    edges
      .iter()
      .all(|edge| edge.kind == Some(GeometryKind::Line) && edge.normal.is_some())
  );
  let mut lengths: Vec<f64> = edges.iter().map(|edge| edge.measure).collect();
  lengths.sort_by(f64::total_cmp);
  assert_eq!(
    lengths,
    [10.0; 4]
      .iter()
      .chain(&[20.0; 4])
      .chain(&[30.0; 4])
      .copied()
      .collect::<Vec<_>>()
  );
}

#[test]
fn a_reference_survives_a_resized_box() {
  let kernel = Kernel::lock();
  let small = cuboid(&kernel, 10.0, 10.0, 10.0);
  let reference = {
    let topology = BodyTopology::new(&kernel, &small);
    let index = face_facing(&topology, [1.0, 0.0, 0.0]);
    (topology.face_ref(STEP, None, index).unwrap(), index)
  };
  let big = cuboid(&kernel, 25.0, 40.0, 70.0);
  let topology = BodyTopology::new(&kernel, &big);
  assert_eq!(
    topology.resolve_face(&reference.0).unwrap(),
    face_facing(&topology, [1.0, 0.0, 0.0])
  );
  assert_eq!(
    reference.1,
    face_facing(&topology, [1.0, 0.0, 0.0]),
    "the key is still right"
  );
}

#[test]
fn an_edge_reference_survives_a_resized_box() {
  let kernel = Kernel::lock();
  let small = cuboid(&kernel, 10.0, 10.0, 10.0);
  let reference = {
    let topology = BodyTopology::new(&kernel, &small);
    let index = topology
      .edges()
      .unwrap()
      .iter()
      .position(|edge| near(edge.centroid, [10.0, 0.0, 5.0]))
      .unwrap();
    topology.edge_ref(STEP, None, index).unwrap()
  };
  let tall = cuboid(&kernel, 10.0, 10.0, 40.0);
  let topology = BodyTopology::new(&kernel, &tall);
  let found = topology.resolve_edge(&reference).unwrap();
  assert!(near(topology.edges().unwrap()[found].centroid, [10.0, 0.0, 20.0]));
}

/// A box with a hole drilled in the top: its faces are numbered differently from the plain box.
fn drilled(kernel: &Kernel) -> Shape {
  let plate = cuboid(kernel, 20.0, 20.0, 10.0);
  let params = HoleParams {
    position: [10.0, 10.0, 10.0],
    direction: [0.0, 0.0, -1.0],
    diameter: 4.0,
    kind: HoleKind::Simple,
    depth: HoleDepth::Distance(5.0),
  };
  kernel.hole(&plate, &params).unwrap()
}

#[test]
fn references_survive_an_earlier_feature_that_renumbers_the_faces() {
  let kernel = Kernel::lock();
  let plain = cuboid(&kernel, 20.0, 20.0, 10.0);
  let with_hole = drilled(&kernel);
  let before = BodyTopology::new(&kernel, &plain);
  let after = BodyTopology::new(&kernel, &with_hole);
  let mut renumbered = 0;
  for index in 0..6 {
    let reference = before.face_ref(STEP, None, index).unwrap();
    let centroid = reference.hint.as_ref().unwrap().centroid;
    // The top face got a hole, so its area and centroid changed slightly; every other face is untouched.
    let Some(expected) = face_at(&after, centroid).filter(|_| centroid[2] != 10.0) else {
      continue;
    };
    renumbered += usize::from(expected != index);
    assert_eq!(after.resolve_face(&reference).unwrap(), expected, "face {index}");
  }
  assert!(
    renumbered > 0,
    "the hole must renumber some face, or the test proves nothing"
  );
}

#[test]
fn an_edge_survives_an_earlier_feature_that_renumbers_the_edges() {
  let kernel = Kernel::lock();
  let plain = cuboid(&kernel, 20.0, 20.0, 10.0);
  let with_hole = drilled(&kernel);
  let before = BodyTopology::new(&kernel, &plain);
  let after = BodyTopology::new(&kernel, &with_hole);
  let index = before
    .edges()
    .unwrap()
    .iter()
    .position(|edge| near(edge.centroid, [10.0, 0.0, 0.0]))
    .unwrap();
  let reference = before.edge_ref(STEP, None, index).unwrap();
  let found = after.resolve_edge(&reference).unwrap();
  assert!(near(after.edges().unwrap()[found].centroid, [10.0, 0.0, 0.0]));
}

#[test]
fn a_face_that_is_gone_is_reported_with_step_kind_and_signature() {
  let kernel = Kernel::lock();
  let cube = cuboid(&kernel, 10.0, 10.0, 10.0);
  let reference = {
    let topology = BodyTopology::new(&kernel, &cube);
    topology
      .face_ref(STEP, None, face_facing(&topology, [1.0, 0.0, 0.0]))
      .unwrap()
  };
  let cylinder = kernel.make_cylinder(5.0, 10.0).unwrap();
  let topology = BodyTopology::new(&kernel, &cylinder);
  let error = topology.resolve_face(&reference).unwrap_err();
  assert!(
    matches!(error, NamingError::Missing { step, .. } if step == STEP),
    "{error:?}"
  );
  let text = error.to_string();
  assert!(
    text.contains("a face") && text.contains("step 2") && text.contains("plane face"),
    "{text}"
  );
  assert!(
    text.contains("area 100") && text.contains("centroid (10, 5, 5)"),
    "{text}"
  );
}

#[test]
fn two_equally_good_matches_are_refused() {
  let kernel = Kernel::lock();
  let left = cuboid(&kernel, 10.0, 10.0, 10.0);
  let right = kernel.move_shape(&left, [20.0, 0.0, 0.0], None).unwrap();
  let both = kernel.combine(&left, &right, daidalos_kernel::BooleanOp::Join).unwrap();
  let topology = BodyTopology::new(&kernel, &both);
  // The top faces sit at x = 5 and x = 25; the reference was made halfway between them, and its key points nowhere.
  let reference = FaceRef {
    step: STEP,
    key: "f999".into(),
    body: None,
    hint: Some(GeometryHint {
      centroid: [15.0, 5.0, 10.0],
      measure: 100.0,
      normal: Some([0.0, 0.0, 1.0]),
      kind: Some(GeometryKind::Plane),
    }),
  };
  let error = topology.resolve_face(&reference).unwrap_err();
  assert!(
    matches!(error, NamingError::Ambiguous { candidates: 2, .. }),
    "{error:?}"
  );
  assert!(error.to_string().contains("ambiguous"));
}

#[test]
fn a_key_that_points_at_the_best_of_equals_wins_the_tie() {
  let kernel = Kernel::lock();
  let left = cuboid(&kernel, 10.0, 10.0, 10.0);
  let right = kernel.move_shape(&left, [20.0, 0.0, 0.0], None).unwrap();
  let both = kernel.combine(&left, &right, daidalos_kernel::BooleanOp::Join).unwrap();
  let topology = BodyTopology::new(&kernel, &both);
  let index = face_at(&topology, [25.0, 5.0, 10.0]).unwrap();
  let reference = topology.face_ref(STEP, None, index).unwrap();
  assert_eq!(topology.resolve_face(&reference).unwrap(), index);
}

fn garbage_face(key: &str, hint: Option<GeometryHint>) -> FaceRef {
  FaceRef {
    step: STEP,
    key: key.into(),
    body: None,
    hint,
  }
}

fn hint(centroid: [f64; 3], measure: f64, normal: Option<[f64; 3]>) -> GeometryHint {
  GeometryHint {
    centroid,
    measure,
    normal,
    kind: Some(GeometryKind::Plane),
  }
}

#[test]
fn hostile_references_never_panic() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let topology = BodyTopology::new(&kernel, &shape);
  let long = "f".repeat(100_000);
  let keys = [
    "",
    "f",
    "e1",
    "x1",
    "f-1",
    "f+1",
    "f 1",
    "f1 ",
    "f１",
    "f99999999999999999999999",
    "ff",
    &long,
    "f1\0",
    "F1",
  ];
  let good = hint([5.0, 5.0, 10.0], 100.0, Some([0.0, 0.0, 1.0]));
  for key in keys {
    let result = topology.resolve_face(&garbage_face(key, Some(good.clone())));
    assert!(matches!(result, Err(NamingError::BadKey { .. })), "{key:?}: {result:?}");
  }
  let bad_numbers = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
  for value in bad_numbers {
    for hint in [
      hint([value, 0.0, 0.0], 1.0, None),
      hint([0.0; 3], value, None),
      hint([0.0; 3], 1.0, Some([value, 0.0, 0.0])),
      hint([0.0; 3], -1.0, None),
    ] {
      let error = topology.resolve_face(&garbage_face("f1", Some(hint))).unwrap_err();
      assert!(matches!(error, NamingError::BadSignature { .. }), "{error:?}");
    }
  }
  // A key without any signature is taken as it is when it is in range, and refused when it is not.
  assert_eq!(topology.resolve_face(&garbage_face("f3", None)).unwrap(), 3);
  assert!(matches!(
    topology.resolve_face(&garbage_face("f600", None)),
    Err(NamingError::Missing { .. })
  ));
  let edge = EdgeRef {
    step: STEP,
    key: "f1".into(),
    body: None,
    hint: None,
  };
  assert!(matches!(topology.resolve_edge(&edge), Err(NamingError::BadKey { .. })));
}

#[test]
fn pseudo_random_signatures_never_panic_and_never_resolve_out_of_range() {
  let kernel = Kernel::lock();
  let shape = drilled(&kernel);
  let topology = BodyTopology::new(&kernel, &shape);
  let count = topology.faces().unwrap().len();
  let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
  let mut next = move || {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    (seed % 2001) as f64 / 10.0 - 100.0
  };
  for round in 0..400 {
    let normal = (round % 3 != 0).then(|| [next(), next(), next()]);
    let hint = hint([next(), next(), next()], next().abs(), normal);
    let reference = garbage_face(&format!("f{}", round % 40), Some(hint));
    if let Ok(index) = topology.resolve_face(&reference) {
      assert!(index < count);
    }
  }
}

#[test]
fn the_new_fields_keep_format_version_one_readable() {
  // A face reference as T-12 wrote it: no body, a hint without a kind.
  let old = r#"{"step":2,"key":"f3","hint":{"centroid":[1.0,2.0,3.0],"measure":4.0}}"#;
  let reference: FaceRef = serde_json::from_str(old).unwrap();
  assert_eq!(reference.body, None);
  assert_eq!(reference.hint.as_ref().unwrap().kind, None);
  assert_eq!(serde_json::to_string(&reference).unwrap(), old);
  let bare: EdgeRef = serde_json::from_str(r#"{"step":2,"key":"e0"}"#).unwrap();
  assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"step":2,"key":"e0"}"#);
  // A whole document with references round-trips.
  let document = super::support::every_kind_document();
  assert_eq!(from_json(&to_json(&document).unwrap()).unwrap(), document);
  assert_eq!(crate::document::FORMAT_VERSION, 1);
}

/// An L: a base of the given length with a block of 20 x 20 x 10 on top of its first half.
fn ell(kernel: &Kernel, length: f64) -> Shape {
  let base = cuboid(kernel, length, 20.0, 10.0);
  let block = kernel
    .move_shape(&cuboid(kernel, 20.0, 20.0, 10.0), [0.0, 0.0, 10.0], None)
    .unwrap();
  kernel.combine(&base, &block, daidalos_kernel::BooleanOp::Join).unwrap()
}

#[test]
fn a_stale_key_pointing_at_the_other_twin_face_is_dropped_when_another_candidate_is_clearly_better() {
  let kernel = Kernel::lock();
  let old = ell(&kernel, 40.0);
  let reference = {
    let topology = BodyTopology::new(&kernel, &old);
    topology
      .face_ref(STEP, None, face_at(&topology, [40.0, 10.0, 5.0]).unwrap())
      .unwrap()
  };
  let new = ell(&kernel, 50.0);
  let topology = BodyTopology::new(&kernel, &new);
  let wanted = face_at(&topology, [50.0, 10.0, 5.0]).unwrap();
  let other = face_at(&topology, [20.0, 10.0, 15.0]).unwrap();
  assert_ne!(wanted, other);
  let stale = FaceRef {
    key: format!("f{other}"),
    ..reference
  };
  assert_eq!(topology.resolve_face(&stale).unwrap(), wanted);
}

#[test]
fn a_key_at_the_wrong_twin_of_a_symmetric_pair_is_ambiguous() {
  let kernel = Kernel::lock();
  let left = cuboid(&kernel, 10.0, 10.0, 10.0);
  let right = kernel.move_shape(&left, [20.0, 0.0, 0.0], None).unwrap();
  let both = kernel.combine(&left, &right, daidalos_kernel::BooleanOp::Join).unwrap();
  let topology = BodyTopology::new(&kernel, &both);
  let twin = face_at(&topology, [25.0, 5.0, 10.0]).unwrap();
  let reference = FaceRef {
    step: STEP,
    key: format!("f{twin}"),
    body: None,
    hint: Some(hint([15.0, 5.0, 10.0], 100.0, Some([0.0, 0.0, 1.0]))),
  };
  let error = topology.resolve_face(&reference).unwrap_err();
  assert!(
    matches!(error, NamingError::Ambiguous { candidates: 2, .. }),
    "{error:?}"
  );
}

#[test]
fn a_stored_normal_must_be_a_unit_vector() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let topology = BodyTopology::new(&kernel, &shape);
  for normal in [[1e6, 0.0, 0.0], [0.0; 3], [0.5, 0.0, 0.0]] {
    let reference = garbage_face("f1", Some(hint([10.0, 5.0, 5.0], 100.0, Some(normal))));
    assert!(
      matches!(topology.resolve_face(&reference), Err(NamingError::BadSignature { .. })),
      "{normal:?}"
    );
  }
}

#[test]
fn the_exact_rule_refuses_anything_but_an_unchanged_signature() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let topology = BodyTopology::new(&kernel, &shape);
  let mut reference = topology.face_ref(STEP, None, 2).unwrap();
  assert_eq!(topology.resolve_face_exact(&reference).unwrap(), 2);
  reference.key = "f5".into();
  assert_eq!(
    topology.resolve_face_exact(&reference).unwrap(),
    2,
    "found by geometry even with a wrong key"
  );
  reference.hint.as_mut().unwrap().measure *= 1.5;
  assert!(topology.resolve_face_exact(&reference).is_err());
  assert!(
    topology.resolve_face(&reference).is_ok(),
    "the guessing rule still finds it"
  );
}

// ----- references for the viewport's selection (face_ref_for / edge_ref_for) -----

mod for_selection {
  use crate::document::GeometryKind;
  use crate::naming::NamingError;
  use crate::rebuild::Engine;
  use crate::tests::rebuild_support::{plate, rebuild, with_topology};

  #[test]
  fn a_selected_index_becomes_a_reference_that_resolves_to_it_again() {
    let plate = plate();
    let model = rebuild(&Engine::new(), &plate.document);
    let face = model.face_ref_for(plate.body, 0).unwrap();
    let edge = model.edge_ref_for(plate.body, 3).unwrap();
    assert_eq!((face.body, face.key.as_str()), (Some(plate.body), "f0"));
    assert_eq!((edge.body, edge.key.as_str()), (Some(plate.body), "e3"));
    assert_eq!(face.step, plate.extrude, "the last built step");
    assert!(
      face
        .hint
        .as_ref()
        .is_some_and(|hint| hint.kind == Some(GeometryKind::Plane))
    );
    let (resolved_face, resolved_edge) = with_topology(&model, plate.body, |t| {
      (t.resolve_face(&face).unwrap(), t.resolve_edge(&edge).unwrap())
    });
    assert_eq!((resolved_face, resolved_edge), (0, 3));
  }

  #[test]
  fn a_stale_index_and_an_unknown_body_are_clear_errors() {
    let plate = plate();
    let model = rebuild(&Engine::new(), &plate.document);
    let error = model.face_ref_for(plate.body, 99).unwrap_err();
    assert!(matches!(error, NamingError::Missing { .. }), "{error}");
    assert!(error.to_string().contains("99"), "{error}");
    assert!(matches!(
      model.edge_ref_for(plate.body, 99),
      Err(NamingError::Missing { .. })
    ));
    let unknown = crate::document::BodyId(4242);
    let error = model.face_ref_for(unknown, 0).unwrap_err();
    assert_eq!(error, NamingError::UnknownBody(unknown));
    assert!(error.to_string().contains("4242"));
  }
}
