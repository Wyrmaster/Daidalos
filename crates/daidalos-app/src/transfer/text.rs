//! Number and size texts shared by the export and import dialogs.

/// A number for display: at most 4 decimals, no trailing zeros.
pub fn format_number(value: f64) -> String {
  crate::forms::expr::format_number(value)
}

/// The size along x, y, z as `120 \u{d7} 40 \u{d7} 10 mm`.
pub fn size_text(size: [f64; 3], unit: &str) -> String {
  let [x, y, z] = size.map(format_number);
  format!("{x} \u{d7} {y} \u{d7} {z} {unit}")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn sizes_are_written_without_noise() {
    assert_eq!(size_text([120.0, 40.00001, 10.5], "mm"), "120 \u{d7} 40 \u{d7} 10.5 mm");
  }
}
