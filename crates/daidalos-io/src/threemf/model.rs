//! Parsing of the model part (`3D/3dmodel.model`) into objects, meshes, components and build items.
//!
//! Only the core specification is read. Elements of other namespaces (materials, slices, beam lattice, ...) are
//! skipped and reported once as warnings, as are colors and textures of the core namespace. The parser is a small
//! state machine over the element stack; every number and index is checked as it is read, so a hostile file is
//! refused after its first bad value and never held in memory beyond the limits.

use std::collections::HashMap;

use daidalos_model::mesh::MAX_COORDINATE;
use quick_xml::events::BytesStart;

use super::error::ThreeMfError;
use super::limits::ThreeMfLimits;
use super::transform::Affine;
use super::unit::ThreeMfUnit;
use super::xml::{CORE_NAMESPACE_PREFIX, Node, Ns, XmlScan, each_attribute, local_name};

type Fallible<T> = Result<T, ThreeMfError>;

/// The geometry of one mesh object, in the unit of the file.
#[derive(Debug, Default)]
pub(super) struct Geometry {
  pub(super) vertices: Vec<[f32; 3]>,
  pub(super) triangles: Vec<[u32; 3]>,
}

/// A reference to another object inside an object.
#[derive(Debug)]
pub(super) struct Component {
  pub(super) object: u32,
  pub(super) transform: Affine,
}

/// The `type` of an object. Only models are printed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) enum ObjectKind {
  #[default]
  Model,
  Other(String),
}

/// One `<object>`.
#[derive(Debug)]
pub(super) struct Object {
  pub(super) id: u32,
  pub(super) name: Option<String>,
  pub(super) kind: ObjectKind,
  pub(super) mesh: Option<Geometry>,
  pub(super) components: Vec<Component>,
}

/// One `<item>` of the build.
#[derive(Debug)]
pub(super) struct Item {
  pub(super) object: u32,
  pub(super) transform: Affine,
  pub(super) part_number: Option<String>,
}

/// What the model part holds.
#[derive(Debug)]
pub(super) struct ModelDoc {
  pub(super) unit: ThreeMfUnit,
  pub(super) objects: Vec<Object>,
  pub(super) index: HashMap<u32, usize>,
  pub(super) items: Vec<Item>,
  pub(super) warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ctx {
  Model,
  Resources,
  Object,
  Mesh,
  Vertices,
  Triangles,
  Components,
  Build,
  Vertex,
  Triangle,
  Component,
  Item,
  Skip,
}

/// The core elements and where they may appear.
const CHILDREN: [(Ctx, &str, Ctx); 11] = [
  (Ctx::Model, "resources", Ctx::Resources),
  (Ctx::Model, "build", Ctx::Build),
  (Ctx::Resources, "object", Ctx::Object),
  (Ctx::Object, "mesh", Ctx::Mesh),
  (Ctx::Object, "components", Ctx::Components),
  (Ctx::Mesh, "vertices", Ctx::Vertices),
  (Ctx::Mesh, "triangles", Ctx::Triangles),
  (Ctx::Vertices, "vertex", Ctx::Vertex),
  (Ctx::Triangles, "triangle", Ctx::Triangle),
  (Ctx::Components, "component", Ctx::Component),
  (Ctx::Build, "item", Ctx::Item),
];

fn known_child(parent: Ctx, name: &str) -> Option<Ctx> {
  CHILDREN
    .iter()
    .find(|(from, element, _)| *from == parent && *element == name)
    .map(|(_, _, ctx)| *ctx)
}

/// Text for a message: escaped and cut, so a hostile value cannot spoil a dialog.
fn shown(text: &str) -> String {
  text.chars().take(40).flat_map(char::escape_default).collect()
}

fn parse_id(text: &str, what: &str) -> Fallible<u32> {
  text
    .trim()
    .parse::<u32>()
    .map_err(|_| ThreeMfError::Model(format!("{what} must be a whole number, not '{}'", shown(text))))
}

fn parse_coordinate(text: &str, axis: &str) -> Fallible<f32> {
  let value = text
    .trim()
    .parse::<f32>()
    .map_err(|_| ThreeMfError::Model(format!("the {axis} of a vertex is not a number: '{}'", shown(text))))?;
  if !value.is_finite() {
    return Err(ThreeMfError::Model(format!(
      "the {axis} of a vertex is not a finite number"
    )));
  }
  if value.abs() > MAX_COORDINATE {
    return Err(ThreeMfError::Model(format!(
      "the {axis} of a vertex is farther than 1e9 from the origin"
    )));
  }
  Ok(value + 0.0)
}

/// Production-extension attributes (`p:path`) point into other model files, which are not read.
fn refuses_path(key: &str) -> Fallible<()> {
  if key == "path" || key.ends_with(":path") {
    Err(ThreeMfError::Unsupported(
      "objects stored in other model files (production extension, attribute 'path')".into(),
    ))
  } else {
    Ok(())
  }
}

const MATERIAL_ATTRIBUTES: [&str; 5] = ["pid", "pindex", "p1", "p2", "p3"];

/// The attributes of an `<object>`.
#[derive(Default)]
struct ObjectAttributes {
  id: Option<u32>,
  name: Option<String>,
  part_number: Option<String>,
  kind: ObjectKind,
  materials: bool,
}

impl ObjectAttributes {
  fn set(&mut self, key: &str, value: &str) -> Fallible<()> {
    match key {
      "id" => self.id = Some(parse_id(value, "an object id")?),
      "name" => self.name = Some(value.to_string()),
      "partnumber" => self.part_number = Some(value.to_string()),
      "type" if value != "model" => self.kind = ObjectKind::Other(shown(value)),
      "pid" | "pindex" => self.materials = true,
      _ => {}
    }
    Ok(())
  }
}

struct Parser<'l> {
  limits: &'l ThreeMfLimits,
  stack: Vec<Ctx>,
  doc: ModelDoc,
  object: Option<Object>,
  root_seen: bool,
  vertices: usize,
  triangles: usize,
  components: usize,
  materials_noted: bool,
}

