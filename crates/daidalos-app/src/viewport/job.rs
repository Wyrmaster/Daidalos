//! Tessellation of a model off the UI thread. One job per model: it tessellates the bodies one after the other (each in
//! a thread pool task that takes the global kernel lock for that body only) and hands every result to the UI as a
//! `SceneUpdate`. A newer job makes the older one stop before its next body; bodies whose shape did not change since
//! the last job are not tessellated again.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use daidalos_kernel::{Kernel, MeshQuality, Shape};
use daidalos_model::document::BodyId;
use daidalos_model::mesh::MeshData;
use daidalos_model::naming::BodyTopology;
use daidalos_model::rebuild::Model;
use gtk::gio;

use super::geometry::BodyGeometry;
use super::scene::SceneUpdate;

/// The source a cached geometry was made from: the same `Arc` means the same shape (the `Arc` is kept, so its address
/// cannot be reused by another shape).
enum Source {
  Solid(Arc<Shape>, MeshQuality),
  Mesh(Arc<MeshData>),
}

impl Source {
  fn same_as(&self, other: &Self) -> bool {
    match (self, other) {
      (Self::Solid(a, qa), Self::Solid(b, qb)) => Arc::ptr_eq(a, b) && qa == qb,
      (Self::Mesh(a), Self::Mesh(b)) => Arc::ptr_eq(a, b),
      _ => false,
    }
  }
}

struct Cached {
  source: Source,
  geometry: Arc<BodyGeometry>,
}

/// Geometry of the bodies of the last job, shared with the worker tasks.
#[derive(Default)]
pub struct GeometryCache {
  entries: HashMap<BodyId, Cached>,
  /// The newest job that owns the cache; a result of an older job is returned but not stored.
  generation: u64,
}

impl GeometryCache {
  fn lookup(&self, id: BodyId, source: &Source) -> Option<Arc<BodyGeometry>> {
    self
      .entries
      .get(&id)
      .filter(|cached| cached.source.same_as(source))
      .map(|cached| Arc::clone(&cached.geometry))
  }

  /// Makes `generation` the owner and drops the entries of bodies that are gone.
  fn begin(&mut self, generation: u64, ids: &[BodyId]) {
    self.generation = self.generation.max(generation);
    self.entries.retain(|id, _| ids.contains(id));
  }

  #[cfg(test)]
  pub fn len(&self) -> usize {
    self.entries.len()
  }
}

/// The bodies of a model that can be drawn: those the rebuild made, in document order. Every one is listed visible; what
/// the user hides is the session's business (`Scene::set_hidden`), the model may be older than the flag.
pub fn layout_of(model: &Model) -> Vec<(BodyId, bool)> {
  model
    .document()
    .bodies()
    .iter()
    .filter(|body| model.body(body.id).is_some() || model.mesh(body.id).is_some())
    .map(|body| (body.id, true))
    .collect()
}

fn source_of(model: &Model, id: BodyId, quality: MeshQuality) -> Option<Source> {
  match model.mesh(id) {
    Some(mesh) => Some(Source::Mesh(Arc::clone(mesh))),
    None => model.body(id).map(|shape| Source::Solid(Arc::clone(shape), quality)),
  }
}

/// Makes the geometry of one body (blocking: call it from a worker thread).
fn tessellate(source: &Source, revision: u64) -> Result<BodyGeometry, String> {
  match source {
    Source::Mesh(data) => Ok(BodyGeometry::from_mesh(data, revision)),
    Source::Solid(shape, quality) => {
      let kernel = Kernel::lock();
      let mesh = kernel.mesh(shape, *quality).map_err(|error| error.to_string())?;
      let geometry = BodyGeometry::from_solid(&mesh, revision).with_shape(Arc::as_ptr(shape) as usize as u64);
      let topology = BodyTopology::new(&kernel, shape);
      Ok(match (topology.faces(), topology.edges()) {
        (Ok(faces), Ok(edges)) => geometry.with_signatures(faces, edges),
        _ => geometry,
      })
    }
  }
}

/// The geometry of one body: from the cache when the source is unchanged, otherwise tessellated and cached.
pub fn body_geometry(
  model: &Model,
  id: BodyId,
  quality: MeshQuality,
  cache: &Mutex<GeometryCache>,
  revisions: &AtomicU64,
  generation: u64,
) -> Result<Arc<BodyGeometry>, String> {
  let source = source_of(model, id, quality).ok_or("the body was not built")?;
  if let Some(hit) = cache.lock().map_err(|_| "cache poisoned")?.lookup(id, &source) {
    return Ok(hit);
  }
  let geometry = Arc::new(tessellate(&source, revisions.fetch_add(1, Ordering::Relaxed) + 1)?);
  let mut cache = cache.lock().map_err(|_| "cache poisoned")?;
  if cache.generation <= generation {
    cache.entries.insert(
      id,
      Cached {
        source,
        geometry: Arc::clone(&geometry),
      },
    );
  }
  Ok(geometry)
}

/// What a job needs besides the model.
#[derive(Clone)]
pub struct JobShared {
  pub cache: Arc<Mutex<GeometryCache>>,
  pub revisions: Arc<AtomicU64>,
}

impl Default for JobShared {
  fn default() -> Self {
    Self {
      cache: Arc::default(),
      revisions: Arc::new(AtomicU64::new(0)),
    }
  }
}

