//! Undo and redo through document snapshots.
//!
//! A [`History`] holds the current document and the snapshots before and after the edits. A document clone costs one
//! pointer per step (steps are `Arc`-shared) plus the small parameter and body lists, so a snapshot per edit is cheap:
//! unchanged steps are shared by every snapshot. The depth is bounded ([`DEFAULT_MAX_DEPTH`] edits), which bounds the
//! memory: at most `depth` snapshots, each one pointer per step (at most 10,000 steps, about 80 KB) plus the steps the
//! edits changed. Selection and view state are not part of the history.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::document::Document;

/// The number of edits that can be undone unless set otherwise.
pub const DEFAULT_MAX_DEPTH: usize = 200;

/// Why a history operation was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HistoryError {
  /// `end_group` or `cancel_group` without a matching `begin_group`.
  #[error("there is no open group of edits")]
  NoGroup,
}

/// A document with the revision it has; revisions identify states for the dirty flag.
#[derive(Debug, Clone)]
struct Snapshot {
  document: Arc<Document>,
  revision: u64,
}

#[derive(Debug)]
struct Entry {
  label: String,
  snapshot: Snapshot,
}

#[derive(Debug)]
struct Group {
  label: String,
  depth: usize,
  before: Snapshot,
  changed: bool,
  /// The redo stack the first commit of the group cleared; `cancel_group` puts it back.
  redo: Vec<Entry>,
}

/// The undo and redo stacks around the current document.
#[derive(Debug)]
pub struct History {
  current: Snapshot,
  /// Documents before each edit, oldest first.
  undo: VecDeque<Entry>,
  /// Documents after each undone edit, the next redo last.
  redo: Vec<Entry>,
  saved: Option<u64>,
  max_depth: usize,
  next_revision: u64,
  /// The coalescing key of the newest undo entry while further edits with it still merge into it.
  open_key: Option<String>,
  group: Option<Group>,
}

impl History {
  /// A history that starts at `document`, which counts as saved.
  pub fn new(document: Document) -> Self {
    Self::with_max_depth(document, DEFAULT_MAX_DEPTH)
  }

  /// Like [`History::new`] with a depth other than the default (at least 1).
  pub fn with_max_depth(document: Document, max_depth: usize) -> Self {
    Self {
      current: Snapshot {
        document: Arc::new(document),
        revision: 0,
      },
      undo: VecDeque::new(),
      redo: Vec::new(),
      saved: Some(0),
      max_depth: max_depth.max(1),
      next_revision: 1,
      open_key: None,
      group: None,
    }
  }

  /// The current document.
  pub fn document(&self) -> &Arc<Document> {
    &self.current.document
  }

  /// The most edits that can be undone.
  pub fn max_depth(&self) -> usize {
    self.max_depth
  }

  /// Changes the depth (at least 1); the oldest entries beyond it are dropped.
  pub fn set_max_depth(&mut self, max_depth: usize) {
    self.max_depth = max_depth.max(1);
    while self.undo.len() > self.max_depth {
      self.undo.pop_front();
    }
    if self.redo.len() > self.max_depth {
      self.redo.drain(..self.redo.len() - self.max_depth);
    }
  }

  fn next_snapshot(&mut self, document: Arc<Document>) -> Snapshot {
    let revision = self.next_revision;
    self.next_revision += 1;
    Snapshot { document, revision }
  }

  fn push_undo(&mut self, entry: Entry) {
    self.undo.push_back(entry);
    if self.undo.len() > self.max_depth {
      self.undo.pop_front();
    }
  }

  /// Makes `document` the current one as one undoable edit called `label`. Committing the very same `Arc` as the
  /// current one does nothing. Clears the redo stack.
  pub fn commit(&mut self, label: impl Into<String>, document: Arc<Document>) {
    self.commit_keyed(label.into(), None, document);
  }

  /// Like [`History::commit`], but repeated commits with the same `key` merge into one undo entry (dragging a
  /// dimension makes many edits, undone in one step). The first commit of a run keeps its label. A run ends with any
  /// other commit, an undo, a redo, `mark_saved`, `begin_group` or [`History::seal`].
  pub fn commit_merging(&mut self, label: impl Into<String>, key: &str, document: Arc<Document>) {
    self.commit_keyed(label.into(), Some(key), document);
  }

  fn commit_keyed(&mut self, label: String, key: Option<&str>, document: Arc<Document>) {
    if Arc::ptr_eq(&self.current.document, &document) {
      return;
    }
    let snapshot = self.next_snapshot(document);
    if let Some(group) = &mut self.group {
      if !group.changed {
        group.changed = true;
        group.redo = std::mem::take(&mut self.redo);
      }
      self.current = snapshot;
      return;
    }
    self.redo.clear();
    let merges = key.is_some() && self.open_key.as_deref() == key && !self.undo.is_empty();
    if merges {
      self.current = snapshot;
      return;
    }
    let before = std::mem::replace(&mut self.current, snapshot);
    self.push_undo(Entry {
      label,
      snapshot: before,
    });
    self.open_key = key.map(str::to_string);
  }

