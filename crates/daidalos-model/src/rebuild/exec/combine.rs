//! Combine bodies.

use daidalos_kernel::BooleanOp as KernelOp;

use super::super::context::Exec;
use super::super::error::{StepError, StepResult};
use super::feature::combine_into;
use super::transform::unique_bodies;
use crate::document::{BooleanOp, CombineStep};

fn check(step: &CombineStep) -> StepResult<()> {
  if step.tools.is_empty() {
    return Err(StepError::failed("choose at least one tool body"));
  }
  if step.tools.contains(&step.target) {
    return Err(StepError::failed("a body cannot be combined with itself"));
  }
  Ok(())
}

fn operation(operation: BooleanOp) -> KernelOp {
  match operation {
    BooleanOp::Join => KernelOp::Join,
    BooleanOp::Cut => KernelOp::Cut,
    BooleanOp::Intersect => KernelOp::Intersect,
  }
}

pub fn run(cx: &mut Exec, step: &CombineStep) -> StepResult<()> {
  check(step)?;
  let tools = unique_bodies(&step.tools);
  for tool in &tools {
    cx.check_cancel()?;
    let shape = cx.body_shape(*tool)?;
    combine_into(cx, step.target, &shape, operation(step.operation))?;
  }
  if !step.keep_tools {
    tools.iter().for_each(|tool| {
      cx.bodies.remove(tool);
    });
  }
  Ok(())
}
