//! The Mirror dialog (AC-4.7): bodies and/or earlier features, and the mirror plane (an origin plane, a construction plane
//! or a flat face). The mirror image is always joined to what it was made from (the payload has no other operation): a
//! mirrored body becomes one body with its image, a mirrored cut or join is applied on the other side too.

use daidalos_model::document::{Document, MirrorStep, StepKind};
use daidalos_model::rebuild::Model;

use super::candidates;
use super::editor::StepEditor;
use super::field::{FieldDesc, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::helpers::{bodies_in, features_in, optional_refs_field, plane_in, ref_field};
use super::overlays;
use crate::tools::overlay::OverlayItem;

pub const BODIES: &str = "bodies";
pub const FEATURES: &str = "features";
pub const PLANE: &str = "plane";

pub struct MirrorEditor;

impl StepEditor for MirrorEditor {
  fn title(&self) -> &'static str {
    "Mirror"
  }

  fn icon(&self) -> &'static str {
    "daidalos-mirror-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    vec![
      optional_refs_field(
        BODIES,
        "Bodies",
        "The bodies to mirror; the image is joined to the body",
        RefKind::Body,
      ),
      optional_refs_field(
        FEATURES,
        "Features",
        "Earlier joins and cuts to repeat on the other side",
        RefKind::Feature,
      ),
      ref_field(
        PLANE,
        "Mirror plane",
        "An origin or construction plane, or click a flat face",
        RefKind::Plane,
        false,
      ),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(BODIES, FieldValue::Refs(Vec::new()));
    values.set(FEATURES, FieldValue::Refs(Vec::new()));
    values.set(PLANE, FieldValue::Refs(Vec::new()));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Mirror(step) = kind else {
      return Err("This step is not a mirror.".to_string());
    };
    let mut values = self.defaults(document);
    let bodies = step.bodies.iter().copied().map(RefValue::Body).collect();
    values.set(BODIES, FieldValue::Refs(bodies));
    let features = step.features.iter().copied().map(RefValue::Feature).collect();
    values.set(FEATURES, FieldValue::Refs(features));
    values.set(PLANE, FieldValue::Refs(vec![RefValue::Plane(step.plane.clone())]));
    Ok(values)
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Body => candidates::bodies(document),
      RefKind::Feature => candidates::features(document),
      RefKind::Plane => candidates::planes(document),
      _ => Vec::new(),
    }
  }

  fn validate(&self, values: &FormValues, _: &Document) -> Vec<FormProblem> {
    if bodies_in(values, BODIES).is_empty() && features_in(values, FEATURES).is_empty() {
      return vec![FormProblem::on(BODIES, "Select bodies or features to mirror.")];
    }
    Vec::new()
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let (bodies, features) = (bodies_in(values, BODIES), features_in(values, FEATURES));
    if bodies.is_empty() && features.is_empty() {
      return Err(FormProblem::on(BODIES, "Select bodies or features to mirror."));
    }
    let plane = plane_in(values, PLANE).ok_or_else(|| FormProblem::on(PLANE, "Select the mirror plane."))?;
    Ok(StepKind::Mirror(MirrorStep {
      bodies,
      features,
      plane,
    }))
  }

  fn overlay_with(
    &self,
    values: &FormValues,
    _: &Document,
    preview: Option<(&Model, daidalos_model::document::StepId)>,
  ) -> Vec<OverlayItem> {
    let Some(plane) = plane_in(values, PLANE) else {
      return Vec::new();
    };
    overlays::plane_ref(&plane, preview.map(|(model, _)| model), "Mirror plane")
  }
}
