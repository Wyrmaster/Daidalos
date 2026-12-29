//! Inline content of a manual page (text, emphasis, code, links, images) as a plain tree, and its Pango markup.

/// One piece of text inside a paragraph, heading, list item or table cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
  Text(String),
  Code(String),
  Emphasis(Vec<Inline>),
  Strong(Vec<Inline>),
  Strike(Vec<Inline>),
  Link {
    dest: String,
    content: Vec<Inline>,
  },
  /// An image; a block of its own when it stands in a paragraph (see `Block::Figure`).
  Image {
    dest: String,
    alt: String,
  },
  /// A hard line break.
  Break,
}

/// The text of `inlines` without any formatting (an image counts as its alt text).
pub fn plain_text(inlines: &[Inline]) -> String {
  let mut text = String::new();
  for inline in inlines {
    match inline {
      Inline::Text(part) | Inline::Code(part) => text.push_str(part),
      Inline::Emphasis(content) | Inline::Strong(content) | Inline::Strike(content) => {
        text.push_str(&plain_text(content));
      }
      Inline::Link { content, .. } => text.push_str(&plain_text(content)),
      Inline::Image { alt, .. } => text.push_str(alt),
      Inline::Break => text.push('\n'),
    }
  }
  text
}

fn escape(text: &str) -> String {
  let mut escaped = String::with_capacity(text.len());
  for character in text.chars() {
    match character {
      '&' => escaped.push_str("&amp;"),
      '<' => escaped.push_str("&lt;"),
      '>' => escaped.push_str("&gt;"),
      '"' => escaped.push_str("&quot;"),
      other => escaped.push(other),
    }
  }
  escaped
}

fn wrap(tag: &str, content: &[Inline]) -> String {
  format!("<{tag}>{}</{tag}>", markup(content))
}

fn markup_of(inline: &Inline) -> String {
  match inline {
    Inline::Text(text) => escape(text),
    Inline::Code(code) => format!("<tt>{}</tt>", escape(code)),
    Inline::Emphasis(content) => wrap("i", content),
    Inline::Strong(content) => wrap("b", content),
    Inline::Strike(content) => wrap("s", content),
    Inline::Link { dest, content } => format!("<a href=\"{}\">{}</a>", escape(dest), markup(content)),
    Inline::Image { alt, .. } => escape(alt),
    Inline::Break => "\n".to_string(),
  }
}

/// Pango markup for `inlines`; every piece of text is escaped.
pub fn markup(inlines: &[Inline]) -> String {
  inlines.iter().map(markup_of).collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn markup_escapes_text_and_nests_emphasis() {
    let inlines = vec![
      Inline::Text("a < b & c".into()),
      Inline::Strong(vec![Inline::Emphasis(vec![Inline::Text("both".into())])]),
      Inline::Code("x<y".into()),
    ];
    assert_eq!(markup(&inlines), "a &lt; b &amp; c<b><i>both</i></b><tt>x&lt;y</tt>");
  }

  #[test]
  fn a_link_keeps_its_destination_escaped_and_plain_text_drops_formatting() {
    let link = Inline::Link {
      dest: "a.md#x\"y".into(),
      content: vec![Inline::Text("see".into())],
    };
    assert_eq!(markup(std::slice::from_ref(&link)), "<a href=\"a.md#x&quot;y\">see</a>");
    let inlines = vec![
      link,
      Inline::Break,
      Inline::Image {
        dest: "images/a.png".into(),
        alt: "alt".into(),
      },
    ];
    assert_eq!(plain_text(&inlines), "see\nalt");
  }
}
