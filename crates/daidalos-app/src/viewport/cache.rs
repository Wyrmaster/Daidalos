//! Which GPU buffers exist for which body and revision. Generic over the buffer type so the invalidation logic is tested
//! without a GL context.

use std::collections::BTreeMap;

/// What a `sync` did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncStats {
  pub uploaded: usize,
  pub kept: usize,
  pub released: usize,
}

/// Buffers keyed by body id; an entry is up to date when its revision equals the wanted one.
#[derive(Debug)]
pub struct BufferCache<K: Ord + Copy, T> {
  entries: BTreeMap<K, (u64, T)>,
}

impl<K: Ord + Copy, T> Default for BufferCache<K, T> {
  fn default() -> Self {
    Self {
      entries: BTreeMap::new(),
    }
  }
}

impl<K: Ord + Copy, T> BufferCache<K, T> {
  pub fn get(&self, key: K) -> Option<&T> {
    self.entries.get(&key).map(|(_, buffers)| buffers)
  }

  pub fn len(&self) -> usize {
    self.entries.len()
  }

  /// Brings the cache in line with `wanted` (key and revision): entries that are not wanted any more are released,
  /// entries with another revision are released and uploaded again, the others stay. `upload` returns `None` when the
  /// buffers cannot be made (the body is then simply not drawn).
  pub fn sync(
    &mut self,
    wanted: &[(K, u64)],
    mut upload: impl FnMut(K) -> Option<T>,
    mut release: impl FnMut(T),
  ) -> SyncStats {
    let mut stats = SyncStats::default();
    let stale: Vec<K> = self
      .entries
      .keys()
      .copied()
      .filter(|key| !wanted.iter().any(|(wanted_key, _)| wanted_key == key))
      .collect();
    for key in stale {
      if let Some((_, buffers)) = self.entries.remove(&key) {
        release(buffers);
        stats.released += 1;
      }
    }
    for &(key, revision) in wanted {
      match self.entries.get(&key) {
        Some((have, _)) if *have == revision => stats.kept += 1,
        Some(_) => {
          if let Some((_, old)) = self.entries.remove(&key) {
            release(old);
            stats.released += 1;
          }
          stats.uploaded += self.insert(key, revision, upload(key));
        }
        None => stats.uploaded += self.insert(key, revision, upload(key)),
      }
    }
    stats
  }

  fn insert(&mut self, key: K, revision: u64, buffers: Option<T>) -> usize {
    buffers.map_or(0, |buffers| {
      self.entries.insert(key, (revision, buffers));
      1
    })
  }

  /// Releases everything (the GL context is going away).
  pub fn clear(&mut self, mut release: impl FnMut(T)) {
    for (_, (_, buffers)) in std::mem::take(&mut self.entries) {
      release(buffers);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn run(cache: &mut BufferCache<u32, String>, wanted: &[(u32, u64)]) -> (SyncStats, Vec<u32>, Vec<String>) {
    let (mut uploads, mut releases) = (Vec::new(), Vec::new());
    let stats = cache.sync(
      wanted,
      |key| {
        uploads.push(key);
        Some(format!("buffers {key}"))
      },
      |old| releases.push(old),
    );
    (stats, uploads, releases)
  }

  #[test]
  fn first_sync_uploads_everything() {
    let mut cache = BufferCache::default();
    let (stats, uploads, _) = run(&mut cache, &[(1, 1), (2, 1)]);
    assert_eq!((stats.uploaded, stats.kept, stats.released), (2, 0, 0));
    assert_eq!(uploads, vec![1, 2]);
    assert_eq!(cache.len(), 2);
  }

  #[test]
  fn an_unchanged_body_is_not_uploaded_again() {
    let mut cache = BufferCache::default();
    run(&mut cache, &[(1, 1), (2, 1)]);
    let (stats, uploads, releases) = run(&mut cache, &[(1, 1), (2, 2)]);
    assert_eq!((stats.uploaded, stats.kept, stats.released), (1, 1, 1));
    assert_eq!(uploads, vec![2], "only the changed body");
    assert_eq!(releases, vec!["buffers 2".to_string()]);
  }

  #[test]
  fn removed_bodies_are_released() {
    let mut cache = BufferCache::default();
    run(&mut cache, &[(1, 1), (2, 1), (3, 1)]);
    let (stats, uploads, releases) = run(&mut cache, &[(2, 1)]);
    assert_eq!((stats.uploaded, stats.kept, stats.released), (0, 1, 2));
    assert!(uploads.is_empty());
    assert_eq!(releases.len(), 2);
    assert!(cache.get(1).is_none() && cache.get(2).is_some());
  }

  #[test]
  fn a_failed_upload_leaves_no_entry_and_is_retried() {
    let mut cache: BufferCache<u32, String> = BufferCache::default();
    let stats = cache.sync(&[(1, 1)], |_| None, |_| {});
    assert_eq!(stats.uploaded, 0);
    assert_eq!(cache.len(), 0);
    let (stats, ..) = run(&mut cache, &[(1, 1)]);
    assert_eq!(stats.uploaded, 1);
  }

  #[test]
  fn clear_releases_all() {
    let mut cache = BufferCache::default();
    run(&mut cache, &[(1, 1), (2, 1)]);
    let mut released = 0;
    cache.clear(|_| released += 1);
    assert_eq!(released, 2);
    assert_eq!(cache.len(), 0);
  }
}