/// Runs one job: the layout first, then every body. `is_current` says whether this job is still the newest one; the job
/// stops as soon as it is not (also after a body that was being tessellated, whose result is dropped).
pub async fn run_job(
  model: Arc<Model>,
  quality: MeshQuality,
  generation: u64,
  shared: JobShared,
  is_current: impl Fn() -> bool,
  mut sink: impl FnMut(SceneUpdate),
) {
  if !is_current() {
    return;
  }
  let layout = layout_of(&model);
  let ids: Vec<BodyId> = layout.iter().map(|(id, _)| *id).collect();
  if let Ok(mut cache) = shared.cache.lock() {
    cache.begin(generation, &ids);
  }
  sink(SceneUpdate::Layout {
    generation,
    bodies: layout,
  });
  for id in ids {
    let (model, shared) = (Arc::clone(&model), shared.clone());
    let work =
      gio::spawn_blocking(move || body_geometry(&model, id, quality, &shared.cache, &shared.revisions, generation));
    let result = work
      .await
      .unwrap_or_else(|_| Err("tessellation stopped unexpectedly".to_string()));
    if !is_current() {
      return;
    }
    sink(match result {
      Ok(geometry) => SceneUpdate::Body {
        generation,
        id,
        geometry,
      },
      Err(message) => SceneUpdate::Failed {
        generation,
        id,
        message,
      },
    });
  }
}

#[cfg(test)]
mod tests {
  use std::cell::{Cell, RefCell};

  use super::*;
  use crate::viewport::demo::build_demo;

  fn run(model: &Arc<Model>, shared: &JobShared, current: impl Fn() -> bool) -> Vec<SceneUpdate> {
    let updates = RefCell::new(Vec::new());
    let context = gtk::glib::MainContext::new();
    context.block_on(run_job(
      Arc::clone(model),
      MeshQuality::Coarse,
      1,
      shared.clone(),
      current,
      |update| updates.borrow_mut().push(update),
    ));
    updates.into_inner()
  }

  #[test]
  fn a_job_delivers_the_layout_and_every_body() {
    let model = build_demo("bracket").unwrap();
    let updates = run(&model, &JobShared::default(), || true);
    assert!(matches!(updates[0], SceneUpdate::Layout { ref bodies, .. } if bodies.len() == 2));
    let bodies: Vec<_> = updates
      .iter()
      .filter_map(|update| match update {
        SceneUpdate::Body { geometry, .. } => Some(geometry),
        _ => None,
      })
      .collect();
    assert_eq!(bodies.len(), 2);
    assert!(
      bodies
        .iter()
        .all(|geometry| geometry.triangle_count() > 10 && !geometry.segments.is_empty())
    );
  }

  #[test]
  fn a_superseded_job_delivers_nothing_more() {
    let model = build_demo("bracket").unwrap();
    assert!(run(&model, &JobShared::default(), || false).is_empty());
    let calls = Cell::new(0);
    let updates = run(&model, &JobShared::default(), || {
      calls.set(calls.get() + 1);
      calls.get() <= 1
    });
    assert_eq!(updates.len(), 1, "only the layout, the first body was dropped");
  }

  #[test]
  fn an_unchanged_model_is_not_tessellated_again() {
    let model = build_demo("bracket").unwrap();
    let shared = JobShared::default();
    let first = run(&model, &shared, || true);
    let second = run(&model, &shared, || true);
    let revisions = |updates: &[SceneUpdate]| -> Vec<u64> {
      updates
        .iter()
        .filter_map(|update| match update {
          SceneUpdate::Body { geometry, .. } => Some(geometry.revision),
          _ => None,
        })
        .collect()
    };
    assert_eq!(revisions(&first), revisions(&second));
    assert_eq!(shared.cache.lock().unwrap().len(), 2);
  }

  #[test]
  fn another_quality_tessellates_again() {
    let model = build_demo("bracket").unwrap();
    let shared = JobShared::default();
    let ids: Vec<BodyId> = layout_of(&model).iter().map(|(id, _)| *id).collect();
    let get = |quality| body_geometry(&model, ids[0], quality, &shared.cache, &shared.revisions, 0).unwrap();
    let coarse = get(MeshQuality::Coarse);
    let again = get(MeshQuality::Coarse);
    let fine = get(MeshQuality::Normal);
    assert!(Arc::ptr_eq(&coarse, &again));
    assert_ne!(coarse.revision, fine.revision);
    assert!(fine.triangle_count() > coarse.triangle_count());
  }

  #[test]
  fn a_superseded_job_leaves_no_entry_behind() {
    let model = build_demo("bracket").unwrap();
    let shared = JobShared::default();
    let ids: Vec<BodyId> = layout_of(&model).iter().map(|(id, _)| *id).collect();
    shared.cache.lock().unwrap().begin(5, &ids[..1]);
    let old = body_geometry(&model, ids[1], MeshQuality::Coarse, &shared.cache, &shared.revisions, 4).unwrap();
    assert!(old.triangle_count() > 0, "the old job still gets its result");
    assert_eq!(shared.cache.lock().unwrap().len(), 0, "but it is not stored");
  }

  #[test]
  fn the_layout_lists_only_built_bodies_in_document_order() {
    let model = build_demo("bracket").unwrap();
    let layout = layout_of(&model);
    assert_eq!(layout.len(), 2);
    assert!(layout[0].0 < layout[1].0 && layout.iter().all(|(_, visible)| *visible));
  }
}
