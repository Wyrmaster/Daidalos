//! The Loft dialog (AC-4.3): an ordered list of at least two profiles (added by picking, removed, moved up or down),
//! smooth or ruled, and the operation with its target body.

use daidalos_model::document::{Document, LoftMode, LoftStep, StepId, StepKind};
use daidalos_model::rebuild::Model;

use super::candidates;
use super::editor::StepEditor;
use super::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::operation;
use super::overlays;
use super::profiles::profiles_of;
use crate::session::EditResult;
use crate::tools::overlay::OverlayItem;

pub const PROFILES: &str = "profiles";
pub const MODE: &str = "mode";

/// The fewest profiles a loft goes through.
pub const MIN_PROFILES: usize = 2;

const MODES: [&str; 2] = ["Smooth", "Ruled"];

pub struct LoftEditor;

impl StepEditor for LoftEditor {
  fn title(&self) -> &'static str {
    "Loft"
  }

  fn icon(&self) -> &'static str {
    "daidalos-loft-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let mut fields = vec![
      FieldDesc {
        id: PROFILES,
        label: "Profiles",
        hint: "In the order the loft passes through them",
        kind: FieldKind::List {
          kind: RefKind::Profile,
          min: MIN_PROFILES,
        },
        range: None,
      },
      FieldDesc {
        id: MODE,
        label: "Surface",
        hint: "",
        kind: FieldKind::Choice(MODES.to_vec()),
        range: None,
      },
    ];
    fields.extend(operation::fields());
    fields
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(PROFILES, FieldValue::Refs(Vec::new()));
    values.set(MODE, FieldValue::Choice(0));
    operation::set_defaults(&mut values);
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Loft(step) = kind else {
      return Err("This step is not a loft.".to_string());
    };
    let mut values = self.defaults(document);
    let profiles = step.profiles.iter().cloned().map(RefValue::Profile).collect();
    values.set(PROFILES, FieldValue::Refs(profiles));
    values.set(MODE, FieldValue::Choice(usize::from(step.mode == LoftMode::Ruled)));
    operation::load(&mut values, &step.operation);
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    operation::is_visible(field, values)
  }

  fn hint(&self, field: &str, values: &FormValues, _: &Document) -> Option<String> {
    if field != MODE {
      return None;
    }
    Some(
      if values.choice(MODE) == 1 {
        "Straight surfaces between neighbouring profiles"
      } else {
        "A smooth surface through all the profiles"
      }
      .to_string(),
    )
  }

  fn candidates(&self, _: &str, kind: RefKind, _: &FormValues, document: &Document) -> Vec<(String, RefValue)> {
    match kind {
      RefKind::Profile => profiles_of(document)
        .into_iter()
        .map(|info| (info.label(), RefValue::Profile(info.reference)))
        .collect(),
      RefKind::Body => candidates::bodies(document),
      _ => Vec::new(),
    }
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let profiles: Vec<_> = values
      .refs(PROFILES)
      .iter()
      .filter_map(|value| match value {
        RefValue::Profile(profile) => Some(*profile),
        _ => None,
      })
      .collect();
    if profiles.len() < MIN_PROFILES {
      return Err(FormProblem::on(PROFILES, "A loft needs at least two profiles."));
    }
    Ok(StepKind::Loft(LoftStep {
      profiles,
      mode: if values.choice(MODE) == 1 {
        LoftMode::Ruled
      } else {
        LoftMode::Smooth
      },
      operation: operation::from_values(values)?,
    }))
  }

  fn add(&self, document: &mut Document, kind: StepKind) -> EditResult<StepId> {
    operation::add(document, kind)
  }

  fn replace(&self, document: &mut Document, id: StepId, kind: StepKind) -> EditResult<()> {
    operation::replace(document, id, kind)
  }

  fn overlay_with(
    &self,
    values: &FormValues,
    document: &Document,
    preview: Option<(&Model, StepId)>,
  ) -> Vec<OverlayItem> {
    overlays::numbers(document, values.refs(PROFILES), preview.map(|(model, _)| model))
  }
}
