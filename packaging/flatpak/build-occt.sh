#!/usr/bin/env bash
# Builds the OpenCascade archive of the Flatpak (T-45) and optionally publishes it as a release. See README.md.
#
#   packaging/flatpak/build-occt.sh            builds dist/occt/<archive> and writes its sha256 into occt.env
#   packaging/flatpak/build-occt.sh --upload   also creates the release <OCCT_RELEASE_TAG> with the archive (gh)
#
# Run it when OpenCascade, the runtime (GNOME 51) or the module (occt-module.yml) changes: raise the revision at the end
# of OCCT_RELEASE_TAG (and the version in the names) in occt.env first, and commit occt.env afterwards. It takes
# about as long as the first full build (15 to 90 minutes, depending on the machine).
# Environment: FLATPAK_BUILDER_ARGS (extra flatpak-builder arguments, for example `--install-deps-from=flathub`).
# Needs: flatpak, flatpak-builder, tar, xz, sha256sum; gh for --upload.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
work="$here/build"
out="$repo/dist/occt"
upload=false
case "${1:-}" in
  '') ;;
  --upload) upload=true ;;
  *) echo "usage: $0 [--upload]" >&2; exit 2 ;;
esac

for tool in flatpak flatpak-builder tar xz sha256sum; do
  command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 1; }
done
$upload && { command -v gh >/dev/null || { echo "missing tool: gh" >&2; exit 1; }; }

# shellcheck source=occt.env
source "$here/occt.env"
epoch="$(git -C "$repo" log -1 --format=%ct)"

# 1. Build only the OpenCascade module; --build-only stops before the cleanup and finish phases, so /app keeps the
#    headers and CMake files that the application needs when it is compiled.
mkdir -p "$work/occt-state" "$out"
# shellcheck disable=SC2086
flatpak-builder --user --force-clean --build-only --state-dir="$work/occt-state" ${FLATPAK_BUILDER_ARGS:-} \
  "$work/occt-build-dir" "$here/occt-build.yml"

# 2. Pack /app of that build, with fixed owner, order and time, so the same build gives the same bytes.
archive="$out/$OCCT_ARCHIVE"
tar --create --directory="$work/occt-build-dir/files" --sort=name --owner=0 --group=0 --numeric-owner \
  --mtime="@$epoch" . | xz --threads=0 -9 > "$archive"
sha="$(sha256sum "$archive" | cut -d' ' -f1)"
sed -i "s/^OCCT_SHA256=.*/OCCT_SHA256=$sha/" "$here/occt.env"
echo "Built $archive"
echo "sha256 $sha (written to occt.env: commit it)"

# 3. Publish. Not a draft: CI downloads it with the token of the workflow, and a draft is invisible to that token.
if $upload; then
  gh release create "$OCCT_RELEASE_TAG" "$archive" --repo "$OCCT_REPO" --target main --prerelease --latest=false \
    --title "OpenCascade for the Flatpak ($OCCT_RELEASE_TAG)" \
    --notes "Prebuilt OpenCascade for packaging/flatpak, built by packaging/flatpak/build-occt.sh. sha256 $sha"
fi
