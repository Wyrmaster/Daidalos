#!/usr/bin/env bash
# Runs smoke parts with REAL input (T-68, AC-15.1): the application in a private headless mutter on a private session
# bus, pointer and keys sent through mutter's RemoteDesktop service. Nothing touches your own desktop or pointer.
#
#   packaging/ci/real-input.sh [binary] [part[,part...]]       defaults: target/debug/daidalos, flow
#
# Needs: mutter (51 or newer), dbus-run-session, a built binary. GUI tests are local only; CI does not run this.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
binary="${1:-$repo/target/debug/daidalos}"
parts="${2:-flow}"
for tool in mutter dbus-run-session; do
  command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 1; }
done
[[ -x "$binary" ]] || { echo "no binary at $binary (cargo build -p daidalos-app)" >&2; exit 1; }

if [[ -z "${DAIDALOS_REAL_INPUT_INNER:-}" ]]; then
  # Re-run this script inside a private session bus.
  exec env DAIDALOS_REAL_INPUT_INNER=1 dbus-run-session -- "$0" "$binary" "$parts"
fi

display="daidalos-real-input-$$"
mutter --headless --wayland --no-x11 --virtual-monitor 1600x1000 --wayland-display "$display" \
  > "${TMPDIR:-/tmp}/$display-mutter.log" 2>&1 &
compositor=$!
trap 'kill "$compositor" 2>/dev/null || true' EXIT
for _ in $(seq 1 100); do
  [[ -S "$XDG_RUNTIME_DIR/$display" ]] && break
  sleep 0.1
done
[[ -S "$XDG_RUNTIME_DIR/$display" ]] || { echo "the private compositor did not start" >&2; exit 1; }

# GSETTINGS_BACKEND=memory: the run must not write the owner's settings; GTK_A11Y=none: no accessibility bus here.
env WAYLAND_DISPLAY="$display" GDK_BACKEND=wayland GSETTINGS_BACKEND=memory GTK_A11Y=none \
  DAIDALOS_SMOKE_INPUT=remote-desktop "$binary" --smoke-part "$parts"
