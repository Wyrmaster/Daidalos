//! Names of recovery files: `<session>-<number>-<label>.daidalos`, with a `.json` sidecar and a `<session>.lock`.

use std::ffi::OsStr;
use std::path::Path;

use crate::project::PROJECT_EXTENSION;

const SESSION_CHARS: usize = 16;
const MAX_LABEL_CHARS: usize = 48;
const MAX_PARSED_LABEL_CHARS: usize = 64;
const MIN_NUMBER_DIGITS: usize = 6;
const MAX_NUMBER_DIGITS: usize = 10;

/// What a recovery file name says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Parsed {
  pub session: String,
  pub number: u64,
}

pub(super) fn is_session_id(text: &str) -> bool {
  text.len() == SESSION_CHARS && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The name of the original project, reduced to ASCII letters, digits, `-` and `_` and cut to 48 characters.
pub(super) fn label(original: Option<&Path>) -> String {
  let stem = original
    .and_then(Path::file_stem)
    .map(|stem| stem.to_string_lossy().into_owned())
    .unwrap_or_default();
  let plain: String = stem
    .chars()
    .take(MAX_LABEL_CHARS)
    .map(|c| {
      if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
        c
      } else {
        '_'
      }
    })
    .collect();
  if plain.is_empty() { "untitled".into() } else { plain }
}

pub(super) fn file_name(session: &str, number: u64, label: &str) -> String {
  format!("{session}-{number:06}-{label}.{PROJECT_EXTENSION}")
}

pub(super) fn sidecar_name(file_name: &str) -> String {
  format!("{file_name}.json")
}

pub(super) fn lock_name(session: &str) -> String {
  format!("{session}.lock")
}

fn plain_label(label: &str) -> bool {
  (1..=MAX_PARSED_LABEL_CHARS).contains(&label.len())
    && label
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn plain_number(number: &str) -> Option<u64> {
  let digits = (MIN_NUMBER_DIGITS..=MAX_NUMBER_DIGITS).contains(&number.len());
  if digits && number.bytes().all(|b| b.is_ascii_digit()) {
    number.parse().ok()
  } else {
    None
  }
}

/// The parts of a recovery file name, or `None` for any other name.
pub(super) fn parse(name: &OsStr) -> Option<Parsed> {
  let text = name.to_str()?;
  let stem = text.strip_suffix(&format!(".{PROJECT_EXTENSION}"))?;
  let (session, rest) = stem.split_at_checked(SESSION_CHARS)?;
  let (number, label) = rest.strip_prefix('-')?.split_once('-')?;
  if !is_session_id(session) || !plain_label(label) {
    return None;
  }
  Some(Parsed {
    session: session.to_string(),
    number: plain_number(number)?,
  })
}

fn all_digits(text: &str) -> bool {
  !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn plain_tail(tail: &str) -> bool {
  tail.starts_with('-')
    && tail
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// The session of a temporary file the atomic writer left behind (`.<name cut to 100 bytes>.<pid>.<n>.tmp` of a
/// recovery file or note), or `None` for any other name.
pub(super) fn parse_temp(name: &OsStr) -> Option<String> {
  let stem = name.to_str()?.strip_prefix('.')?.strip_suffix(".tmp")?;
  let (rest, counter) = stem.rsplit_once('.')?;
  let (target, pid) = rest.rsplit_once('.')?;
  let (session, tail) = target.split_at_checked(SESSION_CHARS)?;
  let valid = all_digits(counter) && all_digits(pid) && plain_tail(tail) && is_session_id(session);
  valid.then(|| session.to_string())
}
