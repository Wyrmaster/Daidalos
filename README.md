# Daidalos

Parametric 3D modeling for 3D printing: sketches with constraints, a parametric timeline and solid features, built on
OpenCascade with a GTK4/libadwaita user interface, written in Rust.

Author: Stefan Pichler. License: MIT.

## Install on Fedora

Fedora users can also build and install the Flatpak (`packaging/flatpak/README.md`), which needs none of the build tools below.
Until then Daidalos is built from source and run from the build directory.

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

System packages (Fedora): see "Install on Fedora" above. Build and run:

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

## Install on Debian/Ubuntu

Debian 13 (trixie) and Ubuntu 24.04 LTS and newer, amd64 only. Download the package and run:

```
sudo apt install ./daidalos_<version>_amd64.deb
```

apt installs every runtime dependency itself (GTK 4, libadwaita and their libraries); nothing else is needed, and no
development, CAD tool, Qt or CGNS package is pulled in. OpenCascade is bundled privately in `/usr/lib/daidalos/` and does
not touch system libraries. The package installs the `daidalos` command (`/usr/bin/daidalos`), a desktop entry, an icon
(a placeholder for now) and the settings schema. Start it from the menu or with `daidalos`; `daidalos --version` prints the
version.

Uninstall: `sudo apt remove daidalos` (`purge` is the same, the package keeps no configuration).

Build the package yourself (needs podman and network access; the first run builds the image with OpenCascade, which takes
a while):

```
packaging/debian/build-deb.sh        # writes dist/daidalos_<version>_amd64.deb
packaging/debian/test-install.sh     # optional: install test in clean debian:trixie and ubuntu:24.04 containers
```

Details: `packaging/debian/README.md`. The desktop file, the AppStream metainfo and the icons are shared with the Flatpak in `packaging/common/` (check them with `packaging/common/validate.sh`). Fedora users: see "Install on Fedora" above; the Flatpak (`packaging/flatpak/`, T-45) works on every distribution.

## Continuous integration and releases

`.github/workflows/ci.yml` runs on every push and pull request inside the project's build image
(`packaging/debian/Containerfile.build`, Ubuntu 24.04 with OpenCascade 7.9): `cargo fmt --check`, Clippy with
`-D warnings`, `cargo test --workspace` (without a display), `./check-complexity.sh` and the offline vendor and build
proof (`packaging/ci/vendor-offline.sh`: `cargo vendor`, then `cargo build --offline` from the vendored copy). A second job
builds the `.deb` with `packaging/debian/build-deb.sh` and inspects it (`dpkg-deb`); it is not installed or run in CI
(`test-install.sh` runs the smoke parts). The GUI tests (smoke run,
launch audit, benchmark, screenshot generator) are not part of CI; run them locally before a release with
`packaging/ci/check.sh --gui` or `DAIDALOS_GUI_TESTS=1 cargo test -p daidalos-app --test smoke`. Without
`DAIDALOS_GUI_TESTS=1` those tests print that they were skipped. The same checks run locally: build the `ci` image stage
and run the script as your own user; the exact commands are in the header of `packaging/ci/check.sh`.
Pushing a tag `vMAJOR.MINOR.PATCH` starts `.github/workflows/release.yml`: it builds the `.deb` (version = tag plus the
run number, for example `1.1.0.5`) and creates a draft release. The Flatpak bundle (`packaging/flatpak/`) is built and attached as well.
