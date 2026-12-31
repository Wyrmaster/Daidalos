//! Selection and hover highlights, drawn after the edges: a translucent tint over selected faces and bodies, thicker
//! accent coloured lines over selected edges and body outlines, and round markers on selected vertices. Everything is
//! drawn with the depth test (less or equal) and without depth writes, so a highlight lies on its surface without
//! flickering and hidden items stay hidden.

use glow::HasContext;

use super::renderer::{Frame, PassContext, Renderer};
use crate::style::Rgba;
use crate::viewport::scene::{SceneBody, ShadingMode};
use crate::viewport::selection::SelectionItem;

/// Opacity of the tint of a face and of a whole body.
const FACE_ALPHA: f32 = 0.55;
const BODY_ALPHA: f32 = 0.30;
/// Line width in logical pixels of a highlighted edge and of a highlighted body outline.
const EDGE_WIDTH: f32 = 3.5;
const OUTLINE_WIDTH: f32 = 2.5;
/// Size in logical pixels of a vertex marker, and the depth bias that keeps it in front of the faces around it.
const MARKER_SIZE: f32 = 14.0;
const MARKER_BIAS: f32 = 3e-6;
/// Opacity of the marker of a vertex that is hidden behind a face (drawn without the depth test).
const HIDDEN_ALPHA: f32 = 0.35;

/// A selected or hovered item.
#[derive(Clone, Copy)]
struct Mark {
  item: SelectionItem,
  hover: bool,
}

fn marks(frame: &Frame) -> Vec<Mark> {
  let hover = frame.hover.filter(|item| !frame.selection.contains(item));
  frame
    .selection
    .iter()
    .map(|&item| Mark { item, hover: false })
    .chain(hover.map(|item| Mark { item, hover: true }))
    .chain(frame.outline.iter().map(|&item| Mark { item, hover: true }))
    .collect()
}

fn color_of(frame: &Frame, mark: Mark, alpha: f32) -> Rgba {
  let base = if mark.hover {
    frame.colors.hover
  } else {
    frame.colors.selection
  };
  [base[0], base[1], base[2], alpha]
}

/// The first index and the number of indices of face `index`, `None` when the face does not exist.
fn face_span(body: &SceneBody, index: u32) -> Option<(u32, u32)> {
  let range = body.geometry.face_ranges.get(index as usize)?;
  Some((range.start, range.end - range.start))
}

/// The first segment and the number of segments of edge `index`.
fn edge_span(body: &SceneBody, index: u32) -> Option<(i32, i32)> {
  let range = body.geometry.edge_ranges.get(index as usize)?;
  Some((range.start as i32, (range.end - range.start) as i32))
}

impl Renderer {
  pub(super) fn draw_highlights(&self, frame: &Frame, ctx: &PassContext) {
    let marks = marks(frame);
    if marks.is_empty() {
      return;
    }
    self.set_blend(true);
    self.set_depth_write(false);
    self.highlight_faces(frame, ctx, &marks);
    self.highlight_edges(frame, ctx, &marks);
    self.highlight_points(frame, ctx, &marks);
  }

