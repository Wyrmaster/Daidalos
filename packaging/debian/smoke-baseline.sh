#!/usr/bin/env bash
# Builds Daidalos in the Ubuntu 24.04 build image (GTK 4.14, libadwaita 1.5) and runs `daidalos --smoke-part <part>` for every part (each with `timeout 300`) under Xvfb with
# Mesa's software renderer (llvmpipe), either in that image or in a clean runtime container of another distribution
# (T-50, T-51).
#
#   packaging/debian/smoke-baseline.sh ubuntu:24.04     # build, then smoke in the build image
#   packaging/debian/smoke-baseline.sh debian:trixie    # smoke of the same binary on Debian 13, runtime packages only
#
# Environment: DAIDALOS_CONTAINER_TARGET (cargo target directory, default ~/.cache/daidalos-container-target),
# DAIDALOS_CONTAINER_CARGO (cargo registry cache, default ~/.cache/daidalos-container-cargo), IMAGE.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
image="${IMAGE:-daidalos-build-ubuntu2404:occt79}"
target="${DAIDALOS_CONTAINER_TARGET:-$HOME/.cache/daidalos-container-target}"
cargo_home="${DAIDALOS_CONTAINER_CARGO:-$HOME/.cache/daidalos-container-cargo}"
distro="${1:-ubuntu:24.04}"
mkdir -p "$target" "$cargo_home"

# Runs under Xvfb, with a session bus, and prints the GL renderer so the log shows llvmpipe.
# LD_LIBRARY_PATH: the OCCT libraries carry no run path of their own, so their dependencies are only found this way
# (the package of T-51 gives them one).
smoke_command='LD_LIBRARY_PATH=/opt/occt/lib LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a -s "-screen 0 1600x1000x24" \
  dbus-run-session -- sh -c "rc=0; for part in window viewport panels tools features sketch constraints edit; do timeout 300 /target/debug/daidalos --smoke-part \$part || rc=1; done; echo exit code \$rc"'

build() {
  podman run --rm --security-opt label=disable -v "$repo":/src:ro -v "$target":/target -v "$cargo_home":/opt/cargo/registry \
    -e CARGO_TARGET_DIR=/target -e GIT_CONFIG_COUNT=1 -e GIT_CONFIG_KEY_0=safe.directory -e GIT_CONFIG_VALUE_0='*' \
    "$image" sh -c 'cargo build --locked -p daidalos-app && pkg-config --modversion gtk4 libadwaita-1'
}

case "$distro" in
  ubuntu:24.04)
    build
    podman run --rm --security-opt label=disable -v "$target":/target "$image" sh -c "$smoke_command"
    ;;
  *)
    build
    occt_libs="$(mktemp -d)"
    trap 'rm -rf "$occt_libs"' EXIT
    podman run --rm --security-opt label=disable -v "$occt_libs":/out "$image" cp -a /opt/occt/lib /out/
    podman run --rm --security-opt label=disable -v "$target":/target:ro -v "$occt_libs/lib":/opt/occt/lib:ro "docker.io/library/$distro" sh -c \
      "apt-get update -qq && apt-get install -y -qq --no-install-recommends libgtk-4-1 libadwaita-1-0 libepoxy0 \
         xvfb xauth libgl1-mesa-dri libegl1 libgles2 dbus-x11 adwaita-icon-theme fonts-dejavu-core librsvg2-common \
         shared-mime-info >/dev/null && dpkg -s libgtk-4-1 libadwaita-1-0 | grep -E '^(Package|Version)' && $smoke_command"
    ;;
esac
