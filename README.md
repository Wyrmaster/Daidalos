# Daidalos

Parametric 3D modeling for 3D printing: sketches with constraints, a parametric timeline and solid features, built on
OpenCascade with a GTK4/libadwaita user interface, written in Rust.

Author: Stefan Pichler. License: MIT.

## Install

Two ready-made packages (Flatpak and .deb) plus a source build. There is no `.rpm` package.
Releases are created on GitHub when a version tag (`vMAJOR.MINOR.PATCH`) is pushed; each one is created as a draft and
the owner publishes it. The Flatpak bundle (`daidalos-<version>-x86_64.flatpak`) is attached to the release together
with the `.deb` (`daidalos_<version>_amd64.deb`). The Flatpak is built only for version tags, so a release is the only
place to get it (or build it yourself, see below).

Releases are listed at <https://github.com/Wyrmaster/Daidalos/releases>. Until a release is published there, build the
Flatpak bundle yourself with `packaging/flatpak/build.sh` (see `packaging/flatpak/README.md`) or build from source
(below).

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

Build the bundle yourself (needs `flatpak-builder`; the first run builds OpenCascade, 15 to 40 minutes):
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

## Manual

Press F1 (or Help in the main menu) for the manual. Its pages are the Markdown files in [`docs/manual/`](docs/manual/index.md);
the application contains the same text. The screenshots in `docs/manual/images/` are made by the application itself:

```
xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- target/debug/daidalos --screenshots docs/manual/images
```

Hard rule: the desktop and the screen are never captured. The command renders only the application's own widgets offscreen;
no screenshot portal, root capture or screenshot tool is used anywhere (a test checks the code, scripts and CI). Details:
`crates/daidalos-app/README.md`.

## Version

The version comes from the git tag (`v1.2.3`), never from the source. `DAIDALOS_VERSION` is `major.minor.patch`,
`DAIDALOS_BUILD` adds the build number from the environment variable `DAIDALOS_BUILD_NUMBER` (default 0). Without a tag
the version is `0.0.0-dev`.

## Continuous integration and releases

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
pushes) and attached as well. The release is a draft that the owner publishes; no `.rpm` is built.
