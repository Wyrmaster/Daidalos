# daidalos-io

Files of Daidalos: the project file (T-20, T-21), STL (T-22) and 3MF (T-23) readers and writers. The export and import
pipelines (presets, watertight check, units, `AssetSource::read_mesh`) come with T-24 and T-25, the dialogs with T-43. Depends on `daidalos-model` (document, `AssetSource`) and `daidalos-kernel` (STEP bytes).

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

## Tests

`src/tests/`: `round_trip.rs` (all parts, determinism, order, bracket-like plate rebuilds to the same volume, STEP of
the model, an imported step rebuilt from the embedded file), `atomic.rs` (injected failure, read-only folder, target
that is a folder, missing folder), `hostile.rs` (cut at every length, flipped bytes, garbage, zip bomb, limits, 5000
entries, claimed entry count, zip64, unsafe and duplicate names, links, encrypted, lying sizes, deep JSON),
`migrate.rs` (chain, gap, failing step, version refusal), `stl.rs` and `threemf.rs` (round trips, detection, cut at every length, hostile text, XML and zip, determinism). `support.rs` has `cube_mesh` and `sphere_mesh`. Fuzz targets are T-26.

## Known limits

- The whole project is read into memory (up to 512 MiB of entries); the importers should not hold a second copy.
- `Assets::read_mesh` is the default (refuses): T-25 implements it with `read_stl` / `read_3mf` (3MF comes back in mm, STL in the unit of the file).
- STL and 3MF are read from a byte slice, so the caller holds the file (up to 256 MiB for a model part) plus the mesh; 3MF additionally holds the parsed objects while it builds the parts (about two copies of the mesh at most). `read_3mf` does not stream.
- Multi-file 3MF (production extension) is not read; percent-encoded relationship targets are not decoded.
- Unreferenced assets are written when given; the caller (T-25) drops orphans before saving.
- The zip crate decompresses deflate itself; a deflate stream can still make it work hard up to the declared (limited)
  size, which is bounded by the limits above.
- `model_step_bytes` takes the kernel lock; with a guard already held use `model_step_bytes_locked`.
- `Assets::read` (the `AssetSource` trait returns `Vec<u8>`) copies the bytes once per call; the stored bytes are shared.
