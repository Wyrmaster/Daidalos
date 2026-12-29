//! The Markdown renderer without widgets (T-55): a page becomes a tree of blocks. `pulldown-cmark` turns the text into
//! events; this module folds them into [`Block`]s that the GTK view (`view.rs`) draws and the tests inspect without a
//! display.

use super::inline::{Inline, plain_text};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::collections::HashMap;

/// One block of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
  /// `slug` is the GitHub style anchor of the heading, unique within the page.
  Heading {
    level: u8,
    slug: String,
    content: Vec<Inline>,
  },
  Paragraph(Vec<Inline>),
  /// An image of its own (an image in a paragraph ends the text before it and starts a new one after it).
  Figure {
    dest: String,
    alt: String,
  },
  /// `start` is the number of the first item of an ordered list.
  List {
    start: Option<u64>,
    items: Vec<Vec<Block>>,
  },
  Table {
    head: Vec<Vec<Inline>>,
    rows: Vec<Vec<Vec<Inline>>>,
  },
  Code(String),
  Quote(Vec<Block>),
  Rule,
}

/// The GitHub style anchor of a heading text: lower case, only letters, digits, `-` and `_`, spaces become hyphens.
pub fn slug(text: &str) -> String {
  text
    .to_lowercase()
    .chars()
    .filter_map(|character| match character {
      ' ' => Some('-'),
      '-' | '_' => Some(character),
      other => other.is_alphanumeric().then_some(other),
    })
    .collect()
}

#[derive(Clone)]
enum SpanKind {
  Root,
  Cell,
  Emphasis,
  Strong,
  Strike,
  Link(String),
  Image(String),
}

struct Span {
  kind: SpanKind,
  content: Vec<Inline>,
}

struct ListState {
  start: Option<u64>,
  items: Vec<Vec<Block>>,
}

#[derive(Default)]
struct TableState {
  head: Vec<Vec<Inline>>,
  rows: Vec<Vec<Vec<Inline>>>,
  row: Vec<Vec<Inline>>,
}

struct Builder {
  /// The block lists being filled: the page, and one more for each open quote or list item.
  blocks: Vec<Vec<Block>>,
  /// The inline lists being filled: the root, and one more for each open emphasis, link, image or table cell.
  spans: Vec<Span>,
  lists: Vec<ListState>,
  table: Option<TableState>,
  heading: Option<u8>,
  code: Option<String>,
}

impl Builder {
  fn new() -> Self {
    Self {
      blocks: vec![Vec::new()],
      spans: vec![Span {
        kind: SpanKind::Root,
        content: Vec::new(),
      }],
      lists: Vec::new(),
      table: None,
      heading: None,
      code: None,
    }
  }

  fn push_block(&mut self, block: Block) {
    if let Some(blocks) = self.blocks.last_mut() {
      blocks.push(block);
    }
  }

  fn push_inline(&mut self, inline: Inline) {
    if let Some(span) = self.spans.last_mut() {
      span.content.push(inline);
    }
  }

  fn open(&mut self, kind: SpanKind) {
    self.spans.push(Span {
      kind,
      content: Vec::new(),
    });
  }

  /// Closes the innermost span and returns its content and kind.
  fn close(&mut self) -> Option<(SpanKind, Vec<Inline>)> {
    (self.spans.len() > 1)
      .then(|| self.spans.pop())
      .flatten()
      .map(|span| (span.kind, span.content))
  }

  fn take_root(&mut self) -> Vec<Inline> {
    self
      .spans
      .first_mut()
      .map(|span| std::mem::take(&mut span.content))
      .unwrap_or_default()
  }

  /// Turns the text collected so far (a tight list item has no paragraph event) into a paragraph.
  fn flush(&mut self) {
    let content = self.take_root();
    for block in paragraph_blocks(content) {
      self.push_block(block);
    }
  }

  fn event(&mut self, event: Event) {
    match event {
      Event::Start(tag) => self.start(tag),
      Event::End(tag) => self.end(tag),
      Event::Text(text) => self.text(&text),
      Event::Code(code) => self.push_inline(Inline::Code(code.to_string())),
      Event::SoftBreak => self.text(" "),
      Event::HardBreak => self.push_inline(Inline::Break),
      Event::Rule => {
        self.flush();
        self.push_block(Block::Rule);
      }
      _ => {}
    }
  }

  fn text(&mut self, text: &str) {
    match &mut self.code {
      Some(code) => code.push_str(text),
      None => self.push_inline(Inline::Text(text.to_string())),
    }
  }

