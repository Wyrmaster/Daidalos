//! The manual against the application (AC-11.5, AC-11.6, AC-11.9, AC-11.15, AC-11.16): no display needed.

use super::blocks::{Block, parse};
use super::data;
use super::inline::Inline;
use super::links::{Target, resolve};
use std::collections::HashSet;

/// Every link and image destination of the inlines, in order.
fn destinations(inlines: &[Inline], found: &mut Vec<(bool, String)>) {
  for inline in inlines {
    match inline {
      Inline::Link { dest, content } => {
        found.push((false, dest.clone()));
        destinations(content, found);
      }
      Inline::Image { dest, .. } => found.push((true, dest.clone())),
      Inline::Emphasis(content) | Inline::Strong(content) | Inline::Strike(content) => destinations(content, found),
      Inline::Text(_) | Inline::Code(_) | Inline::Break => {}
    }
  }
}

/// Every `(is_image, destination)` of a block tree.
fn block_destinations(blocks: &[Block], found: &mut Vec<(bool, String)>) {
  for block in blocks {
    match block {
      Block::Heading { content, .. } | Block::Paragraph(content) => destinations(content, found),
      Block::Figure { dest, .. } => found.push((true, dest.clone())),
      Block::List { items, .. } => items.iter().for_each(|item| block_destinations(item, found)),
      Block::Table { head, rows } => {
        head.iter().for_each(|cell| destinations(cell, found));
        rows.iter().flatten().for_each(|cell| destinations(cell, found));
      }
      Block::Quote(inner) => block_destinations(inner, found),
      Block::Code(_) | Block::Rule => {}
    }
  }
}

fn anchors_of(page: &str) -> HashSet<String> {
  let text = data::page(page).unwrap_or_default();
  parse(text)
    .into_iter()
    .filter_map(|block| match block {
      Block::Heading { slug, .. } => Some(slug),
      _ => None,
    })
    .collect()
}

/// The problems of one link: the page, the anchor or the image does not exist.
fn link_problem(page: &str, is_image: bool, dest: &str) -> Option<String> {
  if is_image {
    let name = super::links::normalize(dest);
    return data::image(&name)
      .is_none()
      .then(|| format!("{page}: image {dest} is missing"));
  }
  match resolve(dest) {
    Target::External(_) => None,
    Target::Anchor(anchor) => (!anchors_of(page).contains(&anchor)).then(|| format!("{page}: no heading #{anchor}")),
    Target::Page { name, anchor } => {
      if data::page(&name).is_none() {
        return Some(format!("{page}: no page {name}"));
      }
      anchor
        .filter(|anchor| !anchors_of(&name).contains(anchor))
        .map(|anchor| format!("{page}: no heading #{anchor} on {name}"))
    }
  }
}

#[test]
fn every_page_is_in_the_reading_order_and_the_order_has_no_missing_page() {
  let embedded: HashSet<&str> = data::PAGES.iter().map(|(name, _)| *name).collect();
  let ordered: HashSet<&str> = data::ORDER.into_iter().collect();
  assert_eq!(embedded, ordered, "docs/manual/*.md and data::ORDER differ");
  assert_eq!(data::START, data::ORDER[0]);
}

#[test]
fn the_index_links_the_five_pages() {
  let mut found = Vec::new();
  block_destinations(&parse(data::page("index.md").unwrap()), &mut found);
  let linked: HashSet<String> = found.into_iter().map(|(_, dest)| dest).collect();
  for page in &data::ORDER[1..] {
    assert!(linked.contains(*page), "index.md does not link {page}");
  }
}

