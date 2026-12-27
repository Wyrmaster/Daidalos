# daidalos-io

Files of Daidalos: the project file (T-20, T-21), autosave and recovery (T-26, `src/recovery/`), STL (T-22) and 3MF
(T-23) readers and writers, the export pipeline (T-24, `src/export/`) and the import pipeline (T-25, `src/import/`);
the dialogs come with T-43. Depends on `daidalos-model` (document, `AssetSource`) and `daidalos-kernel` (tessellation,
STEP).

## Project file (`.daidalos`)

A zip archive. Entries (anything else is refused):

| Entry                 | Content                                                                                      |
|-----------------------|----------------------------------------------------------------------------------------------|
| `project.json`        | The model's JSON (`format_version` + document, `daidalos_model::document::to_json`). Always the first entry. |
| `model.step`          | Optional. All solid bodies of the rebuilt model as one STEP file (`model_step_bytes`), for other tools and as a fallback. |
| `thumbnail.png`       | Optional. PNG bytes supplied by the caller (nothing is rendered here).                       |
| `imports/<name>`      | Embedded originals (STEP, STL, 3MF) that `Imported` steps and mesh bodies name; `<name>` follows the model's asset-name rule (letters, digits, `.`, `_`, `-`). |

The version of the program that wrote the file is the zip comment (`Daidalos 1.2.3`, `Project::app_version`). The
model's JSON refuses unknown fields, so the app version cannot live inside `project.json`.
Detection: zip signature, then `project.json`; the extension is `.daidalos` (`PROJECT_EXTENSION`).

```rust
let mut project = Project::new(document);
project.assets.insert("part.step", bytes);
project.thumbnail = Some(png_bytes);
project.model_step = model_step_bytes(&document, &model)?;
write_project(path, &project)?;            // atomic
let loaded = read_project(path)?;          // limited, validated
let engine = Engine::with_assets(Arc::new(loaded.assets.clone()));   // Assets implements AssetSource
```

- **Zip crate**: `zip` 9.10.1 with `default-features = false, features = ["deflate-flate2-zlib-rs"]`. It is the
  maintained zip crate everybody uses, reads and writes from `Read + Seek` without loading the file, exposes the
  central directory (sizes, modes, methods) without decompressing, and with only deflate it pulls in `flate2`
  (pure-Rust zlib-rs), `crc32fast` and a few small helpers; no bzip2/zstd/lzma/aes C or large Rust dependencies. Entries
  are stored or deflated only. The same crate reads and writes 3MF (T-23).
- **Deterministic output**: entries in a fixed order (`project.json`, `model.step`, `thumbnail.png`, imports sorted by
  name), timestamp 1980-01-01, mode 0644, deflate level 6 (thumbnail stored), so saving the same project twice gives
  the same bytes.
- **Atomic write** (`write_atomically`): a new file `.<name cut to 100 bytes>.<pid>.<n>.tmp` next to the target
  (`create_new`, built from raw name bytes, so long and non-UTF-8 names work), mode copied from an existing target else
  0644 minus the umask, the zip is written through a `BufWriter` (flushed), `fsync`, rename over the target, directory
  `fsync` (best effort). A crash between creating and renaming leaves a stale `.…tmp` file; it is never read and can be
  deleted. On any error the temporary file is
  removed and the target is untouched; a project that fails validation (missing asset, bad thumbnail, too large) is
  refused before any file is created. A symbolic link at the target is replaced by the file, not followed.
- **Writer checks**: every asset the document names (`Imported` steps, mesh bodies) must be supplied; asset names
  valid; the thumbnail must be a PNG whose header (IHDR) says 1 to 4096 pixels per side; sizes within the limits below.

## Reading and hostile files (T-21)

`read_project(path)` / `read_project_bytes(bytes)` use `ProjectReader::default()` (default `Limits` and
`Migrations::standard()`); `ProjectReader { limits, migrations }` for other settings. Every failure is a
`ProjectError` with a message for the user; nothing panics. Order of the checks:

1. Empty file, file size (`max_file_bytes` 576 MiB).
2. The end-of-directory record is looked for in the tail: it must end exactly at the end of the file (no hidden bytes),
   zip64 is refused (never written), and the entry count is checked **before** the zip crate builds its list
   (`max_entries` 4096). The count must match what the crate lists (the crate silently drops repeated names).
