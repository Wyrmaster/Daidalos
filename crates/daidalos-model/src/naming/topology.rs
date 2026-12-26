//! Faces and edges of one body as the kernel describes them, with the conversion to and from references.

use std::cell::OnceCell;

use daidalos_kernel::{EdgeInfo, FaceInfo, Kernel, Shape, SurfaceKind};

use super::matcher::{MatchFailure, Subject, resolve, resolve_exact};
use super::{NamingError, describe};
use crate::document::{BodyId, EdgeRef, FaceRef, GeometryHint, GeometryKind, StepId};

const MAX_KEY_DIGITS: usize = 12;
const MAX_KEY_CHARS_SHOWN: usize = 40;

/// A matching rule: [`resolve`] or [`resolve_exact`].
type Matcher = fn(Subject, Option<usize>, Option<&GeometryHint>, &[GeometryHint]) -> Result<usize, MatchFailure>;

type Signatures = Result<Vec<GeometryHint>, NamingError>;

/// The faces and edges of a shape, described once (bulk queries) when first needed. Holds the kernel guard by
/// reference, so it can only exist while the caller holds the lock.
pub struct BodyTopology<'a> {
  kernel: &'a Kernel,
  shape: &'a Shape,
  faces: OnceCell<Signatures>,
  edges: OnceCell<Signatures>,
}

fn unit(vector: [f64; 3]) -> Option<[f64; 3]> {
  let length = vector.iter().map(|component| component * component).sum::<f64>().sqrt();
  (length.is_finite() && length > 1e-12).then(|| vector.map(|component| component / length))
}

fn face_kind(surface: SurfaceKind) -> GeometryKind {
  match surface {
    SurfaceKind::Plane => GeometryKind::Plane,
    SurfaceKind::Cylinder => GeometryKind::Cylinder,
    SurfaceKind::Cone => GeometryKind::Cone,
    SurfaceKind::Sphere => GeometryKind::Sphere,
    SurfaceKind::Torus => GeometryKind::Torus,
    SurfaceKind::Other => GeometryKind::Surface,
  }
}

fn face_signature(info: &FaceInfo) -> GeometryHint {
  let planar = info.surface == SurfaceKind::Plane;
  GeometryHint {
    centroid: info.centroid,
    measure: info.area,
    normal: if planar { unit(info.normal) } else { None },
    kind: Some(face_kind(info.surface)),
  }
}

fn edge_signature(info: &EdgeInfo) -> GeometryHint {
  let chord = [0, 1, 2].map(|axis| info.end[axis] - info.start[axis]);
  let chord_length = chord.iter().map(|component| component * component).sum::<f64>().sqrt();
  let straight = info.length > 0.0 && chord_length >= info.length * (1.0 - 1e-6);
  GeometryHint {
    centroid: info.centroid,
    measure: info.length,
    normal: unit(chord),
    kind: Some(if straight {
      GeometryKind::Line
    } else {
      GeometryKind::Curve
    }),
  }
}

/// The index in a key such as `f12` (`prefix` is `f` or `e`).
fn parse_key(prefix: char, key: &str) -> Option<usize> {
  let digits = key.strip_prefix(prefix)?;
  let valid = !digits.is_empty() && digits.len() <= MAX_KEY_DIGITS && digits.bytes().all(|byte| byte.is_ascii_digit());
  valid.then(|| digits.parse().ok()).flatten()
}

fn kernel_error(error: daidalos_kernel::KernelError) -> NamingError {
  NamingError::Kernel(error.message().to_string())
}

impl<'a> BodyTopology<'a> {
  /// Describes `shape` lazily; the caller holds the kernel lock.
  pub fn new(kernel: &'a Kernel, shape: &'a Shape) -> Self {
    Self {
      kernel,
      shape,
      faces: OnceCell::new(),
      edges: OnceCell::new(),
    }
  }

  /// The signatures of all faces in kernel order.
  pub fn faces(&self) -> Result<&[GeometryHint], NamingError> {
    let faces = self.faces.get_or_init(|| {
      let infos = self.kernel.face_infos(self.shape).map_err(kernel_error)?;
      Ok(infos.iter().map(face_signature).collect())
    });
    faces.as_deref().map_err(Clone::clone)
  }

