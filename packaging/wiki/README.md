# Wiki sync

`sync-wiki.sh` publishes the manual (`docs/manual/`) to the GitHub wiki of the repository. `docs/manual/` stays the only
place where the manual is edited; the wiki is generated from it and must not be edited by hand.

## First time: create the wiki repository

GitHub creates the wiki's git repository (`<repository>.wiki.git`) only when the first page is saved in the web UI.
Open the repository on GitHub, choose the Wiki tab (the wiki feature has to be enabled in the repository
settings), click "Create the first page" and save any text. The script replaces that page afterwards. Until then
the script stops with "cannot clone".

## Run it

```
packaging/wiki/sync-wiki.sh                       # dry run: clones the wiki, generates, lists what would change
packaging/wiki/sync-wiki.sh --out /some/dir       # the same, and also leaves the generated tree in /some/dir
packaging/wiki/sync-wiki.sh --push                # commits the changes and pushes them (a normal push, never forced)
packaging/wiki/sync-wiki.sh --no-clone --out DIR  # only generate into DIR; no network (for tests)
```

Without `--push` nothing is committed or pushed. With nothing changed there is no commit. The wiki URL defaults to the
`origin` URL plus `.wiki.git` (`--wiki-url` overrides it); the repository's web address (`--repo-url`) defaults to the
`origin` URL without `.git`. Credentials in the URL (`user:token@`) are stripped from the repository address, the
sidebar link and all messages. Git never asks for a password (`GIT_TERMINAL_PROMPT=0`); a missing or private wiki gives
an error. Pushing needs write access to the repository.

> [!WARNING]
> Every wiki page whose name equals a generated page (`Home`, `Getting-started`, `Tool-reference`, `Files-and-export`,
> `Shortcuts`, `Troubleshooting`, `_Sidebar`) is overwritten, including the first page created in the web UI. Do not
> keep your own text in these pages.

## What is generated

- `Home.md` from `index.md`, and one page per manual page with a wiki-style name: `Getting-started`, `Tool-reference`,
  `Files-and-export`, `Shortcuts`, `Troubleshooting`.
- `_Sidebar.md` with the contents.
- `images/`, the images of `docs/manual/images/` copied into the wiki's `images/` folder; the image links stay
  `images/<name>.png` and render in the wiki. Images that the manual no longer has are not removed from the wiki.
- A footer on every page: "This page is generated from docs/manual in the main repository; edit it there."

Link rewriting: `](page.md#anchor)` becomes `](Page#anchor)` (anchors are the same on the wiki); links that leave the
manual (`../...`) become absolute links `<repository>/blob/main/...`. Pages that carry the footer and are no longer in
the manual are removed on the next run; other files of the wiki are left alone.
