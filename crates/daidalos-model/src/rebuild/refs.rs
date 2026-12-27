//! Resolving the face and edge references of a step against the bodies (see [`crate::naming`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use daidalos_kernel::Shape;

use super::context::Exec;
use super::error::{StepError, StepResult};
use crate::document::{BodyId, EdgeRef, FaceRef, StepId};
use crate::naming::{BodyTopology, NamingError};

/// Where a reference looks: the step and, when it names one, the body.
type Place = (StepId, Option<BodyId>);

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

  /// The shapes a reference to `step` (and `body`, when it names one) can be in.
  fn candidate_shapes(&self, step: StepId, body: Option<BodyId>) -> StepResult<Vec<Arc<Shape>>> {
    Ok(
      self
        .output_of(step)?
        .bodies
        .iter()
        .filter(|(id, _)| body.is_none_or(|wanted| wanted == **id))
        .map(|(_, shape)| Arc::clone(shape))
        .collect(),
    )
  }

  fn locate(&self, step: StepId, body: Option<BodyId>, resolve: Resolver) -> StepResult<(Arc<Shape>, usize)> {
    let shapes = self.candidate_shapes(step, body)?;
    let topologies: Vec<BodyTopology> = shapes
      .iter()
      .map(|shape| BodyTopology::new(self.kernel, shape))
      .collect();
    self.locate_in(step, body.is_none(), (&shapes, &topologies), resolve)
  }

  /// Resolves in each of the shapes (whose topologies are given, described at most once each).
  fn locate_in(
    &self,
    step: StepId,
    unnamed: bool,
    (shapes, topologies): (&[Arc<Shape>], &[BodyTopology]),
    resolve: Resolver,
  ) -> StepResult<(Arc<Shape>, usize)> {
    // Without a body to go by, a guess could land in the wrong body: only unchanged signatures count.
    let exact = unnamed && shapes.len() > 1;
    let mut found = Vec::new();
    let mut first_error = None;
    for (shape, topology) in shapes.iter().zip(topologies) {
      match resolve(topology, exact) {
        Ok(index) => found.push((Arc::clone(shape), index)),
        Err(error) => {
          first_error.get_or_insert(error);
        }
      }
    }
    self.single(step, found, first_error)
  }

  /// Several edges at once, in the order given. The topology of a body is described once however many edges are in it,
  /// so a face with n edges costs O(n), not O(n^2). A reference to a step that does not come before this one says so.
  pub fn locate_edges(&self, references: &[EdgeRef]) -> Vec<StepResult<(Arc<Shape>, usize)>> {
    let mut shapes: BTreeMap<Place, StepResult<Vec<Arc<Shape>>>> = BTreeMap::new();
    for reference in references {
      shapes
        .entry((reference.step, reference.body))
        .or_insert_with(|| self.candidate_shapes(reference.step, reference.body));
    }
    let topologies: BTreeMap<Place, Vec<BodyTopology>> = shapes
      .iter()
      .filter_map(|(key, found)| {
        let found = found.as_ref().ok()?;
        Some((
          *key,
          found
            .iter()
            .map(|shape| BodyTopology::new(self.kernel, shape))
            .collect(),
        ))
      })
      .collect();
    references
      .iter()
      .map(|reference| {
        let key = (reference.step, reference.body);
        let (Ok(found), Some(topologies)) = (&shapes[&key], topologies.get(&key)) else {
          return Err(StepError::failed(format!(
            "the edge does not exist before this sketch (step {} comes later or is gone)",
            self.step_name(reference.step)
          )));
        };
        let resolve = |topology: &BodyTopology, exact: bool| {
          if exact {
            topology.resolve_edge_exact(reference)
          } else {
            topology.resolve_edge(reference)
          }
        };
        self.locate_in(reference.step, reference.body.is_none(), (found, topologies), &resolve)
      })
      .collect()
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
