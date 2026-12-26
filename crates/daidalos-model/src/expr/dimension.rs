//! Dimensions, units and quantities. Values are stored in millimetres and radians.

use std::f64::consts::PI;
use std::fmt;

use serde::{Deserialize, Serialize};

/// The largest exponent a dimension may reach (`mm^8`); keeps hostile powers and products from overflowing.
pub const MAX_DIMENSION_EXPONENT: i8 = 8;

/// A physical dimension as exponents of length and angle. `mm * mm` has length 2; a ratio has length 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dimension {
  /// Exponent of length.
  pub length: i8,
  /// Exponent of angle.
  pub angle: i8,
}

impl Dimension {
  /// No dimension: plain numbers and ratios.
  pub const NONE: Dimension = Dimension { length: 0, angle: 0 };
  /// A length.
  pub const LENGTH: Dimension = Dimension { length: 1, angle: 0 };
  /// An angle.
  pub const ANGLE: Dimension = Dimension { length: 0, angle: 1 };

  /// The dimension of a product; `None` when an exponent would leave `-8..=8`.
  pub fn times(self, other: Dimension) -> Option<Dimension> {
    Some(Dimension {
      length: add_exponent(self.length, other.length)?,
      angle: add_exponent(self.angle, other.angle)?,
    })
  }

  /// The dimension of a quotient.
  pub fn divided_by(self, other: Dimension) -> Option<Dimension> {
    self.times(Dimension {
      length: -other.length,
      angle: -other.angle,
    })
  }

  /// The dimension of a whole power.
  pub fn powi(self, exponent: i32) -> Option<Dimension> {
    let scale = |value: i8| i8::try_from(i32::from(value).checked_mul(exponent)?).ok();
    let power = Dimension {
      length: scale(self.length)?,
      angle: scale(self.angle)?,
    };
    power.within_limit().then_some(power)
  }

  /// The dimension of a square root; `None` when an exponent is odd.
  pub fn sqrt(self) -> Option<Dimension> {
    (self.length % 2 == 0 && self.angle % 2 == 0).then_some(Dimension {
      length: self.length / 2,
      angle: self.angle / 2,
    })
  }

  /// Whether this is [`Dimension::NONE`].
  pub fn is_none(self) -> bool {
    self == Self::NONE
  }

  fn within_limit(self) -> bool {
    self.length.abs() <= MAX_DIMENSION_EXPONENT && self.angle.abs() <= MAX_DIMENSION_EXPONENT
  }
}

fn add_exponent(a: i8, b: i8) -> Option<i8> {
  a.checked_add(b).filter(|sum| sum.abs() <= MAX_DIMENSION_EXPONENT)
}

impl fmt::Display for Dimension {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::NONE => write!(f, "a plain number"),
      Self::LENGTH => write!(f, "a length"),
      Self::ANGLE => write!(f, "an angle"),
      Dimension { length, angle } => {
        let parts: Vec<String> = [("mm", length), ("rad", angle)]
          .into_iter()
          .filter(|(_, exponent)| *exponent != 0)
          .map(|(unit, exponent)| format!("{unit}^{exponent}"))
          .collect();
        write!(f, "{}", parts.join(" * "))
      }
    }
  }
}

/// A value with its dimension; the value is in millimetres and radians (or the products and quotients of them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
  /// The value in base units.
  pub value: f64,
  /// Its dimension.
  pub dimension: Dimension,
}

impl Quantity {
  /// A plain number.
  pub fn number(value: f64) -> Self {
    Self {
      value,
      dimension: Dimension::NONE,
    }
  }
}

/// A unit a number or a parameter can carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
  /// No unit: a plain number.
  #[default]
  #[serde(rename = "none")]
  None,
  /// Millimetre (the base unit of length).
  Mm,
  /// Centimetre.
  Cm,
  /// Metre.
  M,
  /// Inch.
  In,
  /// Foot.
  Ft,
  /// Degree.
  Deg,
  /// Radian (the base unit of angle).
  Rad,
}

impl Unit {
  /// Every unit that can be written in an expression.
  pub const WRITTEN: [Unit; 7] = [Unit::Mm, Unit::Cm, Unit::M, Unit::In, Unit::Ft, Unit::Deg, Unit::Rad];

  /// The unit written as `name` in an expression.
  pub fn from_name(name: &str) -> Option<Unit> {
    Self::WRITTEN.into_iter().find(|unit| unit.name() == name)
  }

  /// The text of the unit.
  pub fn name(self) -> &'static str {
    match self {
      Self::None => "",
      Self::Mm => "mm",
      Self::Cm => "cm",
      Self::M => "m",
      Self::In => "in",
      Self::Ft => "ft",
      Self::Deg => "deg",
      Self::Rad => "rad",
    }
  }

  /// The dimension of the unit.
  pub fn dimension(self) -> Dimension {
    match self {
      Self::None => Dimension::NONE,
      Self::Mm | Self::Cm | Self::M | Self::In | Self::Ft => Dimension::LENGTH,
      Self::Deg | Self::Rad => Dimension::ANGLE,
    }
  }

  /// How many base units (mm or rad) one of this unit is.
  pub fn factor(self) -> f64 {
    match self {
      Self::None | Self::Mm | Self::Rad => 1.0,
      Self::Cm => 10.0,
      Self::M => 1000.0,
      Self::In => 25.4,
      Self::Ft => 304.8,
      Self::Deg => PI / 180.0,
    }
  }

  /// Converts a base value (mm or rad) into this unit.
  pub fn from_base(self, value: f64) -> f64 {
    value / self.factor()
  }
}

/// Names that cannot be used for parameters because the expression language owns them.
pub fn is_reserved_name(name: &str) -> bool {
  name == "pi" || Unit::from_name(name).is_some() || super::function::Function::from_name(name).is_some()
}
