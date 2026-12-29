//! Navigation of the manual window without widgets: where the reader is, back and forward, the list of contents and the
//! search by name (AC-11.1, AC-11.10).

use super::blocks::{Block, parse};
use super::data;
use super::inline::plain_text;

/// A place in the manual: a page and optionally a heading of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
  pub page: String,
  pub anchor: Option<String>,
}

impl Location {
  pub fn page(name: &str) -> Self {
    Self {
      page: name.to_string(),
      anchor: None,
    }
  }
}

/// The places the reader has been, with a position for back and forward.
pub struct History {
  places: Vec<Location>,
  at: usize,
}

impl History {
  pub fn new(start: Location) -> Self {
    Self {
      places: vec![start],
      at: 0,
    }
  }

  pub fn current(&self) -> &Location {
    &self.places[self.at]
  }

  /// Goes to `place`; what lay ahead after a step back is dropped, and going to the place that is shown changes nothing.
  pub fn visit(&mut self, place: Location) {
    if self.current() == &place {
      return;
    }
    self.places.truncate(self.at + 1);
    self.places.push(place);
    self.at += 1;
  }

  pub fn can_back(&self) -> bool {
    self.at > 0
  }

  pub fn can_forward(&self) -> bool {
    self.at + 1 < self.places.len()
  }

  pub fn back(&mut self) -> Option<&Location> {
    self.can_back().then(|| {
      self.at -= 1;
      self.current()
    })
  }

  pub fn forward(&mut self) -> Option<&Location> {
    self.can_forward().then(|| {
      self.at += 1;
      self.current()
    })
  }
}

/// One row of the contents list: a page (its first heading) or a heading of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
  pub location: Location,
  pub title: String,
  /// 1 for the page, 2 and 3 for its headings.
  pub level: u8,
}

/// The contents of `pages` (name and text): per page its title, then its headings of level 2 and 3.
pub fn contents<'a>(pages: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<Entry> {
  let mut entries = Vec::new();
  for (name, text) in pages {
    for block in parse(text) {
      let Block::Heading { level, slug, content } = block else {
        continue;
      };
      let title = plain_text(&content);
      match level {
        1 => entries.push(Entry {
          location: Location::page(name),
          title,
          level: 1,
        }),
        2 | 3 => entries.push(Entry {
          location: Location {
            page: name.to_string(),
            anchor: Some(slug),
          },
          title,
          level,
        }),
        _ => {}
      }
    }
  }
  entries
}

/// The contents of the embedded manual.
pub fn manual_contents() -> Vec<Entry> {
  contents(data::page_names().filter_map(|name| data::page(name).map(|text| (name, text))))
}

/// The entries whose title contains `query` (ignoring case and surrounding blanks); an empty query gives all of them.
pub fn search<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
  let query = query.trim().to_lowercase();
  entries
    .iter()
    .filter(|entry| entry.title.to_lowercase().contains(&query))
    .collect()
}

/// The page to open at start: the remembered one when it exists, else the start page.
pub fn start_page(remembered: &str) -> &str {
  if data::page(remembered).is_some() {
    remembered
  } else {
    data::START
  }
}

/// The line at the foot of every page (AC-11.11): the version without build number, the author and the licence.
pub fn footer(version: &str, author: &str) -> String {
  format!("Daidalos {version} · {author} · MIT License")
}

#[cfg(test)]
mod tests {
  use super::*;

  fn place(name: &str) -> Location {
    Location::page(name)
  }

  #[test]
  fn back_and_forward_walk_the_history_and_a_new_visit_drops_the_future() {
    let mut history = History::new(place("a"));
    assert!(!history.can_back() && !history.can_forward());
    history.visit(place("b"));
    history.visit(place("c"));
    history.visit(place("c"));
    assert_eq!(history.back(), Some(&place("b")));
    assert_eq!(history.back(), Some(&place("a")));
    assert_eq!(history.back(), None);
    assert_eq!(history.forward(), Some(&place("b")));
    history.visit(place("d"));
    assert!(!history.can_forward());
    assert_eq!(history.back(), Some(&place("b")));
  }

  #[test]
  fn contents_list_pages_and_headings_and_search_finds_a_tool_by_name() {
    let pages = [
      ("one.md", "# One\n\n## Extrude\n\n### Detail\n\n#### Skipped\n"),
      ("two.md", "# Two\n\n## Fillet\n"),
    ];
    let entries = contents(pages);
    let titles: Vec<&str> = entries.iter().map(|entry| entry.title.as_str()).collect();
    assert_eq!(titles, ["One", "Extrude", "Detail", "Two", "Fillet"]);
    let found = search(&entries, "  FILL ");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].location.anchor.as_deref(), Some("fillet"));
    assert_eq!(search(&entries, "").len(), entries.len());
    assert!(search(&entries, "nothing like it").is_empty());
  }

  #[test]
  fn the_remembered_page_is_only_used_when_it_exists() {
    assert_eq!(start_page("shortcuts.md"), "shortcuts.md");
    assert_eq!(start_page("gone.md"), data::START);
    assert_eq!(start_page(""), data::START);
  }

  #[test]
  fn the_footer_names_version_author_and_licence() {
    assert_eq!(
      footer("1.2.3", "Stefan Pichler"),
      "Daidalos 1.2.3 · Stefan Pichler · MIT License"
    );
  }
}
