//! The Sweep dialog (AC-4.3): the profile, the path (a chain of sketch curves), how the profile is oriented along it and
//! the operation with its target body.

use daidalos_model::document::{Document, StepId, StepKind, SweepFrame, SweepStep};
use daidalos_model::rebuild::Model;

use super::candidates;
use super::editor::StepEditor;
use super::field::{FieldDesc, FieldKind, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::operation;
use super::overlays;
use super::profiles::profiles_of;
use crate::session::EditResult;
use crate::tools::overlay::OverlayItem;

pub const PROFILE: &str = "profile";
pub const PATH: &str = "path";
pub const FRAME: &str = "frame";

/// The entries of the frame choice, in the order of `FRAMES`.
const FRAME_NAMES: [&str; 3] = ["Corrected Frenet", "Frenet", "Fixed"];
const FRAMES: [SweepFrame; 3] = [SweepFrame::CorrectedFrenet, SweepFrame::Frenet, SweepFrame::Fixed];

pub struct SweepEditor;

fn frame_index(frame: SweepFrame) -> usize {
  FRAMES.iter().position(|known| *known == frame).unwrap_or(0)
}

impl StepEditor for SweepEditor {
  fn title(&self) -> &'static str {
    "Sweep"
  }

  fn icon(&self) -> &'static str {
    "daidalos-sweep-symbolic"
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let mut fields = vec![
      FieldDesc {
        id: PROFILE,
        label: "Profile",
        hint: "A closed region of a sketch, across the start of the path",
        kind: FieldKind::Reference {
          kind: RefKind::Profile,
          multiple: false,
        },
        range: None,
      },
      FieldDesc {
        id: PATH,
        label: "Path",
        hint: "Lines, arcs and circles of a sketch that touch end to end",
        kind: FieldKind::Reference {
          kind: RefKind::Path,
          multiple: false,
        },
        range: None,
      },
      FieldDesc {
        id: FRAME,
        label: "Orientation",
        hint: "",
        kind: FieldKind::Choice(FRAME_NAMES.to_vec()),
        range: None,
      },
    ];
    fields.extend(operation::fields());
    fields
  }

  fn defaults(&self, document: &Document) -> FormValues {
    let mut values = FormValues::default();
    let profiles = profiles_of(document);
    let preselected = match profiles.as_slice() {
      [only] => vec![RefValue::Profile(only.reference)],
      _ => Vec::new(),
    };
    values.set(PROFILE, FieldValue::Refs(preselected));
    values.set(PATH, FieldValue::Refs(Vec::new()));
    values.set(FRAME, FieldValue::Choice(0));
    operation::set_defaults(&mut values);
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let StepKind::Sweep(step) = kind else {
      return Err("This step is not a sweep.".to_string());
    };
    let mut values = self.defaults(document);
    values.set(PROFILE, FieldValue::Refs(vec![RefValue::Profile(step.profile)]));
    values.set(PATH, FieldValue::Refs(vec![RefValue::Path(step.path.clone())]));
    values.set(FRAME, FieldValue::Choice(frame_index(step.frame)));
    operation::load(&mut values, &step.operation);
    Ok(values)
  }

  fn is_visible(&self, field: &str, values: &FormValues) -> bool {
    operation::is_visible(field, values)
  }

  fn hint(&self, field: &str, values: &FormValues, _: &Document) -> Option<String> {
    if field != FRAME {
      return None;
    }
    Some(
      match FRAMES[values.choice(FRAME).min(FRAMES.len() - 1)] {
        SweepFrame::CorrectedFrenet => "Follows the path without twisting (the usual choice)",
        SweepFrame::Frenet => "Turns with the curvature of the path; can twist on straight parts",
        SweepFrame::Fixed => "The profile keeps its orientation along the path",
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
      RefKind::Path => candidates::paths(document),
      _ => Vec::new(),
    }
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let Some(RefValue::Profile(profile)) = values.refs(PROFILE).first() else {
      return Err(FormProblem::on(PROFILE, "Select a profile."));
    };
    let Some(RefValue::Path(path)) = values.refs(PATH).first() else {
      return Err(FormProblem::on(PATH, "Select the path."));
    };
    Ok(StepKind::Sweep(SweepStep {
      profile: *profile,
      path: path.clone(),
      frame: FRAMES[values.choice(FRAME).min(FRAMES.len() - 1)],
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
    match values.refs(PATH).first() {
      Some(RefValue::Path(path)) => overlays::path(document, path, preview.map(|(model, _)| model)),
      _ => Vec::new(),
    }
  }
}
