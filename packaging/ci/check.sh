#!/bin/sh
# The CI checks (T-46). Runs INSIDE the build image (packaging/debian/Containerfile.build): format, Clippy, tests,
# the complexity limit and the smoke test under Xvfb. Locally:
#
#   podman build --target ci -f packaging/debian/Containerfile.build -t daidalos-ci:occt79 packaging/debian
#   mkdir -p ~/.cache/daidalos-ci-target
#   podman run --rm --security-opt label=disable --userns=keep-id --user "$(id -u):$(id -g)" \
#     -e HOME=/tmp -e CARGO_HOME=/tmp/cargo \
#     -v "$PWD":/src -w /src -v ~/.cache/daidalos-ci-target:/target -e CARGO_TARGET_DIR=/target \
#     daidalos-ci:occt79 sh packaging/ci/check.sh
#
# Runs as a normal user (not root), so tests that expect "permission denied" really assert. The caller mounts a
# writable target directory (CARGO_TARGET_DIR) and a writable CARGO_HOME (in CI a cached directory, here /tmp/cargo).
set -eu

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

step "cargo test --workspace"
xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- cargo test --workspace --locked

step "check-complexity.sh"
./check-complexity.sh

step "smoke test (xvfb, llvmpipe)"
cargo build --locked -p daidalos-app -p daidalos-stepworker
DAIDALOS_SMOKE_WATCHDOG=900 timeout 1000 \
  xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- "${CARGO_TARGET_DIR:-target}/debug/daidalos" --smoke