  fn start(&mut self, tag: Tag) {
    match tag {
      Tag::Heading { level, .. } => self.heading = Some(level as u8),
      Tag::CodeBlock(kind) => self.start_code(kind),
      Tag::BlockQuote(_) | Tag::Item => {
        self.flush();
        self.blocks.push(Vec::new());
      }
      Tag::List(start) => {
        self.flush();
        self.lists.push(ListState {
          start,
          items: Vec::new(),
        });
      }
      Tag::Table(_) => self.table = Some(TableState::default()),
      Tag::TableCell => self.open(SpanKind::Cell),
      other => self.start_span(other),
    }
  }

  fn start_code(&mut self, _kind: CodeBlockKind) {
    self.flush();
    self.code = Some(String::new());
  }

  fn start_span(&mut self, tag: Tag) {
    match tag {
      Tag::Emphasis => self.open(SpanKind::Emphasis),
      Tag::Strong => self.open(SpanKind::Strong),
      Tag::Strikethrough => self.open(SpanKind::Strike),
      Tag::Link { dest_url, .. } => self.open(SpanKind::Link(dest_url.to_string())),
      Tag::Image { dest_url, .. } => self.open(SpanKind::Image(dest_url.to_string())),
      _ => {}
    }
  }

  fn end(&mut self, tag: TagEnd) {
    match tag {
      TagEnd::Paragraph => self.flush(),
      TagEnd::Heading(_) => self.end_heading(),
      TagEnd::CodeBlock => self.end_code(),
      TagEnd::BlockQuote(_) => self.end_quote(),
      TagEnd::List(_) => self.end_list(),
      TagEnd::Item => self.end_item(),
      TagEnd::Table | TagEnd::TableHead | TagEnd::TableRow | TagEnd::TableCell => self.end_table(tag),
      TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image => self.end_span(),
      _ => {}
    }
  }

  fn end_heading(&mut self) {
    let content = self.take_root();
    if let Some(level) = self.heading.take() {
      self.push_block(Block::Heading {
        level,
        slug: String::new(),
        content,
      });
    }
  }

  fn end_code(&mut self) {
    if let Some(code) = self.code.take() {
      self.push_block(Block::Code(code.trim_end_matches('\n').to_string()));
    }
  }

  fn end_quote(&mut self) {
    self.flush();
    if self.blocks.len() > 1 {
      let inner = self.blocks.pop().unwrap_or_default();
      self.push_block(Block::Quote(inner));
    }
  }

  fn end_item(&mut self) {
    self.flush();
    if self.blocks.len() > 1 {
      let item = self.blocks.pop().unwrap_or_default();
      if let Some(list) = self.lists.last_mut() {
        list.items.push(item);
      }
    }
  }

  fn end_list(&mut self) {
    if let Some(list) = self.lists.pop() {
      self.push_block(Block::List {
        start: list.start,
        items: list.items,
      });
    }
  }

  fn end_table(&mut self, tag: TagEnd) {
    let Some(table) = &mut self.table else {
      return;
    };
    match tag {
      TagEnd::TableHead => table.head = std::mem::take(&mut table.row),
      TagEnd::TableRow => {
        let row = std::mem::take(&mut table.row);
        table.rows.push(row);
      }
      TagEnd::TableCell => {
        if let Some((_, content)) = self.close()
          && let Some(table) = &mut self.table
        {
          table.row.push(content);
        }
      }
      _ => {
        if let Some(table) = self.table.take() {
          self.push_block(Block::Table {
            head: table.head,
            rows: table.rows,
          });
        }
      }
    }
  }

  fn end_span(&mut self) {
    let Some((kind, content)) = self.close() else {
      return;
    };
    let inline = match kind {
      SpanKind::Emphasis => Inline::Emphasis(content),
      SpanKind::Strong => Inline::Strong(content),
      SpanKind::Strike => Inline::Strike(content),
      SpanKind::Link(dest) => Inline::Link { dest, content },
      SpanKind::Image(dest) => Inline::Image {
        dest,
        alt: plain_text(&content),
      },
      SpanKind::Root | SpanKind::Cell => return,
    };
    self.push_inline(inline);
  }

  fn finish(mut self) -> Vec<Block> {
    self.flush();
    let mut blocks = self.blocks.into_iter().next().unwrap_or_default();
    assign_slugs(&mut blocks);
    blocks
  }
}

/// A paragraph's content as blocks: each image ends the text before it and becomes a figure.
fn paragraph_blocks(content: Vec<Inline>) -> Vec<Block> {
  let mut blocks = Vec::new();
  let mut text = Vec::new();
  for inline in content {
    if let Inline::Image { dest, alt } = inline {
      if !text.is_empty() {
        blocks.push(Block::Paragraph(std::mem::take(&mut text)));
      }
      blocks.push(Block::Figure { dest, alt });
    } else {
      text.push(inline);
    }
  }
  if !text.is_empty() {
    blocks.push(Block::Paragraph(text));
  }
  blocks
}