3. Per entry from the directory, nothing decompressed yet: path safety, duplicate names (ignoring case), encrypted
   entries, symbolic links and other non-regular modes, compression other than stored/deflate, declared size per entry
   (`project.json` at most the model's `MAX_JSON_BYTES` 16 MiB, thumbnail 4 MiB, others 256 MiB = the kernel's STEP
   limit), sum over all entries (`max_total_bytes` 512 MiB), compression ratio above 200:1 for entries over 1 MiB
   (zip bomb); the same ratio is checked over all entries together (many entries just under the per-entry exemption).
   When this survey fails (unsafe name, limit) and `project.json` is small and readable, a newer format version is
   reported first (`TooNew`), because a newer file may break rules of this version.
4. `project.json` is unpacked first. Newer versions are refused with `DocumentError::TooNew` ("the file has format
   version 99, this program reads up to version 1; update the program") even if the file has entries this version does
   not know; older ones go through the migrations; the model's `from_json_with` validates the document.
5. Entries with a safe but unknown name are refused (`UnknownEntry`) *after* the version check; this version never
   writes them, and a hostile file gains nothing from hiding data there.
6. Every entry is read through `take(declared + 1)` into one buffer reserved with `try_reserve_exact` (a refusal is a
   `Limit` error, no doubling) and must have exactly its declared size (a lying directory is `Corrupt`; the zip crate
   also checks the CRC). Memory is bounded by the limits, never by what the file claims.

Path rules (`layout::check_path`): printable ASCII only (no blanks, controls, NUL or non-ASCII, so no right-to-left or
look-alike tricks), no `\`, no `:`, no leading or trailing `/`, no empty, `.` or `..` part, at most 200 bytes; under
`imports/` exactly one more part that passes the model's asset-name rule. Names are shown escaped and cut to 60
characters in messages. Nothing is ever extracted to disk, so a name can only select an entry in memory.

A damaged `thumbnail.png` (no PNG signature or IHDR, or a side of 0 or over 4096 pixels) is dropped instead of refusing the project; `model.step` is not parsed
on read (the kernel checks it when it is used).

### Migrations

`Migrations` is a registry of `fn(serde_json::Value) -> Result<Value, String>` keyed by the version they start from
(n to n + 1), applied in order to the JSON of the whole file (`{ format_version, document }`) before the model
deserialises it; the framework sets `format_version` after each step. A gap in the chain is `TooOld`; a failing step is
`Corrupt` naming both versions. Format version 1 is the first, so `Migrations::standard()` is empty. When
`FORMAT_VERSION` is raised: add `.with(n, step)` to `standard()` and a test with a file of version n. The tests use a
fake version 0 and a fake chain 1 to 3.

For authors of migration steps: a step gets the JSON of the whole file, which may be hostile (any shape, the reader's
limits applied only to the old text). It must not assume fields exist and must return `Err` instead of panicking. The
framework backs this up: a panic in a step (`catch_unwind`) becomes `Corrupt`, and after each step the result is checked
for depth (128) and size (`MAX_JSON_BYTES`) without recursion; the model then validates the document completely. A
step that itself builds absurdly deep values can still overflow the stack while building them; build iteratively.

## STL (T-22, `src/stl/`)

```rust
let mesh = read_stl(&bytes)?;                       // binary or ASCII, MeshData in the units of the file
write_stl_binary(&mesh, &mut file)?;                // streams, 84 + 50 n bytes
write_stl_ascii(&mesh, &mut file)?;
write_stl_binary_parts(&[&a, &b], &mut file, &StlLimits::default())?;   // several meshes as one file, nothing joined
let bytes = stl_binary_bytes(&mesh)?;
```

- **Units**: STL has none. The numbers are returned as they are; the import dialog (T-43/T-25) picks the unit (default
  mm) and converts with `MeshData::to_mm`.
- **Detection** (`detect_format`): text if the file starts with `solid` (after an optional BOM, any case) and has no NUL
  byte in its first 1024 bytes; otherwise binary when it has at least 84 bytes. A binary file that starts with `solid`
  (several programs write it into the 80-byte header) has a NUL in its count, so it stays binary. Binary files must be
  exactly `84 + 50 * count` bytes: shorter is "cut off", longer is refused (`LengthMismatch`), never guessed.
- **Limits** (`StlLimits`): file size (binary file of the most triangles plus 1 KiB), `max_triangles` 5 million (the
  model's cap), ASCII words at most 64 bytes, a name line at most 1024 bytes. The count of a binary header is checked
  against the limit and against the real length **before** anything is allocated, so "4 billion triangles" is a
  one-line error. Every coordinate must be finite and within 1e9 (`BadCoordinate` names the triangle in binary files,
  `Malformed` the line and column in ASCII files). `nan` stored as a *normal* in ASCII is tolerated (other programs
  write it); normals are never read, the winding decides.
- **ASCII grammar**: case-insensitive keywords, any white space between tokens, the name is the rest of its line, several
  `solid ... endsolid` blocks are merged. A missing `endsolid` (cut off file) is an error with the position.
- **Welding** (`weld.rs`): corners with equal `f32` bits (`-0` = `0`) share a vertex, as the model's edge check does.
  A hash table (own multiply-xor hasher, splitmix finalizer; SipHash is too slow for 15 million corners) holds one entry
  per distinct vertex, bounded by `MAX_MESH_VERTICES`; the index list is reserved exactly with `try_reserve_exact`.
  Vertices are numbered in order of first use, so a round trip keeps every triangle bit for bit but may renumber
  vertices. Degenerate triangles are kept; `MeshData::degenerate_triangles()` reports them.
- **Writers**: binary header `Daidalos binary STL` padded with zeros (never starts with `solid`), no time stamp, normals
  from the winding in `f64` (zero for a triangle without area), attribute bytes 0. ASCII uses `{:e}` (shortest text that
  reads back to the same `f32`). Both stream through a small buffer (1024 triangles / `BufWriter`); a mesh over the
  limit or an empty list is refused. Output is byte-identical for the same mesh.

## 3MF (T-23, `src/threemf/`)

```rust
let imported = read_3mf(&bytes, &ThreeMfOptions::default())?;   // ImportedMeshes { parts, warnings, unit }
let bytes = write_3mf_bytes(&[ThreeMfPart { name: "Bracket", mesh: &mesh }])?;
write_3mf(&parts, file)?;                                        // W: Write + Seek, returns the writer
```

- **Reader result**: one `ImportedPart { name, object_id, mesh }` per **build item**, in build order, **already in
  millimetres** (the declared `unit` is reported; `micron`, `millimeter`, `centimeter`, `meter`, `inch`, `foot`). Any
  other unit is refused. `warnings` lists what was ignored. Without build items every model object that no component
  uses is imported (with a warning). Objects of another `type` (support, surface, other) and objects without triangles are
  skipped with a warning. 3MF meshes are not welded (3MF is indexed); the model's edge check welds on demand.
- **Transforms**: `transform` of items and components is the 3MF 3x4 row-vector matrix
  (`x' = x m00 + y m10 + z m20 + m30`), applied in `f64`, then the unit factor, then rounded to `f32`. A mirroring
  transform (negative determinant) swaps two corners of every triangle so the winding stays outward; a transform with
  determinant 0 is refused. Components may be nested to `max_component_depth` (4) levels; deeper nesting and cycles are
  a `Limit` error. Every expanded instance counts (`max_instances` 10 000) and adds to the vertex and triangle totals, so
  a tree that multiplies (50 x 50 x 50) stops early.
- **Not supported** (error `Unsupported`, never silently wrong): objects stored in other model files (production
  extension, `p:path` on items or components; Bambu Studio and PrusaSlicer project files use it), a DTD, an unknown unit.
  Ignored with a warning: colors, materials and textures (`pid`, `basematerials`, ...), every element of another
  namespace (slice, beam lattice, ...), `requiredextensions`, thumbnails and slicer settings (never unpacked).
- **Package** (`package.rs`, `opc.rs`): the zip is surveyed with the project reader's functions (`project::survey`:
  end record at the end of the file, no zip64, entry count before the crate builds its list, per entry encryption, links,
  compression method, declared size, ratio, in total ratio and size, duplicates ignoring case) plus: names must be safe
  (no `..`, absolute path, `\`, `:`, control characters, over 300 bytes) but may contain spaces and non-ASCII letters;
  folder entries are accepted. Only `_rels/.rels` (<= 1 MiB) and the model part (<= 256 MiB, per entry limits too) are
  unpacked, through `reader::read_entry_at` (one exact allocation, size must match the directory). The model part is the
  target of the first non-external relationship whose type ends in `/3dmodel`; without relationships, or if none has
  that type, `3D/3dmodel.model` is used (warning). A target the file does not contain is an error. If several model relationships exist, the first whose part is in the file is used. Part names compare
  case-insensitively; percent-encoded targets are not decoded (the default part then applies).
- **XML** (`xml.rs`, `model.rs`): [`quick-xml`](https://crates.io/crates/quick-xml) 0.43.0 (pinned): a small pure-Rust
  pull parser with namespace resolution (`xmlns` prefixes and default namespaces are resolved, so `<c:model>` and
  `<model>` both work), no required dependencies, no entity expansion of its own. It was chosen over `roxmltree` and `xml-rs`
  because it does not build a tree (a 5-million-triangle mesh would need gigabytes as DOM), works on the bytes in
  memory and gives byte positions. Protection: any `<!DOCTYPE>` is refused (so entities cannot be declared and a
  "billion laughs" or external entity file never reaches the parser's entity code; only `&amp; &lt; &gt; &quot; &apos;`
  and character references are resolved in attributes, anything else is an `Xml` error), element depth <= 32,
  attributes per element <= 64, attribute value <= 4096 bytes, duplicate attributes are an error, the part must be UTF-8,
  an `xmlns` flood in one start tag is held by the parser's namespace resolver before the attribute limit applies (bounded by the model part size limit, documented, not prevented), at most one root element which must be the core `<model>`, an end of input inside an element is an error. Text, comments
  and processing instructions are skipped without being decoded. Values: vertex coordinates finite and within 1e9,
  indices whole numbers below the vertex count (checked when `</mesh>` closes), ids unique, an object has a mesh or
  components, never both. Counts: 10 000 objects, 10 000 build items, 100 000 components, `MAX_MESH_VERTICES` and
  `MAX_MESH_TRIANGLES` in the file and again over all instances. Errors that describe content end with `(near byte N)`.
- **Writer**: entries `[Content_Types].xml`, `_rels/.rels`, `3D/3dmodel.model` in this order, time stamp 1980-01-01, mode
  0644, deflate level 6: same input, same bytes. `<model unit="millimeter">`, metadata `Application` = `Daidalos`,
  one `<object type="model">` and one `<item>` per part, vertices and triangles exactly as given (no welding, repair or
  flipping; a watertight mesh stays watertight), numbers as the shortest `f32` text. The XML is streamed into the zip
  through a 64 KiB buffer. Names lose control characters and are cut at 100 characters (an empty name becomes
  `Part n`); more than 10 000 parts, more triangles or vertices than the model's limits, or a model part above the reader's `max_model_bytes` (counted exactly with a dry run; `write_3mf_with` takes other limits) are refused. U+FFFE and U+FFFF are removed from names like control characters.

## Export (T-24, `src/export/`)

Two phases, so the dialog can warn before it writes (AC-7.3) and still let the user export:

```rust
let options = ExportOptions { format: ExportFormat::ThreeMf, quality: ExportQuality::Preset(ExportPreset::Normal), unit: Unit::Mm };
let prepared = prepare_export(&model, &ExportGroup::visible(&document), &options, &mut hooks)?;   // tessellate + check
let report = prepared.report();          // sizes, per-part edge check, skipped bodies, warnings()
prepared.write_file(&path, &mut hooks)?; // atomic; or prepared.to_bytes(&mut hooks)
// or both: export_to_file(&model, &group, &options, &path, &mut hooks)? / export_to_bytes(...)
```

- **Input** is a `Model` snapshot (`Arc<Model>` from the rebuild) and an `ExportGroup`; nothing is rebuilt. Solids are
  tessellated with `Kernel::mesh_with` (deviation and angle of the quality), mesh bodies pass through as they are.
- **Quality** (`ExportQuality`, AC-7.2): `Preset(ExportPreset::{Coarse, Normal, Fine})` (user-visible `label()` and
  `description()`, mapped to the kernel's `COARSE_*`/`NORMAL_*`/`FINE_*` constants: 0.2/0.05/0.01 mm and
  0.6/0.35/0.2 rad) or `Custom { deviation, angle }` within `CUSTOM_DEVIATION_RANGE` (0.001 to 5 mm) and
  `CUSTOM_ANGLE_RANGE` (0.05 to 1.5 rad); other values are `BadQuality`. A tessellation the kernel refuses (over 5 million
  triangles) is `ExportError::Tessellation` naming the body: choose a coarser quality. Custom qualities near the
  limits (for example 5 mm or 1.5 rad) are coarse enough that the tessellation may leave gaps between faces, so the
  mesh can be reported as not closed (AC-7.3); the presets do not.
- **Formats**: `StlBinary` / `StlAscii` write one mesh: the bodies one after the other, nothing joined (the same
  triangles as `ExportList::merged()`, streamed without copying); `ThreeMf` writes one object per body named after the
  body; `Step` writes the exact solids of the chosen bodies through the kernel (always mm, `unit` and `quality` ignored;
  mesh bodies are skipped).
- **Units** (AC-7.1): the model is mm. `ExportOptions::unit` (mm by default; any length unit) scales the numbers of STL and
  3MF by `1 / unit.factor()`. STL has no unit field, so the slicer must read them as that unit; 3MF declares it
  (`write_3mf_in_unit`, `ThreeMfUnit`). `ExportReport::size_mm()` and `size_in_unit()` give the size the slicer will show
  (AC-7.5); `bounds` is the box of all parts in mm and each `PartReport` has its own.
- **Watertight check** (AC-7.3): `MeshCheck::of` pairs the edges of every part before anything is written: open edges,
  non-manifold edges, inconsistent orientation, and triangles without area (these only produce a warning, since a
  sliver with a repeated vertex has no edges); `MeshData::from_kernel_mesh` drops collapsed triangles (a repeated vertex position, as at a sphere pole or cone apex) so an exported kernel mesh has none. `ExportReport::is_watertight()`, `problem_parts()` and `warnings()` feed
  the dialog; the export is never blocked by it. The model's edge check skips a collapsed triangle whole (a pole triangle `(a, a, b)` used to add `a-b` twice and make the neighbour's edge non-manifold). **Welding is exact** (equal `f32` bits): the kernel's faces share
  their edge points bit for bit, and `poles_and_apexes_do_not_break_the_edge_check` (sphere, cone, sphere cut by a box, boxes with three and all twelve edges rounded, all presets: watertight, oriented, no degenerate triangle), `exact_welding_closes_the_tessellation_of_more_kinds_of_solid` plus the filleted
  and holed bracket (`export_list` and the pipeline, all presets) show no open edge, so no tolerance was added.
- **Skip and warn**: a chosen body that does not exist, was not built by the last rebuild (failed or rolled-back step,
  mesh file that did not load) or cannot go into the format is left out and listed in `ExportReport::skipped` with a
  `SkipReason`; the rest is exported. With nothing left, `ExportError::NothingToExport` names the reasons. A body named
  twice is written once. (`Model::export_list` itself still fails with `NotBuilt`; the pipeline looks at each body first.)
- **Progress and cancel** (`ExportHooks { cancel: Option<&AtomicBool>, progress: Option<&mut dyn FnMut(&ExportProgress)> }`):
  the flag is read before each body and before the rename, progress is reported before each body
  (`ExportStage::Tessellate`, `current` of `total`) and before writing. A cancel gives `ExportError::Cancelled`; a
  file being written is removed and the old target stays. Tessellation of one body cannot be interrupted.
- **Kernel lock**: taken for one tessellation (and for the bounding boxes, and STEP writing) at a time, never while the
  progress callback runs and never while the chosen file is written. STEP is written by the kernel into its own
  temporary file under the lock, then the bytes go to the target afterwards.
- **File writing** reuses the project's atomic writer (`write_atomically`: temporary file next to the target, fsync,
  rename, old target intact on any failure or cancel).

## Import (T-25, `src/import/`)

```rust
let store = AssetStore::new();                     // or AssetStore::from_assets(loaded.assets)
let engine = Engine::with_assets(Arc::new(store.clone()));   // the store is the rebuild's AssetSource
let preview = analyze_import_file(&path, &ImportOptions::default())?;   // or analyze_import(bytes, Some(name), &options)
preview.detected();      // size in mm and in the unit of the file, to show before the user accepts (AC-10.4)
preview.items();         // per body: name, counts, bounds, volume, edge check
preview.warnings();      // extension disagrees, 3MF extensions ignored, open mesh, unit doubtful
preview.set_unit(Unit::In)?;                       // the dialog's unit choice; nothing is read again
let report = history.edit("Import part.stl", |document| preview.apply(document, &store))?;   // one undo step
// saving: Project { assets: store.for_document(history.document()), ..Project::new((**history.document()).clone()) }
```

- **Format by content** (`detect_import_format`): `ISO-10303-21` header is STEP, a zip is 3MF, anything the STL
  detection accepts is STL; the file extension is only a hint: a disagreement is a warning, and a garbage file with an
  unfitting extension is `UnknownFormat`, not a misleading STL error. Empty, over `max_file_bytes` (512 MiB, checked from
  the file's metadata before it is read) and unreadable files are errors.
- **STEP** (AC-10.1, AC-10.6): the kernel reads the file in the STEP worker process, so a hostile file cannot crash the app (units converted to mm as the file declares, solids checked); every
  solid becomes its own body with its own `Imported` step `Import <name>` (several solids: `<name> 1`, `<name> 2`, at most
  `max_bodies` = 256). The embedded file is the original bytes when the file has one solid and the unit is mm, otherwise one
  STEP per solid written by the kernel (scaled when a unit correction is chosen). The unit option reads the numbers as
  that unit (for a file that declares mm but was drawn in inches); the default is as declared.
- **STL** (AC-10.3): the user's unit (mm default) says what the numbers mean; the mesh body's record carries the unit and
  the rebuild converts. **3MF**: one mesh body per object, already in mm (the file's unit is shown as the size's unit and
  the dialog's unit is ignored: `unit_applies()` is false). STL and 3MF objects are stored as **binary STL** assets (3MF
  objects in mm, record unit mm): deterministic, small, and one asset holds exactly one mesh, which `read_mesh` needs.
- **Unit labels for the dialog (T-43)**: the kernel converts a STEP file's declared unit to mm while it reads (a file
  declaring metres gives 10000 mm for a 10 m part; tested), and does not report the declared unit, so
  `DetectedSize::unit_name` and `size_in_unit` are in the **chosen** unit (default mm) for STEP and STL. The dialog must
  show the detected size live and label the STEP choice as a correction ("Treat the numbers as ..."), because choosing
  "in" for a file that declares inches would convert twice. 3MF shows its declared unit.
- **Names**: a file with one body takes the file name for the body, also a single-object 3MF (the object's name is
  used only when the 3MF holds several objects).
- **Multi-solid STEP is split**: each solid is written as its own STEP file, so assembly structure, product names,
  colours, layers and PMI of the original are lost (geometry only). A single-solid file keeps its original bytes.
- **Embedding** (AC-10.5): assets are named `<file name>-<hash of content>.<ext>`, so the same content is one file and a
  re-import never replaces another file (a different file under the same name is `AssetCollision`). The document's
  `MeshBody` record carries asset, counts, unit and the content hash of what the rebuild reads back.
- **Atomic**: `apply` works on a copy of the document and puts the files into the store after the document accepted all
  bodies; on an error both are unchanged. A hostile file never reaches `apply`: the readers' limits, the size limit and
  the body limit refuse it in `analyze_import`, with a message.
- **AssetStore** (`src/import/store.rs`): a shared handle (`Arc<RwLock<Assets>>`, clones share) that is the rebuild's
  `AssetSource` and the importers' target. Files stay in it until the app drops it, so the undo and redo of an import
  find them; `for_document(&document)` gives only the files a document refers to, and that is what goes into
  `Project::assets` at save, which drops orphans (removed bodies, undone imports). `AssetStore::from_assets` starts from a
  loaded project.
- **`AssetSource::read_mesh`** is implemented for `Assets` and `AssetStore` with `read_mesh_asset`: a zip is read as 3MF
  (exactly one object, in mm), anything else as STL (in the unit of the file).
- Model side: `Document::import_step_body`, `import_mesh_body`, `remove_body`, `body_users`, `referenced_assets`
  (see the model README).

## Autosave and recovery (T-26, `src/recovery/`)

AC-6.5: the application keeps one `Autosaver` per open document and a recovery copy of a crashed session is offered on
the next start.

```rust
let dir = default_recovery_dir().ok_or("no home")?;          // $XDG_STATE_HOME/daidalos/recovery, else ~/.local/state/...
let mut saver = Autosaver::new(&dir, AutosaveConfig { app_version: Some("1.2.3".into()), ..Default::default() })?;
saver.set_original(Some(path));                               // None for a document never saved
// on a 1 s timer (it only writes when due): TickOutcome::Written(path) or Skipped
saver.tick(&document, &assets, dirty, Instant::now())?;
saver.discard()?;                                             // after a clean save and on clean close
// on start:
for file in find_recoverable(&dir)? { /* file.original_path, file.saved_at, file.size */ }
let project = recover(&file.path)?;  delete_recovery(&file.path)?;
```

- **Files**: `<session>-<number>-<label>.daidalos` is an ordinary project file (same atomic writer, so a failed write
  leaves older copies and no temporary file) plus `<same name>.json` with the original path, time (Unix seconds) and
  program version, and `<session>.lock`. The session is 16 random hex digits, the number counts the copies, the label is
  the original file name reduced to `[A-Za-z0-9_-]` and 48 characters (`untitled` without one). The folder is 0700, every
  file 0600 (the folder is tightened when it exists with wider rights).
- **Throttle**: `tick` writes only when `dirty` and at least `AutosaveConfig::interval` (default 60 s) after the last
  attempt; the first dirty tick writes at once. A failed attempt (disk full, no permission, a document the writer
  refuses) counts for the interval and returns the error; older copies stay. After a write only the newest `keep`
  copies (default 3) of the session are kept. `now` is a parameter so tests use an injected clock. The app calls
  `discard` only after a save succeeded: from then on up to one interval (59 s) of further edits may be uncovered,
  because the next copy is due only then.
- **Liveness**: the session holds `<session>.lock` open with an exclusive `flock` (`File::try_lock`) for as long as it
  runs. `find_recoverable` and `recover` open the lock read-only and try a shared lock: refused means the session is
  alive, granted means it is gone; no lock file means gone. Anything unclear (a link or folder in place of the lock,
  no permission, a file system without locks) counts as alive. The lock belongs to the open file, so it works across
  PID namespaces (Flatpak), needs no `/proc`, and a crash releases it. The process id in the file is only a hint.
  Two running instances never offer each other's files. `tick` makes the lock file again when it vanished. Dropping
  the `Autosaver` removes the lock but not the copies (a panic that unwinds leaves them recoverable).
- **Trust**: `find_recoverable` looks only at names of the exact form from sessions that are gone. Files are opened
  once without following links (`O_NOFOLLOW`) and the open handle is checked: a regular file of this user without
  group or other rights; everything is read from that handle. It reads at most 5000 directory entries and returns the
  newest 100, newest first. The metadata is the note (read up to 16 KiB, cleaned of control, bidirectional and
  invisible characters and cut) or the file's time; the copy itself is not read. `recover` refuses everything else
  and a live session's file, and reads through the limited `ProjectReader`, so a damaged or hostile copy is an
  `Err(RecoveryError::Project)`. `delete_recovery` removes the copy, its note and the stale lock of a session without
  more files. A recovery folder that is a link or belongs to another user is refused.
- **Temporary files**: a crash during a write leaves `.<name>.<pid>.<n>.tmp`; `Autosaver::new` and `find_recoverable`
  remove those of sessions that are gone (exact name pattern, plain files of this user only).

## Tests

`src/tests/`: `recovery.rs` and `recovery_hostile.rs` (T-26: throttle with an injected clock, pruning, discard, crash
simulation and identical recovery, reused process ids, permissions, write failures, links, foreign names, garbage
copies and notes, thousands of files), `fuzzlite.rs` (T-26: a seeded mutation harness over the STL, 3MF, project,
project JSON with migration, STEP (mutated and truncated, through the worker process) and mesh measure entry points; bounded to a few seconds each, scaled with
`DAIDALOS_FUZZ_SCALE=<n>`, other seed with `DAIDALOS_FUZZ_SEED=<n>`; the cargo-fuzz targets are in `/fuzz`), `round_trip.rs` (all parts, determinism, order, bracket-like plate rebuilds to the same volume, STEP of
the model, an imported step rebuilt from the embedded file), `atomic.rs` (injected failure, read-only folder, target
that is a folder, missing folder), `hostile.rs` (cut at every length, flipped bytes, garbage, zip bomb, limits, 5000
entries, claimed entry count, zip64, unsafe and duplicate names, links, encrypted, lying sizes, deep JSON),
`migrate.rs` (chain, gap, failing step, version refusal), `stl.rs` and `threemf.rs` (round trips, detection, cut at every length, hostile text, XML and zip, determinism), `export.rs` (T-24: sizes against the measure tool, round trips of STL, 3MF and STEP, watertight bracket, units, skipping, cancel, progress, atomic write), `import.rs` (T-25: STEP, STL, 3MF, units, hostile files, undo and redo, remove body, saved project rebuilds identically; T-26b: the crashing STEP file is refused by the dialog and a project embedding it loads and rebuilds to a failed step). `export_support.rs` builds the filleted and holed bracket (as a STEP asset), open and flipped meshes. `support.rs` has `cube_mesh` and `sphere_mesh`.

## Known limits

- **STEP reader crash (AC-10.6, covered by T-26b)**: OpenCascade 7.9.3 crashes with SIGSEGV on some damaged STEP files
  (null `DIRECTION` entity in `StepToGeom::MakeDirection`). STEP bytes are therefore read in the `daidalos-stepworker`
  child process (kernel README, "Reading untrusted STEP"); a crash, timeout or memory blow-up is an `ImportError::Step`.
  `analyze_import` needs the worker binary (beside the application, or `DAIDALOS_STEP_WORKER`; tests call
  `ensure_test_worker`). Residual risk is accepted and described in the kernel README: the parent parses the worker's
  reply in-process.
- Recovery liveness relies on `flock`; on a file system without working locks (some network shares) every session
  counts as alive and nothing is offered. The pruning of the session's own copies looks at every name in the folder.
- The recovery copy holds the document and its assets only (no thumbnail, no STEP of the model).
- The whole project is read into memory (up to 512 MiB of entries); the importers should not hold a second copy.
- Meshes imported from STL and 3MF are stored as binary STL (the original text or zip is not kept, so slicer metadata such as colours is lost); a 3MF object is a separate asset.
- The `AssetStore` never frees a file while the app runs, and a store holding many large undone imports grows; `for_document` is the place to drop them (a save and reload starts clean).
- STEP export goes through the kernel's temporary file under the kernel lock. STEP import reads in the worker process without the lock (it is taken to convert the worker's reply), but `analyze_import` still blocks its caller for the read (up to the 60 s timeout): run it on a worker thread.
- A cancel of the export is checked between bodies; the tessellation of one body is not interruptible.
- 3MF import warnings are the reader's; there is no import progress or cancel yet.
- STL and 3MF are read from a byte slice, so the caller holds the file (up to 256 MiB for a model part) plus the mesh; 3MF additionally holds the parsed objects while it builds the parts (about two copies of the mesh at most). `read_3mf` does not stream.
- Multi-file 3MF (production extension) is not read; percent-encoded relationship targets are not decoded.
- Unreferenced assets are written when given; the caller drops orphans before saving with `AssetStore::for_document`.
- The zip crate decompresses deflate itself; a deflate stream can still make it work hard up to the declared (limited)
  size, which is bounded by the limits above.
- `model_step_bytes` takes the kernel lock; with a guard already held use `model_step_bytes_locked`.
- `Assets::read` (the `AssetSource` trait returns `Vec<u8>`) copies the bytes once per call; the stored bytes are shared.
