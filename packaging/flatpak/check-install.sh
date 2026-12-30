#!/usr/bin/env bash
# Checks the installed Flatpak (T-64): every page and image of docs/manual is installed under
# /app/share/doc/<app id>/manual, the pages are the ones in the repository, and the smoke part `manual` (it opens the
# manual via the Help action, which has F1 as its accelerator, and draws every page with its images) passes in the
# installed application. The smoke part tests the copy embedded in the binary; the installed files are proven by the
# comparison with the repository. Needs a display
# (a desktop session, or xvfb-run and dbus-run-session around this script).
#
#   flatpak install --user dist/daidalos-*.flatpak
#   packaging/flatpak/check-install.sh
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
app=io.github.Wyrmaster.Daidalos
docdir="/app/share/doc/$app/manual"
status=0

if [[ -z "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]]; then
  echo "this check needs a display (DISPLAY or WAYLAND_DISPLAY); run it in a desktop session or under xvfb-run" >&2
  exit 2
fi

result() { printf 'RESULT %s: %s\n' "$1" "$2"; [[ "$2" == PASS* ]] || status=1; }

missing=""
for file in "$repo"/docs/manual/*.md; do
  page="$(basename "$file")"
  if flatpak run --command=cat "$app" "$docdir/$page" 2>/dev/null | cmp -s - "$file"; then :; else missing="$missing $page"; fi
done
[[ -z "$missing" ]] && result manual-pages PASS || result manual-pages "FAIL (missing or different:$missing)"

installed="$(flatpak run --command=sh "$app" -c "ls $docdir/images/*.png | wc -l")"
expected="$(ls "$repo"/docs/manual/images/*.png | wc -l)"
[[ "$installed" -eq "$expected" && "$expected" -gt 0 ]] \
  && result manual-images "PASS ($installed images)" || result manual-images "FAIL ($installed of $expected)"

smoke="$(timeout 300 flatpak run "$app" --smoke-part manual 2>&1 || true)"
printf '%s\n' "$smoke" | tail -n 8
if printf '%s\n' "$smoke" | grep -q 'smoke: PASSED'; then
  result manual-smoke-part PASS
else
  result manual-smoke-part FAIL
fi
# The smoke part `flow` with real pointer and key events in a private compositor (T-79, AC-15.2): opt in with
# DAIDALOS_REAL_INPUT=1 (needs mutter; nothing of the desktop in use is touched, see packaging/ci/real-input.sh).
if [[ "${DAIDALOS_REAL_INPUT:-}" == 1 ]]; then
  flow="$(DAIDALOS_REAL_INPUT_FLATPAK="$app" timeout 900 "$repo/packaging/ci/real-input.sh" - flow 2>&1 || true)"
  printf '%s\n' "$flow" | grep -E '^(FAIL|smoke:)' | tail -n 8
  if printf '%s\n' "$flow" | grep -q 'flow: skipped'; then result flow-real-input 'FAIL (the flow part was skipped)'
  elif printf '%s\n' "$flow" | grep -q 'smoke: PASSED'; then result flow-real-input PASS; else result flow-real-input FAIL; fi
fi
exit "$status"