/// Gives every heading its anchor; a repeated heading text gets `-1`, `-2`... like on GitHub.
fn assign_slugs(blocks: &mut [Block]) {
  let mut seen: HashMap<String, usize> = HashMap::new();
  for block in blocks {
    if let Block::Heading {
      slug: anchor, content, ..
    } = block
    {
      let base = slug(&plain_text(content));
      let count = seen.entry(base.clone()).or_insert(0);
      *anchor = if *count == 0 { base } else { format!("{base}-{count}") };
      *count += 1;
    }
  }
}

/// Parses one Markdown page.
pub fn parse(text: &str) -> Vec<Block> {
  let mut builder = Builder::new();
  let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
  for event in Parser::new_ext(text, options) {
    builder.event(event);
  }
  builder.finish()
}

#[cfg(test)]
mod tests {
  use super::*;

  fn text(value: &str) -> Inline {
    Inline::Text(value.into())
  }

  #[test]
  fn headings_get_github_slugs_and_repeats_are_numbered() {
    let blocks = parse("# Move / Copy\n\n## Tool index\n\n## Tool index\n");
    let slugs: Vec<&str> = blocks
      .iter()
      .filter_map(|block| match block {
        Block::Heading { slug, .. } => Some(slug.as_str()),
        _ => None,
      })
      .collect();
    assert_eq!(slugs, ["move--copy", "tool-index", "tool-index-1"]);
    assert_eq!(slug("Contributor note: screenshots"), "contributor-note-screenshots");
  }

  #[test]
  fn paragraphs_carry_bold_italic_code_and_links() {
    let blocks = parse("Press **Save** or _Save As_, see `x` and [the tool](tool-reference.md#fillet).");
    let [Block::Paragraph(content)] = blocks.as_slice() else {
      panic!("{blocks:?}");
    };
    assert!(content.contains(&Inline::Strong(vec![text("Save")])));
    assert!(content.contains(&Inline::Emphasis(vec![text("Save As")])));
    assert!(content.contains(&Inline::Code("x".into())));
    assert!(content.contains(&Inline::Link {
      dest: "tool-reference.md#fillet".into(),
      content: vec![text("the tool")],
    }));
  }

  #[test]
  fn tight_and_loose_lists_nest() {
    let blocks = parse("- one\n- two\n  1. inner\n\n3. three\n");
    let Block::List { start: None, items } = &blocks[0] else {
      panic!("{blocks:?}");
    };
    assert_eq!(items.len(), 2);
    assert_eq!(items[0], vec![Block::Paragraph(vec![text("one")])]);
    assert!(matches!(items[1][1], Block::List { start: Some(1), .. }));
    assert!(matches!(blocks[1], Block::List { start: Some(3), .. }));
  }

  #[test]
  fn tables_have_a_head_and_rows_of_inline_cells() {
    let blocks = parse("| Tool | Id |\n|---|---|\n| [Extrude](#extrude) | `extrude` |\n");
    let Block::Table { head, rows } = &blocks[0] else {
      panic!("{blocks:?}");
    };
    assert_eq!(head, &vec![vec![text("Tool")], vec![text("Id")]]);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][1], vec![Inline::Code("extrude".into())]);
    assert!(matches!(rows[0][0][0], Inline::Link { .. }));
  }

  #[test]
  fn code_blocks_keep_their_text_and_quotes_hold_blocks() {
    let blocks = parse("```\nline 1\n  line 2\n```\n\n> quoted\n\n---\n");
    assert_eq!(blocks[0], Block::Code("line 1\n  line 2".into()));
    assert_eq!(blocks[1], Block::Quote(vec![Block::Paragraph(vec![text("quoted")])]));
    assert_eq!(blocks[2], Block::Rule);
  }

  #[test]
  fn an_image_in_a_paragraph_becomes_a_figure_with_alt_text() {
    let blocks = parse("Before ![The dialog](images/a.png) after\n\n![Alone](images/b.png)\n");
    assert_eq!(
      blocks,
      vec![
        Block::Paragraph(vec![text("Before ")]),
        Block::Figure {
          dest: "images/a.png".into(),
          alt: "The dialog".into()
        },
        Block::Paragraph(vec![text(" after")]),
        Block::Figure {
          dest: "images/b.png".into(),
          alt: "Alone".into()
        },
      ]
    );
  }

  #[test]
  fn raw_html_and_unknown_markup_do_not_break_the_page() {
    let blocks = parse("<div>raw</div>\n\ntext ~~gone~~ <b>x</b>\n");
    assert!(blocks.iter().any(|block| matches!(block, Block::Paragraph(_))));
  }
}
