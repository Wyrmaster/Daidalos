# daidalos-app

The GTK4 / libadwaita application, binary `daidalos`. Author: Stefan Pichler, licence MIT.

## Modules (`src/`)

| File | Content |
|---|---|
| `main.rs` | Module list and `main`, nothing else |
| `app.rs` | `adw::Application` (id `io.github.Wyrmaster.Daidalos`), command line (`parse_options`), `app.quit/about/preferences`, accelerators |
| `window.rs` | Main window: `adw::ToolbarView`, two nested `adw::OverlaySplitView`, breakpoints, `win.*` actions, `LayoutKeeper` (debounced layout saving) |
| `header.rs` | Header bar: panel toggles, New/Open/Save and Undo/Redo (disabled placeholders), main menu |
| `panels.rs` | Placeholders with `adw::StatusPage` empty states: `ViewportPlaceholder` (replaced by the GL viewport in T-29), browser, properties, timeline bar |
| `style.rs` | `Palette` and the pure function `palette(dark, accent)`; `current_palette` reads the `adw::StyleManager` |
| `settings.rs` | `WindowLayout` (pure, clamped), `MeshPreset`, `LayoutStore` (GSettings with memory fallback) |
| `about.rs` | `adw::AboutDialog`, shows the build-time `DAIDALOS_VERSION` (major.minor.patch) |
| `shortcuts.rs` | Keyboard shortcuts dialog (`adw::ShortcutsDialog`), accelerators read from the actions |
| `smoke.rs` | Smoke mode: drives the window and prints a report |
| `build.rs` | Version from the git tag (`DAIDALOS_VERSION`, `DAIDALOS_BUILD`), compiles the GSettings schema |

Layout: the browser (left) and the properties panel (right) are `OverlaySplitView`s around the viewport; the timeline
bar is the bottom bar of the toolbar view. Below 1000 sp the properties panel becomes an overlay, below 700 sp both do
(only the last matching `Breakpoint` is active, so the narrower one lists both splits). Keys: F9 browser, Shift+F9
properties, Ctrl+Q quit, Ctrl+N/O/S/Z, Ctrl+Shift+Z (placeholders until the features exist).

## Dependencies

`gtk4 =0.11.5` (feature `v4_20`) and `libadwaita =0.9.2` (feature `v1_8`) are the newest published gtk4-rs crates; they
pull `glib`/`gio`/`gdk4` 0.22.11. The installed GTK is 4.24 and libadwaita 1.10, the feature levels are kept lower on
purpose so the Flatpak runtime (GNOME 50) fits too. `glib`, `gio` and `gdk` come through the `gtk` re-exports.

## Run

```
cargo run -p daidalos-app            # normal start
```

## Smoke mode

```
timeout 20 target/debug/daidalos --smoke
DAIDALOS_SCREENSHOT_DIR=/some/dir timeout 20 target/debug/daidalos --smoke   # also writes shell-dark.png, shell-light.png
```

There is deliberately no environment variable for smoke mode (a stray one would turn every launch into a smoke run). The run is `NON_UNIQUE`, so it neither forwards to a running Daidalos nor gets swallowed by one. Without a display it prints `smoke: SKIPPED (no display)` and exits 77. A screenshot that cannot be written fails the run.

Builds the window, presents it, runs about two seconds and checks: panel toggle actions, light/dark switching and
palette, about dialog (version without build number), breakpoints at 640 px width, layout round-trip through the
store. Prints one `ok`/`FAIL` line per check and exits 0 only when everything passed. It uses a memory settings
backend, so it never changes the real settings. `cargo test` runs it once (`tests/smoke.rs`, with a watchdog thread instead of `timeout`) when a display variable is set and
the display opens (exit 77 = skipped); the screenshots are rendered by GTK itself (`WidgetPaintable` + renderer), no external tool needed.

## Settings

Schema: `data/io.github.Wyrmaster.Daidalos.gschema.xml` (window size and maximized state, panel visibility and widths,
mesh preset). `build.rs` compiles it (`--strict`) into `OUT_DIR/schemas`; debug builds bake that path in (untrusted
load), release builds do not, so no installation is needed in development. Lookup order: `GSETTINGS_SCHEMA_DIR` (a path
list), the build directory (debug only), the installed schemas. Unit tests compare the schema XML with the Rust constants. When none has the
schema (for example `glib-compile-schemas` was missing), the store keeps the layout in memory only and the app still
starts. Stored values are always clamped (`WindowLayout::clamped`). Changes are saved 500 ms after the last one and on
close. For a system install copy the file to `/usr/share/glib-2.0/schemas/` and run `glib-compile-schemas` there (the
Flatpak does this in T-45).

## Comparison with Stencil (T-28)

Planned: run `flatpak`/installed Stencil and `daidalos` side by side, compare header bar height, button spacing, icon
style and sidebar widths in light and dark mode, using the screenshots from smoke mode next to a screenshot of Stencil,
and adjust `header.rs`, `panels.rs` and the CSS there.

## Known limits

- The version logic of `build/version.rs` is unit-tested in `tests/version.rs`.
- Window size is saved on close and on panel/maximize changes, not on every resize.
- Panel widths are stored and applied at start but cannot be resized by the user yet.
- The app icon is a placeholder (`applications-engineering`) until T-44.