impl<'l> Parser<'l> {
  fn new(limits: &'l ThreeMfLimits) -> Self {
    Self {
      limits,
      stack: Vec::new(),
      doc: ModelDoc {
        unit: ThreeMfUnit::Millimeter,
        objects: Vec::new(),
        index: HashMap::new(),
        items: Vec::new(),
        warnings: Vec::new(),
      },
      object: None,
      root_seen: false,
      vertices: 0,
      triangles: 0,
      components: 0,
      materials_noted: false,
    }
  }

  fn warn(&mut self, text: String) {
    if self.doc.warnings.len() < self.limits.max_warnings && !self.doc.warnings.contains(&text) {
      self.doc.warnings.push(text);
    }
  }

  fn note_materials(&mut self) {
    if !self.materials_noted {
      self.materials_noted = true;
      self.warn("colors, materials and textures are ignored".into());
    }
  }

  fn root(&mut self, ns: Ns, name: &str) -> Fallible<Ctx> {
    if self.root_seen {
      return Err(ThreeMfError::Model("the model has more than one root element".into()));
    }
    self.root_seen = true;
    if ns == Ns::Core && name == "model" {
      Ok(Ctx::Model)
    } else {
      Err(ThreeMfError::NotA3mf(format!(
        "the model part's root element is '{}', not a 3MF <model>",
        shown(name)
      )))
    }
  }

  fn child(&mut self, ns: Ns, name: &str) -> Fallible<Ctx> {
    let Some(&parent) = self.stack.last() else {
      return self.root(ns, name);
    };
    if parent == Ctx::Skip || ns != Ns::Core {
      return Ok(Ctx::Skip);
    }
    let known = known_child(parent, name);
    if known.is_none() && name != "metadata" && name != "metadatagroup" {
      self.warn(format!("the element <{}> is ignored", shown(name)));
    }
    Ok(known.unwrap_or(Ctx::Skip))
  }

  fn start(&mut self, start: &BytesStart<'_>, ns: Ns, empty: bool) -> Fallible<()> {
    let ctx = self.child(ns, local_name(start))?;
    self.enter(ctx, start)?;
    if empty {
      self.leave(ctx)
    } else {
      self.stack.push(ctx);
      Ok(())
    }
  }

  fn end(&mut self) -> Fallible<()> {
    match self.stack.pop() {
      Some(ctx) => self.leave(ctx),
      None => Ok(()),
    }
  }

  fn enter(&mut self, ctx: Ctx, start: &BytesStart<'_>) -> Fallible<()> {
    match ctx {
      Ctx::Model => self.enter_model(start),
      Ctx::Object => self.enter_object(start),
      Ctx::Mesh => self.enter_mesh(),
      Ctx::Vertex => self.add_vertex(start),
      Ctx::Triangle => self.add_triangle(start),
      Ctx::Component => self.add_component(start),
      Ctx::Item => self.add_item(start),
      _ => Ok(()),
    }
  }

