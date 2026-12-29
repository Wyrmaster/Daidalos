//! Where a link or an image reference of a page points (AC-11.1, AC-11.9). Pure, so it is tested without a display.

/// The target of a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
  /// A web address or mail address: handed to the system, never loaded by the manual.
  External(String),
  /// A heading on the same page.
  Anchor(String),
  /// Another page (`name` is its file name in `docs/manual/`), at a heading when `anchor` is set.
  Page { name: String, anchor: Option<String> },
}

fn is_external(dest: &str) -> bool {
  ["http://", "https://", "mailto:"]
    .iter()
    .any(|scheme| dest.starts_with(scheme))
}

/// Folds `./` and `x/../` out of a relative path; a path that leaves the manual keeps its leading `..`.
pub fn normalize(path: &str) -> String {
  let mut parts: Vec<&str> = Vec::new();
  for part in path.split('/') {
    match part {
      "" | "." => {}
      ".." if parts.last().is_some_and(|last| *last != "..") => {
        parts.pop();
      }
      other => parts.push(other),
    }
  }
  parts.join("/")
}

/// Resolves `dest` as written in a page (all pages sit in one folder, so a relative path is relative to the manual).
pub fn resolve(dest: &str) -> Target {
  if is_external(dest) {
    return Target::External(dest.to_string());
  }
  match dest.split_once('#') {
    Some(("", anchor)) => Target::Anchor(anchor.to_string()),
    Some((path, anchor)) => Target::Page {
      name: normalize(path),
      anchor: Some(anchor.to_string()),
    },
    None => Target::Page {
      name: normalize(dest),
      anchor: None,
    },
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn external_links_are_kept_as_they_are() {
    for dest in ["https://example.org/a#b", "http://x", "mailto:a@b.c"] {
      assert_eq!(resolve(dest), Target::External(dest.into()));
    }
  }

  #[test]
  fn anchors_and_pages_are_told_apart() {
    assert_eq!(resolve("#fillet"), Target::Anchor("fillet".into()));
    assert_eq!(
      resolve("./tool-reference.md#fillet"),
      Target::Page {
        name: "tool-reference.md".into(),
        anchor: Some("fillet".into())
      }
    );
    assert_eq!(
      resolve("shortcuts.md"),
      Target::Page {
        name: "shortcuts.md".into(),
        anchor: None
      }
    );
  }

  #[test]
  fn paths_are_normalised_and_escapes_stay_visible() {
    assert_eq!(normalize("images/../images/a.png"), "images/a.png");
    assert_eq!(normalize("../secret.md"), "../secret.md");
    assert_eq!(normalize("a/../../b"), "../b");
  }
}
