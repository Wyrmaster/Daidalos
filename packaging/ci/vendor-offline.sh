#!/bin/sh
# The offline vendor and build proof (T-54, T-46): every crate of Cargo.lock can be vendored, and the application builds
# from the vendored copy alone, with `--offline` and the registry replaced, as the Flatpak build does (see
# packaging/flatpak/build.sh). Runs INSIDE the build image (called by check.sh); needs the network only for the vendor
# step. Builds into its own target directory so the normal one stays untouched.
set -eu

cd "$(dirname "$0")/../.."

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cargo vendor --locked --versioned-dirs "$work/vendor" >/dev/null

CARGO_TARGET_DIR="$work/target" cargo build --locked --offline -p daidalos-app -p daidalos-stepworker \
  --config 'source.crates-io.replace-with = "vendored-sources"' \
  --config "source.vendored-sources.directory = '$work/vendor'"
echo "offline vendored build: OK"
