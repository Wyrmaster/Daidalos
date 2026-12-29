#!/bin/sh
# Runs INSIDE a clean debian:trixie or ubuntu:24.04 container (started by test-install.sh): installs the .deb with
# apt, checks what was pulled in, runs the smoke test and removes the package again. Prints RESULT lines.
set -u
export DEBIAN_FRONTEND=noninteractive
fail=0
result() { printf 'RESULT %s: %s\n' "$1" "$2"; case "$2" in FAIL*) fail=1 ;; esac; }

# Names that must not appear among the newly installed packages (-dev, OCCT, Qt, CGNS, DRAW/Tcl/Tk, VTK, X11 demos).
forbidden='(-dev$|occt|opencascade|qt6|qt5|cgns|draw|tcl|tk8|vtk|x11-apps)'
# Exact names that match the pattern but are legitimate runtime libraries (reason in the comment):
#   systemd-dev: dependency of systemd on Ubuntu 24.04 (pulled in by libgtk-4-1 -> dconf -> dbus-user-session -> systemd);
#   only systemd's pkg-config/udev data files, no compiler or headers of ours.
whitelist=' systemd-dev '

apt-get update -qq >/dev/null 2>&1 || { result apt-update "FAIL"; exit 1; }
cp /pkg/daidalos_*.deb /tmp/daidalos.deb && chmod 644 /tmp/daidalos.deb
dpkg-query -W -f '${Package}\n' | sort > /tmp/before
apt-get install -y --no-install-recommends /tmp/daidalos.deb > /tmp/install.log 2>&1
code=$?
tail -n 3 /tmp/install.log
[ "$code" -eq 0 ] && result install "PASS (exit 0)" || { result install "FAIL (exit $code)"; cat /tmp/install.log; exit 1; }
dpkg-query -W -f '${Package}\n' | sort > /tmp/after
comm -13 /tmp/before /tmp/after > /tmp/new
echo "NEWPACKAGES: $(wc -l < /tmp/new) packages"
for pkg in $(cat /tmp/new); do
  printf 'NEW %s %s KiB\n' "$pkg" "$(dpkg-query -W -f '${Installed-Size}' "$pkg")"
done
bad=""
for pkg in $(grep -E "$forbidden" /tmp/new); do
  case "$whitelist" in *" $pkg "*) ;; *) bad="$bad $pkg" ;; esac
done
[ -z "$bad" ] && result forbidden-packages "PASS (none)" || result forbidden-packages "FAIL:$bad"

missing=0
for bin in /usr/lib/daidalos/daidalos /usr/lib/daidalos/daidalos-stepworker; do
  if ldd "$bin" | grep -q 'not found'; then ldd "$bin" | grep 'not found'; missing=1; fi
done
[ "$missing" -eq 0 ] && result ldd "PASS (no 'not found')" || result ldd "FAIL"
[ "$(readlink -f /usr/bin/daidalos)" = /usr/lib/daidalos/daidalos ] && result symlink "PASS" || result symlink "FAIL"
daidalos --version | grep -Eq '^daidalos [0-9]+\.[0-9]+\.[0-9]+(-dev)?$' \
  && result version "PASS ($(daidalos --version))" || result version "FAIL ($(daidalos --version))"

# Schema: compiled by the glib trigger at install time.
if command -v gsettings >/dev/null; then
  gsettings list-schemas | grep -qx io.github.Wyrmaster.Daidalos && result schema "PASS (gsettings)" || result schema "FAIL"
else
  result schema "FAIL (no gsettings/libglib2.0-bin installed: glib-compile-schemas missing)"
fi
[ -f /usr/share/applications/io.github.Wyrmaster.Daidalos.desktop ] && result desktop-file PASS || result desktop-file FAIL

# Test harness packages (not dependencies of the package): virtual X server, software GL, session bus, schema tool.
apt-get install -y -qq --no-install-recommends xvfb xauth libgl1-mesa-dri libegl1 libgles2 dbus-x11 adwaita-icon-theme \
  fonts-dejavu-core librsvg2-common shared-mime-info libglib2.0-bin >/dev/null 2>&1 || result harness-install FAIL
gsettings list-schemas | grep -qx io.github.Wyrmaster.Daidalos && result schema-after-harness PASS || result schema-after-harness FAIL
# The installed schema must be what the app finds: no GSETTINGS_SCHEMA_DIR, release build.
out=$(LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- \
  sh -c 'rc=0; for part in window viewport panels tools features sketch constraints edit; do timeout 300 daidalos --smoke-part $part || rc=1; done; echo exit code $rc' 2>&1)
echo "$out" | tail -n 8
[ "$(echo "$out" | grep -c 'smoke: PASSED')" = 8 ] && echo "$out" | grep -q 'exit code 0' && result smoke PASS || result smoke FAIL

apt-get remove --purge -y daidalos >/dev/null 2>&1 && apt-get autoremove -y --purge >/dev/null 2>&1 \
  && result remove PASS || result remove FAIL
left=""
for path in /usr/lib/daidalos /usr/bin/daidalos /usr/share/applications/io.github.Wyrmaster.Daidalos.desktop \
  /usr/share/glib-2.0/schemas/io.github.Wyrmaster.Daidalos.gschema.xml \
  /usr/share/icons/hicolor/scalable/apps/io.github.Wyrmaster.Daidalos.svg /usr/share/doc/daidalos; do
  [ -e "$path" ] || [ -L "$path" ] && left="$left $path"
done
[ -z "$left" ] && result files-removed PASS || result files-removed "FAIL:$left"
gsettings list-schemas | grep -qx io.github.Wyrmaster.Daidalos && result schema-removed "FAIL (still listed)" || result schema-removed PASS
exit "$fail"
