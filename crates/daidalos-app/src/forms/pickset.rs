//! The bookkeeping of a field that collects faces or edges from the viewport selection (pure): which selected item made
//! which references, so that a click that selects an item adds them (an edge, its tangent chain, the edges of a face) and
//! a click that deselects it takes them away again, and a chip that is removed also deselects its item.

use super::field::RefValue;
use crate::viewport::selection::SelectionItem;

#[derive(Debug, Default)]
pub struct PickSet {
  /// The selection after the last update.
  seen: Vec<SelectionItem>,
  /// The references each selected item made.
  made: Vec<(SelectionItem, Vec<RefValue>)>,
}

/// What an update did: the field's new references, the first message of an item that could not be referenced.
#[derive(Debug, PartialEq)]
pub struct Update {
  pub refs: Vec<RefValue>,
  pub problem: Option<String>,
}

impl PickSet {
  /// Starts from the selection as it is now: what is selected already is not taken (the references of items that were
  /// picked earlier are kept, so deselecting them still takes their references away).
  pub fn begin(&mut self, items: &[SelectionItem]) {
    self.seen = items.to_vec();
  }

  /// The field's references after the selection changed to `items`: those of deselected items go, those of newly selected
  /// items (made by `make`) are appended without repeats.
  pub fn update(
    &mut self,
    items: &[SelectionItem],
    current: &[RefValue],
    make: &dyn Fn(&SelectionItem) -> Result<Vec<RefValue>, String>,
  ) -> Update {
    let mut refs = current.to_vec();
    for gone in self.seen.iter().filter(|item| !items.contains(item)) {
      if let Some(position) = self.made.iter().position(|(item, _)| item == gone) {
        let (_, taken) = self.made.remove(position);
        refs.retain(|value| !taken.contains(value));
      }
    }
    let problem = self.take_new(items, &mut refs, make);
    self.seen = items.to_vec();
    Update { refs, problem }
  }

  /// Adds the references of the items that were not selected before; the first message of one that failed.
  fn take_new(
    &mut self,
    items: &[SelectionItem],
    refs: &mut Vec<RefValue>,
    make: &dyn Fn(&SelectionItem) -> Result<Vec<RefValue>, String>,
  ) -> Option<String> {
    let mut problem = None;
    for item in items.iter().filter(|item| !self.seen.contains(item)) {
      match make(item) {
        Ok(found) => {
          let fresh: Vec<RefValue> = found.iter().filter(|value| !refs.contains(value)).cloned().collect();
          refs.extend(fresh);
          self.made.push((*item, found));
        }
        Err(message) => problem = problem.or(Some(message)),
      }
    }
    problem
  }

  /// The selected items whose references are all gone from the field (a chip was removed): they are to be deselected.
  pub fn orphans(&mut self, current: &[RefValue]) -> Vec<SelectionItem> {
    let gone: Vec<SelectionItem> = self
      .made
      .iter()
      .filter(|(_, refs)| !refs.is_empty() && refs.iter().all(|value| !current.contains(value)))
      .map(|(item, _)| *item)
      .collect();
    self.made.retain(|(item, _)| !gone.contains(item));
    gone
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_model::document::BodyId;

  fn edge(index: u32) -> SelectionItem {
    SelectionItem::Edge { body: BodyId(1), index }
  }

  fn value(index: u32) -> RefValue {
    RefValue::Body(BodyId(u64::from(index)))
  }

  /// An edge makes its own reference; edge 10 stands for the three edges 11, 12, 13 (a chain); 99 cannot be referenced.
  fn make(item: &SelectionItem) -> Result<Vec<RefValue>, String> {
    let SelectionItem::Edge { index, .. } = item else {
      return Ok(Vec::new());
    };
    match index {
      10 => Ok(vec![value(11), value(12), value(13)]),
      99 => Err("stale".to_string()),
      other => Ok(vec![value(*other)]),
    }
  }

  #[test]
  fn selecting_adds_and_deselecting_takes_away() {
    let mut set = PickSet::default();
    let first = set.update(&[edge(1)], &[], &make);
    assert_eq!(first.refs, vec![value(1)]);
    let second = set.update(&[edge(1), edge(2)], &first.refs, &make);
    assert_eq!(second.refs, vec![value(1), value(2)]);
    let third = set.update(&[edge(2)], &second.refs, &make);
    assert_eq!(third.refs, vec![value(2)]);
  }

  #[test]
  fn a_chain_comes_and_goes_as_one() {
    let mut set = PickSet::default();
    let chain = set.update(&[edge(10)], &[], &make);
    assert_eq!(chain.refs, vec![value(11), value(12), value(13)]);
    let more = set.update(&[edge(10), edge(5)], &chain.refs, &make);
    assert_eq!(more.refs.len(), 4);
    let removed = set.update(&[edge(5)], &more.refs, &make);
    assert_eq!(removed.refs, vec![value(5)]);
  }

  #[test]
  fn a_reference_two_items_made_is_not_repeated() {
    let mut set = PickSet::default();
    let first = set.update(&[edge(11)], &[], &make);
    let both = set.update(&[edge(11), edge(10)], &first.refs, &make);
    assert_eq!(both.refs, vec![value(11), value(12), value(13)]);
  }

  #[test]
  fn what_was_selected_before_begin_is_not_taken_and_errors_are_reported() {
    let mut set = PickSet::default();
    set.begin(&[edge(7)]);
    let update = set.update(&[edge(7), edge(99), edge(3)], &[], &make);
    assert_eq!(update.refs, vec![value(3)]);
    assert_eq!(update.problem.as_deref(), Some("stale"));
  }

  #[test]
  fn a_removed_chip_gives_up_its_item_but_a_partly_removed_chain_stays() {
    let mut set = PickSet::default();
    let update = set.update(&[edge(10), edge(5)], &[], &make);
    assert!(set.orphans(&update.refs).is_empty());
    let without_five: Vec<RefValue> = update
      .refs
      .iter()
      .filter(|value| **value != self::value(5))
      .cloned()
      .collect();
    assert_eq!(set.orphans(&without_five), vec![edge(5)]);
    let one_of_chain = vec![value(11)];
    assert!(set.orphans(&one_of_chain).is_empty(), "one edge of the chain is left");
    assert_eq!(set.orphans(&[]), vec![edge(10)]);
    assert!(set.orphans(&[]).is_empty(), "each item is given up once");
  }
}
