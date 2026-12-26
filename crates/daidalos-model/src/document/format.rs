//! The stored form: JSON with a format version.
//!
//! ```json
//! { "format_version": 1, "document": { "parameters": [], "timeline": [], "bodies": [], ... } }
//! ```
//!
//! The output is deterministic (fixed field order, lists in document order, pretty printed) so saved files diff well.
//! Reading checks the version first; a newer file is refused, an older one goes through a migration hook (the
//! migrations themselves arrive with the project file in T-21).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::error::{DocumentError, DocumentResult};
use super::{Document, RawDocument};

/// The version this program writes and reads without migration.
pub const FORMAT_VERSION: u32 = 1;
/// The largest text [`from_json`] accepts.
pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

#[derive(Serialize)]
struct Envelope<'a> {
  format_version: u32,
  document: &'a Document,
}

/// The document as JSON text.
pub fn to_json(document: &Document) -> DocumentResult<String> {
  let envelope = Envelope {
    format_version: FORMAT_VERSION,
    document,
  };
  serde_json::to_string_pretty(&envelope).map_err(|error| DocumentError::Corrupt(error.to_string()))
}

/// Reads a document; files of another version are refused.
pub fn from_json(text: &str) -> DocumentResult<Document> {
  from_json_with(text, &|found, _| Err(DocumentError::TooOld { found }))
}

/// Reads a document. A file with an older version is passed to `migrate` (old version, old JSON of the whole file)
/// which returns the JSON of the current version; a newer file is always refused with [`DocumentError::TooNew`].
/// A file of the current version is read straight from the text, without an intermediate JSON tree.
pub fn from_json_with(text: &str, migrate: &dyn Fn(u64, Value) -> DocumentResult<Value>) -> DocumentResult<Document> {
  let found = peek_version(text)?;
  if found > u64::from(FORMAT_VERSION) {
    return Err(DocumentError::TooNew {
      found,
      supported: FORMAT_VERSION,
    });
  }
  if found == u64::from(FORMAT_VERSION) {
    let file: File = parse(text)?;
    return Document::try_from(file.document);
  }
  document_of(migrate(found, parse(text)?)?)
}

/// The version of a file without reading the document.
pub fn peek_version(text: &str) -> DocumentResult<u64> {
  check_size(text)?;
  let header: Header = parse(text)?;
  header
    .format_version
    .ok_or_else(|| DocumentError::Corrupt("the file has no format_version".into()))
}

fn check_size(text: &str) -> DocumentResult<()> {
  if text.len() > MAX_JSON_BYTES {
    Err(DocumentError::TooLarge(MAX_JSON_BYTES))
  } else {
    Ok(())
  }
}

#[derive(Deserialize)]
struct Header {
  format_version: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
  #[serde(rename = "format_version")]
  _format_version: u64,
  document: RawDocument,
}

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> DocumentResult<T> {
  serde_json::from_str(text).map_err(|error| DocumentError::Corrupt(error.to_string()))
}

fn document_of(value: Value) -> DocumentResult<Document> {
  let Value::Object(mut fields) = value else {
    return Err(DocumentError::Corrupt("the file is not a JSON object".into()));
  };
  let document = fields
    .remove("document")
    .ok_or_else(|| DocumentError::Corrupt("the file has no document".into()))?;
  fields.remove("format_version");
  if let Some(extra) = fields.keys().next() {
    return Err(DocumentError::Corrupt(format!("unknown field '{extra}'")));
  }
  let raw: RawDocument = serde_json::from_value(document).map_err(|error| DocumentError::Corrupt(error.to_string()))?;
  Document::try_from(raw)
}
