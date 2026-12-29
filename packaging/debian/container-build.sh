#!/bin/sh
# Runs INSIDE the build image (started by build-deb.sh): release build, package tree, Depends, lintian, .deb.
# Inputs (environment): DEB_VERSION, DAIDALOS_BUILD_NUMBER, SOURCE_DATE_EPOCH, MAINTAINER, HOMEPAGE.
# Mounts: /src (repository, read-only), /work (target dir and package tree), /dist (output).
set -eu

occt=/opt/occt
root=/tmp/pkg  # on the container file system: the mounted work directory may not keep file modes (NTFS, exFAT)
priv=/usr/lib/daidalos
export CARGO_TARGET_DIR=/work/target OCCT_DIR=$occt

apt-get update -qq
apt-get install -y -qq --no-install-recommends patchelf lintian binutils >/dev/null

cd /src
cargo build --release --locked -p daidalos-app -p daidalos-stepworker

rm -rf "$root"
mkdir -p "$root$priv/lib" "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/glib-2.0/schemas" \
  "$root/usr/share/applications" "$root/usr/share/metainfo" "$root/usr/share/icons/hicolor/scalable/apps" \
  "$root/usr/share/icons/hicolor/symbolic/apps" "$root/usr/share/doc/daidalos"

# Binaries beside each other: the worker is found next to current_exe(), which resolves the /usr/bin symlink.
for bin in daidalos daidalos-stepworker; do
  install -m 0755 "$CARGO_TARGET_DIR/release/$bin" "$root$priv/$bin"
  strip --strip-unneeded "$root$priv/$bin"
done

# Exactly the OCCT libraries the binaries need: follow the NEEDED entries of libTK*.so.* transitively.
needed() { readelf -d "$1" | sed -n 's/.*Shared library: \[\(libTK[^]]*\)\].*/\1/p'; }
queue=$( { needed "$root$priv/daidalos"; needed "$root$priv/daidalos-stepworker"; } | sort -u)
seen=""
while [ -n "$queue" ]; do
  next=""
  for soname in $queue; do
    case " $seen " in *" $soname "*) continue ;; esac
    seen="$seen $soname"
    real=$(readlink -f "$occt/lib/$soname")
    install -m 0644 "$real" "$root$priv/lib/$(basename "$real")"
    ln -sf "$(basename "$real")" "$root$priv/lib/$soname"
    next="$next $(needed "$real")"
  done
  queue=$(printf '%s\n' $next | sort -u)
done
strip --strip-unneeded "$root$priv"/lib/*.so.*.*
for lib in "$root$priv"/lib/*.so.*.*; do patchelf --set-rpath '$ORIGIN' "$lib"; done
for bin in daidalos daidalos-stepworker; do patchelf --set-rpath '$ORIGIN/lib' "$root$priv/$bin"; done

ln -s ../lib/daidalos/daidalos "$root/usr/bin/daidalos"

# Data files: the shared packaging/common folder (also used by the Flatpak) and the schema of the application.
app_id=io.github.Wyrmaster.Daidalos
common=packaging/common
install -m 0644 crates/daidalos-app/data/$app_id.gschema.xml "$root/usr/share/glib-2.0/schemas/"
install -m 0644 $common/$app_id.desktop "$root/usr/share/applications/"
install -m 0644 $common/icons/hicolor/scalable/apps/$app_id.svg "$root/usr/share/icons/hicolor/scalable/apps/"
install -m 0644 $common/icons/hicolor/symbolic/apps/$app_id-symbolic.svg "$root/usr/share/icons/hicolor/symbolic/apps/"
# The metainfo gets its release entry from the package version (the file in the repository has none: the version
# comes from the git tag and is never hard-coded).
release_version=$(printf '%s' "$DEB_VERSION" | sed 's/+.*//' | cut -d. -f1-3)
release_date=$(date -u -d "@$SOURCE_DATE_EPOCH" +%Y-%m-%d)
release_xml="<releases><release version=\"$release_version\" date=\"$release_date\"/></releases>"
sed "s|<!-- The releases list.*-->|$release_xml|" \
  $common/$app_id.metainfo.xml > "$root/usr/share/metainfo/$app_id.metainfo.xml"
grep -q "<releases><release version=\"$release_version\"" "$root/usr/share/metainfo/$app_id.metainfo.xml" \
  || { echo "the release entry was not written into the metainfo" >&2; exit 1; }
cat > "$root/usr/share/doc/daidalos/copyright" <<COPY
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Daidalos
Upstream-Contact: Stefan Pichler
Source: $HOMEPAGE

Files: *
Copyright: 2026 Stefan Pichler
License: MIT

