//! The rebuild engine (T-14).
//!
//! [`Engine::rebuild`] takes an immutable [`Document`](crate::document::Document), evaluates the parameters, walks the
//! timeline and executes every step against the kernel on a worker thread, and publishes the result as an immutable
//! [`Model`] snapshot.
//!
//! - **Steps** are executed by [`Exec`], which implements `StepVisitor`: one small function per kind of step (see
//!   `exec/`). A step works on the bodies the step before left and may add, replace or remove bodies. New bodies are the
//!   ones the document lists for the step (`BodyKind::Solid { created_by }`), in order.
//! - **Cache**: every step's result (bodies, sketch, plane or axis) is kept. A cached step is reused when it is the same
//!   step, creates the same bodies, every parameter it *read* has the same value (the evaluator records the reads while
//!   the step runs), and all steps before it were reused. So changing a parameter rebuilds from the first step that
//!   uses it, and an edit of a late step rebuilds only from there. [`RebuildStats`] says what ran.
//! - **Errors**: a failing step is recorded with its message (never a panic), the steps after it are `Stale` and not run,
//!   and the model keeps the bodies of the last good step. Suppressed steps pass the bodies on. Steps after the rollback
//!   marker are `RolledBack` and not run.
//! - **Limits**: lengths must be finite and within the kernel's size limit (rejected otherwise), counts are whole
//!   numbers of at least 1 and are clamped to the kernel's pattern limit with a warning on the step.
//! - **Threads**: the kernel lock is taken once per step and released between steps, where progress is reported and the
//!   cancel flag is read; long repeated work inside a step (holes, copies, tools) checks the flag too. The lock is never
//!   held while a callback runs.

mod assets;
mod bodies;
mod cache;
mod context;
mod datum;
mod engine;
mod error;
mod exec;
mod imports;
mod meshes;
mod model;
mod params;
mod refs;
mod vector;

pub use assets::AssetSource;
pub use bodies::{BodyDistance, BodyError, BodyMeasure, BodyView};
pub use context::Exec;
pub use engine::{Engine, Progress, RebuildHandle};
pub use error::{StepError, StepResult};
pub use meshes::{MeshProblem, MeshSet};
pub use model::{
  BodySet, Datum, Model, Projection, RebuildStats, SketchOutput, StepOutput, StepReport, StepStatus, ToolRecord,
};
pub use params::{Count, Evaluator};
