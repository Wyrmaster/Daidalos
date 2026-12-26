//! Version derivation from `git describe` output. Shared by `build.rs` and the unit tests.

/// Version used when no `v*` tag is reachable.
pub const FALLBACK_VERSION: &str = "0.0.0-dev";

/// Extracts `major.minor.patch` from `git describe` output such as `v1.2.3` or `v1.2.3-4-gabc123`.
pub fn parse_describe(describe: &str) -> Option<String> {
  let tag = describe.trim().strip_prefix('v')?;
  let core = tag.split(['-', '+']).next()?;
  let parts: Vec<&str> = core.split('.').collect();
  let valid = parts.len() == 3
    && parts
      .iter()
      .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
  valid.then(|| core.to_string())
}

/// Returns `(version, build)`: `major.minor.patch` and `major.minor.patch.build`.
pub fn resolve(describe: Option<&str>, build_number: Option<&str>) -> (String, String) {
  let build_number = build_number.and_then(|n| n.trim().parse::<u32>().ok()).unwrap_or(0);
  match describe.and_then(parse_describe) {
    Some(version) => {
      let build = format!("{version}.{build_number}");
      (version, build)
    }
    None => (
      FALLBACK_VERSION.to_string(),
      format!("{FALLBACK_VERSION}.{build_number}"),
    ),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parses_plain_tag() {
    assert_eq!(parse_describe("v1.2.3").as_deref(), Some("1.2.3"));
  }

  #[test]
  fn parses_tag_with_commit_distance() {
    assert_eq!(parse_describe("v1.2.3-4-gabc123\n").as_deref(), Some("1.2.3"));
  }

  #[test]
  fn pre_release_tag_yields_core_version() {
    assert_eq!(parse_describe("v1.2.3-rc1").as_deref(), Some("1.2.3"));
  }

  #[test]
  fn rejects_invalid_tags() {
    assert_eq!(parse_describe("1.2.3"), None);
    assert_eq!(parse_describe("v1.2"), None);
    assert_eq!(parse_describe("v1.x.3"), None);
    assert_eq!(parse_describe(""), None);
  }

  #[test]
  fn resolves_with_build_number() {
    assert_eq!(
      resolve(Some("v1.1.0"), Some("5")),
      ("1.1.0".to_string(), "1.1.0.5".to_string())
    );
  }

  #[test]
  fn defaults_build_number_to_zero() {
    assert_eq!(resolve(Some("v1.1.0"), None).1, "1.1.0.0");
    assert_eq!(resolve(Some("v1.1.0"), Some("x")).1, "1.1.0.0");
  }

  #[test]
  fn falls_back_without_tag() {
    assert_eq!(
      resolve(None, Some("7")),
      ("0.0.0-dev".to_string(), "0.0.0-dev.7".to_string())
    );
  }
}
