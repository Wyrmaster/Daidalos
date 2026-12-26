//! Names of bodies and embedded files made from a file name and the content.

/// The longest body label an import makes (the step is `Import <label>` and must stay within the name limit; the
/// label keeps room for a numeric suffix such as ` 12`).
pub(super) const MAX_LABEL_CHARS: usize = 80;
/// The longest part of an embedded file name that comes from the file name.
const MAX_STEM_CHARS: usize = 48;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a 64 of bytes (never 0).
pub(super) fn content_hash(bytes: &[u8]) -> u64 {
  let hash = bytes.iter().fold(FNV_OFFSET, |hash, byte| {
    (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
  });
  hash.max(1)
}

/// A label for a body: control characters removed, trimmed, cut to [`MAX_LABEL_CHARS`]; `fallback` when nothing is
/// left.
pub(super) fn clean_label(raw: &str, fallback: &str) -> String {
  let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
  let cut: String = cleaned.trim().chars().take(MAX_LABEL_CHARS).collect();
  let cut = cut.trim().to_string();
  if cut.is_empty() { fallback.to_string() } else { cut }
}

/// The name of a file without folder and extension, as a label (`Import` when there is none).
pub(super) fn label_from_file_name(file_name: Option<&str>) -> String {
  let stem = file_name
    .and_then(|name| name.rsplit(['/', '\\']).next())
    .and_then(|name| name.rsplit_once('.').map(|(stem, _)| stem).or(Some(name)))
    .unwrap_or("");
  clean_label(stem, "Import")
}

/// The extension of a file name, if any.
pub(super) fn extension_of(file_name: Option<&str>) -> Option<&str> {
  let name = file_name?.rsplit(['/', '\\']).next()?;
  name.rsplit_once('.').map(|(_, extension)| extension)
}

/// `<stem>-<hash as 16 hex digits>.<extension>`: letters, digits, `_` and `-` of the label, so the name passes the
/// document's asset-name rule and equal content has an equal name.
pub(super) fn asset_name(label: &str, hash: u64, extension: &str) -> String {
  let stem: String = label
    .chars()
    .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '-' })
    .take(MAX_STEM_CHARS)
    .collect();
  let stem = stem.trim_matches('-');
  let stem = if stem.is_empty() { "import" } else { stem };
  format!("{stem}-{hash:016x}.{extension}")
}
