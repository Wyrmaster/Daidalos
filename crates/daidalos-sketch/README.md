# daidalos-sketch

2D sketch engine: entities, constraints with analytic Jacobians, a Levenberg-Marquardt solver, degrees-of-freedom
analysis, sketch operations (trim, extend, offset, mirror, patterns, fillet, chamfer, snapping) and the profile finder.
Pure Rust, no OpenCascade; the model crate feeds it already evaluated numbers (millimetres, radians).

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
| `src/analysis/`     | T-9: `Sketch::analyze` (`mod.rs` types and docs, `cluster.rs` per cluster, `row_space.rs` incremental Gram-Schmidt row space, `entities.rs` totals, entity states, issues). |
| `src/geometry.rs`   | `Curve` (evaluated line, circle, arc), intersections with tangent handling, `Sketch::intersections`. |
| `src/edit/`         | T-10: `mod.rs` (`EditResult`, atomic edits, end replacement), `trim.rs` (trim, extend), `offset.rs`, `copy.rs` (copying, mirror), `pattern.rs`, `corner.rs` (fillet, chamfer), `snap.rs`. |
| `src/profile/`      | T-11: `mod.rs` (types, ids, `Sketch::profiles`), `pieces.rs` (split at intersections, nodes), `graph.rs` (bridges, faces), `nesting.rs` (holes), `geo.rs` (segments, winding), `ident.rs` (ids, centroid). |
| `src/projected.rs` | T-37: `ProjectedCurve` (point, line, circle, arc in plane coordinates) and `Sketch::add_projected`: reference curves of other bodies added after the solve, unconstrained, from `PROJECTED_BASE` (40 000, the largest table a stored sketch may have) on so their ids do not depend on the sketch's own entities. |
| `src/data.rs`       | `SketchData` (serde): `Sketch::to_data` / `from_data` with full validation (limits, finite and bounded numbers, slots, positive radii, spline and line rules, arc constraint), used by the model's project format. |
| `src/tests/`        | `cases.rs` (one satisfied sketch per constraint), `residuals.rs` (zero residual, finite-difference Jacobians), `degenerate.rs`, `solver.rs`, `drag.rs`, `entities.rs`, `limits.rs`, `analysis.rs`, `geometry.rs`, `trim.rs`, `offset.rs`, `mirror.rs` (also patterns), `corner.rs`, `snap.rs`, `profiles.rs`. |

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

