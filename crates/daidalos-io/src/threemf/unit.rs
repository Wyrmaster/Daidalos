//! The units a 3MF model can declare.

use super::error::ThreeMfError;

/// The length unit of a 3MF model (`unit` attribute of `<model>`, default millimeter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThreeMfUnit {
  /// 0.001 mm.
  Micron,
  /// The default.
  #[default]
  Millimeter,
  /// 10 mm.
  Centimeter,
  /// 1000 mm.
  Meter,
  /// 25.4 mm.
  Inch,
  /// 304.8 mm.
  Foot,
}

impl ThreeMfUnit {
  /// The unit named in a file.
  pub(super) fn parse(text: &str) -> Result<Self, ThreeMfError> {
    match text {
      "micron" => Ok(Self::Micron),
      "millimeter" => Ok(Self::Millimeter),
      "centimeter" => Ok(Self::Centimeter),
      "meter" => Ok(Self::Meter),
      "inch" => Ok(Self::Inch),
      "foot" => Ok(Self::Foot),
      other => Err(ThreeMfError::Unsupported(format!(
        "the unit '{}'",
        other
          .chars()
          .take(30)
          .flat_map(char::escape_default)
          .collect::<String>()
      ))),
    }
  }

  /// How many millimetres one unit is.
  pub fn millimeters(self) -> f64 {
    match self {
      Self::Micron => 0.001,
      Self::Millimeter => 1.0,
      Self::Centimeter => 10.0,
      Self::Meter => 1000.0,
      Self::Inch => 25.4,
      Self::Foot => 304.8,
    }
  }

  /// The name used in files.
  pub fn name(self) -> &'static str {
    match self {
      Self::Micron => "micron",
      Self::Millimeter => "millimeter",
      Self::Centimeter => "centimeter",
      Self::Meter => "meter",
      Self::Inch => "inch",
      Self::Foot => "foot",
    }
  }
}