  fn leave(&mut self, ctx: Ctx) -> Fallible<()> {
    match ctx {
      Ctx::Mesh => self.check_triangles(),
      Ctx::Object => self.finish_object(),
      _ => Ok(()),
    }
  }

  fn enter_model(&mut self, start: &BytesStart<'_>) -> Fallible<()> {
    let mut unit = ThreeMfUnit::Millimeter;
    let mut notes = Vec::new();
    each_attribute(start, self.limits, |key, value| {
      match key {
        "unit" => unit = ThreeMfUnit::parse(value.trim())?,
        "requiredextensions" => notes.push(format!(
          "the file requires the extensions '{}', which are ignored",
          shown(value)
        )),
        _ if key.starts_with("xmlns:") && !value.starts_with(CORE_NAMESPACE_PREFIX) => {
          notes.push(format!("the extension namespace '{}' is ignored", shown(value)));
        }
        _ => {}
      }
      Ok(())
    })?;
    self.doc.unit = unit;
    notes.into_iter().for_each(|note| self.warn(note));
    Ok(())
  }

  fn enter_object(&mut self, start: &BytesStart<'_>) -> Fallible<()> {
    if self.doc.objects.len() >= self.limits.max_objects {
      return Err(ThreeMfError::Limit(format!(
        "more than {} objects",
        self.limits.max_objects
      )));
    }
    let mut attributes = ObjectAttributes::default();
    each_attribute(start, self.limits, |key, value| attributes.set(key, value))?;
    if attributes.materials {
      self.note_materials();
    }
    let id = attributes
      .id
      .ok_or_else(|| ThreeMfError::Model("an object has no id".into()))?;
    self.object = Some(Object {
      id,
      name: attributes
        .name
        .filter(|text| !text.trim().is_empty())
        .or(attributes.part_number),
      kind: attributes.kind,
      mesh: None,
      components: Vec::new(),
    });
    Ok(())
  }

  fn current(&mut self) -> Fallible<&mut Object> {
    self
      .object
      .as_mut()
      .ok_or_else(|| ThreeMfError::Model("a mesh or component outside an object".into()))
  }

  fn enter_mesh(&mut self) -> Fallible<()> {
    let object = self.current()?;
    if object.mesh.is_some() || !object.components.is_empty() {
      return Err(ThreeMfError::Model(format!(
        "object {} has both a mesh and components, or two meshes",
        object.id
      )));
    }
    object.mesh = Some(Geometry::default());
    Ok(())
  }

  fn add_vertex(&mut self, start: &BytesStart<'_>) -> Fallible<()> {
    if self.vertices >= self.limits.max_vertices {
      return Err(ThreeMfError::Limit(format!(
        "more than {} vertices",
        self.limits.max_vertices
      )));
    }
    let mut position = [None; 3];
    each_attribute(start, self.limits, |key, value| {
      if let Some(axis) = ["x", "y", "z"].iter().position(|name| *name == key) {
        position[axis] = Some(parse_coordinate(value, key)?);
      }
      Ok(())
    })?;
    let [Some(x), Some(y), Some(z)] = position else {
      return Err(ThreeMfError::Model("a vertex needs x, y and z".into()));
    };
    self.vertices += 1;
    let geometry = self.current()?.mesh.as_mut();
    geometry
      .ok_or_else(|| ThreeMfError::Model("a vertex outside a mesh".into()))?
      .vertices
      .push([x, y, z]);
    Ok(())
  }

  fn add_triangle(&mut self, start: &BytesStart<'_>) -> Fallible<()> {
    if self.triangles >= self.limits.max_triangles {
      return Err(ThreeMfError::Limit(format!(
        "more than {} triangles",
        self.limits.max_triangles
      )));
    }
    let mut corners = [None; 3];
    let mut materials = false;
    each_attribute(start, self.limits, |key, value| {
      if let Some(corner) = ["v1", "v2", "v3"].iter().position(|name| *name == key) {
        corners[corner] = Some(parse_id(value, "a triangle's vertex index")?);
      }
      materials |= MATERIAL_ATTRIBUTES.contains(&key);
      Ok(())
    })?;
    if materials {
      self.note_materials();
    }
    let [Some(a), Some(b), Some(c)] = corners else {
      return Err(ThreeMfError::Model("a triangle needs v1, v2 and v3".into()));
    };
    self.triangles += 1;
    let geometry = self.current()?.mesh.as_mut();
    geometry
      .ok_or_else(|| ThreeMfError::Model("a triangle outside a mesh".into()))?
      .triangles
      .push([a, b, c]);
    Ok(())
  }