  /// The signatures of all edges in kernel order.
  pub fn edges(&self) -> Result<&[GeometryHint], NamingError> {
    let edges = self.edges.get_or_init(|| {
      let infos = self.kernel.edge_infos(self.shape).map_err(kernel_error)?;
      Ok(infos.iter().map(edge_signature).collect())
    });
    edges.as_deref().map_err(Clone::clone)
  }

  /// A reference to face `index` as the result of `step`; `body` says which body it is in, when that matters.
  pub fn face_ref(&self, step: StepId, body: Option<BodyId>, index: usize) -> Result<FaceRef, NamingError> {
    let hint = self.faces()?.get(index).cloned();
    hint
      .ok_or_else(|| missing_index(Subject::Face, step, index))
      .map(|hint| FaceRef {
        step,
        key: format!("f{index}"),
        body,
        hint: Some(hint),
      })
  }

  /// A reference to edge `index`; see [`BodyTopology::face_ref`].
  pub fn edge_ref(&self, step: StepId, body: Option<BodyId>, index: usize) -> Result<EdgeRef, NamingError> {
    let hint = self.edges()?.get(index).cloned();
    hint
      .ok_or_else(|| missing_index(Subject::Edge, step, index))
      .map(|hint| EdgeRef {
        step,
        key: format!("e{index}"),
        body,
        hint: Some(hint),
      })
  }

  /// The index of the face in this body, or why it cannot be found.
  pub fn resolve_face(&self, reference: &FaceRef) -> Result<usize, NamingError> {
    find(
      Subject::Face,
      (reference.step, reference.key.as_str(), reference.hint.as_ref()),
      self.faces()?,
      resolve,
    )
  }

  /// The index of the edge in this body, or why it cannot be found.
  pub fn resolve_edge(&self, reference: &EdgeRef) -> Result<usize, NamingError> {
    find(
      Subject::Edge,
      (reference.step, reference.key.as_str(), reference.hint.as_ref()),
      self.edges()?,
      resolve,
    )
  }

  /// Like [`BodyTopology::resolve_face`] but only for a face whose signature is unchanged.
  pub fn resolve_face_exact(&self, reference: &FaceRef) -> Result<usize, NamingError> {
    let given = (reference.step, reference.key.as_str(), reference.hint.as_ref());
    find(Subject::Face, given, self.faces()?, resolve_exact)
  }

  /// Like [`BodyTopology::resolve_edge`] but only for an edge whose signature is unchanged.
  pub fn resolve_edge_exact(&self, reference: &EdgeRef) -> Result<usize, NamingError> {
    let given = (reference.step, reference.key.as_str(), reference.hint.as_ref());
    find(Subject::Edge, given, self.edges()?, resolve_exact)
  }
}

fn missing_index(subject: Subject, step: StepId, index: usize) -> NamingError {
  NamingError::Missing {
    what: subject.article(),
    step,
    description: format!("{} number {index} does not exist", subject.noun()),
  }
}

/// The step, key and signature of a reference.
type Given<'a> = (StepId, &'a str, Option<&'a GeometryHint>);

fn find(subject: Subject, given: Given, candidates: &[GeometryHint], resolve: Matcher) -> Result<usize, NamingError> {
  let (step, key, hint) = given;
  let prefix = if subject == Subject::Face { 'f' } else { 'e' };
  let what = subject.article();
  let index = parse_key(prefix, key).ok_or_else(|| NamingError::BadKey {
    what,
    step,
    key: key.chars().take(MAX_KEY_CHARS_SHOWN).collect(),
  })?;
  resolve(subject, Some(index), hint, candidates).map_err(|failure| match failure {
    MatchFailure::BadSignature => NamingError::BadSignature { what, step },
    MatchFailure::Missing => NamingError::Missing {
      what,
      step,
      description: describe(subject, hint),
    },
    MatchFailure::Ambiguous(candidates) => NamingError::Ambiguous {
      what,
      step,
      description: describe(subject, hint),
      candidates,
    },
  })
}
