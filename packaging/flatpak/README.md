# Flatpak (T-45)

Builds `dist/daidalos-<version>-x86_64.flatpak` for the app id `io.github.Wyrmaster.Daidalos` (amd64 only).

| File | Purpose |
|---|---|
| `io.github.Wyrmaster.Daidalos.yml` | Manifest: GNOME 51, `rust-stable`, modules `opencascade` and `daidalos` |
| `build.sh` | Host script: stages sources, vendors crates, fetches the prebuilt OpenCascade archive, runs `flatpak-builder`, writes the bundle to `dist/` |
| `build-occt.sh` | Builds the OpenCascade archive (once per OpenCascade or runtime change) and publishes it as a release |
| `occt-module.yml`, `occt-build.yml` | The OpenCascade module and the wrapper manifest that `build-occt.sh` builds |
| `occt.env` | Pins the release tag, archive name and sha256 of the prebuilt OpenCascade |
| `install.sh` | Runs inside the build: release build, installation of binaries, schema, desktop file, metainfo, icons |
| `../common/` | Shared data (desktop file, metainfo, icons), also used by the Debian package |

## Prerequisites (Fedora)

```
sudo dnf install flatpak flatpak-builder cargo git
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.gnome.Platform//51 org.gnome.Sdk//51 org.freedesktop.Sdk.Extension.rust-stable//26.08
```

(or run `build.sh` with `FLATPAK_BUILDER_ARGS=--install-deps-from=flathub`.)

## Build, install, run

```
packaging/flatpak/build.sh                                  # writes dist/daidalos-<version>-x86_64.flatpak
flatpak install --user dist/daidalos-*.flatpak
flatpak run io.github.Wyrmaster.Daidalos
flatpak run io.github.Wyrmaster.Daidalos --smoke            # self test (needs a display)
packaging/flatpak/check-install.sh                          # manual files installed, manual smoke part (needs a display)
DAIDALOS_REAL_INPUT=1 packaging/flatpak/check-install.sh    # also the smoke part `flow` with real input in a private compositor (needs mutter)
flatpak uninstall --user io.github.Wyrmaster.Daidalos       # add --delete-data to remove ~/.var/app/<id>
```

OpenCascade is not compiled by this build: `build.sh` downloads the prebuilt archive (see the next section), so a bundle
takes a few minutes. Environment: `DAIDALOS_BUILD` (build number,
default 0), `FLATPAK_BUILDER_ARGS`, `BRANCH` (default `stable`). Where `rofiles-fuse` cannot be mounted (error
`Failure spawning rofiles-fuse`) use `FLATPAK_BUILDER_ARGS=--disable-rofiles-fuse`; it is also needed in restricted
sandboxes and after a failure such as "Transport endpoint is not connected" or a `fusermount3` permission denied. The
bundle records the Flathub runtime repository (`--runtime-repo`), so `flatpak install` fetches the GNOME runtime by itself.

## The OpenCascade archive

Compiling OpenCascade takes 15 to 90 minutes, far more than the rest of the build, and a GitHub runner is too slow
(and too expensive in build minutes) for it. It is therefore built once and published as a release of this
repository; the Flatpak manifest uses it as a staged file.

- `occt.env` pins the release tag (`deps-occt-7.9.3-gnome51-1`), the archive name and its sha256. `build.sh` downloads
  the archive with `gh release download` (the repository is private; in CI with the token of the workflow, without `gh`
  with `curl`), checks the sha256 and stages it as `build/occt/occt.tar.xz`. A mismatch stops the build.
- The archive is `/app` of a build of `occt-module.yml` in the GNOME 51 SDK, headers and CMake files included (the
  application compiles against them; the manifest removes them again at the end). Only the toolkits the kernel needs
  are built.
- To publish a new one (new OpenCascade version, new runtime, other CMake options): change `occt-module.yml` and the
  names and the revision in `occt.env`, run `packaging/flatpak/build-occt.sh --upload` (needs `gh`; it writes the new
  sha256 into `occt.env`), and commit `occt.env`. The release is a pre-release and not a draft, because the token of
  a workflow cannot see draft assets. Run it without `--upload` to only build the archive in `dist/occt/`.