```rust
let analysis = sketch.analyze(&AnalysisOptions::default())?;      // after a solve
analysis.dof; analysis.status;                                    // total freedom, Under/Fully/Over/Conflicting
analysis.entity(line).unwrap().state;                             // colour: UnderConstrained / FullyConstrained / Conflicting
analysis.conflicting().for_each(|issue| highlight(&issue.constraints));
let edit = sketch.trim(line, cursor)?;                            // EditResult: created/removed entities and constraints
sketch.offset(&[a, b, c], 2.0, true)?;                            // left of the direction of travel, with constraints
let candidates = sketch.snap(&SnapQuery { cursor, tolerance: 0.5, from: None })?;
let profiles = sketch.profiles(&ProfileOptions::default())?;      // outer loop + holes, area, stable ids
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

## Analysis (T-9)

- `Sketch::analyze` works on the Jacobian at the current geometry, so call it after `solve`. Rows are added one by one
  to an orthonormal basis of the row space (modified Gram-Schmidt, one re-orthogonalization). The rank is the number
  of rows that add a direction; `dof = live parameters - rank` (a sketch that is not pinned has at least 3 left: two
  translations and a rotation).
- Tolerances (`AnalysisOptions`): a row is independent when the part outside the earlier rows is larger than
  `rank_tolerance` (1e-6) times its own length (rows are of order one at any sketch size, so a relative measure works
  from micrometres to tens of metres); a dependent row is consistent when its residual is at most `residual_tolerance`
  (1e-6 mm or rad). A parameter is determined when less than `FREE_THRESHOLD` (1e-6) of its unit vector lies outside
  the row space.
- A dependent row whose residual is within tolerance is a **redundant** constraint, otherwise a **conflicting** one. The
  issue lists the constraint and the earlier constraints whose combination it is (the rows it is a combination of: a supporting set that depends on the order of the constraints, not necessarily the
  smallest possible one). Independent rows that are unsatisfied (sides 3, 4 and 10 of a triangle) form one conflict of their
  own. Internal `ArcEnds` constraints take part in the maths (and come first, so a user constraint is blamed) but never
  show up in the output.
- `EntityAnalysis::state` is `Conflicting` when a conflicting constraint names the entity, else `FullyConstrained`
  when all its parameters are determined, else `UnderConstrained`; `dof` is the rounded sum of the free parts of its
  parameters (a point shared by two lines counts for both); it is approximate and meant for colouring only.
- Cost: dense rows per cluster (at most 2048 unknowns), O(rows * rank * unknowns); clusters above the limit are an error.

## Sketch operations (T-10)

- Operations mutate the sketch and return an `EditResult` (created and removed entities and constraints). Every
  operation is atomic: on `Err` the sketch is unchanged (it is restored from a copy). They place geometry exactly and do
  not solve; call `solve` afterwards.
- Lines and arcs are shortened or lengthened by *replacing* an end point with a new one (`replace_end`), never by moving
  it, so neighbours that share the old point stay put. Constraints on the entity are resolved again; those that held
  before and fail now (a length) are removed and reported, the old point is removed when nothing uses it.
- `trim` (click position, nearest cuts on both sides, split in two, shorten, delete; a circle becomes an arc), `extend`
  (end nearer to the cursor, nearest entity that is met on the entity itself, new end point constrained onto it),
  `offset` (chain given in order, left of travel, mitred corners, closed chains, one circle; with `constrain` lines are
  `Parallel` + `Distance` to the original and arcs/circles share its centre point), `mirror` (`Symmetric` per point,
  `Equal` for circles, arcs keep counter-clockwise), `rectangular_pattern`, `circular_pattern` (`Equal` for circles),
  `fillet` (tangent arc, optional `Tangent` constraints) and `chamfer`, `intersections` and `snap`.
- `snap` returns candidates within the tolerance sorted by kind (endpoint, centre, midpoint, intersection,
  perpendicular, tangent, on curve, alignments) and then by distance, at most 64. Perpendicular and tangent hints need
  the `from` point.
- `trim_preview(entity, at)` (T-37) gives the polyline of the part `trim` would remove (hover preview of the app).
- Limits: chains of at most 1000 curves, patterns of at most 1000 copies, the entity and constraint limits of the
  sketch (checked before the first change).
- Not supported: ellipses and splines in trim, extend, offset, fillet and intersections (they are copied by mirror and
  patterns, and their points snap); an offset constraint for the radius difference of arcs; trim against only some
  cutters.

## Profile finder (T-11)

- `Sketch::profiles` cuts all non-construction lines, arcs and circles at their intersections (also tangent contacts,
  T-junctions, collinear overlaps), merges piece ends within `ProfileOptions::tolerance` (1e-6 mm), drops bridges and
  dangling pieces, traces the faces of the planar graph (edges leaving in the same direction are ordered by curvature,
  so tangent circles work) and puts the outside of every component as a hole into the smallest enclosing face (exact
  ray-crossing counts on lines and arcs). A profile has an outer loop (counter-clockwise, positive area), holes
  (clockwise), area, a centroid and an id; loops are ordered curve lists (`ProfileCurve` with the source entity and the
  shape in loop direction).
- Duplicate or overlapping curves become one edge and carry the lowest entity id; consecutive pieces of one entity are
  merged back into one curve.
- **Profile ids**: FNV-1a 64-bit hash of the sorted unique entity indices of the outer loop, then of every hole (holes
  sorted). Geometry does not take part, so ids survive moving and resizing, solving, unrelated additions and removals;
  they change when the profile is made of other entities. Profiles with the same entity set (the lunes and the lens of
  two overlapping circles) are told apart by the rank of their centroid (x, then y). The model layer can match by
  `Profile::centroid` when an id disappears.
- Limits: at most 50 000 pieces (`TooManyPieces`). Ellipses and splines do not take part yet. Touching loops (two
  circles that meet in one point) are two profiles; a hole that touches its outer loop is not special-cased.

## Known limits and risks

- Profile ids change when a duplicate overlapping curve with a *lower* entity id is added, or when the lowest-id
  duplicate is deleted (the shared piece then carries another id). Regions with the same entities and the same centroid
  (within 1e-5 mm) share one id.
- A hole that touches its outer loop (a pinched face) comes out as one self-touching outer loop, not as a hole: warn
  the extrude step (T-12 and later) that such profiles may fail in the kernel.
- The profile finder sweeps along x to find candidate pairs; many long horizontal curves with overlapping boxes make it
  O(n^2). Assigning holes (`parent_of`) is O(components x faces x edges); revisit when the UI (T-37) edits big sketches
  live.
- Tangent snapping returns one point per curve (the foot the cursor is nearest to is not chosen specially); both
  tangent points are offered as separate candidates only when both lie within the tolerance.
- Offset refuses an inward distance that collapses or inverts a line or arc.
- Fillets at both ends of one line are checked one at a time and can overlap.
- Grid snapping (T-37: `app/sketching/snap.rs`, with quadrants, body corners and edges and the switches of the sources) and
  the projection of body edges (`rebuild/exec/project.rs` of the model, `add_projected` here) are app and model work; the
  sketch crate offers snapping to its own geometry (projected curves are part of it once added). Trim, extend and the
  other operations see projected curves only if they were added to the sketch the operation runs on; the app runs them on
  the stored sketch, so projected curves are no cutters or boundaries yet.