#[test]
fn no_link_or_image_of_any_page_is_broken() {
  let mut problems = Vec::new();
  for (page, text) in data::PAGES {
    let mut found = Vec::new();
    block_destinations(&parse(text), &mut found);
    for (is_image, dest) in found {
      problems.extend(link_problem(page, is_image, &dest));
    }
  }
  assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn a_broken_link_is_found() {
  assert!(link_problem("index.md", false, "nowhere.md").is_some());
  assert!(link_problem("index.md", false, "getting-started.md#no-such-heading").is_some());
  assert!(link_problem("index.md", false, "#no-such-heading").is_some());
  assert!(link_problem("index.md", true, "images/no-such.png").is_some());
  assert!(link_problem("index.md", false, "getting-started.md#where-to-go-next").is_none());
}

#[test]
fn every_page_parses_into_blocks_that_start_with_its_title() {
  for (page, text) in data::PAGES {
    let blocks = parse(text);
    assert!(
      matches!(blocks.first(), Some(Block::Heading { level: 1, .. })),
      "{page} does not start with a title"
    );
  }
}

// --- The tool reference against the tool registry (AC-11.5) -------------------------------------------------------

/// The cells of the table whose header is exactly `head`, as plain text per row, on the page `page`.
fn table_rows(page: &str, head: &[&str]) -> Vec<Vec<String>> {
  parse(data::page(page).unwrap_or_default())
    .into_iter()
    .find_map(|block| match block {
      Block::Table { head: found, rows }
        if found
          .iter()
          .map(|cell| super::inline::plain_text(cell))
          .eq(head.iter().map(ToString::to_string)) =>
      {
        Some(rows)
      }
      _ => None,
    })
    .unwrap_or_default()
    .iter()
    .map(|row| row.iter().map(|cell| super::inline::plain_text(cell)).collect())
    .collect()
}

/// The dialogs and tools that are not in the Create menu but have an entry in the tool reference.
const UTILITIES: [&str; 6] = ["parameters", "measure", "browser", "timeline", "export", "import"];

#[test]
fn every_registered_tool_has_an_entry_in_the_tool_reference_and_the_reverse() {
  let documented: Vec<(String, String)> = table_rows("tool-reference.md", &["Tool", "Id"])
    .into_iter()
    .map(|row| (row[0].clone(), row[1].clone()))
    .collect();
  let registry = crate::tools::builtin::registry();
  let mut expected: Vec<String> = registry.defs().iter().map(|def| def.id.to_string()).collect();
  expected.extend(UTILITIES.iter().map(ToString::to_string));
  let mut ids: Vec<String> = documented.iter().map(|(_, id)| id.clone()).collect();
  let (mut expected_sorted, mut ids_sorted) = (expected.clone(), ids.clone());
  expected_sorted.sort();
  ids_sorted.sort();
  assert_eq!(ids_sorted, expected_sorted, "the tool index and the registry differ");
  ids.sort();
  ids.dedup();
  assert_eq!(ids.len(), documented.len(), "a tool is listed twice");
  for def in registry.defs() {
    let entry = documented.iter().find(|(_, id)| *id == def.id);
    assert_eq!(entry.map(|(name, _)| name.as_str()), Some(def.label), "{}", def.id);
  }
}

#[test]
fn every_tool_of_the_index_has_its_own_heading() {
  let headings = anchors_of("tool-reference.md");
  for (name, _) in table_rows("tool-reference.md", &["Tool", "Id"])
    .iter()
    .map(|row| (&row[0], &row[1]))
  {
    assert!(headings.contains(&super::blocks::slug(name)), "no heading for {name}");
  }
}

/// The `###` sections of the tool reference with a flag whether the section shows an image.
fn tool_sections() -> Vec<(String, bool)> {
  let mut sections: Vec<(String, bool)> = Vec::new();
  let mut inside = false;
  for block in parse(data::page("tool-reference.md").unwrap_or_default()) {
    match block {
      Block::Heading { level: 3, content, .. } => {
        sections.push((super::inline::markup(&content), false));
        inside = true;
      }
      Block::Heading { .. } => inside = false,
      Block::Figure { .. } if inside => sections
        .iter_mut()
        .last()
        .iter_mut()
        .for_each(|section| section.1 = true),
      _ => {}
    }
  }
  sections
}

/// The `###` headings of the tool reference that have no image before the next heading (AC-11.14).
fn tool_sections_without_image() -> Vec<String> {
  tool_sections()
    .into_iter()
    .filter(|(_, shown)| !shown)
    .map(|(name, _)| name)
    .collect()
}

#[test]
fn every_tool_section_of_the_reference_shows_a_screenshot() {
  assert_eq!(tool_sections_without_image(), Vec::<String>::new());
}

// --- The shortcut tables against the registered accelerators (AC-11.6) -----------------------------------------------

/// The title the shortcut tables give to an action that is not a tool.
const TITLES: [(&str, &str); 29] = [
  ("app.quit", "Quit"),
  ("win.new", "New"),
  ("win.open", "Open"),
  ("win.save", "Save"),
  ("win.save-as", "Save As"),
  ("win.import", "Import"),
  ("win.export", "Export"),
  ("win.toggle-browser", "Browser"),
  ("win.toggle-properties", "Properties"),
  ("win.undo", "Undo"),
  ("win.redo", "Redo"),
  ("win.parameters", "Parameters"),
  ("win.measure", "Measure"),
  ("win.settings", "Settings"),
  ("app.shortcuts", "Keyboard Shortcuts"),
  ("app.help", "Help"),
  ("win.view-fit", "Zoom to Fit"),
  ("win.view-fit-selection", "Zoom to Selection"),
  ("win.view-front", "Front"),
  ("win.view-back", "Back"),
  ("win.view-right", "Right"),
  ("win.view-left", "Left"),
  ("win.view-top", "Top"),
  ("win.view-bottom", "Bottom"),
  ("win.view-isometric", "Isometric"),
  ("win.view-ortho", "Perspective / Orthographic"),
  ("win.view-trackball", "Trackball Orbit"),
  ("win.show-grid", "Grid"),
  ("win.show-axes", "Origin Axes"),
];

/// The name of a key as the manual writes it: `s` as `S`, `comma` as `,`, `KP_1` as `Numpad 1`.
fn key_name(key: &str) -> String {
  match key {
    "comma" => ",".to_string(),
    "question" => "?".to_string(),
    "KP_Decimal" => "Numpad .".to_string(),
    other => match other.strip_prefix("KP_") {
      Some(digit) => format!("Numpad {digit}"),
      None if other.len() == 1 => other.to_uppercase(),
      None => other.to_string(),
    },
  }
}

fn modifier_name(modifier: &str) -> &'static str {
  match modifier {
    "Primary" | "Ctrl" | "Control" => "Ctrl",
    "Shift" => "Shift",
    "Alt" => "Alt",
    other => panic!("unknown modifier {other}"),
  }
}

