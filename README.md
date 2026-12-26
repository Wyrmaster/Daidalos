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

## Packaging

A Flatpak package will follow in a later step (see `packaging/`).
