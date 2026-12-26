# daidalos-io

Files of Daidalos: the project file (T-20, T-21 done). STL/3MF export and import and STEP import come with T-22 to T-25
and T-42/T-43. Depends on `daidalos-model` (document, `AssetSource`) and `daidalos-kernel` (STEP bytes).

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
  are stored or deflated only. The same crate will write 3MF (T-24).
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

## Tests

`src/tests/`: `round_trip.rs` (all parts, determinism, order, bracket-like plate rebuilds to the same volume, STEP of
the model, an imported step rebuilt from the embedded file), `atomic.rs` (injected failure, read-only folder, target
that is a folder, missing folder), `hostile.rs` (cut at every length, flipped bytes, garbage, zip bomb, limits, 5000
entries, claimed entry count, zip64, unsafe and duplicate names, links, encrypted, lying sizes, deep JSON),
`migrate.rs` (chain, gap, failing step, version refusal). Fuzz targets are T-26.

## Known limits

- The whole project is read into memory (up to 512 MiB of entries); the importers should not hold a second copy.
- `Assets::read_mesh` is the default (refuses): the STL/3MF parsers (T-22, T-23, T-25) implement it.
- Unreferenced assets are written when given; the caller (T-25) drops orphans before saving.
- The zip crate decompresses deflate itself; a deflate stream can still make it work hard up to the declared (limited)
  size, which is bounded by the limits above.
- `model_step_bytes` takes the kernel lock; with a guard already held use `model_step_bytes_locked`.
- `Assets::read` (the `AssetSource` trait returns `Vec<u8>`) copies the bytes once per call; the stored bytes are shared.