  /// At the end of a mesh: every index must point at a vertex.
  fn check_triangles(&mut self) -> Fallible<()> {
    let object = self.current()?;
    let Some(geometry) = &object.mesh else {
      return Ok(());
    };
    let count = geometry.vertices.len();
    let bad = geometry.triangles.iter().enumerate().find_map(|(at, triangle)| {
      triangle
        .iter()
        .find(|&&index| index as usize >= count)
        .map(|&index| (at, index))
    });
    match bad {
      Some((at, index)) => Err(ThreeMfError::Model(format!(
        "triangle {} of object {} uses vertex {index}, but the object has {count} vertices",
        at + 1,
        object.id
      ))),
      None => Ok(()),
    }
  }

  fn finish_object(&mut self) -> Fallible<()> {
    let object = self
      .object
      .take()
      .ok_or_else(|| ThreeMfError::Model("an object ends without having started".into()))?;
    if self.doc.index.insert(object.id, self.doc.objects.len()).is_some() {
      return Err(ThreeMfError::Model(format!(
        "the object id {} is used twice",
        object.id
      )));
    }
    self.doc.objects.push(object);
    Ok(())
  }

  fn add_component(&mut self, start: &BytesStart<'_>) -> Fallible<()> {
    if self.components >= self.limits.max_components {
      return Err(ThreeMfError::Limit(format!(
        "more than {} components",
        self.limits.max_components
      )));
    }
    let (target, transform) = self.reference(start)?;
    self.components += 1;
    let object = self.current()?;
    if object.mesh.is_some() {
      return Err(ThreeMfError::Model(format!(
        "object {} has both a mesh and components",
        object.id
      )));
    }
    object.components.push(Component {
      object: target,
      transform,
    });
    Ok(())
  }

  fn add_item(&mut self, start: &BytesStart<'_>) -> Fallible<()> {
    if self.doc.items.len() >= self.limits.max_items {
      return Err(ThreeMfError::Limit(format!(
        "more than {} build items",
        self.limits.max_items
      )));
    }
    let mut part_number = None;
    let (object, transform) = self.reference_with(start, |key, value| {
      if key == "partnumber" {
        part_number = Some(value.to_string());
      }
    })?;
    self.doc.items.push(Item {
      object,
      transform,
      part_number: part_number.filter(|text| !text.trim().is_empty()),
    });
    Ok(())
  }

  fn reference(&self, start: &BytesStart<'_>) -> Fallible<(u32, Affine)> {
    self.reference_with(start, |_, _| {})
  }

  /// The `objectid` and `transform` of a component or item; `other` sees the remaining attributes.
  fn reference_with(&self, start: &BytesStart<'_>, mut other: impl FnMut(&str, &str)) -> Fallible<(u32, Affine)> {
    let (mut target, mut transform) = (None, Affine::IDENTITY);
    each_attribute(start, self.limits, |key, value| {
      refuses_path(key)?;
      match key {
        "objectid" => target = Some(parse_id(value, "an objectid")?),
        "transform" => transform = Affine::parse(value)?,
        _ => other(key, value),
      }
      Ok(())
    })?;
    let target = target.ok_or_else(|| ThreeMfError::Model("a component or item has no objectid".into()))?;
    Ok((target, transform))
  }

  fn finish(self) -> Fallible<ModelDoc> {
    if !self.root_seen {
      return Err(ThreeMfError::NotA3mf("the model part is empty".into()));
    }
    Ok(self.doc)
  }
}

/// Parses the text of the model part.
pub(super) fn parse_model(text: &str, limits: &ThreeMfLimits) -> Fallible<ModelDoc> {
  let mut scan = XmlScan::new(text, limits.max_xml_depth);
  let mut parser = Parser::new(limits);
  loop {
    let node = scan.next()?;
    let result = match node {
      Node::Start(start, ns) => parser.start(&start, ns, false),
      Node::Empty(start, ns) => parser.start(&start, ns, true),
      Node::End => parser.end(),
      Node::Eof => return parser.finish(),
    };
    result.map_err(|error| error.at(scan.offset()))?;
  }
}
