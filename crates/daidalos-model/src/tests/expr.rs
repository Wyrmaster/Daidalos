use super::support::{DEG, close, eval, mm, number};
use crate::expr::{Dimension, ExprErrorKind, NameValue, Quantity, Unit, evaluate, evaluate_as, parse};

#[test]
fn units_convert_to_millimetres_and_radians() {
  assert_eq!(mm("10 mm"), 10.0);
  assert_eq!(mm("2.5cm"), 25.0);
  assert_eq!(mm("1 m"), 1000.0);
  assert!(close(mm("1 in"), 25.4));
  assert!(close(mm("2 ft"), 609.6));
  let angle = eval("90 deg").unwrap();
  assert_eq!(angle.dimension, Dimension::ANGLE);
  assert!(close(angle.value, 90.0 * DEG));
  assert!(close(eval("1.5 rad").unwrap().value, 1.5));
}

#[test]
fn numbers_in_several_forms() {
  assert_eq!(number("42"), 42.0);
  assert_eq!(number(".5 + 1.5"), 2.0);
  assert_eq!(number("1e3"), 1000.0);
  assert_eq!(number("2.5E-1"), 0.25);
  assert!(close(number("pi"), std::f64::consts::PI));
}

#[test]
fn precedence_and_associativity() {
  assert_eq!(number("2 + 3 * 4"), 14.0);
  assert_eq!(number("(2 + 3) * 4"), 20.0);
  assert_eq!(number("10 - 4 - 3"), 3.0);
  assert_eq!(number("100 / 10 / 5"), 2.0);
  assert_eq!(number("2 ^ 3 ^ 2"), 512.0);
  assert_eq!(number("-2 ^ 2"), -4.0);
  assert_eq!(number("2 ^ -1"), 0.5);
  assert_eq!(number("--3"), 3.0);
  assert_eq!(number("+3 - -3"), 6.0);
  assert_eq!(number("2 * -3"), -6.0);
}

#[test]
fn dimensions_combine() {
  assert_eq!(mm("10 mm + 1 cm"), 20.0);
  assert_eq!(mm("2 * 3 mm"), 6.0);
  assert_eq!(mm("(4 mm) ^ 2 / 2 mm"), 8.0);
  assert_eq!(number("6 mm / 3 mm"), 2.0);
  let area = eval("2 mm * 3 mm").unwrap();
  assert_eq!(area.dimension, Dimension { length: 2, angle: 0 });
  assert_eq!(mm("sqrt(4 mm * 9 mm)"), 6.0);
  assert_eq!(mm("(2 mm) ^ 1"), 2.0);
}

#[test]
fn functions() {
  assert!(close(number("sin(90 deg)"), 1.0));
  assert!(close(number("cos(0)"), 1.0));
  assert!(close(number("tan(45 deg)"), 1.0));
  assert_eq!(number("sqrt(16)"), 4.0);
  assert_eq!(number("abs(-3)"), 3.0);
  assert_eq!(number("min(3, 1, 2)"), 1.0);
  assert_eq!(number("max(3, 1, 2)"), 3.0);
  assert_eq!(mm("max(1 cm, 5 mm)"), 10.0);
  assert_eq!(eval("asin(1)").unwrap().dimension, Dimension::ANGLE);
  assert!(close(eval("asin(1)").unwrap().value, 90.0 * DEG));
  assert!(close(eval("acos(1)").unwrap().value, 0.0));
  assert!(close(eval("atan(1)").unwrap().value, 45.0 * DEG));
}

#[test]
fn names_resolve_through_the_callback() {
  let tree = parse("width * 2 + 1 mm").unwrap();
  let names = |name: &str| match name {
    "width" => NameValue::Found(Quantity {
      value: 5.0,
      dimension: Dimension::NONE,
    }),
    _ => NameValue::Missing,
  };
  assert_eq!(
    evaluate(&tree, &names).unwrap_err().kind,
    ExprErrorKind::DimensionMismatch {
      expected: Dimension::NONE,
      found: Dimension::LENGTH
    }
  );
  assert_eq!(tree.names().into_iter().collect::<Vec<_>>(), vec!["width".to_string()]);
}

