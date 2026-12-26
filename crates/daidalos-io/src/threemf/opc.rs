//! Finding the model part through the package relationships (Open Packaging Conventions).
//!
//! `_rels/.rels` lists relationships; the one whose type ends in `/3dmodel` names the model part. When the file has
//! no relationships (some tools omit them) or none of that type, the conventional `3D/3dmodel.model` is used.

use super::error::ThreeMfError;
use super::limits::ThreeMfLimits;
use super::package::{Package, PartRef};
use super::xml::{Node, XmlScan, each_attribute, local_name, utf8};

const RELATIONSHIPS_PART: &str = "_rels/.rels";
const CONTENT_TYPES_PART: &str = "[Content_Types].xml";
/// The part that is used when the relationships do not name the model.
pub(super) const DEFAULT_MODEL_PART: &str = "3D/3dmodel.model";

#[derive(Default)]
struct Relationship {
  kind: String,
  target: String,
  external: bool,
}

impl Relationship {
  fn names_model(&self) -> bool {
    !self.external && self.kind.ends_with("/3dmodel") && !self.target.is_empty()
  }
}

fn relationship(
  start: &quick_xml::events::BytesStart<'_>,
  limits: &ThreeMfLimits,
) -> Result<Relationship, ThreeMfError> {
  let mut found = Relationship::default();
  each_attribute(start, limits, |key, value| {
    match key {
      "Type" => found.kind = value.to_string(),
      "Target" => found.target = value.to_string(),
      "TargetMode" => found.external = value.eq_ignore_ascii_case("external"),
      _ => {}
    }
    Ok(())
  })?;
  Ok(found)
}

/// The targets of the model relationships, in file order.
fn model_targets(bytes: &[u8], limits: &ThreeMfLimits) -> Result<Vec<String>, ThreeMfError> {
  let mut targets = Vec::new();
  let mut scan = XmlScan::new(utf8(bytes)?, limits.max_xml_depth);
  let mut count = 0;
  loop {
    match scan.next()? {
      Node::Start(start, _) | Node::Empty(start, _) if local_name(&start) == "Relationship" => {
        count += 1;
        if count > limits.max_relationships {
          return Err(ThreeMfError::Limit(format!(
            "more than {} relationships",
            limits.max_relationships
          )));
        }
        let found = relationship(&start, limits)?;
        if found.names_model() {
          targets.push(found.target);
        }
      }
      Node::Eof => return Ok(targets),
      _ => {}
    }
  }
}

/// The targets the relationships name for the model, with a warning when there are no relationships.
fn relationship_targets(
  package: &mut Package<'_>,
  limits: &ThreeMfLimits,
  warnings: &mut Vec<String>,
) -> Result<Vec<String>, ThreeMfError> {
  let Some(part) = package.find(RELATIONSHIPS_PART) else {
    warnings.push(format!(
      "the file has no '{RELATIONSHIPS_PART}', so '{DEFAULT_MODEL_PART}' is used"
    ));
    return Ok(Vec::new());
  };
  let bytes = package.read(part, limits.max_rels_bytes, "relationships part")?;
  model_targets(&bytes, limits)
}

/// The model part of the package and the warnings about missing package parts.
pub(super) fn locate(
  package: &mut Package<'_>,
  limits: &ThreeMfLimits,
) -> Result<(PartRef, Vec<String>), ThreeMfError> {
  let mut warnings = Vec::new();
  if package.find(CONTENT_TYPES_PART).is_none() {
    warnings.push(format!("the file has no '{CONTENT_TYPES_PART}'"));
  }
  let targets = relationship_targets(package, limits, &mut warnings)?;
  // The first relationship whose part exists wins; naming only missing parts is an error, naming none uses the default.
  let part = match targets.iter().find_map(|name| package.find(name)) {
    Some(part) => part,
    None if !targets.is_empty() => {
      return Err(ThreeMfError::Model(format!(
        "the relationships name the model part '{}', which is not in the file",
        targets[0]
          .chars()
          .take(60)
          .flat_map(char::escape_default)
          .collect::<String>()
      )));
    }
    None => package
      .find(DEFAULT_MODEL_PART)
      .ok_or_else(|| ThreeMfError::NotA3mf("the file has no 3D model part".into()))?,
  };
  Ok((part, warnings))
}
