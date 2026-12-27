# daidalos-app

The GTK4 / libadwaita application, binary `daidalos`. Author: Stefan Pichler, licence MIT.

## Modules (`src/`)

| File | Content |
|---|---|
| `main.rs` | Module list and `main`, nothing else |
| `app.rs` | `adw::Application` (id `io.github.Wyrmaster.Daidalos`), command line (`parse_options`: `--smoke`, `--demo <name>`), `app.quit/about/preferences`, accelerators |
| `window.rs` | Main window: `adw::ToolbarView`, two nested `adw::OverlaySplitView`, breakpoints, `win.*` actions, `LayoutKeeper` (debounced layout saving) |
| `header.rs` | Header bar: panel toggles, New/Open/Save and Undo/Redo (disabled placeholders), View menu, main menu |
| `panels.rs` | `PanelStyle` (palette CSS for the viewport area and the sidebars), placeholders with `adw::StatusPage` empty states: browser, properties, timeline bar |
| `style.rs` | `Palette` and the pure function `palette(dark, accent)`; `current_palette` reads the `adw::StyleManager` |
| `settings.rs` | `WindowLayout` (pure, clamped), `MeshPreset`, `LayoutStore` (GSettings with memory fallback) |
| `about.rs` | `adw::AboutDialog`, shows the build-time `DAIDALOS_VERSION` (major.minor.patch) |
| `shortcuts.rs` | Keyboard shortcuts dialog (`adw::ShortcutsDialog`), accelerators read from the actions |
| `smoke.rs` | Smoke mode: drives the window and prints a report (async sequence on the main loop) |
| `smoke_gl.rs` | The viewport part of the smoke run: demo bracket, frame read-back and checks, screenshots (T-29, T-30) |
| `viewport/` | The 3D viewport, see below (T-29, T-30) |
| `build.rs` | Version from the git tag (`DAIDALOS_VERSION`, `DAIDALOS_BUILD`), compiles the GSettings schema |

Layout: the browser (left) and the properties panel (right) are `OverlaySplitView`s around the viewport; the timeline
bar is the bottom bar of the toolbar view. Below 1000 sp the properties panel becomes an overlay, below 700 sp both do
(only the last matching `Breakpoint` is active, so the narrower one lists both splits). Keys: F9 browser, Shift+F9
properties, Ctrl+Q quit, Ctrl+N/O/S/Z, Ctrl+Shift+Z (placeholders until the features exist).

## Viewport (`src/viewport/`, T-29 and T-30)

The viewport is a `GtkGLArea` in a `GtkOverlay` (the overlay shows a message when there is no GL). Everything that can be
decided without GL is plain Rust with unit tests; only `gl/` talks to OpenGL.

| File | Content |
|---|---|
| `widget.rs` | `Viewport`: the GLArea, realize/render/unrealize, the model feed (`show_model`, `load_demo`, `set_quality`), camera commands, display options, frame capture for the smoke test |
| `camera.rs`, `pose.rs` | `Camera` (turntable/trackball orbit, pan, zoom to cursor, fit, perspective/orthographic, dynamic clip planes, rays, `project`), `Pose`, `Transition` (eased), `StandardView` |
| `cube.rs` | View cube: where it is drawn, pointer hit test, the 26 regions (6 faces, 12 edges, 8 corners) and the direction each selects |
| `controls.rs` | Gestures: drag, scroll, pinch, motion (the table below); pure `drag_action`, `scroll_action`, `scroll_zoom_factor`, `pinch_factor` |
| `actions.rs` | `win.view-*`, `win.shading`, `win.show-*` actions, accelerators, the View menu |
| `scene.rs` | `Scene` (bodies with `Arc<BodyGeometry>`, visibility, transform, display options), `SceneUpdate` (stale updates ignored), `ShadingMode`, grid spacing |
| `geometry.rs` | `BodyGeometry`: vertices, indices and edge segments from a kernel `Mesh` (solids) or a `MeshData` (imported meshes: creased normals, feature edges) |
| `job.rs` | Tessellation off the UI thread: `run_job`, `GeometryCache`; one `gio::spawn_blocking` task per body, the kernel lock only for that body |
| `cache.rs` | `BufferCache<K, T>`: which GPU buffers exist for which body and revision (generic, tested without GL) |
| `colors.rs` | `ViewportColors::from_palette`: every viewport colour from `style::Palette` (light/dark, accent) |
| `bounds.rs`, `demo.rs` | `Aabb`; the demo document `bracket` built in code (`--demo bracket`) |
| `gl/` | `loader.rs` (libepoxy by `dlopen`), `program.rs`, `shaders.rs`, `body.rs` (GPU buffers), `target.rs` (MSAA target), `cube_mesh.rs`, `labels.rs` (cairo label atlas), `renderer.rs` + `passes.rs` (frame) |

