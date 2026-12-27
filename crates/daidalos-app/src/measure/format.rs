//! Numbers as the panels show them: millimetres, square millimetres, cubic millimetres and degrees, without trailing
//! zeros.

use glam::DVec3;

/// `value` with at most `decimals` decimals and no trailing zeros (`12.5`, `3`, never `-0`).
pub fn trim_number(value: f64, decimals: usize) -> String {
  if !value.is_finite() {
    return "?".to_string();
  }
  let text = format!("{value:.decimals$}");
  let trimmed = if text.contains('.') {
    text.trim_end_matches('0').trim_end_matches('.')
  } else {
    text.as_str()
  };
  if trimmed == "-0" {
    "0".to_string()
  } else {
    trimmed.to_string()
  }
}

/// A number with its unit (`5 mm`); a plain number has no unit text.
pub fn format_value(value: f64, unit: &str) -> String {
  let number = trim_number(value, 4);
  if unit.is_empty() {
    number
  } else {
    format!("{number} {unit}")
  }
}

pub fn format_length(mm: f64) -> String {
  format!("{} mm", trim_number(mm, 3))
}

pub fn format_area(mm2: f64) -> String {
  format!("{} mm\u{b2}", trim_number(mm2, 2))
}

/// Cubic millimetres, with cubic centimetres added from 1000 mm\u{b3} on.
pub fn format_volume(mm3: f64) -> String {
  let base = format!("{} mm\u{b3}", trim_number(mm3, 2));
  if mm3.abs() >= 1000.0 {
    format!("{base} ({} cm\u{b3})", trim_number(mm3 / 1000.0, 3))
  } else {
    base
  }
}

pub fn format_angle(degrees: f64) -> String {
  format!("{}\u{b0}", trim_number(degrees, 2))
}

/// `(x, y, z)` in millimetres.
pub fn format_point(point: DVec3) -> String {
  format!(
    "({}, {}, {}) mm",
    trim_number(point.x, 3),
    trim_number(point.y, 3),
    trim_number(point.z, 3)
  )
}

/// `w \u{d7} d \u{d7} h mm`.
pub fn format_size(size: DVec3) -> String {
  format!(
    "{} \u{d7} {} \u{d7} {} mm",
    trim_number(size.x, 3),
    trim_number(size.y, 3),
    trim_number(size.z, 3)
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn numbers_lose_trailing_zeros_and_negative_zero() {
    assert_eq!(trim_number(12.5, 3), "12.5");
    assert_eq!(trim_number(3.0, 3), "3");
    assert_eq!(trim_number(-0.0001, 3), "0");
    assert_eq!(trim_number(100.0, 0), "100");
    assert_eq!(trim_number(1.0 / 3.0, 3), "0.333");
    assert_eq!(trim_number(f64::NAN, 3), "?");
  }

  #[test]
  fn units_follow_the_number() {
    assert_eq!(format_value(5.0, "mm"), "5 mm");
    assert_eq!(format_value(2.5, ""), "2.5");
    assert_eq!(format_length(80.0), "80 mm");
    assert_eq!(format_area(1234.5678), "1234.57 mm\u{b2}");
    assert_eq!(format_angle(90.0), "90\u{b0}");
  }

  #[test]
  fn big_volumes_also_show_cubic_centimetres() {
    assert_eq!(format_volume(4000.0), "4000 mm\u{b3} (4 cm\u{b3})");
    assert_eq!(format_volume(12.5), "12.5 mm\u{b3}");
  }

  #[test]
  fn points_and_sizes_have_three_parts() {
    assert_eq!(format_point(DVec3::new(1.0, -2.5, 0.0)), "(1, -2.5, 0) mm");
    assert_eq!(format_size(DVec3::new(40.0, 20.0, 5.0)), "40 \u{d7} 20 \u{d7} 5 mm");
  }
}
