//! The matching rules of [`resolve`], independent of the kernel: signatures in, an index out.

use crate::document::GeometryHint;

/// Signatures that agree within this relative amount are the same face or edge, untouched.
const EXACT_TOLERANCE: f64 = 1e-6;
/// A candidate this close to the stored signature (see [`score`]) is taken even when the key points elsewhere.
const NEAR_SCORE: f64 = 0.01;
/// The cosine of the largest turn (10 degrees) a face or edge may have made and still be the same one.
const ORIENTATION_LIMIT: f64 = 0.985;
/// The worst score a candidate may have to be taken by the geometric fallback.
const MAX_SCORE: f64 = 3.0;
/// Another candidate within this factor of the key's score is a tie: the key cannot decide.
const TIE_FACTOR: f64 = 1.05;
/// The best must beat the second best by a factor of two plus this much.
const MIN_GAP: f64 = 0.05;

/// What is being matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
  /// A face: the signature has an area and, when planar, a normal.
  Face,
  /// An edge: the signature has a length and, when open, a direction.
  Edge,
}

impl Subject {
  /// `a face` / `an edge`.
  pub fn article(self) -> &'static str {
    match self {
      Self::Face => "a face",
      Self::Edge => "an edge",
    }
  }

  /// `face` / `edge`.
  pub fn noun(self) -> &'static str {
    match self {
      Self::Face => "face",
      Self::Edge => "edge",
    }
  }

  /// `area` / `length`.
  pub fn measure_name(self) -> &'static str {
    match self {
      Self::Face => "area",
      Self::Edge => "length",
    }
  }

  /// A length that scales distances: the side of a square face, the length of an edge.
  fn size(self, measure: f64) -> f64 {
    let size = match self {
      Self::Face => measure.sqrt(),
      Self::Edge => measure,
    };
    size.max(1e-6)
  }

  /// How well two directions agree: 1 for the same direction; edges have no sense, so opposite counts as the same.
  fn alignment(self, a: [f64; 3], b: [f64; 3]) -> f64 {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    match self {
      Self::Face => dot,
      Self::Edge => dot.abs(),
    }
  }
}

/// Why nothing was returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchFailure {
  /// The signature holds numbers that are not finite or a negative size.
  BadSignature,
  /// No candidate can be the one.
  Missing,
  /// This many candidates are equally good.
  Ambiguous(usize),
}

fn is_valid(hint: &GeometryHint) -> bool {
  let numbers = hint.centroid.iter().chain(hint.normal.iter().flatten());
  numbers.chain([&hint.measure]).all(|value| value.is_finite()) && hint.measure >= 0.0 && has_unit_direction(hint)
}

/// A stored normal or direction must be a unit vector (within 1e-3), or the turn between directions means nothing.
fn has_unit_direction(hint: &GeometryHint) -> bool {
  hint
    .normal
    .is_none_or(|n| ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() <= 1e-3)
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
  (0..3).map(|axis| (a[axis] - b[axis]).powi(2)).sum::<f64>().sqrt()
}

fn relative_difference(a: f64, b: f64) -> f64 {
  (a - b).abs() / a.abs().max(b.abs()).max(1e-12)
}

fn same_kind(hint: &GeometryHint, candidate: &GeometryHint) -> bool {
  match (hint.kind, candidate.kind) {
    (Some(a), Some(b)) => a == b,
    _ => true,
  }
}

fn alignment(subject: Subject, hint: &GeometryHint, candidate: &GeometryHint) -> Option<f64> {
  let (a, b) = hint.normal.zip(candidate.normal)?;
  Some(subject.alignment(a, b))
}

/// Whether the candidate can be the referenced face or edge: same kind, orientation turned by at most 10 degrees.
fn compatible(subject: Subject, hint: &GeometryHint, candidate: &GeometryHint) -> bool {
  same_kind(hint, candidate)
    && is_valid(candidate)
    && alignment(subject, hint, candidate).is_none_or(|cosine| cosine >= ORIENTATION_LIMIT)
}

/// How far the candidate is from the signature: the centroid distance in units of the size, the relative change of
/// the size and the turn of the orientation, added up. 0 is the same face.
fn score(subject: Subject, hint: &GeometryHint, candidate: &GeometryHint) -> f64 {
  let moved = distance(hint.centroid, candidate.centroid) / subject.size(hint.measure);
  let resized = relative_difference(hint.measure, candidate.measure);
  let turned = 1.0 - alignment(subject, hint, candidate).unwrap_or(1.0);
  let total = moved + resized + turned;
  if total.is_finite() { total } else { f64::INFINITY }
}

fn is_exact(subject: Subject, hint: &GeometryHint, candidate: &GeometryHint) -> bool {
  let size = subject.size(hint.measure).max(1.0);
  compatible(subject, hint, candidate)
    && distance(hint.centroid, candidate.centroid) <= EXACT_TOLERANCE * size
    && relative_difference(hint.measure, candidate.measure) <= EXACT_TOLERANCE
    && alignment(subject, hint, candidate).is_none_or(|cosine| cosine >= 1.0 - 1e-9)
}