  /// Edits a copy of the current document and commits it when `change` succeeds; on an error nothing changes.
  pub fn edit<R, E>(
    &mut self,
    label: impl Into<String>,
    change: impl FnOnce(&mut Document) -> Result<R, E>,
  ) -> Result<R, E> {
    let mut document = Document::clone(&self.current.document);
    let result = change(&mut document)?;
    self.commit(label, Arc::new(document));
    Ok(result)
  }

  /// Ends a run of merging commits: the next commit starts a new undo entry even with the same key.
  pub fn seal(&mut self) {
    self.open_key = None;
  }

  /// Starts a group: every commit until the matching `end_group` forms one undo entry called `label`. Groups nest;
  /// inner groups are part of the outer one (their labels are ignored). No undo or redo while a group is open.
  pub fn begin_group(&mut self, label: impl Into<String>) {
    self.open_key = None;
    match &mut self.group {
      Some(group) => group.depth += 1,
      None => {
        self.group = Some(Group {
          label: label.into(),
          depth: 1,
          before: self.current.clone(),
          changed: false,
          redo: Vec::new(),
        });
      }
    }
  }

  /// Ends the innermost group; the outermost one becomes an undo entry when it changed anything.
  pub fn end_group(&mut self) -> Result<(), HistoryError> {
    let group = self.group.as_mut().ok_or(HistoryError::NoGroup)?;
    group.depth -= 1;
    if group.depth > 0 {
      return Ok(());
    }
    if let Some(Group {
      label,
      before,
      changed: true,
      ..
    }) = self.group.take()
    {
      self.push_undo(Entry {
        label,
        snapshot: before,
      });
    }
    Ok(())
  }

  /// Abandons the open group (all levels): the document goes back to where the group began. The redo stack, cleared
  /// by the first edit of the group, comes back.
  pub fn cancel_group(&mut self) -> Result<(), HistoryError> {
    let group = self.group.take().ok_or(HistoryError::NoGroup)?;
    self.current = group.before;
    if group.changed {
      self.redo = group.redo;
    }
    Ok(())
  }

  /// Whether a group is open.
  pub fn in_group(&self) -> bool {
    self.group.is_some()
  }

  /// Whether there is an edit to undo (not while a group is open).
  pub fn can_undo(&self) -> bool {
    self.group.is_none() && !self.undo.is_empty()
  }

  /// Whether there is an edit to redo (not while a group is open).
  pub fn can_redo(&self) -> bool {
    self.group.is_none() && !self.redo.is_empty()
  }

  /// The label of the edit `undo` would undo.
  pub fn undo_label(&self) -> Option<&str> {
    self
      .undo
      .back()
      .filter(|_| self.group.is_none())
      .map(|entry| entry.label.as_str())
  }

  /// The label of the edit `redo` would redo.
  pub fn redo_label(&self) -> Option<&str> {
    self
      .redo
      .last()
      .filter(|_| self.group.is_none())
      .map(|entry| entry.label.as_str())
  }

  /// The number of edits that can be undone.
  pub fn undo_len(&self) -> usize {
    self.undo.len()
  }

  /// The number of edits that can be redone.
  pub fn redo_len(&self) -> usize {
    self.redo.len()
  }

  /// Undoes the newest edit and returns its label.
  pub fn undo(&mut self) -> Option<String> {
    if self.group.is_some() {
      return None;
    }
    let entry = self.undo.pop_back()?;
    let label = entry.label.clone();
    let after = std::mem::replace(&mut self.current, entry.snapshot);
    self.redo.push(Entry {
      label: label.clone(),
      snapshot: after,
    });
    self.open_key = None;
    Some(label)
  }

  /// Redoes the newest undone edit and returns its label.
  pub fn redo(&mut self) -> Option<String> {
    if self.group.is_some() {
      return None;
    }
    let entry = self.redo.pop()?;
    let label = entry.label.clone();
    let before = std::mem::replace(&mut self.current, entry.snapshot);
    self.push_undo(Entry {
      label: label.clone(),
      snapshot: before,
    });
    self.open_key = None;
    Some(label)
  }

  /// Changes the current document without an undo entry and without making it dirty: for results that are not user
  /// edits, such as the step states of a rebuild. The same change is not applied to the snapshots in the stacks, so
  /// store such states again after an undo or redo (a rebuild does).
  pub fn amend<R, E>(&mut self, change: impl FnOnce(&mut Document) -> Result<R, E>) -> Result<R, E> {
    let mut document = Document::clone(&self.current.document);
    let result = change(&mut document)?;
    self.current.document = Arc::new(document);
    Ok(result)
  }

  /// Remembers the current state as the saved one.
  pub fn mark_saved(&mut self) {
    self.saved = Some(self.current.revision);
    self.open_key = None;
  }

  /// Forgets the saved state: the current document counts as changed (a recovered copy that was never saved to its
  /// file).
  pub fn mark_unsaved(&mut self) {
    self.saved = None;
    self.open_key = None;
  }

  /// Whether the current state differs from the saved one. Undoing back to the saved state makes it clean again; a
  /// saved state that has fallen off the depth limit stays unreachable, so the document stays dirty.
  pub fn is_dirty(&self) -> bool {
    self.saved != Some(self.current.revision)
  }
}
