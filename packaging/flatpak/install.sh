#!/bin/sh
# Runs INSIDE the flatpak build (started by the manifest) in the staged source tree: release build and installation.
# Reads build.env written by build.sh: DAIDALOS_VERSION (major.minor.patch), DAIDALOS_BUILD_NUMBER, RELEASE_DATE.
set -eu

. ./packaging/flatpak/build.env
app_id=io.github.Wyrmaster.Daidalos
common=packaging/common
export DAIDALOS_BUILD_NUMBER

cargo build --release --locked --offline -p daidalos-app -p daidalos-stepworker

# The step worker is installed beside the application binary: it is found next to current_exe(), no environment
# variable is needed.
install -Dm755 target/release/daidalos /app/bin/daidalos
install -Dm755 target/release/daidalos-stepworker /app/bin/daidalos-stepworker

# Keep exactly the OpenCascade libraries the binaries need (NEEDED entries of libTK*, transitively).
needed() { readelf -d "$1" | sed -n 's/.*Shared library: \[\(libTK[^]]*\)\].*/\1/p'; }
queue=$( { needed /app/bin/daidalos; needed /app/bin/daidalos-stepworker; } | sort -u)
seen=""
while [ -n "$queue" ]; do
  next=""
  for soname in $queue; do
    case " $seen " in *" $soname "*) continue ;; esac
    seen="$seen $soname"
    next="$next $(needed "$(readlink -f "/app/lib/$soname")")"
  done
  queue=$(printf '%s\n' $next | sort -u)
done
for lib in /app/lib/libTK*; do
  name=$(basename "$lib")
  keep=0
  for soname in $seen; do
    case "$name" in "$soname" | "$soname".*) keep=1 ;; esac # the library and its fully versioned file
    case "$soname" in "$name".*) keep=1 ;; esac # the unversioned development link
  done
  [ "$keep" = 1 ] || rm -f "$lib"
done

install -Dm644 crates/daidalos-app/data/$app_id.gschema.xml /app/share/glib-2.0/schemas/$app_id.gschema.xml
glib-compile-schemas /app/share/glib-2.0/schemas
install -Dm644 $common/$app_id.desktop /app/share/applications/$app_id.desktop
install -Dm644 $common/icons/hicolor/scalable/apps/$app_id.svg /app/share/icons/hicolor/scalable/apps/$app_id.svg
install -Dm644 $common/icons/hicolor/symbolic/apps/$app_id-symbolic.svg \
  /app/share/icons/hicolor/symbolic/apps/$app_id-symbolic.svg

# The manual (T-64): the Markdown pages and the images, the same files the application embeds (the viewer reads its
# embedded copy; these are for reading outside it).
manual=/app/share/doc/$app_id/manual
install -d $manual/images
install -m644 docs/manual/*.md $manual/
install -m644 docs/manual/images/*.png $manual/images/

# The metainfo gets its release entry from the version (the file in the repository has none: the version comes from
# the git tag and is never hard-coded).
release_xml="<releases><release version=\"$DAIDALOS_VERSION\" date=\"$RELEASE_DATE\"/></releases>"
install -d /app/share/metainfo
sed "s|<!-- The releases list.*-->|$release_xml|" $common/$app_id.metainfo.xml \
  > /app/share/metainfo/$app_id.metainfo.xml
grep -q "<releases><release version=\"$DAIDALOS_VERSION\"" /app/share/metainfo/$app_id.metainfo.xml \
  || { echo "the release entry was not written into the metainfo" >&2; exit 1; }
