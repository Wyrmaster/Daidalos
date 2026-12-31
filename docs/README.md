# Documentation

## Manual

The manual is also inside the application (F1, or Help in the main menu).

- [Manual index](manual/index.md)
- [Getting started](manual/getting-started.md): a first printable part in about 15 minutes.
- [Tool reference](manual/tool-reference.md): every tool and dialog, with short recipes.
- [Handles in the 3D view](manual/on-canvas-handles.md): drag arrows and rings, pick origin axes and planes.
- [Files and export](manual/files-and-export.md): save, open, recovery, import, export, units and printing tips.
- [Keyboard shortcuts](manual/shortcuts.md)
- [Troubleshooting](manual/troubleshooting.md)
- [Wiki](https://github.com/Wyrmaster/Daidalos/wiki) mirrors the manual. It is generated from `manual/` and published
  with [`packaging/wiki/sync-wiki.sh`](../packaging/wiki/README.md); the manual here stays the source.

The images in `manual/images/` are made by the application itself (see the contributor note in
[Troubleshooting](manual/troubleshooting.md#contributor-note-screenshots)); the desktop is never captured.

## For contributors and packagers

- [Performance and the benchmark](performance.md)
- Packaging: [Flatpak](../packaging/flatpak/README.md), [Debian package](../packaging/debian/README.md)
- Crates: [`daidalos-app`](../crates/daidalos-app/README.md), [`daidalos-model`](../crates/daidalos-model/README.md),
  [`daidalos-sketch`](../crates/daidalos-sketch/README.md), [`daidalos-kernel`](../crates/daidalos-kernel/README.md),
  [`daidalos-io`](../crates/daidalos-io/README.md)
- Specification and plan: [spec](../specs/001-core-modeling/spec.md), [plan](../specs/001-core-modeling/plan.md),
  [tasks](../specs/001-core-modeling/tasks.md)
- [`CODEMAP.md`](../CODEMAP.md): where things are in the code. `codemap.html` in this folder is a generated,
  interactive map of the architecture; open it in a browser after downloading it.
