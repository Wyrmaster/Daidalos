#!/usr/bin/env bash
# Runs smoke parts with REAL input (T-68, AC-15.1): the application in a private headless mutter on a private session
# bus, pointer and keys sent through mutter's RemoteDesktop service. Nothing touches your own desktop or pointer.
#
#   packaging/ci/real-input.sh [binary] [part[,part...]]       defaults: target/debug/daidalos, flow
#   DAIDALOS_REAL_INPUT_FLATPAK=io.github.Wyrmaster.Daidalos packaging/ci/real-input.sh - flow
#                                                              the same part in the INSTALLED Flatpak (T-79, AC-15.2)
#   packaging/ci/real-input.sh target/debug/daidalos "--screenshots /path/to/dir"   raw arguments, for the manual images
#   packaging/ci/real-input.sh /usr/bin/daidalos flow          the installed .deb (see packaging/debian/check-real-input.sh)
#
# Nothing is installed by this script and nothing of the owner's desktop is used: the application connects to the private
# compositor and the private session bus only; the Flatpak gets those two sockets and no more.
#
# Needs: mutter (51 or newer), dbus-run-session, a built binary. GUI tests are local only; CI does not run this.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
binary="${1:-$repo/target/debug/daidalos}"
parts="${2:-flow}"
for tool in mutter dbus-run-session; do
  command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 1; }
done
flatpak_app="${DAIDALOS_REAL_INPUT_FLATPAK:-}"
if [[ -n "$flatpak_app" ]]; then
  command -v flatpak >/dev/null || { echo "missing tool: flatpak" >&2; exit 1; }
  flatpak info "$flatpak_app" >/dev/null 2>&1 || { echo "the Flatpak $flatpak_app is not installed" >&2; exit 1; }
fi
[[ -n "$flatpak_app" || -x "$binary" ]] || { echo "no binary at $binary (cargo build -p daidalos-app)" >&2; exit 1; }

if [[ -z "${DAIDALOS_REAL_INPUT_INNER:-}" ]]; then
  # Re-run this script inside a private session bus.
  exec env DAIDALOS_REAL_INPUT_INNER=1 DAIDALOS_REAL_INPUT_FLATPAK="$flatpak_app" dbus-run-session -- "$0" "$binary" "$parts"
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
watchdog="${DAIDALOS_SMOKE_WATCHDOG:-900}"
log="$(mktemp)"
trap 'kill "$compositor" 2>/dev/null || true; rm -f "$log"' EXIT
set +e
{
  if [[ -n "$flatpak_app" ]]; then
    # The sandbox sees the private compositor (--socket=wayland uses WAYLAND_DISPLAY) and the private session bus, which the
    # RemoteDesktop session of the private mutter needs; the settings stay in memory. The sandbox always names the socket
    # wayland-0, so the application is started through a link that carries the private display's name (the application
    # refuses real input on any other display).
    env WAYLAND_DISPLAY="$display" GDK_BACKEND=wayland flatpak run --socket=wayland --socket=session-bus \
      --env=GSETTINGS_BACKEND=memory --env=GTK_A11Y=none --env=DAIDALOS_SMOKE_WATCHDOG="$watchdog" \
      --env=DAIDALOS_SMOKE_INPUT=remote-desktop --env=DAIDALOS_REAL_INPUT_INNER=1 --command=sh "$flatpak_app" -c \
      'ln -s wayland-0 "$XDG_RUNTIME_DIR/$1" && WAYLAND_DISPLAY="$1" exec daidalos --smoke-part "$2"' sh "$display" "$parts"
  elif [[ "$parts" == --* ]]; then
    # Raw arguments instead of smoke parts (for example `--screenshots <dir>`): the images are rendered from the
    # application's own widgets in the private compositor, never from a desktop.
    read -r -a args <<< "$parts"
    env WAYLAND_DISPLAY="$display" GDK_BACKEND=wayland GSETTINGS_BACKEND=memory GTK_A11Y=none "$binary" "${args[@]}"
  else
    env WAYLAND_DISPLAY="$display" GDK_BACKEND=wayland GSETTINGS_BACKEND=memory GTK_A11Y=none \
      DAIDALOS_SMOKE_WATCHDOG="$watchdog" DAIDALOS_SMOKE_INPUT=remote-desktop "$binary" --smoke-part "$parts"
  fi
} 2>&1 | tee "$log"
status="${PIPESTATUS[0]}"
set -e
# A run that asked for real input must not have skipped it (the application fails on a refused guard itself; this catches
# an older binary or a changed script).
if [[ "$parts" != --* ]] && grep -q 'flow: skipped' "$log"; then
  echo "real-input.sh: the flow part was skipped, so no real input was driven: FAILED" >&2
  exit 1
fi
exit "$status"
