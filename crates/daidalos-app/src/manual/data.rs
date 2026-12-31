//! The pages and images of `docs/manual/`, embedded at build time (`build.rs`, AC-11.2, AC-11.3): the manual is part of
//! the binary, so it opens the same from `cargo run`, the `.deb` and the Flatpak, and no file is read at run time.

include!(concat!(env!("OUT_DIR"), "/manual_data.rs"));

/// The pages in reading order (the order of the contents list); every embedded page has to be listed here (a test
/// checks it).
pub const ORDER: [&str; 7] = [
  "index.md",
  "getting-started.md",
  "tool-reference.md",
  "on-canvas-handles.md",
  "files-and-export.md",
  "shortcuts.md",
  "troubleshooting.md",
];

/// The page opened first, and when the remembered page does not exist any more.
pub const START: &str = "index.md";

/// The text of the page `name` (`getting-started.md`).
pub fn page(name: &str) -> Option<&'static str> {
  PAGES.iter().find(|(known, _)| *known == name).map(|(_, text)| *text)
}

/// The bytes of the image `name` (`images/extrude-dialog.png`).
pub fn image(name: &str) -> Option<&'static [u8]> {
  IMAGES.iter().find(|(known, _)| *known == name).map(|(_, bytes)| *bytes)
}

/// The names of the pages in reading order; a page that is not in [`ORDER`] is left out.
pub fn page_names() -> impl Iterator<Item = &'static str> {
  ORDER.into_iter().filter(|name| page(name).is_some())
}