  /// What a mark paints over faces: the span of indices of a face, or all of a body (only where faces are drawn).
  fn face_target<'a>(frame: &'a Frame, mark: Mark) -> Option<(&'a SceneBody, (u32, u32), f32)> {
    let drawn = frame.scene.options.shading != ShadingMode::Wireframe;
    match mark.item {
      SelectionItem::Face { body, index } => {
        let body = frame.scene.body(body).filter(|body| body.visible)?;
        Some((body, face_span(body, index)?, FACE_ALPHA))
      }
      SelectionItem::Body(body) if drawn => {
        let body = frame.scene.body(body).filter(|body| body.visible)?;
        Some((body, (0, body.geometry.indices.len() as u32), BODY_ALPHA))
      }
      _ => None,
    }
  }

  fn highlight_faces(&self, frame: &Frame, ctx: &PassContext, marks: &[Mark]) {
    let (gl, program) = (&self.gl, &self.programs.tint);
    program.bind(gl);
    program.mat4(gl, "u_view_proj", &ctx.view_proj);
    program.mat4(gl, "u_view", &ctx.view);
    for &mark in marks {
      let Some((body, (first, count), alpha)) = Self::face_target(frame, mark) else {
        continue;
      };
      let [r, g, b, a] = color_of(frame, mark, alpha);
      program.vec4(gl, "u_color", [r, g, b, a]);
      program.mat4(gl, "u_model", &body.transform);
      if let Some(gpu) = self.bodies.get(body.id) {
        gpu.draw_face_range(gl, first, count);
      }
    }
  }

  /// Edges: the segments of a selected edge, and every segment of a selected body (its outline).
  fn highlight_edges(&self, frame: &Frame, ctx: &PassContext, marks: &[Mark]) {
    for &mark in marks {
      let (id, width, span) = match mark.item {
        SelectionItem::Edge { body, index } => (body, EDGE_WIDTH, Some(index)),
        SelectionItem::Body(body) => (body, OUTLINE_WIDTH, None),
        _ => continue,
      };
      let Some(body) = frame.scene.body(id).filter(|body| body.visible) else {
        continue;
      };
      let (first, count) = match span {
        Some(index) => edge_span(body, index).unwrap_or((0, 0)),
        None => (0, body.geometry.segments.len() as i32),
      };
      self.line_uniforms(ctx, width, 0.0, color_of(frame, mark, 1.0));
      self.programs.line.mat4(&self.gl, "u_model", &body.transform);
      if let Some(gpu) = self.bodies.get(id) {
        gpu.draw_edge_range(&self.gl, first, count);
      }
    }
  }

  /// Vertex markers: a dimmed one without the depth test (so a selected corner behind a face can still be found), then
  /// the full one with it.
  fn highlight_points(&self, frame: &Frame, ctx: &PassContext, marks: &[Mark]) {
    let (gl, program) = (&self.gl, &self.programs.point);
    program.bind(gl);
    program.mat4(gl, "u_view_proj", &ctx.view_proj);
    program.float(gl, "u_size", MARKER_SIZE * ctx.scale);
    program.float(gl, "u_bias", MARKER_BIAS);
    for (depth_test, alpha) in [(false, HIDDEN_ALPHA), (true, 1.0)] {
      // SAFETY: plain GL calls on the current context.
      unsafe {
        if depth_test {
          gl.enable(glow::DEPTH_TEST);
        } else {
          gl.disable(glow::DEPTH_TEST);
        }
      }
      self.draw_markers(frame, marks, alpha);
    }
    // SAFETY: plain GL call.
    unsafe { gl.bind_vertex_array(None) };
  }

  fn draw_markers(&self, frame: &Frame, marks: &[Mark], alpha: f32) {
    let (gl, program) = (&self.gl, &self.programs.point);
    for &mark in marks {
      let SelectionItem::Vertex { body, index } = mark.item else {
        continue;
      };
      let Some(body) = frame.scene.body(body).filter(|body| body.visible) else {
        continue;
      };
      program.vec4(gl, "u_color", color_of(frame, mark, alpha));
      program.mat4(gl, "u_model", &body.transform);
      if let Some(gpu) = self.bodies.get(body.id) {
        gpu.draw_points(gl, index as i32, 1);
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use std::sync::Arc;

  use daidalos_model::document::BodyId;

  use super::*;
  use crate::style::palette;
  use crate::viewport::colors::ViewportColors;
  use crate::viewport::geometry::{BodyGeometry, BodyKind};
  use crate::viewport::scene::{Scene, SceneUpdate};

  fn scene() -> Scene {
    let mut scene = Scene::new();
    scene.apply(SceneUpdate::Layout {
      generation: 1,
      bodies: vec![(BodyId(1), true)],
    });
    let geometry = BodyGeometry {
      indices: vec![0; 12],
      face_ranges: vec![0..6, 6..12],
      segments: vec![
        crate::viewport::geometry::Segment {
          a: [0.0; 3],
          b: [1.0; 3]
        };
        3
      ],
      edge_ranges: vec![0..2, 2..3],
      ..BodyGeometry::blank(1, BodyKind::Solid)
    };
    scene.apply(SceneUpdate::Body {
      generation: 1,
      id: BodyId(1),
      geometry: Arc::new(geometry),
    });
    scene
  }

  #[test]
  fn spans_come_from_the_ranges_and_missing_ones_are_none() {
    let scene = scene();
    let body = scene.body(BodyId(1)).unwrap();
    assert_eq!(face_span(body, 1), Some((6, 6)));
    assert_eq!(face_span(body, 2), None);
    assert_eq!(edge_span(body, 0), Some((0, 2)));
    assert_eq!(edge_span(body, 1), Some((2, 1)));
    assert_eq!(edge_span(body, 7), None);
  }

  #[test]
  fn hover_is_lighter_than_the_selection() {
    let colors = ViewportColors::from_palette(&palette(true, [0.2, 0.5, 0.9, 1.0]));
    let sum = |c: Rgba| c[0] + c[1] + c[2];
    assert!(sum(colors.hover) > sum(colors.selection));
  }
}
