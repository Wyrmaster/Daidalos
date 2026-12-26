//! Splitting a sketch into independent clusters: connected components of the graph that links every unknown with the
//! unknowns it shares a term with. Clusters are solved separately, so editing one part never disturbs another.

use std::collections::BTreeMap;

use crate::term::Term;

/// Unknowns and terms that belong together.
#[derive(Debug, Default)]
pub(crate) struct Cluster {
  /// Sorted, unique parameter indices.
  pub vars: Vec<usize>,
  /// Indices into the term list.
  pub terms: Vec<usize>,
}

struct DisjointSets {
  parent: Vec<usize>,
}

impl DisjointSets {
  fn new(count: usize) -> Self {
    Self {
      parent: (0..count).collect(),
    }
  }

  fn find(&mut self, mut item: usize) -> usize {
    while self.parent[item] != item {
      self.parent[item] = self.parent[self.parent[item]];
      item = self.parent[item];
    }
    item
  }

  fn union(&mut self, a: usize, b: usize) {
    let (a, b) = (self.find(a), self.find(b));
    self.parent[a] = b;
  }
}

/// Groups the terms into clusters, ordered by their smallest unknown. Unknowns without terms belong to no cluster.
pub(crate) fn split(terms: &[Term], param_count: usize) -> Vec<Cluster> {
  let mut sets = DisjointSets::new(param_count);
  for term in terms {
    let vars = term.vars();
    for &var in &vars[1..] {
      sets.union(vars[0], var);
    }
  }
  let mut clusters: BTreeMap<usize, Cluster> = BTreeMap::new();
  for (index, term) in terms.iter().enumerate() {
    let cluster = clusters.entry(sets.find(term.vars()[0])).or_default();
    cluster.terms.push(index);
    cluster.vars.extend_from_slice(term.vars());
  }
  let mut clusters: Vec<Cluster> = clusters.into_values().collect();
  for cluster in &mut clusters {
    cluster.vars.sort_unstable();
    cluster.vars.dedup();
  }
  clusters.sort_by_key(|cluster| cluster.vars[0]);
  clusters
}