/// `<Primary><Shift>s` as `Ctrl+Shift+S`.
fn key_label(accelerator: &str) -> String {
  let mut parts = Vec::new();
  let mut rest = accelerator;
  while let Some(inner) = rest.strip_prefix('<') {
    let (modifier, after) = inner.split_once('>').unwrap_or((inner, ""));
    parts.push(modifier_name(modifier).to_string());
    rest = after;
  }
  parts.push(key_name(rest));
  parts.join("+")
}

fn title_of(action: &str) -> &'static str {
  TITLES
    .iter()
    .find(|(known, _)| *known == action)
    .unwrap_or_else(|| {
      panic!("{action} has an accelerator but no title in the manual's shortcut test (add it, and its table row)")
    })
    .1
}

/// `(title, keys)` of the action accelerators and the tools, in the order of the table of the page.
fn application_rows() -> Vec<(String, String)> {
  let mut rows: Vec<(String, String)> = crate::app::ACCELERATORS
    .iter()
    .chain(crate::viewport::actions::ACCELERATORS.iter())
    .map(|(action, keys)| {
      (
        title_of(action).to_string(),
        keys.iter().map(|key| key_label(key)).collect::<Vec<_>>().join(", "),
      )
    })
    .collect();
  for def in crate::tools::builtin::registry().defs() {
    rows.extend(def.accel.map(|accel| (def.label.to_string(), key_label(accel))));
  }
  rows
}

fn view_rows() -> Vec<(String, String)> {
  crate::viewport::actions::VIEWPORT_KEYS
    .iter()
    .map(|(action, keys)| {
      (
        title_of(action).to_string(),
        keys.iter().map(|key| key_label(key)).collect::<Vec<_>>().join(", "),
      )
    })
    .collect()
}

fn table_pairs(head: &[&str]) -> Vec<(String, String)> {
  table_rows("shortcuts.md", head)
    .into_iter()
    .map(|row| (row[0].clone(), row[1].clone()))
    .collect()
}

