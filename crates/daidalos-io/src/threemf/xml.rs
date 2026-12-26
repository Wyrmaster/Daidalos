//! A restricted XML reader for the parts of a 3MF file.
//!
//! XML parsers are attacked through entities (a "billion laughs" file expands a few kilobytes into gigabytes), deep
//! nesting and huge attributes. This reader never expands anything: a DTD (`<!DOCTYPE ...>`, where entities are
//! declared) is refused, so only the five predefined entities and character references can occur, and those are
//! resolved by `quick-xml` without growth beyond the input. Nesting depth, attribute count and attribute length are
//! limited (the attribute checks run while iterating, so they stop at the limit; the namespace bindings of an `xmlns`
//! flood in one start tag are read by `quick-xml` before that, bounded only by the size of the tag, which is bounded by
//! the model part limit). Text between elements is skipped without being decoded. The reader works on the bytes in memory, which
//! the zip layer has already limited.

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;

use super::error::ThreeMfError;
use super::limits::ThreeMfLimits;

/// The namespace of the core 3MF elements (all versions).
pub(super) const CORE_NAMESPACE_PREFIX: &str = "http://schemas.microsoft.com/3dmanufacturing/core/";
/// The namespace of the package relationships.
const RELATIONSHIPS_NAMESPACE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// Which namespace an element is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ns {
  /// The 3MF core namespace.
  Core,
  /// The package relationships namespace.
  Relationships,
  /// Anything else, including no namespace.
  Other,
}

fn classify(resolved: &ResolveResult<'_>) -> Ns {
  match resolved {
    ResolveResult::Bound(namespace) if namespace.as_ref().starts_with(CORE_NAMESPACE_PREFIX) => Ns::Core,
    ResolveResult::Bound(namespace) if namespace.as_ref() == RELATIONSHIPS_NAMESPACE => Ns::Relationships,
    _ => Ns::Other,
  }
}

/// What the scanner found.
pub(super) enum Node<'a> {
  /// A start tag.
  Start(BytesStart<'a>, Ns),
  /// An empty element (`<a/>`).
  Empty(BytesStart<'a>, Ns),
  /// An end tag.
  End,
  /// The end of the document, with every element closed.
  Eof,
}

/// Walks over the elements of an XML document.
pub(super) struct XmlScan<'a> {
  reader: NsReader<&'a [u8]>,
  depth: usize,
  max_depth: usize,
}

fn xml_error(error: impl std::fmt::Display) -> ThreeMfError {
  ThreeMfError::Xml(error.to_string())
}

impl<'a> XmlScan<'a> {
  /// Starts on the text of a part (a part that is not UTF-8 is refused before, see [`utf8`]).
  pub(super) fn new(text: &'a str, max_depth: usize) -> Self {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    Self {
      reader: NsReader::from_str(text),
      depth: 0,
      max_depth,
    }
  }

  /// The byte offset after the last event.
  pub(super) fn offset(&self) -> u64 {
    self.reader.buffer_position()
  }

  fn deeper(&mut self) -> Result<(), ThreeMfError> {
    if self.depth >= self.max_depth {
      return Err(ThreeMfError::Limit(format!(
        "elements nested more than {} levels deep",
        self.max_depth
      )));
    }
    Ok(())
  }

  /// One event: a node, or `None` for what is skipped (comments, text, declarations, processing instructions).
  fn step(&mut self) -> Result<Option<Node<'a>>, ThreeMfError> {
    let (resolved, event) = self.reader.read_resolved_event().map_err(xml_error)?;
    let ns = classify(&resolved);
    match event {
      Event::Start(start) => {
        self.deeper()?;
        self.depth += 1;
        Ok(Some(Node::Start(start, ns)))
      }
      Event::Empty(start) => {
        self.deeper()?;
        Ok(Some(Node::Empty(start, ns)))
      }
      Event::End(_) => {
        self.depth = self.depth.saturating_sub(1);
        Ok(Some(Node::End))
      }
      Event::DocType(_) => Err(ThreeMfError::Unsupported(
        "a DTD (<!DOCTYPE>) is refused because entities could expand without limit".into(),
      )),
      Event::Eof => self.end_of_document().map(Some),
      _ => Ok(None),
    }
  }

  fn end_of_document(&self) -> Result<Node<'a>, ThreeMfError> {
    if self.depth > 0 {
      Err(xml_error("the XML ends inside an element (it is cut off)"))
    } else {
      Ok(Node::Eof)
    }
  }

  /// The next element event; comments, text, declarations and processing instructions are skipped.
  pub(super) fn next(&mut self) -> Result<Node<'a>, ThreeMfError> {
    loop {
      if let Some(node) = self.step()? {
        return Ok(node);
      }
    }
  }
}

/// Calls `visit` with every attribute of an element: the full name (with prefix) and the value with the predefined
/// entities resolved. Count and length are limited; an entity that is not predefined is an error.
pub(super) fn each_attribute(
  start: &BytesStart<'_>,
  limits: &ThreeMfLimits,
  mut visit: impl FnMut(&str, &str) -> Result<(), ThreeMfError>,
) -> Result<(), ThreeMfError> {
  for (count, attribute) in start.attributes().enumerate() {
    if count >= limits.max_attributes {
      return Err(ThreeMfError::Limit(format!(
        "an element with more than {} attributes",
        limits.max_attributes
      )));
    }
    let attribute = attribute.map_err(xml_error)?;
    if attribute.value.len() > limits.max_attribute_bytes {
      return Err(ThreeMfError::Limit(format!(
        "an attribute value of {} bytes (at most {})",
        attribute.value.len(),
        limits.max_attribute_bytes
      )));
    }
    let value = attribute.normalized_value(XmlVersion::Implicit1_0).map_err(xml_error)?;
    visit(attribute.key.as_ref(), &value)?;
  }
  Ok(())
}

/// The local name of an element (without prefix).
pub(super) fn local_name<'b>(start: &'b BytesStart<'_>) -> &'b str {
  start.local_name().into_inner()
}

/// The text of a part; XML parts of a 3MF file are UTF-8.
pub(super) fn utf8(bytes: &[u8]) -> Result<&str, ThreeMfError> {
  std::str::from_utf8(bytes)
    .map_err(|error| xml_error(format!("the part is not UTF-8 text (byte {})", error.valid_up_to())))
}
