# Daidalos

Parametric 3D modeling for 3D printing: sketches with constraints, a parametric timeline and solid features, built on
OpenCascade with a GTK4/libadwaita user interface, written in Rust.

Author: Stefan Pichler. License: MIT.

## Development build

System packages (Fedora):

```
sudo dnf install opencascade-devel cmake gcc-c++ gtk4-devel libadwaita-devel
```

Build and run:

```
cargo run
```

Checks (all must be clean):

```
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./check-complexity.sh
```

`check-complexity.sh` needs `rust-code-analysis-cli` (`cargo install rust-code-analysis-cli`) and fails when a function
has a cyclomatic complexity above 11. Clippy enforces a cognitive complexity of at most 10.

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

Details: `packaging/debian/README.md`. Fedora users build with `cargo` (see above) or use the Flatpak (T-45, later).