#[test]
fn the_shortcut_tables_equal_the_registered_accelerators() {
  assert_eq!(
    table_pairs(&["Action", "Shortcut"]),
    application_rows(),
    "application shortcuts"
  );
  assert_eq!(
    table_pairs(&["Action", "Keys in the 3D view"]),
    view_rows(),
    "keys of the 3D view"
  );
}

#[test]
fn key_labels_read_like_the_keys() {
  assert_eq!(key_label("<Primary><Shift>s"), "Ctrl+Shift+S");
  assert_eq!(key_label("<Primary><Alt>r"), "Ctrl+Alt+R");
  assert_eq!(key_label("<Shift>F9"), "Shift+F9");
  assert_eq!(key_label("<Primary>comma"), "Ctrl+,");
  assert_eq!(key_label("<Primary>KP_1"), "Ctrl+Numpad 1");
  assert_eq!(key_label("F1"), "F1");
}

#[test]
#[ignore = "prints the shortcut tables for docs/manual/shortcuts.md"]
fn print_shortcut_tables() {
  let table = |head: [&str; 2], rows: Vec<(String, String)>| {
    println!("| {} | {} |\n|---|---|", head[0], head[1]);
    rows.iter().for_each(|(title, keys)| println!("| {title} | {keys} |"));
  };
  table(["Action", "Shortcut"], application_rows());
  table(["Action", "Keys in the 3D view"], view_rows());
}

// --- The images: budget, names and the set the generator makes (AC-11.14, AC-11.15, AC-11.16) ---------------------------

use crate::screenshots::{MAX_IMAGE_BYTES, MAX_TOTAL_BYTES, SHOTS, reference};

/// The image names (`images/x.png`) the pages refer to.
fn referenced_images() -> HashSet<String> {
  let mut found = Vec::new();
  for (_, text) in data::PAGES {
    block_destinations(&parse(text), &mut found);
  }
  found
    .into_iter()
    .filter(|(is_image, _)| *is_image)
    .map(|(_, dest)| super::links::normalize(&dest))
    .collect()
}

#[test]
fn the_pages_refer_to_exactly_the_images_the_generator_makes() {
  let made: HashSet<String> = SHOTS.iter().map(|shot| reference(shot.name)).collect();
  assert_eq!(
    referenced_images(),
    made,
    "docs/manual pages and screenshots::SHOTS differ"
  );
}

#[test]
fn every_made_image_is_committed_and_no_other_image_is() {
  let made: HashSet<String> = SHOTS.iter().map(|shot| reference(shot.name)).collect();
  let committed: HashSet<String> = data::IMAGES.iter().map(|(name, _)| name.to_string()).collect();
  assert_eq!(
    committed, made,
    "run `daidalos --screenshots docs/manual/images`, see docs/manual/README.md"
  );
}

#[test]
fn the_images_are_png_files_within_the_size_budget() {
  let mut total = 0;
  for (name, bytes) in data::IMAGES {
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "{name} is not a PNG file");
    assert!(
      bytes.len() <= MAX_IMAGE_BYTES,
      "{name} is {} KB, the limit is {} KB",
      bytes.len() / 1024,
      MAX_IMAGE_BYTES / 1024
    );
    total += bytes.len();
  }
  assert!(total <= MAX_TOTAL_BYTES, "the images are {} KB together", total / 1024);
}

#[test]
fn every_image_has_alt_text() {
  for (page, text) in data::PAGES {
    let mut figures = Vec::new();
    collect_figures(&parse(text), &mut figures);
    for alt in figures {
      assert!(alt.trim().len() >= 3, "{page}: an image has no alt text");
    }
  }
}

fn collect_figures(blocks: &[Block], found: &mut Vec<String>) {
  for block in blocks {
    match block {
      Block::Figure { alt, .. } => found.push(alt.clone()),
      Block::List { items, .. } => items.iter().for_each(|item| collect_figures(item, found)),
      Block::Quote(inner) => collect_figures(inner, found),
      _ => {}
    }
  }
}

