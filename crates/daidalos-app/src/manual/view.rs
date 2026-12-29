//! The GTK widgets of a manual page (T-55): labels with Pango markup for text, boxes for lists and quotes, a grid for
//! tables, a monospace label for code, pictures for images. No web engine. The block tree comes from `blocks.rs`.

use super::blocks::Block;
use super::inline::{Inline, markup};
use gtk::prelude::*;
use gtk::{glib, pango};
use std::collections::HashMap;
use std::rc::Rc;

/// Called with the destination of a link as written in the page when the reader follows it.
pub type OnLink = Rc<dyn Fn(&str)>;

/// Finds the bytes of an image by the destination written in the page; `None` for an image that does not exist.
pub type ImageSource = Rc<dyn Fn(&str) -> Option<&'static [u8]>>;

/// A built page: its widget and the heading widgets by anchor, so the window can scroll to a heading.
pub struct PageView {
  pub widget: gtk::Box,
  pub anchors: HashMap<String, gtk::Widget>,
}

struct Context {
  on_link: OnLink,
  images: ImageSource,
}

fn column(spacing: i32) -> gtk::Box {
  gtk::Box::builder()
    .orientation(gtk::Orientation::Vertical)
    .spacing(spacing)
    .build()
}

fn text_label(inlines: &[Inline], context: &Context) -> gtk::Label {
  label_with_role(inlines, context, gtk::AccessibleRole::Label)
}

fn label_with_role(inlines: &[Inline], context: &Context, role: gtk::AccessibleRole) -> gtk::Label {
  let label = gtk::Label::builder()
    .accessible_role(role)
    .use_markup(true)
    .label(markup(inlines))
    .wrap(true)
    .wrap_mode(pango::WrapMode::WordChar)
    .xalign(0.0)
    .hexpand(true)
    .build();
  let on_link = Rc::clone(&context.on_link);
  label.connect_activate_link(move |_, dest| {
    if dest.starts_with("http://") || dest.starts_with("https://") || dest.starts_with("mailto:") {
      return glib::Propagation::Proceed;
    }
    on_link(dest);
    glib::Propagation::Stop
  });
  label
}

fn heading(level: u8, content: &[Inline], context: &Context) -> gtk::Label {
  let label = label_with_role(content, context, gtk::AccessibleRole::Heading);
  label.add_css_class(match level {
    1 => "title-1",
    2 => "title-2",
    3 => "title-3",
    _ => "heading",
  });
  label.set_margin_top(if level == 1 { 0 } else { 12 });
  label
}

fn code_block(code: &str) -> gtk::Widget {
  let label = gtk::Label::builder()
    .label(code)
    .selectable(true)
    .xalign(0.0)
    .wrap(true)
    .wrap_mode(pango::WrapMode::WordChar)
    .css_classes(["monospace"])
    .margin_top(8)
    .margin_bottom(8)
    .margin_start(10)
    .margin_end(10)
    .build();
  let frame = gtk::Box::builder().css_classes(["card"]).build();
  frame.append(&label);
  frame.upcast()
}

fn figure(dest: &str, alt: &str, context: &Context) -> gtk::Widget {
  let texture =
    (context.images)(dest).and_then(|bytes| gtk::gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)).ok());
  match texture {
    Some(texture) => {
      let picture = gtk::Picture::for_paintable(&texture);
      picture.set_alternative_text(Some(alt));
      picture.set_can_shrink(true);
      picture.set_halign(gtk::Align::Start);
      picture.add_css_class("card");
      picture.upcast()
    }
    None => {
      let label = gtk::Label::new(Some(&format!("[image not found: {alt}]")));
      label.set_xalign(0.0);
      label.upcast()
    }
  }
}

fn list(start: Option<u64>, items: &[Vec<Block>], context: &Context) -> gtk::Widget {
  let list = column(4);
  list.set_margin_start(12);
  for (index, item) in items.iter().enumerate() {
    let row = gtk::Box::builder().spacing(8).build();
    let marker = match start {
      Some(first) => format!("{}.", first + index as u64),
      None => "•".to_string(),
    };
    let marker = gtk::Label::builder()
      .label(marker)
      .valign(gtk::Align::Start)
      .xalign(1.0)
      .width_chars(2)
      .build();
    row.append(&marker);
    let content = column(4);
    content.set_hexpand(true);
    for block in item {
      content.append(&block_widget(block, context));
    }
    row.append(&content);
    list.append(&row);
  }
  list.upcast()
}

fn table_cell(inlines: &[Inline], context: &Context) -> gtk::Label {
  let label = text_label(inlines, context);
  label.set_valign(gtk::Align::Start);
  label
}

/// A table is a column of rows; the cells of a row are equally wide, so the columns line up. A grid of
/// wrapping labels reports a minimum height far above its natural height to GTK, rows of boxes do not.
fn table(head: &[Vec<Inline>], rows: &[Vec<Vec<Inline>>], context: &Context) -> gtk::Widget {
  let table = column(6);
  table.set_margin_top(8);
  table.set_margin_bottom(8);
  table.set_margin_start(12);
  table.set_margin_end(12);
  let heads: Vec<Vec<Inline>> = head.iter().map(|cell| vec![Inline::Strong(cell.clone())]).collect();
  for cells in std::iter::once(&heads).chain(rows.iter()) {
    let row = gtk::Box::builder().spacing(24).homogeneous(true).build();
    for cell in cells {
      row.append(&table_cell(cell, context));
    }
    table.append(&row);
  }
  let frame = gtk::Box::builder().css_classes(["card"]).build();
  frame.append(&table);
  frame.upcast()
}

fn quote(blocks: &[Block], context: &Context) -> gtk::Widget {
  let inner = column(8);
  inner.set_margin_start(12);
  inner.set_margin_top(4);
  inner.set_margin_bottom(4);
  for block in blocks {
    inner.append(&block_widget(block, context));
  }
  let frame = gtk::Box::builder().css_classes(["card"]).build();
  frame.append(&inner);
  frame.upcast()
}

fn block_widget(block: &Block, context: &Context) -> gtk::Widget {
  match block {
    Block::Heading { level, content, .. } => heading(*level, content, context).upcast(),
    Block::Paragraph(content) => text_label(content, context).upcast(),
    Block::Figure { dest, alt } => figure(dest, alt, context),
    Block::List { start, items } => list(*start, items, context),
    Block::Table { head, rows } => table(head, rows, context),
    Block::Code(code) => code_block(code),
    Block::Quote(blocks) => quote(blocks, context),
    Block::Rule => gtk::Separator::new(gtk::Orientation::Horizontal).upcast(),
  }
}

/// Builds the widgets of a page.
pub fn build(blocks: &[Block], on_link: OnLink, images: ImageSource) -> PageView {
  let context = Context { on_link, images };
  let page = column(10);
  let mut anchors = HashMap::new();
  for block in blocks {
    let widget = block_widget(block, &context);
    if let Block::Heading { slug, .. } = block {
      anchors.insert(slug.clone(), widget.clone());
    }
    page.append(&widget);
  }
  PageView { widget: page, anchors }
}
