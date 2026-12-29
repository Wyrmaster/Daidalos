# Viewport performance (AC-2.7, T-33)

AC-2.7: a body of 50 000 triangles stays interactive, at least 30 fps, on the owner's machine. The owner ticks the
criterion after the manual check below; the automatic benchmark only measures and prints.

## The benchmark (`--bench`)

```
cargo build --release -p daidalos-app
timeout 200 target/release/daidalos --bench [--bench-frames 300] [--bench-json numbers.json]
```

Use a release build; debug builds are several times slower on the CPU side and say nothing about AC-2.7. The run opens
the window (side panels hidden, 1400 x 900 asked for), builds the `heavy` demo, orbits the camera and prints a table.
It exits with code 0 when frames were drawn without GL errors and both bodies are there; it never checks a frame rate
(`cargo test` runs it with 30 frames as `bench_run_reports_numbers`).

The `heavy` demo (`src/viewport/demo_heavy.rs`, also `daidalos --demo heavy`) is deterministic, 50 296 triangles at the
default mesh quality:

| Body | Kind | Triangles | Edge segments | Faces / edges |
|---|---|---|---|---|
| Plate 300 x 120 x 8 mm with 133 through holes | kernel solid | 19 696 | 4 933 | 139 / 411 |
| Torus with a fixed bump pattern | imported mesh (`MeshData`) | 30 600 | 17 497 (crease edges) | none |

What is measured (order of the printed table):

- **frame cost**: CPU + GPU time of one `render()` call with `glFinish` at the end, so it is not limited by the display;
  `cpu` is the part until `render()` returned. 1000 / avg is the rate this machine could reach.
- **frame clock**: interval between GTK frame clock ticks while orbiting, the rate the compositor really delivered
  (limited by the refresh rate; this is what you see).
- three orbit phases, 300 frames each: shaded with edges plus grid, planes, axes, view cube, a selected face and body
  and a hovered edge (MSAA 4x); wireframe with the same extras; shaded with edges, model only (to see what the extras
  cost).
- **tessellation** per body from scratch (kernel tessellation plus topology signatures, or the mesh conversion) and
  **upload** per body (buffers filled, GPU finished).
- **pick**: the id pass plus read-backs at 36 positions, next to the CPU reference picker.
- **model update**: one body fed to the scene again as after a rebuild (scene update on the CPU, selection retargeting
  included) and the frame that uploads it.
- **memory**: resident set size from `/proc/self/status` at start, with the model shown and after the run. The start
  value includes the demo build (OCCT).

## Measuring by hand (the owner's check for AC-2.7)

1. `target/release/daidalos --demo heavy` (the same scene; the model needs about 5 s to appear because the 133 holes are
   cut first); the browser lists "Plate" and "Scan".
2. Open the GTK inspector with `Ctrl+Shift+D` (or start with `GTK_DEBUG=interactive`), page **Visual**, switch on
   **Show Framerate**. GTK draws the frame clock rate (`GtkFpsOverlay`) into the window. The inspector's **Recorder**
   page can record frames with their timings as well. The overlay shows the frame clock rate, the same quantity as the
   "frame clock" column of `--bench`. The inspector shortcut can be disabled (`org.gtk.gtk4.Settings.Debug
   enable-inspector-keybinding`); then start with `GTK_DEBUG=interactive`.
