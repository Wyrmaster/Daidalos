//! The evaluated parameters: values in base units (mm, rad), evaluation order and incremental re-evaluation.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::graph::{Analysis, analyze};
use super::{Parameter, is_valid_parameter_name};
use crate::expr::{ExprError, ExprErrorKind, ExprResult, NameValue, Node, Quantity, evaluate_as, parse};

/// What `set` and `remove` re-evaluated.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Update {
  /// The names that were evaluated again, dependencies first (the changed parameter itself comes first).
  pub evaluated: Vec<String>,
}

#[derive(Debug, Clone)]
struct Entry {
  parameter: Parameter,
  tree: ExprResult<Node>,
  dependencies: BTreeSet<String>,
  value: ExprResult<f64>,
}

impl Entry {
  fn new(parameter: Parameter) -> Self {
    let tree = parse(&parameter.expression);
    let dependencies = tree.as_ref().map(Node::names).unwrap_or_default();
    let value = Err(ExprError::new(ExprErrorKind::Empty, 0, 0));
    Self {
      parameter,
      tree,
      dependencies,
      value,
    }
  }
}

/// All parameters with their values. A parameter with an error (syntax, unknown name, dimension, cycle) keeps the
/// error as its value; parameters that use it fail with [`ExprErrorKind::BrokenDependency`].
#[derive(Debug, Clone, Default)]
pub struct ParameterTable {
  entries: BTreeMap<String, Entry>,
  analysis: Analysis,
}

impl ParameterTable {
  /// Builds the table and evaluates everything. Later parameters with a repeated name replace earlier ones.
  pub fn from_parameters(parameters: &[Parameter]) -> Self {
    let entries = parameters
      .iter()
      .map(|parameter| (parameter.name.clone(), Entry::new(parameter.clone())))
      .collect();
    let mut table = Self {
      entries,
      analysis: Analysis::default(),
    };
    table.reanalyze();
    let all: BTreeSet<String> = table.entries.keys().cloned().collect();
    table.evaluate_in_order(&all);
    table
  }

  /// The parameter called `name`.
  pub fn get(&self, name: &str) -> Option<&Parameter> {
    self.entries.get(name).map(|entry| &entry.parameter)
  }

  /// The value of the parameter in base units (mm or rad), or the error it has.
  pub fn value(&self, name: &str) -> Option<Result<f64, &ExprError>> {
    self.entries.get(name).map(|entry| entry.value.as_ref().map(|v| *v))
  }

  /// All names, dependencies first.
  pub fn order(&self) -> &[String] {
    &self.analysis.order
  }

  /// The names that use `name` directly or indirectly, in evaluation order.
  pub fn dependents(&self, name: &str) -> Vec<String> {
    let affected = self.affected(name);
    self
      .analysis
      .order
      .iter()
      .filter(|candidate| candidate.as_str() != name && affected.contains(*candidate))
      .cloned()
      .collect()
  }

  /// Adds or replaces a parameter and re-evaluates it and everything that depends on it. Refused (the table stays
  /// as it was) for an invalid name, a syntax error in the expression, or a cycle; the error of a cycle holds the path.
  pub fn set(&mut self, parameter: Parameter) -> ExprResult<Update> {
    if !is_valid_parameter_name(&parameter.name) {
      return Err(ExprError::new(ExprErrorKind::UnknownName(parameter.name), 0, 0));
    }
    let entry = Entry::new(parameter);
    entry.tree.as_ref().map_err(Clone::clone)?;
    let name = entry.parameter.name.clone();
    let previous = self.entries.insert(name.clone(), entry);
    if let Some(cycle) = self.cycle_through(&name) {
      self.restore(&name, previous);
      return Err(ExprError::new(ExprErrorKind::Cycle(cycle), 0, 0));
    }
    self.reanalyze();
    Ok(self.reevaluate(&name))
  }

  /// Removes a parameter; whatever used it fails with an unknown name.
  pub fn remove(&mut self, name: &str) -> Update {
    let affected = self.affected(name);
    if self.entries.remove(name).is_none() {
      return Update::default();
    }
    self.reanalyze();
    self.evaluate_in_order(&affected);
    Update {
      evaluated: self.ordered(&affected),
    }
  }

