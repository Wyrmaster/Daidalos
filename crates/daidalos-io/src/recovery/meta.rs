//! The sidecar `<recovery file>.json`: where the document came from. It is only a hint; everything in it is cut,
//! cleaned and optional, and a missing or broken sidecar never stops a recovery.

use std::fs::Permissions;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde_json::{Value, json};

use crate::project::ProjectError;
use crate::project::atomic::write_atomically;

use super::dir::{FILE_MODE, open_private};
use super::error::RecoveryError;

const MAX_SIDECAR_BYTES: u64 = 16 * 1024;
const MAX_PATH_CHARS: usize = 1024;
const MAX_VERSION_CHARS: usize = 64;

/// What the sidecar says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Meta {
  pub original_path: Option<String>,
  pub saved_at: Option<u64>,
  pub app_version: Option<String>,
}

pub(super) fn write(path: &Path, meta: &Meta) -> Result<(), RecoveryError> {
  let value = json!({
    "original_path": meta.original_path,
    "saved_at": meta.saved_at,
    "app_version": meta.app_version,
  });
  let text = value.to_string();
  write_atomically(path, |file| {
    file
      .set_permissions(Permissions::from_mode(FILE_MODE))
      .and_then(|()| file.write_all(text.as_bytes()))
      .map_err(|error| ProjectError::io("cannot write the recovery note", error))
  })
  .map_err(RecoveryError::from)
}

/// Letters that only steer the display (bidirectional controls, zero-width and invisible format characters).
fn is_invisible(c: char) -> bool {
  matches!(
    c,
    '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}'
  )
}

fn clean(value: Option<&Value>, max_chars: usize) -> Option<String> {
  let text: String = value?
    .as_str()?
    .chars()
    .filter(|c| !c.is_control() && !is_invisible(*c))
    .take(max_chars)
    .collect();
  if text.is_empty() { None } else { Some(text) }
}

/// The sidecar of a recovery file; empty when there is none or it is not usable.
pub(super) fn read(path: &Path) -> Meta {
  let Some((file, metadata)) = open_private(path) else {
    return Meta::default();
  };
  let mut bytes = Vec::new();
  let read = file.take(MAX_SIDECAR_BYTES + 1).read_to_end(&mut bytes);
  if metadata.len() > MAX_SIDECAR_BYTES || read.is_err() || bytes.len() as u64 > MAX_SIDECAR_BYTES {
    return Meta::default();
  }
  let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
    return Meta::default();
  };
  Meta {
    original_path: clean(value.get("original_path"), MAX_PATH_CHARS),
    saved_at: value.get("saved_at").and_then(Value::as_u64),
    app_version: clean(value.get("app_version"), MAX_VERSION_CHARS),
  }
}
