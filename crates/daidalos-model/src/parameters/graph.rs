//! Dependency analysis: evaluation order and cycles, without recursion (parameter chains can be long).

use std::collections::{BTreeMap, BTreeSet};

/// The result of [`analyze`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Analysis {
  /// Every name, dependencies before the names that use them.
  pub order: Vec<String>,
  /// For each name that is part of a cycle, the cycle as a path that starts and ends with the same name.
  pub cycles: BTreeMap<String, Vec<String>>,
}

/// Orders `dependencies` (name -> names it uses; names that are not keys are ignored) and finds cycles.
pub fn analyze(dependencies: &BTreeMap<String, BTreeSet<String>>) -> Analysis {
  let names: Vec<&String> = dependencies.keys().collect();
  let index: BTreeMap<&String, usize> = names.iter().enumerate().map(|(i, name)| (*name, i)).collect();
  let adjacency: Vec<Vec<usize>> = names
    .iter()
    .map(|name| {
      dependencies[*name]
        .iter()
        .filter_map(|dep| index.get(dep).copied())
        .collect()
    })
    .collect();
  let mut walk = Walk {
    adjacency: &adjacency,
    state: vec![State::New; names.len()],
    order: Vec::new(),
    cycles: Vec::new(),
  };
  (0..names.len()).for_each(|root| walk.visit(root));
  let mut analysis = Analysis {
    order: walk.order.iter().map(|&i| names[i].clone()).collect(),
    cycles: BTreeMap::new(),
  };
  for cycle in &walk.cycles {
    let path: Vec<String> = cycle.iter().map(|&i| names[i].clone()).collect();
    for &member in cycle {
      analysis
        .cycles
        .entry(names[member].clone())
        .or_insert_with(|| path.clone());
    }
  }
  analysis
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
  New,
  Open,
  Done,
}

struct Walk<'a> {
  adjacency: &'a [Vec<usize>],
  state: Vec<State>,
  order: Vec<usize>,
  cycles: Vec<Vec<usize>>,
}

impl Walk<'_> {
  fn visit(&mut self, root: usize) {
    if self.state[root] != State::New {
      return;
    }
    self.state[root] = State::Open;
    let mut stack = vec![(root, 0_usize)];
    while let Some(&(node, next)) = stack.last() {
      match self.adjacency[node].get(next) {
        Some(&dependency) => {
          if let Some(frame) = stack.last_mut() {
            frame.1 += 1;
          }
          self.enter(dependency, &mut stack);
        }
        None => {
          self.state[node] = State::Done;
          self.order.push(node);
          stack.pop();
        }
      }
    }
  }

  fn enter(&mut self, dependency: usize, stack: &mut Vec<(usize, usize)>) {
    match self.state[dependency] {
      State::New => {
        self.state[dependency] = State::Open;
        stack.push((dependency, 0));
      }
      State::Open => {
        let from = stack.iter().position(|frame| frame.0 == dependency).unwrap_or(0);
        let mut cycle: Vec<usize> = stack[from..].iter().map(|frame| frame.0).collect();
        cycle.push(dependency);
        self.cycles.push(cycle);
      }
      State::Done => {}
    }
  }
}
