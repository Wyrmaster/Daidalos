//! The closed profiles of the sketches of a document, for the profile pickers (sketches are drawn by T-35; until
//! then a profile is chosen from a list). Found with the sketch crate's profile finder from the stored sketch data,
//! the same ids the rebuild uses.

use daidalos_kernel::Plane;
use daidalos_model::document::{Document, OriginPlane, PlaneDefinition, PlaneRef, ProfileRef, StepId, StepKind};
use daidalos_model::rebuild::Model;
use daidalos_sketch::{ProfileOptions, Sketch};

use super::expr::{ExprKind, ExprStatus, check_expression};
use crate::tools::overlay::SketchFrame;

/// One profile of one sketch.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileInfo {
  pub reference: ProfileRef,
  pub sketch_name: String,
  /// Position among the profiles of its sketch, from 1.
  pub number: usize,
  /// mm squared.
  pub area: f64,
  /// Where the profile is centred in the sketch plane.
  pub centroid: (f64, f64),
  /// The sketch plane when it needs no rebuild (an origin plane or an offset of one).
  pub frame: Option<SketchFrame>,
}

impl ProfileInfo {
  /// `Sketch 1 \u{b7} profile 2 (800 mm\u{b2})`.
  pub fn label(&self) -> String {
    format!(
      "{} \u{b7} profile {} ({} mm\u{b2})",
      self.sketch_name,
      self.number,
      super::expr::format_number(self.area)
    )
  }
}

/// The frame of a plane that needs no rebuild: an origin plane, or a construction plane that is an offset of one (other
/// planes need the rebuild).
pub(super) fn plane_frame(document: &Document, plane: &PlaneRef) -> Option<SketchFrame> {
  match plane {
    PlaneRef::Origin { plane } => Some(SketchFrame::from_plane(match plane {
      OriginPlane::Xy => &Plane::XY,
      OriginPlane::Xz => &Plane::XZ,
      OriginPlane::Yz => &Plane::YZ,
    })),
    PlaneRef::Construction { step } => {
      let StepKind::ConstructionPlane(construction) = &document.step(*step)?.kind else {
        return None;
      };
      let PlaneDefinition::Offset { base, distance } = &construction.definition else {
        return None;
      };
      let ExprStatus::Value(distance) = check_expression(distance.as_str(), ExprKind::Length, document) else {
        return None;
      };
      let mut frame = plane_frame(document, base)?;
      frame.origin += frame.normal() * distance.base;
      Some(frame)
    }
    PlaneRef::Face { .. } => None,
  }
}

/// The frame of the plane a sketch lies on: an origin plane or an offset of one needs no rebuild; for a sketch on a
/// planar face, an angled or three-point construction plane, the plane the rebuild made of it (`model`) is used.
pub fn sketch_frame(document: &Document, model: Option<&Model>, sketch: StepId) -> Option<SketchFrame> {
  let StepKind::Sketch(step) = &document.step(sketch)?.kind else {
    return None;
  };
  plane_frame(document, &step.plane).or_else(|| model?.plane_of(sketch).map(|plane| SketchFrame::from_plane(&plane)))
}

/// The profile with its frame: the one the document alone gives, else the one of the model.
pub fn framed(mut info: ProfileInfo, document: &Document, model: Option<&Model>) -> ProfileInfo {
  if info.frame.is_none() {
    info.frame = sketch_frame(document, model, info.reference.sketch);
  }
  info
}

/// The profiles of one sketch step (none when it is not a sketch or its data cannot be read).
pub(super) fn profiles_of_step(document: &Document, id: StepId) -> Vec<ProfileInfo> {
  let Some(step) = document.step(id) else {
    return Vec::new();
  };
  let StepKind::Sketch(sketch_step) = &step.kind else {
    return Vec::new();
  };
  let Ok(profiles) =
    Sketch::from_data(&sketch_step.sketch).and_then(|sketch| sketch.profiles(&ProfileOptions::default()))
  else {
    return Vec::new();
  };
  let frame = plane_frame(document, &sketch_step.plane);
  profiles
    .iter()
    .enumerate()
    .map(|(index, profile)| ProfileInfo {
      reference: ProfileRef {
        sketch: id,
        profile: profile.id.value(),
      },
      sketch_name: step.name.clone(),
      number: index + 1,
      area: profile.area,
      centroid: profile.centroid,
      frame,
    })
    .collect()
}

/// Every profile of every sketch, in timeline order.
pub fn profiles_of(document: &Document) -> Vec<ProfileInfo> {
  document
    .timeline()
    .iter()
    .flat_map(|step| profiles_of_step(document, step.id))
    .collect()
}

/// The profile a reference points at, if the sketch still has it.
pub fn find(document: &Document, reference: &ProfileRef) -> Option<ProfileInfo> {
  profiles_of_step(document, reference.sketch)
    .into_iter()
    .find(|info| info.reference == *reference)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::demo::build_demo;

  #[test]
  fn the_profiles_of_the_block_demo_are_its_one_rectangle() {
    let model = build_demo("block").unwrap();
    let profiles = profiles_of(model.document());
    assert_eq!(profiles.len(), 1);
    let profile = &profiles[0];
    assert!((profile.area - 800.0).abs() < 1e-6);
    assert_eq!(profile.number, 1);
    assert!(profile.frame.is_some());
    assert!(profile.label().contains("800 mm"), "{}", profile.label());
    assert_eq!(find(model.document(), &profile.reference).as_ref(), Some(profile));
  }

  #[test]
  fn a_document_without_sketches_has_no_profiles() {
    assert!(profiles_of(&Document::new()).is_empty());
  }

  #[test]
  fn a_vanished_profile_is_not_found() {
    let model = build_demo("block").unwrap();
    let mut reference = profiles_of(model.document())[0].reference;
    reference.profile += 1;
    assert!(find(model.document(), &reference).is_none());
  }
}
