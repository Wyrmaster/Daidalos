[spec](spec.md) · [spec (readable)](spec-humanreadable.md) · [plan](plan.md) · [plan (readable)](plan-humanreadable.md) · [tasks](tasks.md) · [tasks (readable)](tasks-humanreadable.md)

# Plan (readable)

Status: In progress. Details in [plan.md](plan.md).

## The big choices
- **Rust + GTK4/libadwaita** for the app, so it looks native and like Stencil.
- **OpenCascade** does the real 3D geometry. We write a small own bridge to it instead of using a ready-made crate, so
  we can reach shell, draft, loft and sweep.
- **Own sketch solver** in Rust, the part that keeps a sketch valid while you drag points and set dimensions.
- **OpenGL inside a GTK widget** draws the model.
- **Five crates**, so everything except the window can be tested without a screen.

## How it is built
1. **Kernel bridge** ([T-2 to T-6](tasks.md#t-2)): Rust calls OpenCascade for extrude, revolve, sweep, loft, fillet,
   shell and so on, and gets meshes and measurements back. Errors come back as messages, not crashes.
2. **Sketch engine** ([T-7 to T-11](tasks.md#t-7)): shapes, constraints, dimensions, a solver, a check for how
   constrained a sketch is, and the finder for closed shapes.
3. **Model and timeline** ([T-12 to T-19](tasks.md#t-12)): the document is a list of steps. Changing a step rebuilds only
   what follows, in the background. Parameters are formulas with units. Undo works on whole-document snapshots.
4. **Files** ([T-20 to T-26](tasks.md#t-20)): `.daidalos` is a zip with JSON, a STEP copy and a thumbnail. STL and 3MF are
   written and read by us. Every reader checks sizes and paths so broken files cannot hurt.
5. **App and viewport** ([T-27 to T-33](tasks.md#t-27)): window layout, light/dark, orbit/pan/zoom, view cube, selection
   by drawing IDs and reading the pixel under the cursor.
6. **Tools** ([T-34 to T-41](tasks.md#t-34)): sketch tools, feature dialogs with live preview, timeline (a row of step chips with a
   draggable rollback marker, drag and drop reordering, a context menu and errors shown on the chip), parameters dialog
   (a table with live checks, applied in one go).
7. **Packaging** ([T-44 to T-49](tasks.md#t-44)): version from the git tag, Flatpak with OpenCascade inside, automatic
   checks and releases, then the private GitHub repo (only after you approve this plan).

## Quality rules
Zero warnings, Clippy clean, complexity limits (10 and 11 per function) checked by script, 2-space formatting, unit
tests per crate, fuzz tests for all file readers, and an end-to-end test that builds a bracket, saves, reloads,
exports and checks the size.

## Main risks
- Editing an early step can break references of later steps (the classic "topological naming" problem). We match by
  stable keys and geometry, and show a clear error when we cannot.
- OpenCascade sweep, loft and draft fail on odd input; each feature reports its own error and keeps the last good model.
- The solver is a lot of work; it is built and tested first.
- OpenGL in Flatpak on your Nvidia setup needs a check.

## Decided
- GitHub account `Wyrmaster`, private repo `Daidalos`, app id `io.github.Wyrmaster.Daidalos`, icon option 5 (compass).

## Questions for you
- "Combine" for imported STL/3MF meshes: I plan only to group them with other bodies for export, no union or cut on meshes in v1. OK?