#[test]
fn errors_carry_positions_and_kinds() {
  let error = eval("1 mm + 2 deg").unwrap_err();
  assert!(matches!(error.kind, ExprErrorKind::DimensionMismatch { .. }));
  assert_eq!((error.start, error.end), (7, 12));
  let error = eval("1 / (2 - 2)").unwrap_err();
  assert_eq!(error.kind, ExprErrorKind::DivisionByZero);
  assert_eq!(
    (error.start, error.end),
    (5, 10),
    "the span of the divisor, without the parentheses"
  );
  let error = eval("3 + width").unwrap_err();
  assert_eq!(error.kind, ExprErrorKind::UnknownName("width".into()));
  assert_eq!((error.start, error.end), (4, 9));
  assert!(error.to_string().contains("unknown name 'width'"));
  assert!(error.to_string().contains("position 5"));
  assert_eq!(eval("2 $ 3").unwrap_err().kind, ExprErrorKind::UnexpectedChar('$'));
  assert_eq!(
    eval("5 parsec").unwrap_err().kind,
    ExprErrorKind::UnknownUnit("parsec".into())
  );
  assert_eq!(
    eval("foo(1)").unwrap_err().kind,
    ExprErrorKind::UnknownFunction("foo".into())
  );
  assert!(matches!(
    eval("sin(1, 2)").unwrap_err().kind,
    ExprErrorKind::ArgumentCount { found: 2, .. }
  ));
  assert!(matches!(
    eval("min(1)").unwrap_err().kind,
    ExprErrorKind::ArgumentCount { found: 1, .. }
  ));
  assert!(matches!(
    eval("(1 + 2").unwrap_err().kind,
    ExprErrorKind::Unexpected { .. }
  ));
  assert!(matches!(
    eval("1 2").unwrap_err().kind,
    ExprErrorKind::Unexpected { .. }
  ));
  assert!(matches!(
    eval("1 +").unwrap_err().kind,
    ExprErrorKind::Unexpected { .. }
  ));
  assert_eq!(eval("   ").unwrap_err().kind, ExprErrorKind::Empty);
  assert_eq!(eval("").unwrap_err().kind, ExprErrorKind::Empty);
}

#[test]
fn domain_and_overflow_errors() {
  assert!(matches!(eval("sqrt(-1)").unwrap_err().kind, ExprErrorKind::Domain(_)));
  assert!(matches!(eval("sqrt(4 mm)").unwrap_err().kind, ExprErrorKind::Domain(_)));
  assert!(matches!(eval("asin(2)").unwrap_err().kind, ExprErrorKind::Domain(_)));
  assert!(matches!(eval("(-8) ^ 0.5").unwrap_err().kind, ExprErrorKind::Domain(_)));
  assert!(matches!(
    eval("(2 mm) ^ 0.5").unwrap_err().kind,
    ExprErrorKind::Domain(_)
  ));
  assert!(matches!(eval("(2 mm) ^ 9").unwrap_err().kind, ExprErrorKind::Domain(_)));
  assert_eq!(eval("0 ^ -1").unwrap_err().kind, ExprErrorKind::DivisionByZero);
  assert_eq!(eval("10 ^ 400").unwrap_err().kind, ExprErrorKind::NotFinite);
  assert_eq!(eval("1e308 * 10").unwrap_err().kind, ExprErrorKind::NotFinite);
  assert_eq!(
    eval("1e999").unwrap_err().kind,
    ExprErrorKind::InvalidNumber("1e999".into())
  );
  assert!(matches!(
    eval("sin(2 mm)").unwrap_err().kind,
    ExprErrorKind::DimensionMismatch { .. }
  ));
  assert!(matches!(
    eval("2 ^ (1 mm)").unwrap_err().kind,
    ExprErrorKind::DimensionMismatch { .. }
  ));
  assert!(matches!(
    eval("min(1 mm, 2)").unwrap_err().kind,
    ExprErrorKind::DimensionMismatch { .. }
  ));
}

#[test]
fn required_dimension_and_default_unit() {
  let none = |_: &str| NameValue::Missing;
  let tree = |text: &str| parse(text).unwrap();
  assert_eq!(
    evaluate_as(&tree("5"), &none, Dimension::LENGTH, Unit::Cm).unwrap(),
    50.0
  );
  assert!(close(
    evaluate_as(&tree("90"), &none, Dimension::ANGLE, Unit::Deg).unwrap(),
    90.0 * DEG
  ));
  assert_eq!(
    evaluate_as(&tree("5 mm"), &none, Dimension::LENGTH, Unit::Cm).unwrap(),
    5.0
  );
  assert!(evaluate_as(&tree("5 deg"), &none, Dimension::LENGTH, Unit::Mm).is_err());
  assert!(evaluate_as(&tree("5"), &none, Dimension::LENGTH, Unit::None).is_err());
  assert_eq!(
    evaluate_as(&tree("5"), &none, Dimension::NONE, Unit::None).unwrap(),
    5.0
  );
  assert!(evaluate_as(&tree("5 mm"), &none, Dimension::NONE, Unit::None).is_err());
}

#[test]
fn unit_names_round_trip() {
  for unit in Unit::WRITTEN {
    assert_eq!(Unit::from_name(unit.name()), Some(unit));
  }
  assert_eq!(Unit::from_name("km"), None);
  assert!(close(Unit::In.from_base(25.4), 1.0));
}

#[test]
fn units_bind_to_the_number_and_bare_words_are_errors() {
  assert_eq!(eval("2mm^2").unwrap().dimension, Dimension { length: 2, angle: 0 });
  assert_eq!(eval("2mm^2").unwrap().value, 4.0, "(2 mm)^2");
  assert!(matches!(eval("2 pi").unwrap_err().kind, ExprErrorKind::UnknownUnit(_)));
}

#[test]
fn dimensions_print_with_units() {
  assert_eq!(Dimension { length: 2, angle: 0 }.to_string(), "mm^2");
  assert_eq!(Dimension { length: 1, angle: -1 }.to_string(), "mm^1 * rad^-1");
  assert_eq!(Dimension::LENGTH.to_string(), "a length");
}
