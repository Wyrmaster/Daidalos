//! A term is one residual function bound to the unknowns it reads. Constraints resolve to terms; the solver only
//! knows terms.

use crate::residual::{Local, LocalFn, MAX_VARS};

/// One residual function bound to parameter indices.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Term {
  func: LocalFn,
  vars: [usize; MAX_VARS],
  count: usize,
  value: f64,
  weight: f64,
  owner: Option<usize>,
}

impl Term {
  /// Binds `func` to `vars` (at most [`MAX_VARS`]; the layout is documented by the function).
  pub(crate) fn new(func: LocalFn, vars: &[usize], value: f64) -> Self {
    let mut bound = [0; MAX_VARS];
    bound[..vars.len()].copy_from_slice(vars);
    Self {
      func,
      vars: bound,
      count: vars.len(),
      value,
      weight: 1.0,
      owner: None,
    }
  }

  /// A soft term: its residuals are multiplied by `weight`.
  pub(crate) fn weighted(mut self, weight: f64) -> Self {
    self.weight = weight;
    self
  }

  /// Records the constraint this term belongs to.
  pub(crate) fn owned_by(mut self, constraint: usize) -> Self {
    self.owner = Some(constraint);
    self
  }

  /// The constraint this term belongs to (`None` for temporary terms such as the drag target).
  pub(crate) fn owner(&self) -> Option<usize> {
    self.owner
  }

  /// The parameter indices the term reads.
  pub(crate) fn vars(&self) -> &[usize] {
    &self.vars[..self.count]
  }

  /// The same term over other parameter indices.
  pub(crate) fn remapped(&self, map: impl Fn(usize) -> usize) -> Self {
    let mut term = *self;
    for var in &mut term.vars[..self.count] {
      *var = map(*var);
    }
    term
  }

  /// Residuals and Jacobian rows (weighted) at the parameter values `x`.
  pub(crate) fn evaluate(&self, x: &[f64]) -> Local {
    let mut local_values = [0.0; MAX_VARS];
    for (slot, &var) in local_values.iter_mut().zip(self.vars()) {
      *slot = x[var];
    }
    let mut local = (self.func)(&local_values, self.value);
    for row in 0..local.rows {
      local.res[row] *= self.weight;
      for partial in &mut local.jac[row] {
        *partial *= self.weight;
      }
    }
    local
  }

  /// Weighted residuals with their Jacobian rows as sparse `(unknown, partial)` lists.
  pub(crate) fn linearize(&self, x: &[f64]) -> Vec<(f64, Vec<(usize, f64)>)> {
    let local = self.evaluate(x);
    (0..local.rows)
      .map(|row| (local.res[row], merge_partials(self.vars(), &local.jac[row])))
      .collect()
  }
}

/// Merges the local partials of one row by unknown (an unknown may appear twice in `vars`).
fn merge_partials(vars: &[usize], partials: &[f64]) -> Vec<(usize, f64)> {
  let mut row: Vec<(usize, f64)> = Vec::with_capacity(vars.len());
  for (&var, &partial) in vars.iter().zip(partials) {
    match row.iter_mut().find(|(index, _)| *index == var) {
      Some((_, sum)) => *sum += partial,
      None => row.push((var, partial)),
    }
  }
  row
}
