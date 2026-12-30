//! The Fillet and Chamfer dialogs (AC-4.4): the edges (picked in the viewport, several; a face adds all its edges; an option
//! takes the tangent chain of every edge), the radius or distance, with the live preview showing what the kernel makes
//! of it (a radius that is too large is shown as the kernel's message).

use daidalos_model::document::{BodyId, Document, EdgeDressUp, EdgeRef, StepKind};
use glam::Vec3;

use super::capture::PickRules;
use super::editor::StepEditor;
use super::expr::ExprKind;
use super::field::{FieldDesc, FieldValue, FormProblem, FormValues, RefKind, RefValue};
use super::handle_geometry::{HandleContext, across, to_vec};
use super::handles::HandleSpec;
use super::helpers::{expression_field, expression_of, flag_field, ref_field};
use daidalos_kernel::MAX_SIZE;

pub const EDGES: &str = "edges";
pub const CHAIN: &str = "chain";
pub const SIZE: &str = "size";

/// The smallest radius or distance (mm) the dialog accepts.
const MIN_SIZE: f64 = 1e-3;

/// Fillet or chamfer: the two share the payload and the fields; the chamfer cuts equal distances on both faces.
pub struct DressUpEditor {
  chamfer: bool,
}

impl DressUpEditor {
  pub const fn fillet() -> Self {
    Self { chamfer: false }
  }

  pub const fn chamfer() -> Self {
    Self { chamfer: true }
  }
}

fn edges_in(values: &FormValues) -> Vec<EdgeRef> {
  values
    .refs(EDGES)
    .iter()
    .filter_map(|value| match value {
      RefValue::Edge(edge) => Some(edge.clone()),
      _ => None,
    })
    .collect()
}

/// The body the edges belong to; they all have to belong to the same one.
fn body_of(edges: &[EdgeRef]) -> Result<BodyId, FormProblem> {
  let mut bodies = edges.iter().map(|edge| edge.body);
  let Some(Some(first)) = bodies.next() else {
    return Err(FormProblem::on(
      EDGES,
      "The edges do not say which body they belong to.",
    ));
  };
  if bodies.all(|body| body == Some(first)) {
    Ok(first)
  } else {
    Err(FormProblem::on(EDGES, "Pick the edges of one body."))
  }
}

impl StepEditor for DressUpEditor {
  fn title(&self) -> &'static str {
    if self.chamfer { "Chamfer" } else { "Fillet" }
  }

  fn icon(&self) -> &'static str {
    if self.chamfer {
      "daidalos-chamfer-symbolic"
    } else {
      "daidalos-fillet-symbolic"
    }
  }

  fn fields(&self) -> Vec<FieldDesc> {
    let (label, hint) = if self.chamfer {
      ("Distance", "How far the bevel reaches along both faces")
    } else {
      ("Radius", "The radius of the round")
    };
    vec![
      ref_field(
        EDGES,
        "Edges",
        "Switch Select on and click edges (a face adds all its edges)",
        RefKind::Edge,
        true,
      ),
      flag_field(
        CHAIN,
        "Tangent chain",
        "A picked edge brings the edges that continue it without a corner",
      ),
      expression_field(SIZE, label, hint, ExprKind::Length, Some((MIN_SIZE, MAX_SIZE))),
    ]
  }

  fn defaults(&self, _: &Document) -> FormValues {
    let mut values = FormValues::default();
    values.set(EDGES, FieldValue::Refs(Vec::new()));
    values.set(CHAIN, FieldValue::Bool(false));
    values.set(SIZE, FieldValue::Text("1 mm".to_string()));
    values
  }

  fn load(&self, kind: &StepKind, document: &Document) -> Result<FormValues, String> {
    let step = match (kind, self.chamfer) {
      (StepKind::Fillet(step), false) | (StepKind::Chamfer(step), true) => step,
      _ => return Err(format!("This step is not a {}.", self.title().to_lowercase())),
    };
    let mut values = self.defaults(document);
    let edges = step.edges.iter().cloned().map(RefValue::Edge).collect();
    values.set(EDGES, FieldValue::Refs(edges));
    values.set(SIZE, FieldValue::Text(step.size.as_str().to_string()));
    Ok(values)
  }

  fn pick_rules(&self, field: &str, values: &FormValues) -> PickRules {
    PickRules {
      tangent_chain: field == EDGES && values.flag(CHAIN),
      face_edges: field == EDGES,
    }
  }

  fn hint(&self, field: &str, values: &FormValues, _: &Document) -> Option<String> {
    if field != EDGES {
      return None;
    }
    let count = values.refs(EDGES).len();
    Some(match count {
      0 => "Switch Select on and click edges (a face adds all its edges)".to_string(),
      1 => "1 edge. Click more edges, or an edge again to take it off.".to_string(),
      many => format!("{many} edges. Click more edges, or an edge again to take it off."),
    })
  }

  /// One arrow at the first picked edge, across it, drives the radius or the distance (AC-26.4).
  fn handles(&self, values: &FormValues, _: &Document, _: &HandleContext) -> Vec<HandleSpec> {
    let Some(hint) = edges_in(values).first().and_then(|edge| edge.hint.clone()) else {
      return Vec::new();
    };
    let direction = hint.normal.map_or(Vec3::X, |direction| across(to_vec(direction)));
    vec![HandleSpec::arrow(SIZE, SIZE, (to_vec(hint.centroid), direction), 1.0)]
  }

  fn build(&self, values: &FormValues, _: &Document) -> Result<StepKind, FormProblem> {
    let edges = edges_in(values);
    let body = body_of(&edges)?;
    let step = EdgeDressUp {
      body,
      edges,
      size: expression_of(values, SIZE)?,
    };
    Ok(if self.chamfer {
      StepKind::Chamfer(step)
    } else {
      StepKind::Fillet(step)
    })
  }
}
