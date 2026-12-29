//! What one pick stands for in a dialog that collects edges: all the edges of a face, and the tangent chain of an edge
//! (the topology comes from the kernel's edge-face map, the curve ends from the tessellation's edge polylines).

use daidalos_kernel::Kernel;

use super::geometry::BodyGeometry;
use super::selection::SelectionItem;
use super::widget::Viewport;
use crate::forms::chain::{EdgeEnds, ends_of_polyline, tangent_chain};

/// The ends of every edge of a body, from the polyline of each.
fn ends_of_edges(geometry: &BodyGeometry) -> Vec<EdgeEnds> {
  (0..geometry.edge_ranges.len() as u32)
    .map(|index| {
      let segments = geometry.edge_segments(index);
      let points: Vec<[f32; 3]> = segments
        .first()
        .map(|segment| segment.a)
        .into_iter()
        .chain(segments.iter().map(|segment| segment.b))
        .collect();
      ends_of_polyline(&points)
    })
    .collect()
}

impl Viewport {
  /// The edges that border a face, as selection items.
  pub fn edges_of_face(&self, face: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
    let SelectionItem::Face { body, index } = *face else {
      return Err("not a face".to_string());
    };
    let (model, _) = self.current_body(body)?;
    let edges = model.face_edges(body, index as usize).ok_or("the face has no edges")?;
    Ok(
      edges
        .into_iter()
        .map(|edge| SelectionItem::Edge {
          body,
          index: edge as u32,
        })
        .collect(),
    )
  }

  /// The edge and the edges that continue it without a corner, as selection items (the edge first).
  pub fn tangent_chain_of(&self, edge: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
    let SelectionItem::Edge { body, index } = *edge else {
      return Err("not an edge".to_string());
    };
    let (model, geometry) = self.current_body(body)?;
    let shape = model.body(body).ok_or("the body is not a solid of the model")?;
    let faces = Kernel::lock().edge_face_map(shape).map_err(|error| error.to_string())?;
    let ends = ends_of_edges(&geometry);
    if faces.len() != ends.len() {
      return Err("the edges of the body changed".to_string());
    }
    Ok(
      tangent_chain(index as usize, &ends, &faces)
        .into_iter()
        .map(|found| SelectionItem::Edge {
          body,
          index: found as u32,
        })
        .collect(),
    )
  }

  /// The item that stands for an edge reference on screen (for the highlight while the pointer is over its chip):
  /// only an edge made by the step the model on screen ended with, whose index is the one of the shown body.
  pub fn item_of_edge(&self, edge: &daidalos_model::document::EdgeRef) -> Option<SelectionItem> {
    let body = edge.body?;
    let (model, geometry) = self.current_body(body).ok()?;
    if model.last_built_step() != Some(edge.step) {
      return None;
    }
    let index: u32 = edge.key.strip_prefix('e')?.parse().ok()?;
    ((index as usize) < geometry.edge_ranges.len()).then_some(SelectionItem::Edge { body, index })
  }

  /// The same for a face reference.
  pub fn item_of_face(&self, face: &daidalos_model::document::FaceRef) -> Option<SelectionItem> {
    let body = face.body?;
    let (model, geometry) = self.current_body(body).ok()?;
    if model.last_built_step() != Some(face.step) {
      return None;
    }
    let index: u32 = face.key.strip_prefix('f')?.parse().ok()?;
    ((index as usize) < geometry.face_ranges.len()).then_some(SelectionItem::Face { body, index })
  }
}
