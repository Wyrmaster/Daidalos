//! Stable references to faces and edges (T-15), the "topological naming" of the model.
//!
//! OpenCascade reports no history, so a reference is made of three things (see [`FaceRef`](crate::document::FaceRef)):
//! the step whose result it belongs to, a key (`f12` / `e3`: the index in the kernel's deterministic enumeration) and
//! a geometric signature taken when the reference was made (kind, centroid, area or length, normal or direction).
//!
//! Resolution against a body ([`BodyTopology`]) works in this order:
//!
//! 1. The key's face or edge is accepted at once when its signature is still the same (nothing changed).
//! 2. Otherwise every face or edge that can be the same one (same kind, same orientation) is scored by how far its
//!    centroid moved and how much its size changed. A candidate that is practically unchanged wins even when the key
//!    points elsewhere (a feature inserted earlier renumbered the faces).
//! 3. Otherwise the key is kept only when it points at the only compatible candidate (a resized box keeps its faces
//!    even though they moved a lot), or when its score is at most 3, no other candidate is clearly better (twice as
//!    good plus 0.05) and none ties with it (within 5 percent). A key that is beaten is dropped; a tie is ambiguous.
//! 4. Without a usable key the best candidate is taken if its score is at most 3 and it is clearly better than the
//!    second best.
//! 5. Otherwise the reference fails with a [`NamingError`] that names the step, the kind of thing and its signature:
//!    nothing was found, or two candidates were equally good (never a silent guess).
//!
//! The rules are heuristics: the key helps a reference to a face that moved and settles nothing between equals.
//!
//! A reference without a signature (written by hand) is resolved by its key alone. Garbage in a reference (bad key,
//! out-of-range index, NaN or infinite numbers) is an error, never a panic.

mod matcher;
mod topology;

pub use matcher::{MatchFailure, Subject};
pub use topology::BodyTopology;

use crate::document::{BodyId, GeometryHint, StepId};

/// Why a reference could not be resolved.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum NamingError {
  /// The key is not `f<number>` / `e<number>` of the right letter.
  #[error("the key '{key}' of {what} reference to step {step} is not valid")]
  BadKey {
    /// The kind of reference (`a face`, `an edge`).
    what: &'static str,
    /// The step of the reference.
    step: StepId,
    /// The key as stored (shortened).
    key: String,
  },
  /// The stored signature holds numbers that are not finite.
  #[error("the geometry stored with {what} reference to step {step} is not valid (a number is not finite)")]
  BadSignature {
    /// The kind of reference.
    what: &'static str,
    /// The step of the reference.
    step: StepId,
  },
  /// Nothing in the body is the referenced face or edge any more.
  #[error("{what} that step {step} made ({description}) no longer exists in the body")]
  Missing {
    /// The kind of reference.
    what: &'static str,
    /// The step of the reference.
    step: StepId,
    /// The signature in words.
    description: String,
  },
  /// Several faces or edges match equally well.
  #[error("{what} that step {step} made ({description}) is ambiguous: {candidates} candidates match equally well")]
  Ambiguous {
    /// The kind of reference.
    what: &'static str,
    /// The step of the reference.
    step: StepId,
    /// The signature in words.
    description: String,
    /// How many candidates tie.
    candidates: usize,
  },
  /// The model has no solid body with this id (it vanished, or it is a mesh body).
  #[error("body {0} is not a solid body of the model")]
  UnknownBody(BodyId),
  /// The kernel could not describe the body.
  #[error("cannot read the topology of the body: {0}")]
  Kernel(String),
}

/// The signature in words for messages: `plane face, area 100, centroid (5, 0, 10)`.
pub fn describe(subject: Subject, hint: Option<&GeometryHint>) -> String {
  let Some(hint) = hint else {
    return "no signature stored".to_string();
  };
  let kind = hint.kind.map_or_else(
    || subject.noun().to_string(),
    |kind| format!("{kind:?} {}", subject.noun()),
  );
  let [x, y, z] = hint.centroid;
  format!(
    "{}, {} {}, centroid ({}, {}, {})",
    kind.to_lowercase(),
    subject.measure_name(),
    short(hint.measure),
    short(x),
    short(y),
    short(z)
  )
}

fn short(value: f64) -> String {
  if value.is_finite() {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
  } else {
    "?".to_string()
  }
}
