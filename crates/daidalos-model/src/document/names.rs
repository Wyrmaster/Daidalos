//! Name rules: steps, bodies and parameters have unique names.

use super::error::{DocumentError, DocumentResult};

/// The longest name of a step or body in characters.
pub const MAX_NAME_CHARS: usize = 100;

/// Checks that a step or body name can be shown and used: not empty, no padding, no control characters.
pub fn check_name(name: &str) -> DocumentResult<()> {
  let reason = if name.is_empty() {
    Some("it is empty")
  } else if name.trim() != name {
    Some("it starts or ends with a blank")
  } else if name.chars().count() > MAX_NAME_CHARS {
    Some("it is too long")
  } else if name.chars().any(char::is_control) {
    Some("it contains a control character")
  } else {
    None
  };
  match reason {
    Some(reason) => Err(DocumentError::InvalidName {
      name: name.chars().take(MAX_NAME_CHARS).collect(),
      reason,
    }),
    None => Ok(()),
  }
}

/// Whether two names are the same for the uniqueness rule (letter case does not matter).
pub fn same_name(a: &str, b: &str) -> bool {
  a.chars()
    .flat_map(char::to_lowercase)
    .eq(b.chars().flat_map(char::to_lowercase))
}

/// The form of a name that is compared for uniqueness.
pub fn name_key(name: &str) -> String {
  name.chars().flat_map(char::to_lowercase).collect()
}

/// `base` if no name is taken by it, else `base 2`, `base 3`, ...
pub fn unique_name<'a>(base: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
  let is_free = |candidate: &str| !taken.clone().any(|name| same_name(name, candidate));
  if is_free(base) {
    return base.to_string();
  }
  (2..)
    .map(|number| format!("{base} {number}"))
    .find(|candidate| is_free(candidate))
    .unwrap_or_else(|| base.to_string())
}

/// The longest name of an embedded file.
pub const MAX_ASSET_CHARS: usize = 128;

/// Checks the name of an embedded file (`imports/<name>`): plain, no path parts.
pub fn check_asset_name(name: &str) -> DocumentResult<()> {
  let ok = !name.is_empty()
    && name.chars().count() <= MAX_ASSET_CHARS
    && !name.contains("..")
    && name
      .chars()
      .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    && !name.starts_with('.');
  if ok {
    Ok(())
  } else {
    Err(DocumentError::InvalidName {
      name: name.chars().take(MAX_NAME_CHARS).collect(),
      reason: "an embedded file name has letters, digits, '.', '_' and '-' only",
    })
  }
}
