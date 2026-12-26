//! The syntax tree of an expression.

use std::collections::BTreeSet;

use super::function::Function;

/// A binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
  /// `+`
  Add,
  /// `-`
  Sub,
  /// `*`
  Mul,
  /// `/`
  Div,
  /// `^`
  Pow,
}

/// The shape of a node.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
  /// A number with its unit already applied: value in base units and its dimension.
  Number(super::dimension::Quantity),
  /// A parameter name.
  Name(String),
  /// `-x`
  Negate(Box<Node>),
  /// `a op b`
  Binary(BinaryOp, Box<Node>, Box<Node>),
  /// `f(a, b, ...)`
  Call(Function, Vec<Node>),
}

/// A node with the span of text it came from and the height of the tree below it.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
  /// What it is.
  pub kind: NodeKind,
  /// First character offset.
  pub start: usize,
  /// Character offset after the last character.
  pub end: usize,
  /// Height of the subtree (a leaf is 1).
  pub depth: usize,
}

impl Node {
  /// The parameter names the expression refers to.
  pub fn names(&self) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    self.collect_names(&mut names);
    names
  }

  fn collect_names(&self, names: &mut BTreeSet<String>) {
    match &self.kind {
      NodeKind::Number(_) => {}
      NodeKind::Name(name) => {
        names.insert(name.clone());
      }
      NodeKind::Negate(inner) => inner.collect_names(names),
      NodeKind::Binary(_, left, right) => {
        left.collect_names(names);
        right.collect_names(names);
      }
      NodeKind::Call(_, arguments) => arguments.iter().for_each(|argument| argument.collect_names(names)),
    }
  }
}
