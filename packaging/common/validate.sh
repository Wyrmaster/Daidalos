#!/usr/bin/env bash
# Validates the shared packaging data (T-44): desktop file, AppStream metainfo and the GSettings schema.
# Needs desktop-file-validate (desktop-file-utils), appstreamcli (appstream) and glib-compile-schemas (glib2).
set -euo pipefail

common="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$common/../.." && pwd)"
app_id=io.github.Wyrmaster.Daidalos

desktop-file-validate "$common/$app_id.desktop"
appstreamcli validate --no-net "$common/$app_id.metainfo.xml"
glib-compile-schemas --strict --dry-run "$repo/crates/daidalos-app/data"
echo "packaging data is valid"