  fn restore(&mut self, name: &str, previous: Option<Entry>) {
    match previous {
      Some(entry) => self.entries.insert(name.to_string(), entry),
      None => self.entries.remove(name),
    };
  }

  /// The cycle `name` is part of, if any: a path from `name` through its dependencies back to `name`. Found by a
  /// breadth-first search from the dependencies of `name`, so it also finds `name` inside a bigger knot of cycles.
  fn cycle_through(&self, name: &str) -> Option<Vec<String>> {
    let mut parent: BTreeMap<&str, &str> = BTreeMap::new();
    let mut queue = VecDeque::from([name]);
    while let Some(current) = queue.pop_front() {
      let Some(entry) = self.entries.get(current) else {
        continue;
      };
      for dependency in entry.dependencies.iter().map(String::as_str) {
        if dependency == name {
          return Some(path_back(&parent, current, name));
        }
        if self.entries.contains_key(dependency) && !parent.contains_key(dependency) {
          parent.insert(dependency, current);
          queue.push_back(dependency);
        }
      }
    }
    None
  }

  fn dependency_map(&self) -> BTreeMap<String, BTreeSet<String>> {
    self
      .entries
      .iter()
      .map(|(name, entry)| (name.clone(), entry.dependencies.clone()))
      .collect()
  }

  fn reanalyze(&mut self) {
    self.analysis = analyze(&self.dependency_map());
  }

  /// `name` plus everything that depends on it.
  fn affected(&self, name: &str) -> BTreeSet<String> {
    let mut affected = BTreeSet::from([name.to_string()]);
    let mut queue = vec![name.to_string()];
    while let Some(current) = queue.pop() {
      for (candidate, entry) in &self.entries {
        if entry.dependencies.contains(&current) && affected.insert(candidate.clone()) {
          queue.push(candidate.clone());
        }
      }
    }
    affected
  }

  fn ordered(&self, names: &BTreeSet<String>) -> Vec<String> {
    self
      .analysis
      .order
      .iter()
      .filter(|name| names.contains(*name))
      .cloned()
      .collect()
  }

  fn reevaluate(&mut self, name: &str) -> Update {
    let affected = self.affected(name);
    self.evaluate_in_order(&affected);
    Update {
      evaluated: self.ordered(&affected),
    }
  }

  fn evaluate_in_order(&mut self, names: &BTreeSet<String>) {
    for name in self.ordered(names) {
      let value = self.compute(&name);
      if let Some(entry) = self.entries.get_mut(&name) {
        entry.value = value;
      }
    }
  }

  fn compute(&self, name: &str) -> ExprResult<f64> {
    if let Some(cycle) = self.analysis.cycles.get(name) {
      return Err(ExprError::new(ExprErrorKind::Cycle(cycle.clone()), 0, 0));
    }
    let entry = &self.entries[name];
    let tree = entry.tree.as_ref().map_err(Clone::clone)?;
    let unit = entry.parameter.unit;
    evaluate_as(tree, &|other| self.lookup(other), unit.dimension(), unit)
  }

  fn lookup(&self, name: &str) -> NameValue {
    match self.entries.get(name) {
      None => NameValue::Missing,
      Some(entry) => match &entry.value {
        Ok(value) => NameValue::Found(Quantity {
          value: *value,
          dimension: entry.parameter.unit.dimension(),
        }),
        Err(_) => NameValue::Failed,
      },
    }
  }
}

/// `name -> ... -> last -> name`, following the parents back from `last` (the chain ends at `name`).
fn path_back(parent: &BTreeMap<&str, &str>, last: &str, name: &str) -> Vec<String> {
  let mut chain = vec![last];
  while let Some(&before) = parent.get(chain[chain.len() - 1]) {
    chain.push(before);
  }
  let mut path: Vec<String> = chain.iter().rev().map(|step| step.to_string()).collect();
  path.push(name.to_string());
  path
}
