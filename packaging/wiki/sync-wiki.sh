#!/bin/sh
# Publishes docs/manual/ to the GitHub wiki of the repository. docs/manual/ stays the only place where the manual is
# edited; the wiki pages are generated from it. See README.md in this folder.
#
#   packaging/wiki/sync-wiki.sh                    dry run: clone, generate, show what would change
#   packaging/wiki/sync-wiki.sh --out DIR          also leave the generated tree in DIR
#   packaging/wiki/sync-wiki.sh --no-clone --out DIR   only generate into DIR (no network, no git)
#   packaging/wiki/sync-wiki.sh --push             commit the changes and push them (never forced)
#
# Options: --wiki-url URL (default: origin URL without .git, plus .wiki.git), --repo-url URL (the web address of the
# repository, used for links that leave the manual; default: origin URL without .git).
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
manual="$repo/docs/manual"
marker='This page is generated from docs/manual in the main repository; edit it there'

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# Never prompt for a user name or password: a missing or private wiki gives an error instead.
export GIT_TERMINAL_PROMPT=0

# A URL without credentials (user:token@host), so that they never reach a generated file or a message.
strip_userinfo() {
  printf '%s' "$1" | sed -E 's#^(https?://)[^/@]*@#\1#'
}

usage() {
  sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
}

out=''
push=0
clone=1
wiki_url=''
repo_url=''
while [ "$#" -gt 0 ]; do
  case "$1" in
    --out) [ "$#" -ge 2 ] || { usage >&2; exit 2; }; out="$2"; shift 2 ;;
    --push) push=1; shift ;;
    --no-clone) clone=0; shift ;;
    --wiki-url) [ "$#" -ge 2 ] || { usage >&2; exit 2; }; wiki_url="$2"; shift 2 ;;
    --repo-url) [ "$#" -ge 2 ] || { usage >&2; exit 2; }; repo_url="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if [ "$clone" = 0 ] && { [ -z "$out" ] || [ "$push" = 1 ]; }; then
  echo "--no-clone needs --out DIR and cannot be combined with --push" >&2
  exit 2
fi

# The web address of the repository: https://github.com/OWNER/REPO (from the origin remote unless given).
if [ -z "$repo_url" ]; then
  origin="$(git -C "$repo" remote get-url origin 2>/dev/null || true)"
  [ -n "$origin" ] || { echo "no origin remote; pass --repo-url" >&2; exit 2; }
  repo_url="$(printf '%s' "$origin" | sed -E 's#^git@([^:]+):#https://\1/#; s#^ssh://git@([^/]+)/#https://\1/#; s#\.git$##')"
fi
repo_url="$(strip_userinfo "${repo_url%/}")"
# An explicit --wiki-url is used for the clone as given (it may carry credentials) but is never printed.
[ -n "$wiki_url" ] || wiki_url="$repo_url.wiki.git"

# Wiki page name of a manual file: index -> Home, getting-started -> Getting-started.
page_name() {
  case "$1" in
    index) echo Home ;;
    *) printf '%s%s\n' "$(printf '%s' "$1" | cut -c1 | tr 'a-z' 'A-Z')" "$(printf '%s' "$1" | cut -c2-)" ;;
  esac
}

# Title of a manual file: its first heading.
title_of() {
  sed -n 's/^# //p' "$manual/$1.md" | head -n 1
}

# Writes the wiki pages, the sidebar and the images into $1.
generate() {
  dest="$1"
  mkdir -p "$dest"
  # Remove what an earlier run generated (pages carrying the marker, the images), so deleted pages disappear.
  for old in "$dest"/*.md; do
    [ -e "$old" ] || continue
    if grep -qF "$marker" "$old"; then rm -f "$old"; fi
  done
  # The images are copied over the wiki's own images folder; images of an earlier run that the manual no longer has
  # stay (see README.md).
  mkdir -p "$dest/images"
  cp -R "$manual/images/." "$dest/images/"

  # One sed script: links to other manual pages become wiki page links (the #anchor stays), links that leave the
  # manual (../something) become absolute links into the repository.
  script="$work/links.sed"
  : > "$script"
  for file in "$manual"/*.md; do
    base="$(basename "$file" .md)"
    printf 's#\\]\\(%s\\.md([)\\#])#](%s\\1#g\n' "$base" "$(page_name "$base")" >> "$script"
  done
  printf 's#\\]\\((\\.\\./)+#](%s/blob/main/#g\n' "$repo_url" >> "$script"

  for file in "$manual"/*.md; do
    base="$(basename "$file" .md)"
    {
      sed -E -f "$script" "$file"
      printf '\n---\n\n*%s.*\n' "$marker"
    } > "$dest/$(page_name "$base").md"
  done

  {
    echo "**[$(title_of index)](Home)**"
    echo
    # The order of docs/manual/index.md; a page missing from this list is still listed, after these.
    for base in getting-started tool-reference files-and-export shortcuts troubleshooting; do
      echo "- [$(title_of "$base")]($(page_name "$base"))"
    done
    for file in "$manual"/*.md; do
      base="$(basename "$file" .md)"
      case "$base" in index|getting-started|tool-reference|files-and-export|shortcuts|troubleshooting) continue ;; esac
      echo "- [$(title_of "$base")]($(page_name "$base"))"
    done
    echo
    echo "[Source repository]($repo_url)"
    printf '\n---\n\n*%s.*\n' "$marker"
  } > "$dest/_Sidebar.md"
}

if [ "$clone" = 0 ]; then
  generate "$out"
  echo "generated the wiki tree in $out (no clone, nothing to compare or push)"
  exit 0
fi

if ! git clone --quiet "$wiki_url" "$work/wiki" 2>"$work/clone.err"; then
  sed -E 's#(https?://)[^/@ ]*@#\1#g' "$work/clone.err" >&2
  echo "cannot clone the wiki repository. A new wiki has no repository until its first page is saved in the web UI;" >&2
  echo "see packaging/wiki/README.md." >&2
  exit 1
fi
generate "$work/wiki"
[ -z "$out" ] || { generate "$out"; echo "generated tree also written to $out"; }

git -C "$work/wiki" add -A
if git -C "$work/wiki" diff --cached --quiet; then
  echo "the wiki is up to date; nothing to do"
  exit 0
fi
git -C "$work/wiki" status --short
if [ "$push" = 1 ]; then
  git -C "$work/wiki" commit --quiet -m "Update the manual from docs/manual ($(git -C "$repo" rev-parse --short HEAD))"
  git -C "$work/wiki" push --quiet
  echo "pushed to $(strip_userinfo "$wiki_url")"
else
  echo "dry run: the changes above would be committed and pushed with --push"
fi
