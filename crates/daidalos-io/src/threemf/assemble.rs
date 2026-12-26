//! From the parsed model to meshes: one part per build item, components and transforms applied, units converted to
//! millimetres.

use std::collections::HashSet;

use daidalos_model::mesh::MeshData;

use super::error::ThreeMfError;
use super::limits::ThreeMfLimits;
use super::model::{Item, ModelDoc, Object, ObjectKind};
use super::transform::Affine;
use super::{ImportedMeshes, ImportedPart};

/// Positions and indices of the part that is being built.
#[derive(Default)]
struct PartGeometry {
  positions: Vec<[f32; 3]>,
  indices: Vec<u32>,
}

struct Assembler<'a> {
  doc: &'a ModelDoc,
  limits: &'a ThreeMfLimits,
  factor: f64,
  vertices: usize,
  triangles: usize,
  instances: usize,
  warnings: Vec<String>,
}

fn shown(text: &str) -> String {
  text.chars().take(40).flat_map(char::escape_default).collect()
}

/// A name for the part: no control characters, at most 100 characters.
fn clean_name(name: Option<&str>, id: u32) -> String {
  let cleaned: String = name
    .unwrap_or_default()
    .chars()
    .filter(|character| !character.is_control() && !matches!(character, '\u{fffe}' | '\u{ffff}'))
    .take(100)
    .collect();
  if cleaned.trim().is_empty() {
    format!("Object {id}")
  } else {
    cleaned
  }
}

impl<'a> Assembler<'a> {
  fn warn(&mut self, text: String) {
    if self.warnings.len() < self.limits.max_warnings && !self.warnings.contains(&text) {
      self.warnings.push(text);
    }
  }

  fn object(&self, id: u32) -> Result<&'a Object, ThreeMfError> {
    self.doc.index.get(&id).map(|&at| &self.doc.objects[at]).ok_or_else(|| {
      ThreeMfError::Model(format!(
        "an item or component refers to the object {id}, which does not exist"
      ))
    })
  }

  fn reserve(&mut self, vertices: usize, triangles: usize) -> Result<(), ThreeMfError> {
    self.vertices += vertices;
    self.triangles += triangles;
    if self.vertices > self.limits.max_vertices || self.triangles > self.limits.max_triangles {
      return Err(ThreeMfError::Limit(format!(
        "the objects, with their instances, make more than {} vertices or {} triangles",
        self.limits.max_vertices, self.limits.max_triangles
      )));
    }
    Ok(())
  }

  fn add_mesh(&mut self, object: &Object, transform: &Affine, out: &mut PartGeometry) -> Result<(), ThreeMfError> {
    let Some(geometry) = &object.mesh else {
      return Ok(());
    };
    self.reserve(geometry.vertices.len(), geometry.triangles.len())?;
    let determinant = transform.determinant();
    if !determinant.is_finite() || determinant == 0.0 {
      return Err(ThreeMfError::Model(format!(
        "object {} is placed with a transform that flattens it to nothing",
        object.id
      )));
    }
    let base = out.positions.len() as u32;
    let factor = self.factor;
    out.positions.extend(geometry.vertices.iter().map(|vertex| {
      transform
        .apply(vertex.map(f64::from))
        .map(|value| (value * factor) as f32 + 0.0)
    }));
    // A mirroring transform turns every triangle inside out: swap two corners to keep the winding outward.
    let mirrored = determinant < 0.0;
    out.indices.extend(geometry.triangles.iter().flat_map(|&[a, b, c]| {
      let [b, c] = if mirrored { [c, b] } else { [b, c] };
      [base + a, base + b, base + c]
    }));
    Ok(())
  }

  fn add_object(
    &mut self,
    id: u32,
    transform: &Affine,
    depth: usize,
    out: &mut PartGeometry,
  ) -> Result<(), ThreeMfError> {
    if depth > self.limits.max_component_depth {
      return Err(ThreeMfError::Limit(format!(
        "components nested more than {} levels deep (or an object that contains itself)",
        self.limits.max_component_depth
      )));
    }
    self.instances += 1;
    if self.instances > self.limits.max_instances {
      return Err(ThreeMfError::Limit(format!(
        "more than {} object instances",
        self.limits.max_instances
      )));
    }
    let object = self.object(id)?;
    self.add_mesh(object, transform, out)?;
    for component in &object.components {
      self.add_object(component.object, &component.transform.then(transform), depth + 1, out)?;
    }
    Ok(())
  }

  fn part(&mut self, item: &Item) -> Result<Option<ImportedPart>, ThreeMfError> {
    let object = self.object(item.object)?;
    if let ObjectKind::Other(kind) = &object.kind {
      self.warn(format!(
        "the object {} is of the type '{kind}' and is skipped",
        object.id
      ));
      return Ok(None);
    }
    let mut geometry = PartGeometry::default();
    self.add_object(item.object, &item.transform, 0, &mut geometry)?;
    let name = clean_name(object.name.as_deref().or(item.part_number.as_deref()), object.id);
    if geometry.indices.is_empty() {
      self.warn(format!("the object '{}' has no triangles and is skipped", shown(&name)));
      return Ok(None);
    }
    let mesh = MeshData::new(geometry.positions, geometry.indices).map_err(|source| ThreeMfError::Mesh {
      part: name.clone(),
      source,
    })?;
    Ok(Some(ImportedPart {
      name,
      object_id: object.id,
      mesh,
    }))
  }
}

/// The items to import: the build items, or, when the file has none, every model object that no component uses.
fn items_to_import(doc: &ModelDoc) -> (Vec<Item>, Option<String>) {
  if !doc.items.is_empty() {
    let items = doc
      .items
      .iter()
      .map(|item| Item {
        object: item.object,
        transform: item.transform,
        part_number: item.part_number.clone(),
      })
      .collect();
    return (items, None);
  }
  let used: HashSet<u32> = doc
    .objects
    .iter()
    .flat_map(|object| object.components.iter().map(|component| component.object))
    .collect();
  let items = doc
    .objects
    .iter()
    .filter(|object| !used.contains(&object.id))
    .map(|object| Item {
      object: object.id,
      transform: Affine::IDENTITY,
      part_number: None,
    })
    .collect();
  (
    items,
    Some("the file has no build items, so all objects are imported".to_string()),
  )
}

/// Builds the meshes of a model. `warnings` are those found before (package level); the parser's follow.
pub(super) fn assemble(
  doc: &ModelDoc,
  limits: &ThreeMfLimits,
  mut warnings: Vec<String>,
) -> Result<ImportedMeshes, ThreeMfError> {
  let (items, note) = items_to_import(doc);
  let mut assembler = Assembler {
    doc,
    limits,
    factor: doc.unit.millimeters(),
    vertices: 0,
    triangles: 0,
    instances: 0,
    warnings: doc.warnings.clone(),
  };
  if let Some(note) = note {
    assembler.warn(note);
  }
  let mut parts = Vec::new();
  for item in &items {
    parts.extend(assembler.part(item)?);
  }
  if parts.is_empty() {
    return Err(ThreeMfError::Model(
      "the file has no model object with triangles".into(),
    ));
  }
  warnings.append(&mut assembler.warnings);
  Ok(ImportedMeshes {
    parts,
    warnings,
    unit: doc.unit,
  })
}