### Rendering

Forward renderer in this order: faces, origin planes, ground grid, edges, plane outlines and axes, view cube.

- **Faces**: Blinn-Phong with a headlight and a weaker fill light (both fixed to the camera), per-vertex normals as the
  kernel provides them (smooth on curved faces, sharp between faces because every face has its own vertices). Imported
  meshes get creased normals (35 degrees) and feature edges. Faces are pushed back with polygon offset so edges on them win.
- **Edges**: instanced screen-space quads (no geometry shader): every segment of the kernel's edge polylines is one
  instance of a 4-vertex strip, clipped at the camera plane, 1.5 px wide, opaque (the multisampled target smooths them).
- **Shading modes** (View menu, `win.shading`): shaded with edges (default), shaded, wireframe (all edges, no faces),
  hidden line (faces in the background colour fill the depth buffer, edges on top).
- **Grid**: a square on the plane z = 0 whose lines are computed per pixel: two decades at once (about 40 px apart), the
  finer one fades out, the whole grid fades with distance and at grazing angles. **Origin planes** XY/XZ/YZ are
  translucent quads with outlines, **axes** are the positive halves in red/green/blue. Sizes follow the model bounds
  (at least 50 mm). All three can be switched off in the View menu (AC-2.6).
- **MSAA**: GtkGLArea has no multisampling, so the frame is drawn into an own framebuffer with 4x multisampled colour
  and depth renderbuffers (falls back to 2x, 1x, and to drawing straight into GTK's framebuffer) and resolved with a blit.
- **HiDPI**: sizes in device pixels (`scale_factor`), line widths and the cube scale with it; pointer input is in logical pixels.
- **Buffers**: one vertex buffer, index buffer and edge instance buffer per body, in `BufferCache` keyed by body id and
  geometry revision. A body is uploaded only when its revision changed; a model that changes one body re-tessellates
  and re-uploads only that body (the tessellation cache compares the shape `Arc`).
- **Colours** come from `style::Palette` through `ViewportColors` and follow light/dark and the accent colour.

### Model feed

`Viewport::show_model(Arc<Model>)` starts a job: the layout (which bodies, visible or not) goes to the scene first, then
each body is tessellated in a thread-pool task (`Kernel::lock()` per body, mesh preset from the settings) and arrives as
a `SceneUpdate`. A newer model makes the older job stop before its next body (generation counter, the scene also ignores
stale updates). Old geometry keeps showing until the new one arrives. The first model is fitted into the view as soon as
the first body arrives. Mesh bodies (`MeshData`) go through the same path. `--demo bracket` builds a small document in
code (plate with rounded corners, two holes, a pocket, and a block as second body) and rebuilds it on a worker thread.

### Controls

| Input | Action |
|---|---|
| Left or middle mouse drag | Orbit (turntable: Z stays up, the view cannot flip over the poles) |
| Shift + left/middle drag, right drag | Pan |
| Ctrl + left/middle drag | Zoom |
| Mouse wheel | Zoom towards the pointer |
| Touchpad two-finger scroll | Orbit; with Shift pan; with Ctrl zoom |
| Pinch | Zoom towards the fingers |
| Click on the view cube (face, edge or corner) | Animated turn to that view; hovering highlights the part |
| Home (viewport focused) / Ctrl+Home | Zoom to fit |
| KP_Decimal or Shift+Home (viewport focused) / Ctrl+Shift+Home | Zoom to selection (fits everything while T-31 has no selection) |
| Numpad 1 / 3 / 7 / 0 (viewport focused) | Front / right / top / isometric; with Ctrl: back / left / bottom |
| Alt+1 .. Alt+7 | Front, back, left, right, top, bottom, isometric (work everywhere, also without numpad) |
| Numpad 5 (viewport focused) or Alt+8 | Toggle perspective / orthographic |
| Alt+9 | Toggle trackball orbit |
| Alt+G / Alt+A | Show or hide grid / axes |

Plain keys (Home, numpad) are a shortcut controller on the viewport, so a future text entry keeps them; application accelerators all carry a modifier. All of this is also in the View menu of the header bar. Standard views keep target and distance and only turn the
camera; "fit" and the first model frame the bounds. Transitions are driven by the frame clock (tick callback), user input
cancels them. Left drag orbits and a plain click is left free for selection (T-31). A press on the view cube's square
but outside the cube itself orbits like anywhere else. **Sketch tools (FR-3) must take the left button from the camera**
(gate orbit/zoom by the tool mode in `controls.rs::drag_action`). The automatic framing of a new model stops as soon as the user touches the camera.

### GL requirements

An OpenGL ES 3.0 context (every GTK4 backend can create one; GTK's own renderer uses it). The shaders also compile as
desktop GLSL 3.30 (`gl/shaders.rs::header`), but the area asks for ES because NVIDIA's EGL on Wayland refuses a desktop
GL 3.3 context. Function pointers come from libepoxy loaded with `dlopen` (`libloading`), so no `-devel` package and no
EGL/GLX code are needed. If no context can be created or a shader does not compile, a message is shown in the area
(and logged), the application keeps working, and the smoke run prints `viewport: SKIPPED (...)` instead of failing.
Only the ES path is used today; the `#version 330 core` header in `gl/shaders.rs` is unreachable (and untested) until the area asks for desktop GL.
The no-GL skip path of the smoke run was exercised by hand with an earlier version (GL 3.3 refused); its decision logic (`gl_verdict`) is unit tested.
The mesh preset follows the `mesh-preset` GSettings key live (`LayoutKeeper::follow_mesh_preset` -> `Viewport::set_quality`); there is no preferences UI yet.
Context loss: unrealize deletes every GL object, realize makes new ones (the scene stays, buffers are uploaded again).

### Dependencies of the viewport

`glow =0.18.0` (GL bindings that accept any loader), `glam =0.34.4` (vectors, matrices, quaternions; the OpenGL
projection matrices are two small functions in `camera.rs` because glam 0.34 moved its own to a `camera` module with other
conventions), `libloading =0.8.9` (libepoxy). Face labels of the cube are drawn with cairo (`gtk::cairo`).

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
timeout 60 target/debug/daidalos --smoke
DAIDALOS_SCREENSHOT_DIR=/some/dir timeout 60 target/debug/daidalos --smoke   # also writes shell-*.png and viewport-*.png
cargo run -p daidalos-app -- --demo bracket          # the demo model in the viewport
```

There is deliberately no environment variable for smoke mode (a stray one would turn every launch into a smoke run). The run is `NON_UNIQUE`, so it neither forwards to a running Daidalos nor gets swallowed by one. Without a display it prints `smoke: SKIPPED (no display)` and exits 77. A screenshot that cannot be written fails the run.

Builds the window, presents it, runs about eight seconds and checks: panel toggle actions, light/dark switching and
palette, about dialog (version without build number), layout round-trip through the store, the viewport (below) and
the breakpoints at 640 px width.

Viewport checks (`smoke_gl.rs`): the demo bracket is tessellated (two bodies, triangles), one GPU buffer set per body,
no GL errors, zoom to fit centres the model, zoom to selection targets the selection, a coarser mesh preset gives fewer
triangles and the original comes back, every view accelerator is registered. Then nine scenarios (shaded with edges
dark and light, wireframe dark and light, hidden line, shaded, orthographic isometric, front, top) are drawn twice:
once without grid, planes, axes and cube, read back with `glReadPixels` and judged (not only background, lit pixels exist
and vary, edge-coloured pixels exist, no lit faces in line modes, no GL errors), once complete for the PNG
`viewport-<scenario>.png`. Finally an animated change to the top view must end exactly there and a click on the middle
of the view cube must pick the facing side. Without a GL context the part prints `viewport: SKIPPED (<reason>)` and the run still passes. Prints one `ok`/`FAIL` line per check and exits 0 only when everything passed. It uses a memory settings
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

- T-33 notes: profile the per-call overhead of libepoxy's lazy function stubs (every GL call goes through `epoxy_glXxx`) and consider resolving the function pointers once.

- Viewport: no picking, hover or selection highlight yet (T-31); the frame rate of AC-2.7 is not measured yet (T-33).
- Viewport: planes, grid and bodies are not sorted for transparency; the translucent origin planes are drawn after the opaque bodies without depth writes, which is correct against bodies but not between planes.
- Viewport: mesh bodies have no per-body colours or transforms beyond the identity (`SceneBody::transform` is in place for later); a body of more than 2^31 indices is refused.
- Viewport: one MSAA target is allocated for the area size and recreated on every size change (no pooling).

- The version logic of `build/version.rs` is unit-tested in `tests/version.rs`.
- Window size is saved on close and on panel/maximize changes, not on every resize.
- Panel widths are stored and applied at start but cannot be resized by the user yet.
- The app icon is a placeholder (`applications-engineering`) until T-44.