3. Orbit with the left mouse button held down for ten seconds (also with the touchpad and scroll wheel), once in
   *Shaded with Edges* and once in *Wireframe*, with the grid, planes and axes on, a face selected and the pointer over
   an edge (the benchmark's setup). Pan and zoom too.
4. The number must stay at 30 or more, in practice at the refresh rate of the monitor; the frame rate drops only
   while the model is rebuilt (tessellation runs off the UI thread and the viewport keeps drawing the old geometry).
5. Make the window as large as the monitor (the pixel count matters) and, if it is a different machine, note the GPU and
   which one GTK uses (`glxinfo -B` / the "GPU" line of `--bench`).

## Numbers from this machine

AMD Ryzen 7 8700G (16 threads), NVIDIA GeForce RTX 5070 Ti (driver 620.73.04, used by GTK/EGL; there is also the
Radeon 780M iGPU), Fedora, GNOME on Wayland, GTK 4.24.2, 100 Hz monitor, viewport 1400 x 797 pixels, scale 1, MSAA 4x.
Release build, 300 frames per phase, run of 2026-12-27 (`--bench`, 50 296 triangles).

| Orbit phase | Frame cost avg / p95 / max | Potential fps | CPU part | Frame clock avg / p95 / max |
|---|---|---|---|---|
| shaded+edges, grid/planes/axes, selection+hover | 0.34 / 0.62 / 2.65 ms | 2 900 | 0.16 ms | 10.2 / 10.5 / 20.9 ms (98 fps) |
| wireframe, grid/planes/axes, selection+hover | 0.29 / 0.56 / 0.72 ms | 3 400 | 0.15 ms | 10.0 / 10.0 / 10.7 ms (100 fps) |
| shaded+edges, model only | 0.22 / 0.28 / 0.63 ms | 4 500 | 0.11 ms | 10.0 / 10.0 / 10.5 ms (100 fps) |

Other numbers of the same run:

| What | Result |
|---|---|
| Tessellation (kernel, 139 faces, 411 edges) | 330 ms (mesh body: 7 ms) |
| Upload of a body (buffers, GPU finished) | 1.0 ms plate, 1.7 ms mesh |
| Pick, id pass + read-backs | avg 0.15 ms, p95 0.50 ms, max 2.3 ms (CPU picker: avg 0.48 ms) |
| Model update (one body replaced) | scene update 0.03 ms, uploading frame 0.8 ms (a normal frame 0.34 ms) |
| Memory | +32 MB with the model shown (255 to 287 MB), +43 MB after the run |
| Building the demo plate (133 holes, boolean) | about 4.5 s of the 4.9 s until the model is drawn |

The frame clock sits at the 100 Hz of the monitor: the viewport keeps the display rate with a factor of about 30 of
headroom (a frame costs 0.34 ms of a 10 ms budget). The 20 ms maximum is the one frame at the start of a phase (the
display mode changed). For a feeling of the limit, the mesh body was made 6 times bigger once (211 696 triangles in
total, 121 750 edge segments, not kept as a test): frame cost 0.51 ms shaded with edges, 0.40 ms wireframe, upload of the
body 11.5 ms, still 100 fps on the display.

Verdict on this machine: AC-2.7 is met with a very large margin. Whether it also holds on weaker hardware (an iGPU, a
software renderer) is what the manual check above is for; run `--bench` there and compare the "frame cost" column with
the 33 ms budget.

## What was optimised (T-33)

- **libepoxy lazy stubs.** `epoxy_glFoo` holds a stub until the function was called once, and GTK calls only a few; the
  renderer copied 705 of 708 pointers while they still were stubs and so stayed on the slow resolving path for every call.
  `viewport/gl/loader.rs` now replaces a stub by the real function (from `libGLESv2`, else `eglGetProcAddress` while the
  context is current), for OpenGL ES contexts only. The renderer is built again for every GL context, so a lost
  context loads fresh pointers. Effect: CPU part of a frame 0.163 to 0.155 ms (shaded with edges), 0.156 to 0.150 ms
  (wireframe), 0.113 to 0.105 ms (model only), reproducible over three alternating runs, about 5 %. The
  total frame cost changes by 0.01 ms.
- Measured and left alone because the numbers do not justify more code: per-frame allocations and uniform uploads (the
  whole CPU part is 0.16 ms), the edge pass (17 497 + 4 933 instanced segments: wireframe is cheaper than shaded with
  edges), overdraw of grid and translucent planes plus highlights (about 0.1 ms: 0.34 ms with, 0.22 ms without the
  extras), MSAA resolve (inside the 0.22 ms), the id pass allocation (a pick is 0.15 ms on average and runs only when the
  pointer rests).
- Pixels are unchanged: the 19 viewport screenshots of the smoke run (`DAIDALOS_SCREENSHOT_DIR`) were compared before and
  after: 0 differing pixels (largest channel difference 0). Method: `DAIDALOS_SCREENSHOT_DIR=<dir> timeout 100 <binary> --smoke`
  with the old and the new binary, then `python3 -I` with Pillow: `ImageChops.difference(old, new)` per file, counting
  pixels whose channel difference is above 8 and printing the largest difference.

## Known limits and bottlenecks

- The first frame after a display mode change takes up to about 2 ms (state setup); after changing the geometry the
  frame that uploads buffers costs about 1 ms per 20 000 triangles (`GpuBody::upload` creates five vertex arrays and six
  buffers per body, ids included).
- Tessellation of kernel bodies is the slow part of a model change (330 ms for 139 faces, on a worker thread under the
  global kernel lock): the viewport keeps its frame rate but shows the old geometry meanwhile. The cost grows with the
  number of faces and the mesh quality, not with the frame rate.
- A scan with many crease edges produces one instanced quad per segment; 120 000 segments cost 0.4 ms here. The edges of
  the kernel are cheaper per triangle than those of meshes.
- The CPU picker (fallback without GL) costs 0.5 ms here, 1.6 ms at 211 000 triangles, and linear in the triangle count.
- Measured on the NVIDIA GPU only (the GPU line of the report is the one GTK made its context on; the Radeon 780M iGPU
  of this machine was not measured).

## Result on the owner's machine (AC-2.7)

Run on 2026-12-29 with the release build (`target/release/daidalos --bench`, v1.0.0, NVIDIA GeForce RTX 5070 Ti, viewport
1400 x 801, MSAA 4x, 50 296 triangles, 300 frames per phase). The frame clock delivered 97.1 fps (shaded with edges,
grid, planes and axes, selection and hover), 99.9 fps (wireframe) and 99.7 fps (model only), against the required 30 fps.
The frame cost averaged 0.31, 0.27 and 0.22 ms. AC-2.7 holds.
