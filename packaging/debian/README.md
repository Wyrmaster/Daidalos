# Debian package (T-51)

Builds and tests `daidalos_<version>_amd64.deb` for Debian 13 (trixie) and Ubuntu 24.04 LTS and newer (amd64 only).

| File | Purpose |
|---|---|
| `Containerfile.build` | Build image `daidalos-build-ubuntu2404:occt79`: Ubuntu 24.04, private OpenCascade 7.9.3 in `/opt/occt`, GTK 4.14 / libadwaita 1.5 dev packages, Rust (T-50) |
| `build-deb.sh` | Host script: builds the image if missing, derives the version, runs `container-build.sh` in the image |
| `container-build.sh` | Runs in the image: release build, package tree, `Depends` with `dpkg-shlibdeps`, `dpkg-deb`, lintian |
| `test-install.sh` | Host script: runs `container-test.sh` in fresh `debian:trixie` and `ubuntu:24.04` containers |
| `container-test.sh` | Runs in the test container: install, checks, manual files (T-64), smoke test (its `manual` part opens the embedded manual via the Help action, which has F1 as its accelerator), purge |
| `../common/` | Shared data (desktop file, metainfo, icons), also used by the Flatpak (T-45) |
| `check-real-input.sh` | Host script: runs the smoke part `flow` (real pointer and key events, private compositor) against the installed package (T-79) |
| `smoke-baseline.sh` | Smoke test of a development build on the baseline distributions (T-50) |

## Build and test

```
packaging/debian/build-deb.sh       # writes dist/daidalos_<version>_amd64.deb (dist/ is gitignored)
packaging/debian/test-install.sh    # installs it in debian:trixie and ubuntu:24.04, runs every `--smoke-part`, purges
```

CI (`.github/workflows/ci.yml`, job `deb`) runs `build-deb.sh` on every push and inspects the package with `dpkg-deb`;
`test-install.sh` is not run by CI because it runs the smoke parts (GUI tests, local before a release).

`build-deb.sh` needs podman (or docker: `CONTAINER_ENGINE=docker`, used by the release workflow) and network access (apt, crates.io). Environment: `DAIDALOS_BUILD` (build number, default 0),
`MAINTAINER`, `HOMEPAGE`, `IMAGE`, `DAIDALOS_CONTAINER_CARGO` (cargo registry cache). The cargo target directory is
`packaging/debian/build/target` (gitignored); the repository is mounted read-only.

## Version

`git describe --tags --match 'v*.*.*'` gives the tag. Package version = `<major.minor.patch>.<build>`, for example
`1.2.3.5` (`DAIDALOS_BUILD=5`). A build that is not exactly on the tag appends `+git<commits since the tag>.<sha>`
(`1.2.3.5+git12.abcdef123`), which sorts after the release it follows. Without any tag the base is `0.0.0` and the
count is that of all commits (`0.0.0.0+git26.a96c063a3`). `daidalos --version` prints `major.minor.patch` (the build
number only appears in the package version, AC-9.3).

## What the package contains

```
/usr/bin/daidalos                          symlink to ../lib/daidalos/daidalos
/usr/lib/daidalos/daidalos                 application (rpath $ORIGIN/lib)
/usr/lib/daidalos/daidalos-stepworker      STEP import worker, found beside current_exe() (the symlink is resolved)
/usr/lib/daidalos/lib/libTK*.so.7.9[.3]    exactly the OpenCascade libraries the binaries need (rpath $ORIGIN)
/usr/share/glib-2.0/schemas/...gschema.xml GSettings schema, compiled by the glib trigger
/usr/share/applications/io.github.Wyrmaster.Daidalos.desktop
/usr/share/metainfo/io.github.Wyrmaster.Daidalos.metainfo.xml   release entry generated from the package version
/usr/share/icons/hicolor/scalable/apps/io.github.Wyrmaster.Daidalos.svg            drafting compass (option 5)
/usr/share/icons/hicolor/symbolic/apps/io.github.Wyrmaster.Daidalos-symbolic.svg
/usr/share/doc/daidalos/{copyright,changelog.gz}
/usr/share/doc/daidalos/manual/*.md        the manual pages (T-64), the same files as docs/manual/
/usr/share/doc/daidalos/manual/images/*.png  their images
```

OpenCascade is private: nothing in `/usr/lib` is replaced, and no OCCT, DRAW, Qt or CGNS package is needed.
`changelog.gz` (not `changelog.Debian.gz`) because the package is native (no Debian revision), as lintian requires.

## Depends

Computed with `dpkg-shlibdeps` against the final binaries and the private library directory, then reviewed:

```
libadwaita-1-0 (>= 1.5), libc6 (>= 2.39), libcairo2, libfontconfig1, libfreetype6, libgcc-s1, libglib2.0-0t64,
libgraphene-1.0-0, libgtk-4-1 (>= 4.14), libstdc++6 (>= 13.1), libglib2.0-bin
```

- The tool derives `libgtk-4-1 (>= 4.13.5)` and `libadwaita-1-0 (>= 1.5~beta)` from symbols; the script sets the
  supported baseline 4.14 / 1.5 (AC-9.9).
- `libglib2.0-bin` is added by hand: it provides `glib-compile-schemas`. Installing a file in
  `/usr/share/glib-2.0/schemas` activates the glib trigger (declared by `libglib2.0-0t64`), which compiles the schema, but
  only when that tool exists. With `--no-install-recommends` on trixie it is not installed otherwise, the schema stays
  uncompiled and the app would not save its layout. The install test caught this. No maintainer scripts are needed.
- `libc6 (>= 2.39)` comes from building on Ubuntu 24.04, the oldest target; Debian 13 has 2.41.
- No `-dev`, OpenCascade, Qt, CGNS, Tcl/Tk or X server package. `libepoxy0` is not listed because the binary does not
  link it; GTK pulls what is needed. No `Recommends`.

## Lintian

The build runs lintian and fails on any `E:`. Accepted:

- `W: no-manual-page`: no man page yet.
- `I: hardening-no-bindnow`, `hardening-no-fortify-functions`, `binary-has-unneeded-section .comment`,
  `spelling-error-in-binary`, `no-md5sums...`: information only (OpenCascade is built unmodified in the image; the Rust
  binaries do not use fortify).

## Placeholder and open points

- The maintainer is `Stefan Pichler <maintainer@invalid.example>` and the homepage `https://example.invalid/daidalos`:
  set the real values with `MAINTAINER` and `HOMEPAGE` (or change the defaults in `build-deb.sh`).
- The mounted work directory may not keep file modes (NTFS/exFAT), so the package tree is assembled on the container's
  own file system (`/tmp/pkg`).
- Desktop file, metainfo and icons live in `packaging/common/` (T-44, validated by `packaging/common/validate.sh`). Reuse for T-45 (the install layout, `$ORIGIN` rpath and OCCT library
  selection logic in `container-build.sh`).
