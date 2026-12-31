<div align="center">

# Daidalos

**Parametric 3D modeling for 3D printing**

Sketches with constraints, an editable parametric timeline and solid features, on OpenCascade, with a GTK 4 and
libadwaita interface, written in Rust.

[![CI](https://github.com/Wyrmaster/Daidalos/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Wyrmaster/Daidalos/actions/workflows/ci.yml)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)
![Platform: Linux](https://img.shields.io/badge/platform-Linux%20%7C%20GNOME-4a86cf)
![Rust 1.85+](https://img.shields.io/badge/rust-1.85%2B-orange)

[Install](#install) · [Documentation](#documentation) · [Manual](docs/manual/index.md) ·
[Wiki](https://github.com/Wyrmaster/Daidalos/wiki) · [Releases](https://github.com/Wyrmaster/Daidalos/releases)

<img src="docs/manual/images/sketch-constraints.png" alt="A sketch with constraints, dimensions and a parameter"
     width="800">

</div>

Author: Stefan Pichler. License: MIT.

**Contents:** [What it does](#what-daidalos-does) · [Install](#install) · [Development build](#development-build) ·
[Documentation](#documentation) · [Version](#version) · [Continuous integration](#continuous-integration-and-releases)

---

## What Daidalos does

Daidalos is a desktop 3D modeling tool for designing parts you want to 3D print, in the spirit of Fusion 360 but
without the online parts. You draw a sketch, turn it into a solid, refine the solid, and export a mesh for your slicer.
Slicing and printing happen in other programs.

| | |
|---|---|
| **Sketches with constraints** | Lines, rectangles, circles, arcs, ellipses, polygons, points and splines on an origin plane or a flat face. Constraints and dimensions pin the shapes down; the sketch shows how much freedom is left and turns green when it is fully constrained. |
| **Parameters** | Name a value (`width = 40 mm`) and use it, or an expression such as `width / 2`, in any number field. Change the parameter and the model follows. Number fields also take units (`mm cm m in ft deg rad`). |
| **Solid features** | Extrude, Revolve, Sweep, Loft and Combine make solids from sketches. Fillet, Chamfer, Shell, Hole and Draft modify them; Mirror, Pattern, Move / Copy and Scale transform them; construction planes and axes help to place things. Every tool shows a live preview before you press OK. |
| **An editable timeline** | Every step is a chip along the bottom. Double-click one to change it, suppress it, reorder steps, or roll the model back to an earlier step; the model is rebuilt after each change. A step that cannot be built is marked with the reason, and the last good bodies stay. Every edit is one undo step. |
| **Measure** | Distances, angles and bounding boxes between faces, edges, points and bodies; a properties panel shows the volume and size of the selection. |
| **Import and export** | Import STEP (as editable solids), STL and 3MF (as mesh bodies for measuring, moving, scaling and re-export). Export STL, 3MF or STEP, with a mesh quality choice and a closed-mesh check that warns about holes before a slicer finds them. |
| **Files and safety** | A project is one `.daidalos` file (a zip archive); saving writes a temporary file and moves it into place, so a failed save leaves the old file intact. While there are unsaved changes, recovery copies are made automatically and offered after a crash. The model is in millimetres; number fields accept other units. |
| **Look** | A GTK 4 and libadwaita application whose colours are taken from the system style (light or dark). Built on OpenCascade, the geometry kernel, and written in Rust. |

<table>
  <tr>
    <td width="50%"><img src="docs/manual/images/extrude-dialog.png"
        alt="The Extrude dialog with a live preview in the 3D view"><br>
      <sub>Extrude with a live preview in the 3D view</sub></td>
    <td width="50%"><img src="docs/manual/images/measure-card.png"
        alt="Measuring the distance between two faces"><br>
      <sub>Measuring the distance between two faces</sub></td>
  </tr>
</table>

What it is not: there is no cloud storage, no account and no online collaboration, and the application has no network
code of its own (no HTTP client is among its dependencies). It is not a slicer.

> [!WARNING]
> **Status: work in progress.** The specification (`specs/001-core-modeling/`) is still marked "In progress": most of
> the tool set, the manual and the Flatpak and Debian packages are built, but many acceptance criteria are not yet
> ticked off as verified (62 of 82 at the time of writing), for example the frame-rate check on large models and the
> first run of the GitHub workflows. There is no published release yet. Expect rough edges.

---

## Install

| Your system | Use | Needs |
|---|---|---|
| Fedora and other distributions | [Flatpak bundle](#fedora-and-other-distributions-flatpak) | `flatpak` |
| Debian 13, Ubuntu 24.04 and newer (amd64) | [`.deb` package](#debianubuntu-deb-package) | `apt` |
| Any, to develop | [Build from source](#build-from-source) | Rust, OpenCascade, GTK 4 |

> [!NOTE]
> There is no `.rpm` package. Releases are created on GitHub when a version tag (`vMAJOR.MINOR.PATCH`) is pushed; each
> one is created as a draft and the owner publishes it. The Flatpak bundle (`daidalos-<version>-x86_64.flatpak`) is
> attached to the release together with the `.deb` (`daidalos_<version>_amd64.deb`). The Flatpak is built only for
> version tags, so a release is the only place to get it (or build it yourself, see below).

> [!WARNING]
> Releases are listed at <https://github.com/Wyrmaster/Daidalos/releases>. Until a release is published there, build
> the Flatpak bundle yourself with `packaging/flatpak/build.sh` (see `packaging/flatpak/README.md`) or build from
> source (below).

### Fedora and other distributions: Flatpak

The Flatpak works on every distribution and needs no build tools. Fedora has Flatpak installed on the Workstation
edition; otherwise install it and add the Flathub remote once:

```
sudo dnf install flatpak
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
```

Download `daidalos-<version>-x86_64.flatpak` from the release, then:

```
flatpak install --user daidalos-<version>-x86_64.flatpak
flatpak run io.github.Wyrmaster.Daidalos
```

The bundle records the Flathub runtime repository, so `flatpak install` fetches the GNOME runtime it needs by itself
(that needs the Flathub remote and network access). The application also appears in the application menu.

Uninstall: `flatpak uninstall --user io.github.Wyrmaster.Daidalos`; add `--delete-data` to remove the user data. The
application has no file system permission: files go through the file chooser portal, and its settings and the autosave
and recovery files live under `~/.var/app/io.github.Wyrmaster.Daidalos/`.

Build the bundle yourself (needs `flatpak-builder` and `gh`; it downloads a prebuilt OpenCascade, a few minutes):
`packaging/flatpak/build.sh` writes `dist/daidalos-<version>-x86_64.flatpak`. Details: `packaging/flatpak/README.md`.

### Debian/Ubuntu: .deb package

Debian 13 (trixie) and Ubuntu 24.04 LTS and newer, amd64 only. Download `daidalos_<version>_amd64.deb` from the
release on GitHub (see above) and run:

```
sudo apt install ./daidalos_<version>_amd64.deb
```

apt installs every runtime dependency itself (GTK 4, libadwaita and their libraries); nothing else is needed, and no
development, CAD tool, Qt or CGNS package is pulled in. OpenCascade is bundled privately in `/usr/lib/daidalos/` and
does not touch system libraries. The package installs the `daidalos` command (`/usr/bin/daidalos`), a desktop entry,
an icon (a placeholder for now) and the settings schema. Start it from the menu or with `daidalos`; `daidalos
--version` prints the version.

Uninstall: `sudo apt remove daidalos` (`purge` is the same, the package keeps no configuration).

Build the package yourself (needs podman and network access; the first run builds the image with OpenCascade, which
takes a while):

```
packaging/debian/build-deb.sh        # writes dist/daidalos_<version>_amd64.deb
packaging/debian/test-install.sh     # optional: install test in clean debian:trixie and ubuntu:24.04 containers
```

Details: `packaging/debian/README.md`. The desktop file, the AppStream metainfo and the icons are shared with the
Flatpak in `packaging/common/` (check them with `packaging/common/validate.sh`). Fedora and other distributions: use
the Flatpak above.

### Build from source

<details>
<summary>Dependencies, build steps and notes (click to expand)</summary>

Use this to develop, or when neither package fits. Daidalos is built from source and run from the build directory
(Fedora commands; on other distributions install the equivalent packages).

1. Build dependencies:

   ```
   sudo dnf install opencascade-devel cmake gcc-c++ gtk4-devel libadwaita-devel
   ```

   plus a Rust toolchain of version 1.85 or newer (edition 2024; developed with 1.101), for example from
   <https://rustup.rs>. GTK 4, libadwaita and libepoxy are normally installed on a Fedora desktop already.

2. Build everything. The workspace has two programs, the application and the STEP worker that reads untrusted STEP
   files in a separate process, and both must be built:

   ```
   cargo build --release --workspace
   ```

3. Start it:

   ```
   target/release/daidalos
   ```

   Keep `daidalos-stepworker` in the same directory as `daidalos`; without it STEP import reports an error.

`opencascade-devel` is only needed to build. Fedora's package depends on `opencascade-draw`, which in turn pulls in the
OpenCASCADE DRAWEXE, Qt6 Designer, Qt6 Linguist and CGNS launchers. They are build-time dependencies of Fedora's own
package and cannot be removed without removing `opencascade-devel` too (do not use `dnf autoremove` afterwards).
The built `target/release/daidalos` links OpenCascade's shared libraries (`libTK*.so.7.9`, from the `opencascade-*`
runtime packages such as `opencascade-foundation`), so keep those installed.

</details>

---

## Development build

System packages (Fedora): see "Build from source" under Install above. Build and run:

```
cargo build --workspace
cargo run -p daidalos-app
```

(`cargo run` without `-p` does not work, because the workspace has two programs. The STEP worker must have been
built, which `cargo build --workspace` does.)

Checks (all must be clean):

```
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./check-complexity.sh
```

`check-complexity.sh` needs `rust-code-analysis-cli` (`cargo install rust-code-analysis-cli`) and fails when a function
has a cyclomatic complexity above 11. Clippy enforces a cognitive complexity of at most 10.

The real-input smoke parts and the manual images run in a private headless compositor, never on your desktop:

```
packaging/ci/real-input.sh target/debug/daidalos flow
packaging/ci/real-input.sh target/debug/daidalos "--screenshots /path/to/dir"
```

The first drives the application with real pointer and key events (one or more smoke parts, comma separated); the second
renders the images of the manual (`docs/manual/images`) from the application's own widgets.

---

## Documentation

The manual is part of the application: press F1, or choose Help in the main menu. The same pages are Markdown files in
[`docs/manual/`](docs/manual/index.md), so they read well on GitHub:

- [Getting started](docs/manual/getting-started.md): a first printable part in about 15 minutes.
- [Tool reference](docs/manual/tool-reference.md): every tool and dialog, with short recipes.
- [Handles in the 3D view](docs/manual/on-canvas-handles.md): drag arrows and rings, pick origin axes and planes.
- [Files and export](docs/manual/files-and-export.md): save, open, recovery, import, export, units and printing tips.
- [Keyboard shortcuts](docs/manual/shortcuts.md)
- [Troubleshooting](docs/manual/troubleshooting.md)
- [Wiki](https://github.com/Wyrmaster/Daidalos/wiki): mirrors the manual. It is generated from `docs/manual/` and
  published with `packaging/wiki/sync-wiki.sh` (see `packaging/wiki/README.md`); the manual in the repository stays the
  source.

For contributors and packagers:

- [Documentation index](docs/README.md), with the same links.
- [Performance and the benchmark](docs/performance.md).
- Packaging: [Flatpak](packaging/flatpak/README.md), [Debian package](packaging/debian/README.md).
- Crates: [`daidalos-app`](crates/daidalos-app/README.md) (the application),
  [`daidalos-model`](crates/daidalos-model/README.md), [`daidalos-sketch`](crates/daidalos-sketch/README.md),
  [`daidalos-kernel`](crates/daidalos-kernel/README.md), [`daidalos-io`](crates/daidalos-io/README.md).
- Specification and plan: [`specs/001-core-modeling/`](specs/001-core-modeling/spec.md) (spec, plan, tasks).
- [`CODEMAP.md`](CODEMAP.md): where things are in the code.

The screenshots in `docs/manual/images/` are made by the application itself:

```
xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- target/debug/daidalos --screenshots docs/manual/images
```

Hard rule: the desktop and the screen are never captured. The command renders only the application's own widgets
offscreen; no screenshot portal, root capture or screenshot tool is used anywhere (a test checks the code, scripts and
CI). Details: `crates/daidalos-app/README.md`.

---

## Version

The version comes from the git tag (`v1.2.3`), never from the source. `DAIDALOS_VERSION` is `major.minor.patch`,
`DAIDALOS_BUILD` adds the build number from the environment variable `DAIDALOS_BUILD_NUMBER` (default 0). Without a tag
the version is `0.0.0-dev`.

---

## Continuous integration and releases

<details>
<summary>What CI runs, the GUI tests, and how releases are made (click to expand)</summary>

`.github/workflows/ci.yml` runs on every push and pull request inside the project's build image
(`packaging/debian/Containerfile.build`, Ubuntu 24.04 with OpenCascade 7.9): `cargo fmt --check`, Clippy with
`-D warnings`, `cargo test --workspace` (without a display), `./check-complexity.sh` and the offline vendor and
build proof (`packaging/ci/vendor-offline.sh`: `cargo vendor`, then `cargo build --offline` from the vendored copy).
A second job builds the `.deb` with `packaging/debian/build-deb.sh` and inspects it (`dpkg-deb`); it is not
installed or run in CI (`test-install.sh` runs the smoke parts). The GUI tests (smoke run, launch audit, benchmark,
screenshot generator) are not part of CI; run them locally before a release with `packaging/ci/check.sh --gui` or
`DAIDALOS_GUI_TESTS=1 cargo test -p daidalos-app --test smoke`. Without `DAIDALOS_GUI_TESTS=1` those tests print
that they were skipped. The same checks run locally: build the `ci` image stage and run the script as your own user;
the exact commands are in the header of `packaging/ci/check.sh`. Pushing a tag `vMAJOR.MINOR.PATCH` starts
`.github/workflows/release.yml`: it builds the `.deb` (version = tag plus the run number, for example `1.1.0.5`) and
creates a draft release. The Flatpak bundle (`packaging/flatpak/`) is built only for version tags (not on ordinary
pushes) and attached as well; it uses a prebuilt OpenCascade archive (a release `deps-occt-…`, built with
`packaging/flatpak/build-occt.sh`), because compiling OpenCascade takes about 90 minutes. The release is a draft that the owner publishes; no `.rpm` is built.

</details>
