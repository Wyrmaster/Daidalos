#!/bin/sh
# The CI checks (T-46). Runs INSIDE the build image (packaging/debian/Containerfile.build): format, Clippy, the tests that
# need no window or display, and the complexity limit. The GUI tests (smoke parts, launch audit, benchmark, screenshot
# generator) are NOT part of CI; they run locally before a release with `--gui` (Xvfb in the image, or your own
# display). Locally:
#
#   podman build --target ci -f packaging/debian/Containerfile.build -t daidalos-ci:occt79 packaging/debian
#   mkdir -p ~/.cache/daidalos-ci-target
#   podman run --rm --security-opt label=disable --userns=keep-id --user "$(id -u):$(id -g)" \
#     -e HOME=/tmp -e CARGO_HOME=/tmp/cargo \
#     -v "$PWD":/src -w /src -v ~/.cache/daidalos-ci-target:/target -e CARGO_TARGET_DIR=/target \
#     daidalos-ci:occt79 sh packaging/ci/check.sh [--gui]
#
# Runs as a normal user (not root), so tests that expect "permission denied" really assert. The caller mounts a
# writable target directory (CARGO_TARGET_DIR) and a writable CARGO_HOME (in CI a cached directory, here /tmp/cargo).
set -eu

gui=0
case "${1:-}" in
  "") ;;
  --gui) gui=1 ;;
  *) echo "usage: check.sh [--gui]" >&2; exit 2 ;;
esac

# The OCCT libraries carry no run path of their own, so their dependencies are only found through this.
export LD_LIBRARY_PATH="/opt/occt/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export LIBGL_ALWAYS_SOFTWARE=1

step() { printf '\n==> %s\n' "$*"; }

# jq and rust-code-analysis-cli are part of the `ci` stage of the image (packaging/debian/Containerfile.build).
command -v jq >/dev/null && command -v rust-code-analysis-cli >/dev/null \
  || { echo "build the image with --target ci (see the header)" >&2; exit 2; }

step "cargo fmt --check"
cargo fmt --all --check

step "cargo clippy -D warnings"
cargo clippy --workspace --all-targets --locked -- -D warnings

step "cargo test --workspace (no display; the GUI tests report that they are skipped)"
env -u DISPLAY -u WAYLAND_DISPLAY cargo test --workspace --locked

step "check-complexity.sh"
./check-complexity.sh

if [ "$gui" = 1 ]; then
  step "GUI tests: integration tests and smoke run (xvfb, llvmpipe), local opt-in"
  DAIDALOS_GUI_TESTS=1 xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- \
    cargo test --locked -p daidalos-app --test smoke
  cargo build --locked -p daidalos-app -p daidalos-stepworker
  DAIDALOS_SMOKE_WATCHDOG=900 timeout 1000 \
    xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- "${CARGO_TARGET_DIR:-target}/debug/daidalos" --smoke
fi
