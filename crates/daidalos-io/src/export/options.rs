//! What the export dialog chooses: format, mesh quality and unit.

use std::ops::RangeInclusive;

use daidalos_kernel::MeshQuality;
use daidalos_model::expr::{Dimension, Unit};

use super::error::ExportError;
use crate::threemf::ThreeMfUnit;

/// The file formats of an export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
  /// Binary STL: one mesh (all bodies appended), no unit.
  StlBinary,
  /// ASCII STL: like binary, as text (larger, for tools that need it).
  StlAscii,
  /// 3MF: one object per body, with the unit declared.
  ThreeMf,
  /// STEP: the exact solids (no tessellation), always in mm.
  Step,
}

impl ExportFormat {
  /// Every format, in the order the dialog lists them.
  pub const ALL: [ExportFormat; 4] = [Self::StlBinary, Self::StlAscii, Self::ThreeMf, Self::Step];

  /// The name shown to the user.
  pub fn label(self) -> &'static str {
    match self {
      Self::StlBinary => "STL (binary)",
      Self::StlAscii => "STL (text)",
      Self::ThreeMf => "3MF",
      Self::Step => "STEP",
    }
  }

  /// The file extension without the dot.
  pub fn extension(self) -> &'static str {
    match self {
      Self::StlBinary | Self::StlAscii => "stl",
      Self::ThreeMf => "3mf",
      Self::Step => "step",
    }
  }

  /// Whether the format holds triangles (mesh quality and unit apply) rather than exact solids.
  pub fn is_mesh(self) -> bool {
    !matches!(self, Self::Step)
  }
}

/// The quality presets of the export dialog. They map to the kernel's tessellation presets (deviation in mm and angle
/// in radians are the named constants `COARSE_*`, `NORMAL_*` and `FINE_*` of `daidalos-kernel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportPreset {
  /// Fast and small, visibly faceted on curves.
  Coarse,
  /// Good for most prints.
  #[default]
  Normal,
  /// Smooth curves, large files.
  Fine,
}

impl ExportPreset {
  /// Every preset, coarsest first.
  pub const ALL: [ExportPreset; 3] = [Self::Coarse, Self::Normal, Self::Fine];

  /// The kernel preset.
  pub fn quality(self) -> MeshQuality {
    match self {
      Self::Coarse => MeshQuality::Coarse,
      Self::Normal => MeshQuality::Normal,
      Self::Fine => MeshQuality::Fine,
    }
  }

  /// The largest distance between mesh and surface in mm.
  pub fn deviation(self) -> f64 {
    self.quality().deviation()
  }

  /// The largest angle between neighbouring triangles or curve segments in radians.
  pub fn angle(self) -> f64 {
    self.quality().angle()
  }

  /// The name shown to the user.
  pub fn label(self) -> &'static str {
    match self {
      Self::Coarse => "Coarse",
      Self::Normal => "Normal",
      Self::Fine => "Fine",
    }
  }

  /// The label with the numbers, for example `Normal (0.05 mm, 20.1°)`.
  pub fn description(self) -> String {
    format!(
      "{} ({} mm, {:.1}°)",
      self.label(),
      self.deviation(),
      self.angle().to_degrees()
    )
  }
}

/// The deviations (mm) a custom quality may use.
pub const CUSTOM_DEVIATION_RANGE: RangeInclusive<f64> = 0.001..=5.0;
/// The angles (radians) a custom quality may use.
pub const CUSTOM_ANGLE_RANGE: RangeInclusive<f64> = 0.05..=1.5;

/// The mesh quality of an export: a preset or own numbers (AC-7.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExportQuality {
  /// One of the presets.
  Preset(ExportPreset),
  /// Deviation in mm ([`CUSTOM_DEVIATION_RANGE`]) and angle in radians ([`CUSTOM_ANGLE_RANGE`]).
  Custom {
    /// The largest distance between mesh and surface in mm.
    deviation: f64,
    /// The largest angle between neighbouring triangles or curve segments in radians.
    angle: f64,
  },
}

impl Default for ExportQuality {
  fn default() -> Self {
    Self::Preset(ExportPreset::Normal)
  }
}

impl ExportQuality {
  /// The deviation in mm.
  pub fn deviation(self) -> f64 {
    match self {
      Self::Preset(preset) => preset.deviation(),
      Self::Custom { deviation, .. } => deviation,
    }
  }

  /// The angle in radians.
  pub fn angle(self) -> f64 {
    match self {
      Self::Preset(preset) => preset.angle(),
      Self::Custom { angle, .. } => angle,
    }
  }

  pub(super) fn check(self) -> Result<(), ExportError> {
    let Self::Custom { deviation, angle } = self else {
      return Ok(());
    };
    if !CUSTOM_DEVIATION_RANGE.contains(&deviation) {
      return Err(ExportError::BadQuality(format!(
        "the deviation must be between {} and {} mm",
        CUSTOM_DEVIATION_RANGE.start(),
        CUSTOM_DEVIATION_RANGE.end()
      )));
    }
    if !CUSTOM_ANGLE_RANGE.contains(&angle) {
      return Err(ExportError::BadQuality(format!(
        "the angle must be between {} and {} radians",
        CUSTOM_ANGLE_RANGE.start(),
        CUSTOM_ANGLE_RANGE.end()
      )));
    }
    Ok(())
  }
}

/// Everything the export dialog chooses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExportOptions {
  /// The file format.
  pub format: ExportFormat,
  /// The mesh quality (STL and 3MF only).
  pub quality: ExportQuality,
  /// The unit of the numbers in STL and 3MF files (a length; mm by default, AC-7.1). STEP is always in mm.
  pub unit: Unit,
}

impl ExportOptions {
  /// The defaults for a format: normal quality, millimetres.
  pub fn new(format: ExportFormat) -> Self {
    Self {
      format,
      quality: ExportQuality::default(),
      unit: Unit::Mm,
    }
  }

  pub(super) fn check(&self) -> Result<(), ExportError> {
    self.quality.check()?;
    if self.unit.dimension() != Dimension::LENGTH {
      return Err(ExportError::BadUnit(self.unit));
    }
    Ok(())
  }

  /// How many mm one unit of the file is.
  pub(super) fn unit_in_mm(&self) -> f64 {
    self.unit.factor()
  }

  /// The unit declared in a 3MF file.
  pub(super) fn three_mf_unit(&self) -> ThreeMfUnit {
    match self.unit {
      Unit::Cm => ThreeMfUnit::Centimeter,
      Unit::M => ThreeMfUnit::Meter,
      Unit::In => ThreeMfUnit::Inch,
      Unit::Ft => ThreeMfUnit::Foot,
      _ => ThreeMfUnit::Millimeter,
    }
  }
}
