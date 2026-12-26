//! Resolving the face and edge references of a step against the bodies (see [`crate::naming`]).

use std::sync::Arc;

use daidalos_kernel::Shape;

use super::context::Exec;
use super::error::{StepError, StepResult};
use crate::document::{BodyId, EdgeRef, FaceRef, StepId};
use crate::naming::{BodyTopology, NamingError};

/// Resolves a reference in one body; the flag asks for an unchanged signature only.
type Resolver<'r> = &'r dyn Fn(&BodyTopology, bool) -> Result<usize, NamingError>;

impl Exec<'_> {
  /// The indices of faces in the current shape of `body`.
  pub fn resolve_faces(&self, references: &[FaceRef], body: BodyId) -> StepResult<(Arc<Shape>, Vec<usize>)> {
    let shape = self.body_shape(body)?;
    let topology = BodyTopology::new(self.kernel, &shape);
    let indices = references
      .iter()
      .map(|reference| topology.resolve_face(reference).map_err(StepError::from))
      .collect::<StepResult<Vec<_>>>()?;
    Ok((shape, indices))
  }

  /// The indices of edges in the current shape of `body`.
  pub fn resolve_edges(&self, references: &[EdgeRef], body: BodyId) -> StepResult<(Arc<Shape>, Vec<usize>)> {
    let shape = self.body_shape(body)?;
    let topology = BodyTopology::new(self.kernel, &shape);
    let indices = references
      .iter()
      .map(|reference| topology.resolve_edge(reference).map_err(StepError::from))
      .collect::<StepResult<Vec<_>>>()?;
    Ok((shape, indices))
  }

  /// A face that is not tied to a body of the step (a sketch plane, an extent target): it is looked for in the result
  /// of the step that made the reference.
  pub fn locate_face(&self, reference: &FaceRef) -> StepResult<(Arc<Shape>, usize)> {
    self.locate(reference.step, reference.body, &|topology, exact| {
      if exact {
        topology.resolve_face_exact(reference)
      } else {
        topology.resolve_face(reference)
      }
    })
  }

  /// An edge that is not tied to a body of the step; see [`Exec::locate_face`].
  pub fn locate_edge(&self, reference: &EdgeRef) -> StepResult<(Arc<Shape>, usize)> {
    self.locate(reference.step, reference.body, &|topology, exact| {
      if exact {
        topology.resolve_edge_exact(reference)
      } else {
        topology.resolve_edge(reference)
      }
    })
  }

  fn locate(&self, step: StepId, body: Option<BodyId>, resolve: Resolver) -> StepResult<(Arc<Shape>, usize)> {
    let shapes: Vec<Arc<Shape>> = self
      .output_of(step)?
      .bodies
      .iter()
      .filter(|(id, _)| body.is_none_or(|wanted| wanted == **id))
      .map(|(_, shape)| Arc::clone(shape))
      .collect();
    // Without a body to go by, a guess could land in the wrong body: only unchanged signatures count.
    let exact = body.is_none() && shapes.len() > 1;
    let mut found = Vec::new();
    let mut first_error = None;
    for shape in shapes {
      match resolve(&BodyTopology::new(self.kernel, &shape), exact) {
        Ok(index) => found.push((shape, index)),
        Err(error) => {
          first_error.get_or_insert(error);
        }
      }
    }
    self.single(step, found, first_error)
  }

  fn single(
    &self,
    step: StepId,
    mut found: Vec<(Arc<Shape>, usize)>,
    first_error: Option<NamingError>,
  ) -> StepResult<(Arc<Shape>, usize)> {
    let name = self.step_name(step);
    match (found.len(), first_error) {
      (1, _) => Ok(found.remove(0)),
      (0, Some(error)) => Err(error.into()),
      (0, None) => Err(StepError::failed(format!(
        "step {name} left no body to take the reference from"
      ))),
      (count, _) => Err(StepError::failed(format!(
        "a reference to step {name} matches in {count} bodies; name the body"
      ))),
    }
  }
}
