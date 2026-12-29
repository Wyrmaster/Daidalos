//! The guard of the hard rule (AC-11.13): no screen or desktop capture tool is named in code, scripts or CI. The names are
//! written in pieces below so that this file does not contain them itself.

use std::path::{Path, PathBuf};

/// Words that name a capture tool or interface; a match is a whole word, ignoring case.
fn tool_words() -> Vec<String> {
  [
    ["gr", "im"],
    ["scr", "ot"],
    ["spec", "tacle"],
    ["flame", "shot"],
    ["ma", "im"],
    ["gnome-", "screenshot"],
    ["xdg-desktop-", "portal-screenshot"],
    ["x11", "grab"],
    ["kms", "grab"],
    ["wf-", "recorder"],
    ["pipe", "wire-capture"],
    ["Screen", "Cast"],
    ["xw", "d"],
  ]
  .iter()
  .map(|pieces| pieces.concat().to_lowercase())
  .collect()
}

/// Phrases (several words) that name a capture; a match is a substring, ignoring case.
fn tool_phrases() -> Vec<String> {
  [
    ["x:", "root"],
    ["-window ", "root"],
    ["portal.", "Screenshot"],
    ["org.freedesktop.portal.", "Screen"],
    ["gdk_pixbuf_get_from_", "window"],
    ["XGet", "Image"],
    ["root", "_window()"],
  ]
  .iter()
  .map(|pieces| pieces.concat().to_lowercase())
  .collect()
}

fn is_word_char(byte: u8) -> bool {
  byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The first capture word or phrase in `text`.
fn offence(text: &str, words: &[String], phrases: &[String]) -> Option<String> {
  let lower = text.to_lowercase();
  let bytes = lower.as_bytes();
  for word in words {
    for (at, _) in lower.match_indices(word.as_str()) {
      let before = at == 0 || !is_word_char(bytes[at - 1]);
      let after = bytes.get(at + word.len()).is_none_or(|byte| !is_word_char(*byte));
      if before && after {
        return Some(word.clone());
      }
    }
  }
  phrases.iter().find(|phrase| lower.contains(phrase.as_str())).cloned()
}

fn is_checked(path: &Path) -> bool {
  let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
  let extension = path
    .extension()
    .and_then(|extension| extension.to_str())
    .unwrap_or_default();
  ["rs", "sh", "yml", "yaml", "py", "toml", "xml", "in"].contains(&extension)
    || name.starts_with("Containerfile")
    || name.starts_with("Dockerfile")
}

fn is_skipped(name: &str) -> bool {
  [
    "target",
    "dist",
    "build",
    "vendor",
    ".git",
    ".flatpak-builder",
    ".codemap",
    "node_modules",
  ]
  .contains(&name)
}

/// All code, script and CI files below `dir`.
fn files(dir: &Path, found: &mut Vec<PathBuf>) {
  let Ok(entries) = std::fs::read_dir(dir) else {
    return;
  };
  for entry in entries.flatten() {
    let path = entry.path();
    let name = entry.file_name().to_string_lossy().to_string();
    if path.is_dir() {
      if !is_skipped(&name) {
        files(&path, found);
      }
    } else if is_checked(&path) {
      found.push(path);
    }
  }
}

fn repository() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn no_code_script_or_ci_file_names_a_screen_capture_tool() {
  let (words, phrases) = (tool_words(), tool_phrases());
  let mut found = Vec::new();
  files(&repository(), &mut found);
  assert!(found.len() > 50, "the scan found only {} files", found.len());
  let offences: Vec<String> = found
    .iter()
    .filter_map(|path| {
      let text = std::fs::read_to_string(path).ok()?;
      offence(&text, &words, &phrases).map(|word| format!("{}: {word}", path.display()))
    })
    .collect();
  assert!(offences.is_empty(), "{offences:#?}");
}

#[test]
fn the_guard_finds_a_tool_as_a_word_and_a_phrase_but_not_inside_other_words() {
  let (words, phrases) = (tool_words(), tool_phrases());
  let tool = ["gr", "im"].concat();
  assert!(offence(&format!("run {tool} -o x.png"), &words, &phrases).is_some());
  assert!(offence(&format!("{tool}ace is not a tool"), &words, &phrases).is_none());
  assert!(offence(&["magick x:", "root a.png"].concat(), &words, &phrases).is_some());
  assert!(offence("renders the widget tree offscreen", &words, &phrases).is_none());
}