/// T-67 tester pass: hostile and odd input to the pure parts of the viewer must neither panic nor hang.
mod hostile {
  use super::super::blocks::parse;
  use super::super::inline::{markup, plain_text};
  use super::super::links::{Target, resolve};
  use super::super::nav::{contents, search};

  fn blocks_of(text: &str) -> usize {
    parse(text).len()
  }

  #[test]
  fn odd_documents_parse_without_a_panic() {
    assert_eq!(blocks_of(""), 0);
    assert_eq!(blocks_of("\n\n\n"), 0);
    blocks_of(&"a".repeat(2_000_000));
    blocks_of(&"word ".repeat(400_000));
    blocks_of("<script>alert(1)</script>\n\n<b>x</b> and <img src=x onerror=y>");
    blocks_of("# \u{1F600}\u{202E}\u{0}\u{1}\u{7f} \u{4e2d}\u{6587}\n\n\u{1F600} **\u{0301}**");
    blocks_of("![](missing.png) ![alt](../../etc/passwd) [x](#nope) [y](nothing.md#also) []() [](#)");
    blocks_of("|a|b|\n|-|-|\n|1|\n|1|2|3|4|5|\n");
    blocks_of("|a|\n|-|\n");
    blocks_of("```\nunterminated");
    blocks_of("[a]: b\n\n[a]\n\n[[[[[[[[[[[[[[[");
  }

  #[test]
  fn huge_and_deep_structures_parse() {
    let columns = 2000;
    let head = format!("|{}\n|{}\n", "h|".repeat(columns), "-|".repeat(columns));
    let row = format!("|{}\n", "c|".repeat(columns));
    blocks_of(&format!("{head}{}", row.repeat(500)));
    blocks_of(&">".repeat(5000));
    blocks_of(&format!("{} x", "> ".repeat(2000)));
    let nested: String = (0..300)
      .map(|depth| format!("{}- x\n", " ".repeat(depth * 2)))
      .collect();
    blocks_of(&nested);
    blocks_of(&format!("{}x{}", "*".repeat(3000), "*".repeat(3000)));
    blocks_of(&format!("{}x{}", "[".repeat(5000), "](a)".repeat(100)));
    let many_headings: String = (0..20_000).map(|n| format!("## Same {}\n", n % 3)).collect();
    let entries = contents([("big.md", many_headings.as_str())]);
    assert_eq!(entries.len(), 20_000);
  }

  #[test]
  fn markup_and_plain_text_survive_odd_inlines() {
    for text in ["**a *b ~~c~~ `d` [e](f&g\"h)**", "<>&\"'", "`<b>`", "\u{0}\u{1}"] {
      let blocks = parse(text);
      let _ = blocks.len();
    }
    let blocks = parse("[a&b](x\"y)");
    if let Some(super::Block::Paragraph(content)) = blocks.first() {
      let text = markup(content);
      assert!(!text.contains("x\"y"), "{text}");
      assert_eq!(plain_text(content), "a&b");
    }
  }

  #[test]
  fn search_takes_any_text() {
    let entries = contents([("a.md", "# Tool\n\n## Extrude (mm)\n\n## [x]*\n")]);
    for query in [
      "",
      "   ",
      ".*",
      "(",
      "[",
      "\\",
      "*",
      "\u{1F600}",
      "\u{130}",
      "ß",
      "EXTRUDE",
      &"x".repeat(1_000_000),
    ] {
      let _ = search(&entries, query);
    }
    assert_eq!(search(&entries, ".*").len(), 0);
    assert_eq!(search(&entries, "[x]*").len(), 1);
    assert_eq!(search(&entries, "(MM)").len(), 1);
  }

  #[test]
  fn links_of_every_shape_resolve() {
    for dest in [
      "",
      "#",
      "##",
      "a#b#c",
      "?x",
      "..",
      "../..",
      "a/./b/../../..",
      "C:\\x",
      "file:///etc/passwd",
      "javascript:1",
      "HTTP://x",
    ] {
      let _ = resolve(dest);
    }
    assert_eq!(
      resolve("a#b#c"),
      Target::Page {
        name: "a".into(),
        anchor: Some("b#c".into())
      }
    );
  }
}