Files: usr/lib/daidalos/lib/*
Copyright: 1999-2026 OPEN CASCADE SAS
License: LGPL-2.1
 The bundled Open CASCADE Technology 7.9 libraries are licensed under the GNU Lesser General Public License
 version 2.1 with the Open CASCADE exception. See https://dev.opencascade.org/resources/licensing.
 .
 On Debian systems, the complete text of the GNU Lesser General Public License version 2.1 can be found in
 /usr/share/common-licenses/LGPL-2.1.

License: MIT
$(sed -n '3,$p' LICENSE | sed 's/^$/./; s/^/ /')
COPY
chmod 0644 "$root/usr/share/doc/daidalos/copyright"
{
  echo "daidalos ($DEB_VERSION) unstable; urgency=medium"
  echo
  echo "  * Debian package built by packaging/debian/build-deb.sh (T-51)."
  echo
  echo " -- $MAINTAINER  $(date -R -u -d "@$SOURCE_DATE_EPOCH")"
} | gzip -9n > "$root/usr/share/doc/daidalos/changelog.gz"
chmod 0644 "$root/usr/share/doc/daidalos/changelog.gz"
# The manual (T-64): the Markdown pages and the images, the same files the application embeds. The viewer inside the
# application reads its own embedded copy, so these are for reading outside it (a file manager, a browser).
mkdir -p "$root/usr/share/doc/daidalos/manual/images"
cp docs/manual/*.md "$root/usr/share/doc/daidalos/manual/"
cp docs/manual/images/*.png "$root/usr/share/doc/daidalos/manual/images/"

# Depends: computed from the final binaries and the private library directory, then reviewed (see README).
shl=/tmp/shlibs
rm -rf "$shl"; mkdir -p "$shl/debian"
printf 'Source: daidalos\n\nPackage: daidalos\nArchitecture: amd64\n' > "$shl/debian/control"
(cd "$shl" && dpkg-shlibdeps -O -l"$root$priv/lib" -e"$root$priv/daidalos" -e"$root$priv/daidalos-stepworker" \
  "$root$priv"/lib/*.so.*.* 2> "$shl/warnings" | sed 's/^shlibs:Depends=//' > "$shl/depends") || { cat "$shl/warnings"; exit 1; }
cat "$shl/warnings"
depends=$(cat "$shl/depends")
# The symbol-based minimums are lower bounds of what the binaries use; the supported baseline (AC-9.9) is stricter.
depends=$(printf '%s' "$depends" | sed -e 's/libgtk-4-1 ([^)]*)/libgtk-4-1 (>= 4.14)/' \
  -e 's/libadwaita-1-0 ([^)]*)/libadwaita-1-0 (>= 1.5)/')
# libglib2.0-bin: provides glib-compile-schemas for the glib trigger that compiles our GSettings schema after install;
# without it the schema would stay uncompiled and the app would not persist its settings. Found in the install test.
depends="$depends, libglib2.0-bin"
echo "Depends: $depends"

size=$(du -sk --exclude=DEBIAN "$root" | cut -f1)
cat > "$root/DEBIAN/control" <<CTRL
Package: daidalos
Version: $DEB_VERSION
Architecture: amd64
Maintainer: $MAINTAINER
Installed-Size: $size
Depends: $depends
Section: graphics
Priority: optional
Homepage: $HOMEPAGE
Description: Parametric 3D modeling for 3D printing
 Daidalos is a parametric 3D modeler for designing printable parts: sketches
 with constraints, a parametric timeline, solid features, and STL, 3MF and
 STEP import and export. It uses a private copy of OpenCascade (installed
 in /usr/lib/daidalos) and does not replace any system library.
CTRL

# Deterministic modes and file times (ownership: dpkg-deb --root-owner-group), md5sums for dpkg --verify.
find "$root" -type d -exec chmod 0755 {} +
find "$root" -type f -exec chmod 0644 {} +
chmod 0755 "$root$priv/daidalos" "$root$priv/daidalos-stepworker"
(cd "$root" && find usr -type f | sort | xargs md5sum > DEBIAN/md5sums)
chmod 0644 "$root/DEBIAN/md5sums"
find "$root" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
mkdir -p /dist
deb="/dist/daidalos_${DEB_VERSION}_amd64.deb"
dpkg-deb --build --root-owner-group -Zxz "$root" "$deb"
dpkg-deb --info "$deb" | sed -n '1,/Description/p'
ls -l "$deb"

# Lintian: errors fail the build; warnings are listed (accepted ones are documented in the README).
lintian --no-tag-display-limit --display-info "$deb" | tee /work/lintian.txt || true
if grep -q '^E:' /work/lintian.txt; then echo "lintian reported errors" >&2; exit 1; fi