/// The compatible candidates with their scores, best first.
fn rank(subject: Subject, hint: &GeometryHint, candidates: &[GeometryHint]) -> Vec<(usize, f64)> {
  let mut ranked: Vec<(usize, f64)> = candidates
    .iter()
    .enumerate()
    .filter(|(_, candidate)| compatible(subject, hint, candidate))
    .map(|(index, candidate)| (index, score(subject, hint, candidate)))
    .collect();
  ranked.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
  ranked
}

/// The best candidate when it is close enough and clearly better than the rest.
fn clear_best(ranked: &[(usize, f64)]) -> Result<usize, MatchFailure> {
  let &(best, best_score) = ranked.first().ok_or(MatchFailure::Missing)?;
  if best_score > MAX_SCORE {
    return Err(MatchFailure::Missing);
  }
  let limit = best_score * 2.0 + MIN_GAP;
  match ranked.iter().filter(|(_, other)| *other < limit).count() {
    1 => Ok(best),
    tied => Err(MatchFailure::Ambiguous(tied)),
  }
}

/// Like [`resolve`] but only accepts a candidate whose signature is unchanged (the key's, else any other). For
/// references that cannot say which body they are in: a guess would be taken from the wrong body.
pub fn resolve_exact(
  subject: Subject,
  key: Option<usize>,
  hint: Option<&GeometryHint>,
  candidates: &[GeometryHint],
) -> Result<usize, MatchFailure> {
  let Some(hint) = hint else {
    return key
      .filter(|&index| index < candidates.len())
      .ok_or(MatchFailure::Missing);
  };
  if !is_valid(hint) {
    return Err(MatchFailure::BadSignature);
  }
  let exact = |index: &usize| is_exact(subject, hint, &candidates[*index]);
  key
    .filter(|&index| index < candidates.len() && exact(&index))
    .or_else(|| (0..candidates.len()).find(exact))
    .ok_or(MatchFailure::Missing)
}

/// Finds the face or edge a reference stands for among `candidates` (the signatures of all faces or edges of the
/// body, in the kernel's order). `key` is the index from the reference's key.
pub fn resolve(
  subject: Subject,
  key: Option<usize>,
  hint: Option<&GeometryHint>,
  candidates: &[GeometryHint],
) -> Result<usize, MatchFailure> {
  let key = key.filter(|&index| index < candidates.len());
  let Some(hint) = hint else {
    return key.ok_or(MatchFailure::Missing);
  };
  if !is_valid(hint) {
    return Err(MatchFailure::BadSignature);
  }
  if let Some(index) = key.filter(|&index| is_exact(subject, hint, &candidates[index])) {
    return Ok(index);
  }
  let ranked = rank(subject, hint, candidates);
  if let Some(&(best, best_score)) = ranked.first()
    && best_score <= NEAR_SCORE
  {
    return Ok(near_or_key(key, best, &ranked));
  }
  match key_verdict(key, &ranked) {
    Some(verdict) => verdict,
    None => clear_best(&ranked),
  }
}

/// What the key's candidate says: `Some(Ok)` when it is kept, `Some(Err)` when it ties with another candidate, and
/// `None` when the key must be dropped (it points at nothing compatible, is too far off, or another candidate is
/// clearly better).
fn key_verdict(key: Option<usize>, ranked: &[(usize, f64)]) -> Option<Result<usize, MatchFailure>> {
  let key = key?;
  let key_score = ranked.iter().find(|(index, _)| *index == key)?.1;
  if ranked.len() == 1 {
    return Some(Ok(key));
  }
  if key_score > MAX_SCORE || is_beaten(key, key_score, ranked) {
    return None;
  }
  Some(match ties(key, key_score, ranked) {
    0 => Ok(key),
    tied => Err(MatchFailure::Ambiguous(tied + 1)),
  })
}

/// Whether another candidate is clearly better than the key's.
fn is_beaten(key: usize, key_score: f64, ranked: &[(usize, f64)]) -> bool {
  ranked
    .iter()
    .any(|&(index, score)| index != key && score * 2.0 + MIN_GAP < key_score)
}

/// How many other candidates score about as well as the key's.
fn ties(key: usize, key_score: f64, ranked: &[(usize, f64)]) -> usize {
  ranked
    .iter()
    .filter(|&&(index, score)| index != key && score <= key_score * TIE_FACTOR + 1e-9)
    .count()
}

/// Among candidates that are practically unchanged, the key's if it is one of them.
fn near_or_key(key: Option<usize>, best: usize, ranked: &[(usize, f64)]) -> usize {
  key
    .filter(|index| {
      ranked
        .iter()
        .any(|(other, score)| other == index && *score <= NEAR_SCORE)
    })
    .unwrap_or(best)
}
