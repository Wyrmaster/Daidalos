#!/usr/bin/env bash
# Runs the smoke part `flow` (real pointer and key events) against the INSTALLED .deb (T-79, AC-15.2): /usr/bin/daidalos
# must belong to the package `daidalos`. Install the package first (`sudo apt install ./dist/daidalos_*.deb`, or in a
# disposable container/VM); this script installs nothing, and it uses a private compositor and a private session bus only
# (packaging/ci/real-input.sh), never the desktop in use. Needs mutter and dbus-run-session.
#
#   packaging/debian/check-real-input.sh
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
binary=/usr/bin/daidalos
dpkg -S "$binary" 2>/dev/null | grep -q '^daidalos:' || { echo "$binary is not installed from the daidalos package" >&2; exit 1; }
exec "$repo/packaging/ci/real-input.sh" "$binary" flow
