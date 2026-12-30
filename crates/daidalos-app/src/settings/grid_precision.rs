//! The grid snap precision (FR-12, pure): its limits and the check of a typed value. The settings window only shows the
//! message of a refusal; the schema range of `grid-precision` repeats the two limits (a test compares them).

/// The smallest precision in mm.
pub const MIN_MM: f64 = 0.001;
/// The largest precision in mm.
pub const MAX_MM: f64 = 1000.0;
/// The precision of a fresh installation in mm.
pub const DEFAULT_MM: f64 = 1.0;

/// The range as the messages name it.
const RANGE: &str = "0.001 to 1000 mm";

/// True for a value the grid may use.
pub fn is_valid(value: f64) -> bool {
  value.is_finite() && (MIN_MM..=MAX_MM).contains(&value)
}

/// A stored value that is not valid gives the default.
pub fn or_default(value: f64) -> f64 {
  if is_valid(value) { value } else { DEFAULT_MM }
}

/// True for a comma followed by exactly three digits (`1,000`): a thousands separator, not a decimal comma. It is refused
/// instead of read as 1.0.
fn thousands_separator(text: &str) -> bool {
  let Some((head, tail)) = text.split_once(',') else {
    return false;
  };
  let digits = tail.chars().take_while(char::is_ascii_digit).count();
  !head.is_empty() && digits == 3 && head.chars().all(|c| c.is_ascii_digit())
}

/// The number a text stands for, a decimal comma accepted (`0,25`); `None` when it is not a number.
fn number(text: &str) -> Option<f64> {
  let text = text.trim();
  if thousands_separator(text) {
    return None;
  }
  let text = if text.contains('.') {
    text.to_string()
  } else {
    text.replace(',', ".")
  };
  let plain = text
    .chars()
    .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'));
  plain
    .then(|| text.parse::<f64>().ok())
    .flatten()
    .filter(|value| value.is_finite())
}

/// The precision a text stands for, or the message that says why it is refused (every message names the range).
pub fn parse(text: &str) -> Result<f64, String> {
  let Some(value) = number(text) else {
    let hint = if thousands_separator(text.trim()) {
      " Write 1000 or 1.000, not 1,000."
    } else {
      ""
    };
    return Err(format!("That is not a number.{hint} Enter a precision from {RANGE}."));
  };
  if value == 0.0 {
    return Err(format!("The precision cannot be zero. Enter a precision from {RANGE}."));
  }
  if value < 0.0 {
    return Err(format!(
      "The precision cannot be negative. Enter a precision from {RANGE}."
    ));
  }
  if !is_valid(value) {
    return Err(format!(
      "The precision is out of range. Enter a precision from {RANGE}."
    ));
  }
  Ok(value)
}

/// The text of a precision for the field: the shortest form that reads back as the same number.
pub fn display(value: f64) -> String {
  format!("{value}")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn numbers_inside_the_range_are_taken() {
    assert_eq!(parse("1"), Ok(1.0));
    assert_eq!(parse(" 0.25 "), Ok(0.25));
    assert_eq!(parse("0,5"), Ok(0.5));
    assert_eq!(parse("0.001"), Ok(MIN_MM));
    assert_eq!(parse("1000"), Ok(MAX_MM));
    assert_eq!(parse("1e-2"), Ok(0.01));
  }

  #[test]
  fn every_refusal_names_the_range() {
    for text in [
      "", "abc", "1 mm", "nan", "inf", "-inf", "1,2,3", "1,000", "0", "0.0", "-1", "-0.5", "0.0009", "1000.1", "1e9",
    ] {
      let message = parse(text).expect_err(text);
      assert!(message.contains("0.001 to 1000 mm"), "{text}: {message}");
    }
  }

  #[test]
  fn a_comma_with_three_digits_is_not_read_as_a_decimal() {
    for text in ["1,000", " 12,345 ", "0,001,5"] {
      assert_eq!(number(text), None, "{text}");
    }
    assert!(parse("1,000").unwrap_err().contains("not 1,000"));
    assert_eq!(parse("0,25"), Ok(0.25));
    assert_eq!(parse("0,5"), Ok(0.5));
    assert_eq!(parse("0,0015"), Ok(0.0015));
  }

  #[test]
  fn the_message_tells_what_is_wrong() {
    assert!(parse("abc").unwrap_err().starts_with("That is not a number"));
    assert!(parse("0").unwrap_err().contains("zero"));
    assert!(parse("-2").unwrap_err().contains("negative"));
    assert!(parse("5000").unwrap_err().contains("out of range"));
    assert!(parse("0.0001").unwrap_err().contains("out of range"));
  }

  #[test]
  fn validity_matches_the_limits_and_a_bad_stored_value_gives_the_default() {
    assert!(is_valid(MIN_MM) && is_valid(MAX_MM) && is_valid(DEFAULT_MM));
    for value in [0.0, -1.0, 0.0005, 1001.0, f64::NAN, f64::INFINITY] {
      assert!(!is_valid(value), "{value}");
      assert_eq!(or_default(value), DEFAULT_MM);
    }
    assert_eq!(or_default(0.25), 0.25);
  }

  #[test]
  fn the_display_reads_back_as_the_same_number() {
    for value in [1.0, 0.25, 0.001, 1000.0, 12.5] {
      assert_eq!(parse(&display(value)), Ok(value));
    }
    assert_eq!(display(1.0), "1");
  }
}
