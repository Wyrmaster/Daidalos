//! Picking the profiles of the finished sketches in the viewport (T-37, AC-3.9; pure): the pointer ray meets the plane of
//! every sketch of the model, and the profile it lands in (the smallest one) is the hit; the plane met first wins.

use daidalos_model::document::StepId;
use daidalos_model::rebuild::Model;
use glam::Vec3;

use super::selection::SelectionItem;
use crate::sketching::profile::profile_at;
use crate::tools::overlay::SketchFrame;

/// The profile under a ray among the sketches `pickable` (the visible ones): the sketch step and the profile id; the plane
/// met first wins.
pub fn pick_profile(model: &Model, pickable: &[StepId], origin: Vec3, direction: Vec3) -> Option<SelectionItem> {
  pick_profile_depth(model, pickable, origin, direction).map(|(_, item)| item)
}

/// `pick_profile` with the distance of the hit from the ray origin (to compare it with a face of a body).
pub fn pick_profile_depth(
  model: &Model,
  pickable: &[StepId],
  origin: Vec3,
  direction: Vec3,
) -> Option<(f32, SelectionItem)> {
  let mut best: Option<(f64, SelectionItem)> = None;
  for (step, output) in model.sketch_outputs().filter(|(step, _)| pickable.contains(step)) {
    let frame = SketchFrame::from_plane(&output.plane);
    let Some((u, v)) = frame.intersect(origin, direction) else {
      continue;
    };
    let Some(profile) = profile_at(&output.profiles, (u, v)) else {
      continue;
    };
    let distance = frame.to_world(u, v).as_vec3().distance(origin);
    if best.is_none_or(|(known, _)| f64::from(distance) < known) {
      best = Some((
        f64::from(distance),
        SelectionItem::Profile {
          sketch: step.0,
          profile: profile.id.value(),
        },
      ));
    }
  }
  best.map(|(distance, item)| (distance as f32, item))
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::demo::build_demo;

  #[test]
  fn a_ray_from_above_finds_the_profile_of_the_block_sketch_and_a_ray_beside_it_none() {
    let model = build_demo("block").unwrap();
    let (step, output) = model.sketch_outputs().next().unwrap();
    let everything = [step];
    let id = output.profiles[0].id.value();
    let frame = SketchFrame::from_plane(&output.plane);
    let at = |u: f64, v: f64| frame.to_world(u, v).as_vec3() + frame.normal().as_vec3() * 50.0;
    let down = -frame.normal().as_vec3();
    assert_eq!(
      pick_profile(&model, &everything, at(10.0, 5.0), down),
      Some(SelectionItem::Profile {
        sketch: step.0,
        profile: id
      })
    );
    assert_eq!(pick_profile(&model, &everything, at(500.0, 5.0), down), None);
    assert_eq!(
      pick_profile(&model, &[], at(10.0, 5.0), down),
      None,
      "a hidden sketch is not picked"
    );
  }
}