## Offline build and vendored crates

`build.sh` runs `cargo vendor --locked --versioned-dirs` on the staged sources (the versions are those of the pinned
`Cargo.lock`; the result is cached in `packaging/flatpak/build/vendor` and reused while `Cargo.lock` and the manifests
stay the same) and writes a cargo source replacement (`build/cargo-config.toml`). The build then runs with
`cargo build --locked --offline` and without network access. The only download is the OpenCascade archive, which
`flatpak-builder` fetches (checked by sha256) before the build starts; `flatpak-builder --download-only` prefetches it.
Nothing generated is committed: `packaging/flatpak/build/` is ignored by git.

## Version

As in the Debian package: `git describe --tags --match 'v*.*.*'` gives the tag; the bundle is named
`daidalos-<major.minor.patch>.<build>[+git<commits>.<sha>]-x86_64.flatpak`. The staged source tree gets its own git
repository with the tag, so `build.rs` derives the version as usual (`daidalos --version` prints
`major.minor.patch`). The metainfo gets its `<releases>` entry from that version when installing (the repository file
has none). Without any tag the version is `0.0.0`.

## Layout in the sandbox

```
/app/bin/daidalos                    application
/app/bin/daidalos-stepworker         STEP import worker, found beside current_exe() (no DAIDALOS_STEP_WORKER needed)
/app/lib/libTK*.so.7.9[.3]           exactly the OpenCascade libraries the binaries need (found in /app/lib)
/app/share/glib-2.0/schemas/         GSettings schema, compiled at build time
/app/share/{applications,metainfo,icons}/...
```

## The manual (T-64)

The Markdown pages and images of `docs/manual/` are installed in `/app/share/doc/io.github.Wyrmaster.Daidalos/manual/`
(`install.sh`). The application shows its own embedded copy (F1, or Help in the main menu); `check-install.sh` checks that the installed files
equal the repository's and that the smoke part `manual` (it opens the embedded manual via the Help action, which has F1 as its accelerator, and
draws every page with its images) passes in the installed application. The installed files themselves are proven by the
comparison, the smoke part tests the embedded copy.

## Permissions

Only `--share=ipc`, `--socket=wayland`, `--socket=fallback-x11` and `--device=dri`. No filesystem access:

- Files are opened and saved through the file chooser portal (GTK uses it automatically inside a sandbox); the app
  only gets the files the user picks (document portal).
- Autosave and crash recovery files live under `$XDG_STATE_HOME`, which the sandbox maps to
  `~/.var/app/io.github.Wyrmaster.Daidalos/.local/state/daidalos/recovery`.
- Settings (window layout and so on) use GSettings with the keyfile backend of the sandbox
  (`~/.var/app/io.github.Wyrmaster.Daidalos/config/glib-2.0/settings/keyfile`).

## Validation

```
packaging/common/validate.sh                      # desktop file, metainfo, schema
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest \
  packaging/flatpak/io.github.Wyrmaster.Daidalos.yml
```

The second command needs `flatpak install flathub org.flatpak.Builder`.

## CI

`.github/workflows/release.yml` (job `flatpak`) builds the bundle on a version tag on the `ubuntu-24.04` runner
(`flatpak` and `flatpak-builder` from apt, an AppArmor sysctl for bubblewrap, `--disable-rofiles-fuse`) and attaches it
to the draft release together with the `.deb`. `elfutils` is installed on the runner (flatpak-builder runs `eu-strip` and
`eu-elfcompress`). OpenCascade is not compiled there: the job downloads the prebuilt archive named in `occt.env`, so only
Daidalos is built. The image `ghcr.io/flathub-infra/flatpak-github-actions:gnome-51` exists
but is not used: it is built from the flatpak-builder-lint application and has no cargo or package manager to rely on.
