#!/usr/bin/env bash
# Builds dist/daidalos-<version>.<build>-x86_64.flatpak (T-45). See README.md.
#
#   packaging/flatpak/build.sh
#
# Environment: DAIDALOS_BUILD (build number, default 0), FLATPAK_BUILDER_ARGS (extra flatpak-builder arguments, for
# example `--install-deps-from=flathub`), BRANCH (default stable).
# Needs: flatpak, flatpak-builder, cargo, git, tar; the GNOME 51 platform and SDK and the rust-stable 26.08
# extension (see README.md); gh (or curl) for the prebuilt OpenCascade archive, see build-occt.sh. Network is only used to
# vendor the crates and to download that archive.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
here="$repo/packaging/flatpak"
work="$here/build"
dist="$repo/dist"
app_id=io.github.Wyrmaster.Daidalos
build_number="${DAIDALOS_BUILD:-0}"
branch="${BRANCH:-stable}"

for tool in flatpak flatpak-builder cargo git tar; do
  command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 1; }
done

# Version, as in packaging/debian/build-deb.sh: <tag>.<build>; a build off the tag appends +git<commits>.<sha>.
describe="$(git -C "$repo" describe --tags --match 'v*.*.*' --long 2>/dev/null || true)"
sha="$(git -C "$repo" rev-parse --short=9 HEAD)"
if [[ "$describe" =~ ^v([0-9]+\.[0-9]+\.[0-9]+)-([0-9]+)-g[0-9a-f]+$ ]]; then
  base="${BASH_REMATCH[1]}"
  distance="${BASH_REMATCH[2]}"
else
  base="0.0.0"
  distance="$(git -C "$repo" rev-list --count HEAD)"
fi
version="$base.$build_number"
[[ "$distance" == 0 ]] || version="$version+git$distance.$sha"
epoch="${SOURCE_DATE_EPOCH:-$(git -C "$repo" log -1 --format=%ct)}"

# 1. Stage the sources: tracked and new (not ignored) files of the working tree, without target/, dist/ or .git.
#    A fresh git repository with the tag v<base> gives build.rs its version (git describe).
rm -rf "$work/src"
mkdir -p "$work/src" "$dist"
(cd "$repo" && { git ls-files; git ls-files --others --exclude-standard; } | sort -u \
  | while IFS= read -r file; do [[ -e "$file" || -L "$file" ]] && printf '%s\n' "$file"; done \
  | tar --create --files-from=- ) | tar --extract --directory="$work/src"
cat > "$work/src/packaging/flatpak/build.env" <<ENV
DAIDALOS_VERSION=$base
DAIDALOS_BUILD_NUMBER=$build_number
RELEASE_DATE=$(date -u -d "@$epoch" +%Y-%m-%d)
ENV
git -C "$work/src" init -q
git -C "$work/src" add -A
git -C "$work/src" -c user.name=flatpak -c user.email=flatpak@invalid commit -q -m "staged sources"
git -C "$work/src" tag "v$base"

# 2. Vendor the crates (needs the network the first time; the result is cached by the hash of Cargo.lock and the
#    manifests, and the Flatpak build itself runs offline).
key="$(cat "$repo/Cargo.lock" "$repo"/Cargo.toml "$repo"/crates/*/Cargo.toml | sha256sum | cut -d' ' -f1)"
if [[ ! -f "$work/vendor/.key" || "$(cat "$work/vendor/.key")" != "$key" ]]; then
  rm -rf "$work/vendor"
  (cd "$work/src" && cargo vendor --locked --versioned-dirs "$work/vendor" >/dev/null)
  echo "$key" > "$work/vendor/.key"
fi
# Cargo source replacement: the registry is replaced by the vendor directory (a path relative to the source tree).
# Cargo.lock has no git dependencies, so crates.io is the only source to replace.
cat > "$work/cargo-config.toml" <<'CONFIG'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CONFIG

# 3. The prebuilt OpenCascade archive (built and published by build-occt.sh; the tag, name and sha256 are pinned in
#    occt.env). gh downloads it from the release (the repository is private; in CI the token of the workflow is used),
#    and the sha256 is checked before the archive is staged for the manifest.
# shellcheck source=occt.env
source "$here/occt.env"
[[ -n "$OCCT_SHA256" ]] || { echo "occt.env has no OCCT_SHA256: run packaging/flatpak/build-occt.sh first" >&2; exit 1; }
mkdir -p "$work/occt"
cached="$work/occt/$OCCT_ARCHIVE"
if [[ ! -f "$cached" ]] || ! echo "$OCCT_SHA256  $cached" | sha256sum --check --status; then
  rm -f "$cached"
  if command -v gh >/dev/null; then
    gh release download "$OCCT_RELEASE_TAG" --repo "$OCCT_REPO" --pattern "$OCCT_ARCHIVE" --dir "$work/occt"
  else
    curl --fail --location --output "$cached" \
      "https://github.com/$OCCT_REPO/releases/download/$OCCT_RELEASE_TAG/$OCCT_ARCHIVE"
  fi
  echo "$OCCT_SHA256  $cached" | sha256sum --check --status \
    || { echo "$OCCT_ARCHIVE does not match the sha256 in occt.env" >&2; rm -f "$cached"; exit 1; }
fi
ln -f "$cached" "$work/occt/occt.tar.xz" 2>/dev/null || cp -f "$cached" "$work/occt/occt.tar.xz"

# 4. Build into a local repository and bundle it.
mkdir -p "$work/state"
# shellcheck disable=SC2086
flatpak-builder --user --force-clean --default-branch="$branch" --state-dir="$work/state" \
  --repo="$work/repo" ${FLATPAK_BUILDER_ARGS:-} "$work/build-dir" "$here/$app_id.yml"
bundle="$dist/daidalos-$version-x86_64.flatpak"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  "$work/repo" "$bundle" "$app_id" "$branch"
echo "Built $bundle"
