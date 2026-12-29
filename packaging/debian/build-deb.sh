#!/usr/bin/env bash
# Builds dist/daidalos_<version>_amd64.deb inside the Ubuntu 24.04 build image (see README.md).
#
#   packaging/debian/build-deb.sh
#
# Environment: DAIDALOS_BUILD (build number, default 0), IMAGE, CONTAINER_ENGINE (podman or docker, default podman),
# DAIDALOS_CONTAINER_CARGO (cargo registry cache),
# MAINTAINER, HOMEPAGE.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
image="${IMAGE:-daidalos-build-ubuntu2404:occt79}"
engine="${CONTAINER_ENGINE:-podman}"
cargo_home="${DAIDALOS_CONTAINER_CARGO:-$HOME/.cache/daidalos-container-cargo}"
work="$repo/packaging/debian/build"
dist="$repo/dist"
build_number="${DAIDALOS_BUILD:-0}"
mkdir -p "$work" "$dist" "$cargo_home"

if ! "$engine" image inspect "$image" >/dev/null 2>&1; then
  "$engine" build --target build -f "$repo/packaging/debian/Containerfile.build" -t "$image" "$repo/packaging/debian"
fi

# Debian version: <tag>.<build>, e.g. 1.2.3.5 for v1.2.3. A build that is not exactly on the tag appends
# +git<commits>.<sha> (sorts after the release it follows); without any tag the base is 0.0.0.<build>.
describe="$(git -C "$repo" describe --tags --match 'v*.*.*' --long 2>/dev/null || true)"
sha="$(git -C "$repo" rev-parse --short=9 HEAD)"
if [[ "$describe" =~ ^v([0-9]+\.[0-9]+\.[0-9]+)-([0-9]+)-g[0-9a-f]+$ ]]; then
  base="${BASH_REMATCH[1]}"
  distance="${BASH_REMATCH[2]}"
else
  base="0.0.0"
  distance="$(git -C "$repo" rev-list --count HEAD)"
fi
version="$base.$build_number"
if [[ "$distance" != 0 ]]; then
  version="$version+git$distance.$sha"
fi

"$engine" run --rm --security-opt label=disable \
  -v "$repo":/src:ro -v "$work":/work -v "$dist":/dist -v "$cargo_home":/opt/cargo/registry \
  -e DEB_VERSION="$version" -e DAIDALOS_BUILD_NUMBER="$build_number" \
  -e SOURCE_DATE_EPOCH="$(git -C "$repo" log -1 --format=%ct)" \
  -e MAINTAINER="${MAINTAINER:-Stefan Pichler <maintainer@invalid.example>}" \
  -e HOMEPAGE="${HOMEPAGE:-https://example.invalid/daidalos}" \
  -e GIT_CONFIG_COUNT=1 -e GIT_CONFIG_KEY_0=safe.directory -e GIT_CONFIG_VALUE_0='*' \
  "$image" sh /src/packaging/debian/container-build.sh

echo "Built $dist/daidalos_${version}_amd64.deb"
