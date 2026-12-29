#!/usr/bin/env bash
# Installs dist/daidalos_*.deb in fresh debian:trixie and ubuntu:24.04 containers with --no-install-recommends, checks
# that only runtime packages come with it, checks the manual files, runs the smoke test (its `manual` part opens the embedded manual via the Help action) and removes it again (see README.md).
#
#   packaging/debian/test-install.sh [path/to/daidalos.deb]
set -uo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
deb="${1:-$(ls -t "$repo"/dist/daidalos_*_amd64.deb | head -n 1)}"
[[ -f "$deb" ]] || { echo "no .deb found: $deb" >&2; exit 2; }
deb="$(readlink -f "$deb")"  # exactly this file is mounted, never the folder it is in
logs="$(mktemp -d)"
trap 'rm -rf "$logs"' EXIT
status=0
declare -A summary

for image in debian:trixie ubuntu:24.04; do
  echo "=== $image ==="
  podman run --rm --security-opt label=disable \
    -v "$deb":/pkg/daidalos.deb:ro -v "$repo/packaging/debian/container-test.sh":/test.sh:ro -v "$repo/docs/manual":/pkg-manual:ro \
    "docker.io/library/$image" sh /test.sh 2>&1 | tee "$logs/$image.log" | grep -v '^NEW '
  [[ "${PIPESTATUS[0]}" -eq 0 ]] || status=1
  echo "--- newly installed packages on $image ($(grep -c '^NEW ' "$logs/$image.log")) ---"
  grep '^NEW ' "$logs/$image.log" | sed 's/^NEW //' | column -t
  summary[$image]="$(grep '^RESULT ' "$logs/$image.log" | sed 's/^RESULT //')"
done

echo
echo "=== Summary ==="
for image in debian:trixie ubuntu:24.04; do
  echo "$image"
  echo "${summary[$image]}" | sed 's/^/  /'
done
exit "$status"
