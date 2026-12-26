use super::support::eval;
use crate::expr::{ExprErrorKind, MAX_EXPR_CHARS, MAX_NESTING, parse};

#[test]
fn deep_parentheses_are_refused_not_crashed() {
  let text = format!("{}1{}", "(".repeat(5000), ")".repeat(5000));
  assert!(matches!(eval(&text).unwrap_err().kind, ExprErrorKind::TooLong(_)));
  let within_length = format!("{}1{}", "(".repeat(500), ")".repeat(500));
  assert_eq!(
    eval(&within_length).unwrap_err().kind,
    ExprErrorKind::TooDeep(MAX_NESTING)
  );
  let ok = format!("{}1{}", "(".repeat(MAX_NESTING / 2), ")".repeat(MAX_NESTING / 2));
  assert_eq!(eval(&ok).unwrap().value, 1.0);
}

#[test]
fn long_operator_chains_are_bounded() {
  let minus = format!("{}1", "-".repeat(1000));
  assert!(matches!(eval(&minus).unwrap_err().kind, ExprErrorKind::TooDeep(_)));
  let chain = vec!["1"; 500].join("+");
  assert!(matches!(eval(&chain).unwrap_err().kind, ExprErrorKind::TooDeep(_)));
  let nested_calls = format!("{}1{}", "abs(".repeat(300), ")".repeat(300));
  assert!(eval(&nested_calls).is_err());
  let powers = vec!["2"; 400].join("^");
  assert!(eval(&powers).is_err());
}

#[test]
fn huge_texts_are_refused_early() {
  let text = "1+".repeat(MAX_EXPR_CHARS);
  assert!(matches!(parse(&text).unwrap_err().kind, ExprErrorKind::TooLong(_)));
  let at_limit = "1".repeat(MAX_EXPR_CHARS);
  assert!(parse(&at_limit).is_err(), "too large a number, but not too long");
  assert!(matches!(
    parse(&"1".repeat(MAX_EXPR_CHARS + 1)).unwrap_err().kind,
    ExprErrorKind::TooLong(_)
  ));
}

#[test]
fn nasty_strings_never_panic() {
  let nines = "9".repeat(400);
  let samples = [
    "\0",
    "((((",
    "))))",
    ",,,",
    "min(,)",
    "min(1,)",
    "sin()",
    "1e",
    "1e+",
    ".",
    "..5",
    "1..2",
    "1.2.3",
    "٣",
    "ü",
    "🙂",
    "1 mm mm",
    "mm",
    "min(1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17)",
    "^",
    "2^",
    "^2",
    "- - - -",
    "pi pi",
    "1 pi",
    "1e308 mm * 1e308",
    "2 ^ 2 ^ 2 ^ 2 ^ 2 ^ 2 ^ 2",
    "0/0",
    "-0",
    nines.as_str(),
    "1e-400",
    "sin(1e308)",
    "tan(pi / 2)",
    "(1 mm)^8 * (1 mm)",
    "((1 mm)^8)^2",
  ];
  for sample in samples {
    let _ = eval(sample);
  }
}

#[test]
fn pseudo_random_input_never_panics() {
  const ALPHABET: &[u8] = b"0123456789.+-*/^(), eE_abcmdgrinftsqpo";
  let mut state: u64 = 0x2545F4914F6CDD1D;
  let mut next = || {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    state
  };
  for _ in 0..20_000 {
    let length = (next() % 40) as usize;
    let text: String = (0..length)
      .map(|_| char::from(ALPHABET[(next() % ALPHABET.len() as u64) as usize]))
      .collect();
    let _ = eval(&text);
  }
}
