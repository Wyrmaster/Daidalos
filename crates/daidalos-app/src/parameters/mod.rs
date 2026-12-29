//! The Parameters dialog (T-41): a table of the user parameters (name, expression, value, unit, comment) with live
//! validation. The rows are plain data in `draft.rs`; applying them is one undo step.

pub mod dialog;
pub mod draft;

#[cfg(test)]
mod tests {
  use std::path::Path;

  /// Every numeric field of the application is a text field checked by the expression language (`forms/expr.rs`, the
  /// sketch dimension and numeric entries), so a parameter name works everywhere. A spin button or a scale would take
  /// numbers only; this keeps one from slipping in.
  #[test]
  fn no_numeric_field_bypasses_the_expression_language() {
    fn sources(directory: &Path, found: &mut Vec<std::path::PathBuf>) {
      for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
          sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
          found.push(path);
        }
      }
    }
    let mut files = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    assert!(files.len() > 50);
    let banned = ["gtk::SpinButton", "gtk::Scale", "adw::SpinRow"];
    for file in files.iter().filter(|file| !file.ends_with("parameters/mod.rs")) {
      let text = std::fs::read_to_string(file).unwrap();
      for word in banned {
        assert!(!text.contains(word), "{} uses {word}", file.display());
      }
    }
  }
}
