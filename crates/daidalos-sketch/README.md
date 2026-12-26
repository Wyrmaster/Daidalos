# daidalos-sketch

2D sketch engine: entities, constraints with analytic Jacobians, and a Levenberg-Marquardt solver. Pure Rust, no
OpenCascade; the model crate feeds it already evaluated numbers (millimetres, radians). Analysis (T-9), sketch
operations (T-10) and the profile finder (T-11) are added later.

| File                | Role                                                                                              |
|---------------------|---------------------------------------------------------------------------------------------------|
| `src/sketch.rs`     | `Sketch`: flat parameter vector, entities, constraints, validation and the size limits.           |
| `src/entity.rs`     | `Entity`, `EntityKind` (point, line, circle, arc, ellipse, spline), `EntityId`, `SplineKind`.     |
| `src/constraint.rs` | `Constraint` = `Position` / `Orientation` / `Dimension` enums, `ConstraintId`.                    |
| `src/resolve.rs`    | Validates a constraint against the sketch and turns it into terms.                                |
| `src/residual.rs`   | The residual functions with analytic Jacobians, one per kind of relation.                         |
| `src/term.rs`       | A residual function bound to parameter indices, with weight and owning constraint.                |
| `src/cluster.rs`    | Connected components of the constraint graph (union-find).                                        |
| `src/lm.rs`         | Levenberg-Marquardt for one cluster (sparse Jacobian rows, dense damped normal equations).        |
| `src/linalg.rs`     | Dense Cholesky solve that watches the clock.                                                      |
| `src/solve.rs`      | `SolveOptions`, `SolveReport`, `Sketch::solve` and `Sketch::drag`.                                |
| `src/tests/`        | `cases.rs` (one satisfied sketch per constraint), `residuals.rs` (zero residual, finite-difference Jacobians), `degenerate.rs`, `solver.rs`, `drag.rs`, `entities.rs`, `limits.rs`. |

## Using it

```rust
let mut sketch = Sketch::new();
let a = sketch.add_point(0.0, 0.0)?;
let b = sketch.add_point(9.0, 1.0)?;
let line = sketch.add_line(a, b)?;
sketch.add_constraint(Position::Fix { point: a, x: 0.0, y: 0.0 })?;
sketch.add_constraint(Orientation::Horizontal { a: line, b: None })?;
sketch.add_constraint(Dimension::Length { line, value: 10.0 })?;
let report = sketch.solve(&SolveOptions::default())?;   // report.status == SolveStatus::Converged
sketch.drag(b, (12.0, 5.0), &SolveOptions::default())?;  // live dragging, warm start
```

## Model

- Every number (coordinates, radii) is one entry of `Sketch::params()`. A point owns two consecutive entries, a
  circle/arc one for its radius. Entities store indices only, so the solver addresses every unknown by one number.
- An arc is centre, start and end point plus a radius unknown; `add_arc` adds the internal constraint `ArcEnds` that ties
  both end points to the circle. Because of that, radius, diameter, equal, concentric and tangent work the same on
  circles and arcs. Arcs run counter-clockwise from start to end.
- Ellipses (centre, major vertex, minor radius) and splines (fit or control points, degree) are stored and their points
  can be constrained; there are no constraints on the ellipse or spline curves themselves yet (no tangent to them, no
  point on them).
- A point "on" an arc (coincident) is on its full circle, not limited to the angular range of the arc. `add_arc` needs a
  start point away from the centre.
- Constraints are plain values. `add_constraint` resolves them once into terms and rejects wrong kinds, unknown ids and
  non-finite or out-of-range values; the sketch is unchanged on error. Tangent between two circles is external or
  internal depending on their position when it is added and stays so afterwards. The distance from a point to a line
  is unsigned.
- Residuals are in millimetres (angles in radians) and their partials stay of order one at any sketch size: parallel and
  perpendicular use `sqrt(|a| |b|) * sin/cos`, equal compares lengths, point-line, tangent and symmetric use real
  distances. One absolute tolerance and one damping therefore work from micrometres to hundreds of metres.
- Ids are never reused. `remove_constraint` and `remove_entity` leave gaps (`remove_entity` also removes everything that
  depends on the entity and returns what it removed); `set_fix_position` moves a `Fix`; the limits count live items.
- Internal constraints (`Constraint::is_internal`, the arc end points) are not counted by `constraint_count`, cannot be
  removed alone and are listed apart in `ClusterReport::internal_constraints`.
- `Sketch::jacobian()` returns the sparse Jacobian rows with the id of the owning constraint, for rank analysis (T-9).

## Solver

- `solve` splits the terms into clusters (connected components over shared unknowns) and solves each from the current
  values. A solved cluster does not depend on the others, and unknowns without constraints are never touched.
- Levenberg-Marquardt with Nielsen damping and plain identity damping (all unknowns are lengths or angles). A step is only
  taken when the cost drops and all numbers stay finite, so the sketch always holds the best point found.
- `SolveStatus`: `Converged`, `Stalled` (no step helps: inconsistent constraints or local minimum; the least-squares
  compromise is kept), `MaxIterations`, `TimedOut`. The report lists the clusters with their constraint ids. The time limit is checked before
  every damping attempt and inside the factorization, and `drag` shares one limit between its two phases.
- `drag` pulls a point with a soft target (weight 0.1) in the cluster(s) of that point only, then solves the hard
  constraints again from there, so an unreachable target ends on the nearest solution. Everything else stays untouched.
- Limits: 10 000 entities, 20 000 constraints, 256 points per spline, 2048 unknowns per cluster (dense normal equations:
  two buffers of 32 MB, about 70 MB; every cluster is checked before any is solved, so a refusal changes nothing); `SolveOptions` bounds iterations (1 to 10 000) and wall-clock time. Larger input returns an error.
- No dependencies besides `thiserror`; the linear algebra is a small own Cholesky.

## Adding a constraint

1. `src/residual.rs`: add a function `fn(&[f64; 8], f64) -> Local` that reads the local values (points as x/y pairs first,
   then scalars; document the layout) and returns residuals with their partial derivatives. Clamp lengths and use the x
   axis as direction where a direction is undefined, so degenerate input stays finite.
2. `src/constraint.rs`: add a variant to `Position`, `Orientation` or `Dimension`.
3. `src/resolve.rs`: a small function that checks the entities (`point_var`, `line_vars`, `round`, `center_var`), validates
   values and returns `Term::new(func, &gather(points, scalars), value)`; call it from the match in the group.
4. `src/tests/cases.rs`: add a sketch that satisfies it exactly. `residuals.rs` then checks zero residual, Jacobians
   against central finite differences (step 1e-6, tolerance `1e-6 * (1 + |analytic|)`, also at jittered geometry) and
   `degenerate.rs` checks collapsed geometry for NaN.
5. Keep functions small: cyclomatic complexity at most 11 (`./check-complexity.sh`), cognitive at most 10 (Clippy).
