# Progress log

The plan (in Polish) is in [PLAN.md](PLAN.md). Stages are numbered as there.

## 2026-10-08 — stage 0, first increment

### Done

- **Monorepo** `c1-studio`: a Cargo workspace. The Python `c1cat` was imported with its
  git history into `legacy/c1cat-py` (via `git subtree`) to serve as the oracle for
  differential tests.
- **`c1model`**, the contract:
  - canonical `Photo`, `Collection`, `KeywordNode`;
  - `Change`/`Op` with `base` values for conflict detection;
  - the `PhotoSource` trait;
  - `MemorySource` (the reference implementation);
  - `conformance::{check_read, check_write}`.
- **`source-c1`**, Capture One read-only:
  - catalog discovery (`C1_CATALOG`, then `%APPDATA%\c1studio\config.json`, then
    `C:\c1_catalogs\*\*.cocatalogdb`);
  - a torn-copy-safe snapshot (retries on a hot journal or a change mid-copy);
  - extraction ported from `mirror.py` (variants, collections and membership, keyword
    library with usage counts, styles and local/retouch layer counts);
  - thumbnail and original tiers;
  - Capture One process detection.
- **`c1index`**, the library:
  - a redb store (row → photo, fingerprints, keys, collections, keywords, meta);
  - a tantivy index whose schema covers every filter of the Python selector;
  - a custom facet collector that counts per dimension straight from the columnar
    fields;
  - `Filter`, which mirrors `selector.py`;
  - incremental sync by source cursor plus per-photo fingerprint, with deletions
    detected on full snapshots;
  - sorting and paging.
- **`c1cat`** (Rust CLI): `sync`, `status`, `find` (`--ids`/`--json`), `count`, `facets`,
  with the same selection flags as the Python CLI.

### Measured on the real catalog (99 716 photos, debug build with optimised deps)

| What | Time |
|---|---|
| Snapshot: copy plus extraction of the whole catalog | 2.4 s (Python in WSL: ~23 s) |
| First full sync into the library: store plus index | 13 s |
| Re-sync, catalog unchanged | 0.18 s |
| Facets (rating, camera, keyword tree) over 28 k matches | 3.7 ms |
| Facets (city, country) over all 99 716 | 8.8 ms |

### Found along the way

- **GPS in degrees-and-minutes form** (`50,2.2566833N`) is used by ~800 images. The
  Python `parse_gps` silently dropped all of them: 6 photos with GPS before the fix, 808
  after. Fixed in Rust only; the legacy oracle still has the bug, so `--gps` and
  `--near` will differ in the differential tests by design.
- `ZVERSIONINFO` keeps one row per Capture One version that ever opened the catalog.
  The current schema is the newest row (`ORDER BY Z_PK DESC`), not the first.
- Two catalogs exist under `C:\c1_catalogs` (`fuji`, `other`).
  `%APPDATA%\c1studio\config.json` points at `fuji`.

### Tests

23 unit and integration tests pass (`cargo test --workspace`); `cargo clippy` is clean.
Two more tests run against the live catalog and are `#[ignore]`d by default:
`cargo test -p source-c1 --test live -- --ignored`.

### Deviations from the plan

- `PhotoSource` is synchronous, not async. Every Capture One operation is blocking
  SQLite or file I/O, and the UI will call it from a worker thread. A REST source can
  block internally.
- Change detection uses the catalog file's cursor (mtime and size) plus per-photo
  fingerprints. Capture One has no usable per-row modification dates: they hold a .NET
  `MinValue` sentinel.
- The Python oracle runs in WSL (where it already works) rather than getting a Windows
  platform layer.

## 2026-10-10 — stage 0, the speed gate

### Done

- **`c1cat bench`** builds a synthetic library and times it against the gate.
  - The library has 250 k photos and 2 000 keywords. It is shaped like a real catalog:
    photos come in shoots that share a camera, a place and keywords; use is skewed
    towards a few keywords, cameras and places; most photos are unrated.
  - It is fed through the normal `Library::sync`. It lives in
    `%LOCALAPPDATA%\c1studio\bench\<photos>-<keywords>-<seed>` and is reused on later
    runs.
  - Every query asks for the first 200 photos by date, plus counts over the 8 sidebar
    dimensions (rating, colour, year, camera, lens, keyword tree, album, country).
  - Each filter is built around a real photo in the library, so it always has at least
    one hit.
  - A failed gate exits non-zero.
- **Facet counting fixed.** Ordinals were turned back into strings with one random
  dictionary lookup each; on a 2 000-node keyword tree that took 150 ms per query. The
  collector now reads the dictionary once, in ordinal order
  (`sorted_ords_to_term_cb`).
- **Segments are searched in parallel** (tantivy's multithread executor). This mainly
  helps queries that match most of the library.
- A test now compares facet counts with a brute-force count, across two segments and
  thousands of distinct keywords.
- Four source files had been saved with a BOM and double-encoded UTF-8: `find` printed
  `â˜…` for each star. They are repaired.

### Gate: passed (release build, i7-1365U, 250 000 photos)

| Query | p50 | p95 | Gate |
|---|---|---|---|
| Open the library | 50 ms | | < 1 s ✓ |
| Browse everything, 8 counts | 6.1 ms | 6.7 ms | — |
| 1 filter | 2.2 ms | 5.9 ms | — |
| 3–5 filters | 0.8 ms | 1.7 ms | p95 < 10 ms ✓ |
| Text plus 1–3 filters | 0.5 ms | 1.4 ms | p95 < 30 ms ✓ |

Before the two fixes, 3–5 filters took 30.9 ms at p95 and browsing everything took
224 ms at p50. Roaring bitmaps, the plan's fallback, are not needed.

On the real catalog, counts over all 99 716 photos dropped from 8.8 ms to 3.6 ms.

The synthetic build itself takes about 14 s for 250 k photos (sync 13.6 s), and the
library is 135 MB of store plus 99 MB of index in 13 segments.

### Differential test: Rust matches the Python oracle

`tools/difftest/difftest.py` sends the same selector flags through the Rust
`c1cat find --ids` and through the legacy Python selector in WSL (`oracle.py`, which
imports `legacy/c1cat-py` and runs every case in one process). It compares the sets of
variant ids.

- 75 cases cover every selector flag, combinations of them, and cases built from real
  photos (ids, image ids, folders, exact filenames).
- The result on the real catalog: 72 identical, 3 different by design (`--gps has`,
  `--gps none`, `--near`: the GPS parsing bug above; Python sees 6 photos with GPS,
  Rust 808).
- One more bug in the oracle: its comparison regex takes whole numbers only, so
  `--aperture '<=2.8'` (the example in its own help) and `--rating '>2.5'` fail there.
  Those two cases go to Python as `0-2.8` and `3-5`. Fixed in Rust only.
- WSL and Windows are both in Europe/Warsaw time, so `--year`, `--month`, `--from` and
  `--to` agree.

Run it with `python tools/difftest/difftest.py` after `cargo build --release -p c1cat`;
`-k NAME` runs a subset. A run takes ~18 s.

### Preview tier: Capture One's `.cop`, rendered in Rust

- **`c1image`**, a new crate, turns any source's `ImageRef` into sRGB pixels:
  - `.cot` thumbnails and JPEGs are decoded with their EXIF orientation applied;
  - `.cop` previews get white balance, then highlight scaling (the 99.5th percentile
    becomes white, as in Python), then the sRGB curve;
  - for raws, it takes the camera's embedded JPEG: the RAF header offset, or the
    largest IFD preview in DNG/CR2/NEF/ARW, skipping lossless-JPEG raw data.
- **`source-c1`** now serves the preview tier. `.cop` is at
  `Cache\Previews\<ZIMAGE.ZSIDECARPATH>.cop`, with a case-insensitive fallback.
- **`c1cat image --tier thumb|preview|original -o DIR [selector]`** writes JPEGs, to
  check the result by eye.
- Speed: a 2560 px preview takes ~265 ms, a thumbnail ~5 ms.

Three findings, each checked against Capture One's own thumbnails:

- **jxl-oxide tone-maps by default.** Capture One declares a 2 000-nit intensity target.
  Asked for SDR, jxl-oxide applies Rec. 2408 tone mapping, which bends the linear data;
  its values came out ~7.7× libjxl's, and not proportionally. We ask for PQ output and
  invert PQ ourselves. The result equals libjxl's (imagecodecs) to within float rounding
  at every pixel checked.
- **White balance comes from the combined layer.** The other candidates are the
  adjustment layer (user overrides, set on 7 986 variants) and the default layer
  (Python's choice). Styles also change white balance, so the combined layer differs
  from both on 6 800 variants. On 300 such variants, combined matched Capture One's
  thumbnail best 144 times, against 80 for adjustment and 76 for default (median
  channel-balance error 0.198 / 0.225 / 0.234). The fallback order is combined, then
  adjustment, then default.
- **Previews are stored unrotated.** `ZROTATION` on the combined layer is the
  clockwise turn to apply (270 on 3 135 variants, 90 on 402, 180 on 22, the user's own
  rotation included). A few values carry straightening (`358.42`); they snap to the
  nearest quarter turn. `ImageRef` gained a `rotation` field for this. Python never
  rotated previews.

Not done here:

- **Originals are untested on real files.** Drive H: is offline; the RAF and TIFF parsers
  are only tested on synthetic files.
- **Originals use EXIF orientation, not `ZROTATION`.** A user's rotation in Capture One
  will not show on them yet.

### Previews take Capture One's look from its thumbnail

What Capture One keeps in `Cache\`:

| File | What it is |
|---|---|
| `Thumbnails\*.cot` | JPEG, 450 px on the long edge (all 3 000 sampled), with every edit applied. |
| `Previews\*.cop` | JPEG-XL, 2560 px, linear sensor data before white balance and tone. **Already cropped and straightened** (a 2.26 crop gives a 2560×1133 `.cop`); quarter turns are not applied. |
| `Previews\*.cof` | 1000×667 greyscale detail map, not a picture. Possibly free sharpness data for stage 3. |
| `Browser\*.bc` | 34-byte records. |

So Capture One stores no large render with edits: it develops the `.cop` on the GPU
whenever it shows one. The preview now borrows what it lacks from the `.cot`, which is
Capture One's own finished render:

- **Black and white** when the thumbnail is grey, or, without a thumbnail (4% of
  variants), when `ZBWENABLED` is set or the film curve is ACROS/Monochrome/Sepia.
  - The flags alone miss many: in a sample, 434 of 481 grey thumbnails had `ZBWENABLED`
    off.
  - A raw shot in ACROS with the curve on "Auto" takes the simulation from the raw file,
    which the catalog does not record.
- **The tone curve:** the preview's brightness distribution is matched to the
  thumbnail's, keeping each pixel's colour ratios.

Measured with `cargo run --release -p c1cat --example lookcheck` (120 random photos,
median absolute difference from the thumbnail per channel, out of 255):

| | before | + b&w | + b&w + tones |
|---|---|---|---|
| black-and-white photos (48) | 32.7 | 32.5 | 8.1 |
| colour photos (72) | 27.6 | 27.6 | 6.8 |

Two limits:

- **Matching aims at the thumbnail, which is itself the target**, so the numbers flatter
  it a little. But the match is one global curve, which cannot copy detail, and side by
  side the previews look like Capture One's.
- **A stale thumbnail skews the curve slightly.** For example, one straightened photo
  still has a thumbnail with black corners. Colour saturation and colour grading are not
  matched.

`ImageRef` gained `monochrome` and `look` (a path to the small render).

### The app skeleton: Tauri 2 + Svelte 5

`app/` holds the window (`app/src-tauri`, a workspace member) and the UI (`app/src`:
Svelte 5, Vite 8, TypeScript 5.9; `svelte-check` does not support TypeScript 7 yet).

- **Commands:** `status`, `query` (any `Filter` as JSON, plus `QueryOptions`), `photo`,
  `collections`, `sync`. `Filter`, `Range` and `QueryOptions` now take serde defaults,
  so the UI sends only the fields it sets.
- **The `c1img:` protocol:**
  - `/thumb/<row>` sends Capture One's `.cot` as stored, without decoding it;
  - `/preview/<row>` renders the `.cop` (~250 ms) and sends a JPEG;
  - on Windows the page reaches it as `http://c1img.localhost/...`.
- **Startup:** the app opens the catalog and library, and syncs in the background.
  A `library-changed` event refreshes the window when anything moved.
- **UI, dark like Capture One:**
  - a search bar;
  - the sidebar counts rating, colour, year, camera, keyword tree (one level at a time,
    with a breadcrumb), albums and country; click a value to filter by it;
  - a grid of thumbnails that loads 300 at a time as you scroll;
  - a viewer that shows the thumbnail at once and swaps in the preview, with ← → Esc and
    EXIF, rating, place and keywords.

Checked on the real catalog by driving the WebView over its DevTools port:

| Query | Photos | Time |
|---|---|---|
| Everything | 99 716 | 9.9 ms |
| Year 2025 + keyword street | 8 743 | 16.7 ms |
| + text "tokyo" | 689 | 5.1 ms |

The viewer showed the black-and-white preview, and no errors appeared. A cold debug
build of the app takes 4.5 min.

Known gaps, for stage 1 (the first two fixed below):

- **Selecting a value hides the others in its group.** Counts follow the current filter,
  so with 2025 picked, Year lists only 2025. The fix is counting each group without its
  own constraint.
- **The grid is not virtualised.** It only appends pages of 300.
- **No thumbnail cache headers beyond `max-age`.**

## Stage 1: the browser

### Sidebar counts per group, and a virtual grid

- **Each group counts without its own filter** (`QueryOptions::facets_ignore_own`,
  `Filter::without`). With 2025 picked, Year still lists every year, counted over the
  other filters; the other groups count over everything picked. It costs one more
  counting pass per group the filter picks from.
  - Benchmark at 250k photos, counting this way: 3–5 filters p95 4.9 ms (was 1.7 ms
    counting over the matches only), text p95 2.6 ms, everything p95 8.4 ms. Gates pass.
- **The grid keeps only what is on screen** (`app/src/Grid.svelte`): about 60–85
  cells at any scroll position, absolutely placed inside a box as tall as the whole
  result. Photo rows load in pages of 500 as the grid reaches them, and the viewer
  loads the next page when stepping past one.
  - On the real catalog (99 716 photos, a 2.2 million px tall grid), jumping to the
    middle or the end fills the screen with thumbnails in about 70 ms.
  - Closing the viewer scrolls the grid to the photo last shown.
  - The scrollbar is always present: WebView2 did not report the width change when it
    appeared, which left the last column under it.

### The library tree: albums, smart albums, folders, keywords

The sidebar now starts with three trees, each node counted with the other filters
applied (its own pick aside). Picking a node filters by it, and picking it again lets
go. Open branches and folded sections are remembered between runs.

- **Albums:** groups, projects, albums and smart albums, nested as in Capture One.
  Groups only expand. The catalog's hidden root ("[Collection]", pk 1) is no longer
  reported as a collection.
- **Smart albums.** Capture One stores their rules (`ZSMARTCRITERIA`), not their
  members. `source-c1/src/smart.rs` reads the rules into `c1model::SmartRule`, and the
  library expands a picked smart album into a filter.
  - The catalog's 27 smart albums use three kinds of condition, and all three are
    supported: keyword contains (substring of a keyword's name at any level, ignoring
    case), rating (is / at least / greater than) and capture year. Anything else is
    kept as `Unsupported`, and the album shows disabled with the reason.
  - "street 4+" selects 5 084 photos, the same as the equivalent filter written by hand.
  - Counting all 27 under a filter takes 14 ms, in a separate call so it never delays
    the grid.
- **Folders:** a new `folder` dimension (schema 2) holds every folder above each photo
  in the path's own case (`H:`, `H:/fotos`, `H:/fotos/2026_06`). Names sort naturally,
  ignoring the leading spaces some folder names on H: have.
- **Keywords:** the whole tree from the counts, replacing the one-level list and
  breadcrumb.
- **Filters gained** `keywords_containing`, and `all_of` / `any_of` groups of nested
  filters (what smart albums expand into).
- **The store now records its model version** (`MODEL_VERSION` 2, as `Collection`
  gained `rule`). A store written by another version is dropped and refilled by the
  next sync, which takes a few seconds for the real catalog.

### Selection and the details panel

- **Click selects, double-click or Enter opens** the viewer, as in Capture One. Arrow
  keys, Page Up/Down, Home and End move the selection and keep it on screen.
- **The details panel** (right, toggled with `i` or the Details button, remembered)
  shows the selected photo:
  - rating, colour label, edited and in-trash marks;
  - capture time, camera, lens, exposure, pixel size;
  - keywords, albums, place and GPS (with where the position came from), IPTC caption
    fields, folder, file size, import time, styles, layers and the catalog id.
- **Links filter the grid:** each level of a keyword, an album, the folder and the
  camera. The tree opens the branches above what was picked so it shows.
- **The viewer shows the same panel** at its side while it is on, and stepping with
  ← → updates both.

Stage 1 is done. The app does not load originals: they may be offline, so the cached
previews are the largest image it shows. The `original` tier stays in `c1cat image`, untested
on real files.

- **Fixed:** after a filter change, cells already on screen kept the previous result's
  thumbnails while the details panel and viewer showed the photo now at that position.
  The page map was swapped for a new one, but the variable holding it was not reactive.

## Stage 2: editing and sync to Capture One

### Writing ratings and colour tags (`source-c1/src/write.rs`)

Ported from the Python `safety.py` and `cmd_meta.py`. Capture One now reports ratings
and colour tags as writable.

- **Write status, cheapest check first:** `Locked` while Capture One runs, while a
  rollback journal is present, or while any program holds the file (an open with no
  sharing fails). `ReadOnly` when the journal mode is not `delete` or the schema is not
  160800. `Ready` otherwise.
- **`plan` reads the live catalog,** so it works with Capture One open. Each change
  compares its `base` with the catalog: apply, no-op (already so) or conflict (someone
  changed it, or the photo is gone).
- **`apply`:**
  - refuses unless the status is `Ready`;
  - backs the catalog up through SQLite's backup API into `<data dir>/backups`, with a
    JSON manifest beside each copy;
  - an unchanged catalog reuses its newest backup, and the newest 5 are kept;
  - then, in one `BEGIN IMMEDIATE` transaction, it re-plans and writes nothing if the
    catalog no longer agrees (`StalePlan`).
- **Where the values go:** both metadata rows (adjustment and combined layer), never
  the default layer. Unrated and no colour are NULL. `ZDOCUMENTCONTENT.ZDATEMODIFIED`
  is stamped.
- **CLI:** `c1cat rate --set 0-5 | --clear` and `c1cat color --set NAME`. They take the
  usual selectors, are dry runs unless `--apply` is given, and refuse an empty
  selection.
- **Tests:**
  - A test catalog built from the real schema (`tests/fixtures/schema.sql`) runs the
    unit tests and the conformance checks (`check_read`, `check_write`).
  - It also runs an end-to-end apply: backup first, then the next snapshot sees the
    change.
- **Differential test against Python:** `tools/difftest/writetest.py`.
  - It copies the catalog twice and runs the same six edits through both
    implementations: rate, colour, clear, none and 0 on 20 variants in four starting
    states.
  - It then compares every table row by row. On the real catalog the copies are
    identical: 33 changes, 32 metadata rows differ from the original, and nothing else
    changed.

### Editing in the app, the queue, and writing to Capture One

- **Editing:**
  - Click picks a photo; Ctrl+click adds or removes one; Shift+click adds a range;
    Ctrl+A picks the whole result; Esc goes back to one.
  - Capture One's keys: 0–5 set the stars (0 clears); `-`, `+` and `*` tag red, green
    and yellow.
  - The details panel's stars and colour dots edit too, and say how many photos an
    edit applies to.
  - Ctrl+Z undoes an edit and Ctrl+Y (or Ctrl+Shift+Z) redoes it, one key press or
    click at a time, however many photos it touched.
- **The library shows an edit at once** (filters, counts, panel), whether Capture One
  is open or not. A blue dot marks photos with edits not yet written, and the footer
  says how many are waiting.
- **The queue** (`c1index/src/edits.rs`) lives in `edits.redb`, beside the store and not
  in it. The store is a copy of the sources and is dropped on a format change; this is
  the user's own work.
  - One entry per photo and field. `base` is what Capture One held when the field was
    first edited.
  - Editing a field back to that value removes the entry.
  - Values are JSON, so an old queue still reads after `Op` grows.
- **Syncs keep queued edits on top** of what Capture One sends:
  - Capture One already holding the wanted value settles the entry.
  - Capture One changing the field to something else marks a conflict (`theirs`), and
    the user's value keeps showing until they choose.
- **Event log:** every edit made here, and every rating, colour, keyword and album
  change a sync brings in, goes to an event log (for the history views of stage 4).
- **"Write to Capture One…"** pulls Capture One's state, then shows:
  - what would be written;
  - conflicts, each with *Keep mine* or *Take Capture One's*, one by one or all;
  - edits that can no longer be written;
  - edits already matching.

  It writes only while Capture One is closed and every conflict is settled. On
  success the queue empties and the backup's path is shown. *Undo all…* drops the
  queue.
- **Tests:**
  - Seven library tests on a memory source:
    - an edit shows and is queued;
    - queued edits stay on top of a sync;
    - a conflict is marked, then kept or taken;
    - the same change made in the source settles the queue;
    - the queue is written to the source and settled;
    - discarding shows the source's value again;
    - the queue outlives a dropped store.
  - In the app, against the live library: rate, Ctrl+click, tag, undo, redo, and the
    dialog's plan. Nothing was written, and the queue was left as found.
  - End to end on a copy of the catalog, in a second app instance:
    - two edits, then a rating changed in the copy behind the app's back;
    - the dialog shows the conflict, *Keep mine*, write;
    - the copy holds both values on the adjustment and combined rows only;
    - the backup holds the state before the write;
    - both pass `PRAGMA integrity_check`.

### Writing on demand, autosave as an option

At the user's request, nothing goes to Capture One unless they ask: edits queue in the
app until *Write to Capture One…*. **Autosave** (a footer checkbox, off by default, kept
in `<data dir>/settings.json`) writes the queue by itself.

- **How autosave runs:** a backend loop (`autosave_loop` in the app) checks every 4 s.
  It writes once there has been no edit for 8 s, the queue is non-empty, and the
  catalog is free, through the same plan, conflict and backup rules as the dialog.
- **What it says in the footer:**
  - "saving to Capture One when you pause…";
  - waits for Capture One to close (or for another program holding the file);
  - "autosave paused: N conflicts" (opens the list);
  - "saved N edits at 09:21";
  - failures.

  A pause for conflicts or a failure is not retried until the queue changes.
- **Backups shared by the app's own writes:** while only the app has written since the
  newest backup (the catalog still matches the size and time recorded after the app's
  last write) and the backup is under an hour old, the next write reuses it, instead of
  copying the 730 MB catalog every few seconds.
  - Backup times are whole nanoseconds and milliseconds: decimals did not survive the
    trip through JSON exactly.
- **Fixed:** photos that tie on the sort key (same capture second, same import, same
  rating) swapped places when one was edited, because an edit re-adds its document
  and the index broke ties by document order. The sort keys now carry the row
  (schema 3): `captured_sort`, `imported_sort` and `rating_sort`.
- **Tested end to end** on a copy of the catalog, in a second app instance:
  - autosave off: an edit stays queued and the catalog is unchanged;
  - turned on: written after the pause; a second edit shares the backup;
  - the file held open with no sharing (as Capture One does): it waits, and saves a
    second after the file is released;
  - a rating changed in the copy behind the app: "paused: 1 conflict", nothing
    written; *Keep mine*, then saved with the user's value;
  - a new backup is made after the outside change.

### Keywords

- **Writing** (`source-c1/src/keywords.rs`), ported from the Python `keywords.py` and
  `cmd_keywords.py`:
  - A photo's keyword string is parsed with its indices. Added paths are appended and
    numbered after the last; removed ones are dropped and the indices made dense again.
  - The string is written to the adjustment row sorted by path (bytes) and to the
    combined row sorted by index. No keywords is NULL.
  - A missing keyword node (and any missing level above it) is inserted into the
    `ZKEYWORD` nested set the same way Python does: everything at or after the gap is
    lifted into a disjoint range and brought back two higher, so the UNIQUE and CHECK
    constraints hold at every step.
  - The tree is checked before the commit; a broken tree rolls the write back. Names
    with `,` or an empty level are refused.
  - Keyword sets do not conflict: adding one that is there, or removing one that is
    not, is a no-op.
- **CLI:** `c1cat keyword add|remove PATH... <selector> [--apply]`.
- **Differential test:** `writetest.py` now also runs six keyword edits:
  - an existing keyword;
  - new nested ones;
  - a child under the tree's first root, which shifts 564 nodes;
  - three at once;
  - two removals.

  On the real catalog the Rust and Python copies are identical, `ZKEYWORD`
  included. (The Python side rebuilds its mirror before each keyword edit, since it
  starts from the mirror's keywords.)
- **The queue** keeps one entry per photo and keyword (`keyword:<path>`). Adding then
  removing the same keyword cancels out. Multi-keyword ops are split.
- **In the app:**
  - each keyword in the details panel has a × to remove it;
  - an "Add a keyword" field (Ctrl+K) completes from the catalog's 560 keywords, most
    used first, and takes nested paths (`trips | japan`);
  - both apply to every picked photo;
  - queued keywords show in blue;
  - the panel sorts keywords so the list keeps still;
  - the Write dialog lists `keyword: + uitest|nested` / `keyword: − cola`.
- **Tests:** four write tests and one library test. In the live app: add, remove, the
  dialog, undo twice; the queue was left empty.

### Keyword tree: rename, join (replace), group, ungroup, and a search bar

- **One primitive** (`c1model::KeywordRemap`): a list of `from → to` paths. Each
  keyword, with everything under it, moves to its new path; one landing on a keyword
  already there folds into it. The four operations are built on it:
  - rename;
  - join several into one, existing or new (replace is a join of one);
  - group under a parent, existing or new, or move to the top level;
  - ungroup: the children move up a level, and the group goes if no photo carries it
    itself.
- **Writing** (`source-c1/src/keywords.rs`):
  1. Every photo whose keyword string has a moved path is rewritten, keeping index
     order and dropping duplicates, as Python's `_rewrite_paths` does.
  2. The tree is reshaped. Nodes keep their `Z_PK` and columns; folded ones are
     deleted once nothing points at them (the bundled SQLite enforces `ZPARENT`'s
     foreign key). Missing parents are created.
  3. Every moving node first steps aside under a temporary name, so
     `UNIQUE(ZNAME, ZPARENT)` never trips; a name swap works.
  4. The intervals are renumbered (Python's `rebuild_tree` order) only when the
     structure changed; a plain rename leaves them, as Python does.
  5. The whole tree is checked before the commit.
- **CLI:** `c1cat keyword rename | move | merge | group | ungroup`.
- **Differential test:** rename, move to the top level, move under an existing and
  under a new parent, and merge, on the real catalog. Identical to Python, `ZKEYWORD`
  included (565 rows).
- **Queued like everything else** (`remaps` in `edits.redb`, applied in order):
  - the library rewrites its photos at once;
  - syncs lay the remaps over what Capture One sends;
  - queued keyword edits follow their keyword to its new path;
  - the keyword list (completion) shows the tree as it will be.
- **Undo:** drops the remap and re-reads the photos it touched from the source: their
  fingerprints are cleared, and the next sync is a full one.
- **Planning:** photo edits are planned against the catalog as the remaps will leave
  it (`PhotoSource::plan_after`), so removing a keyword just renamed is not lost.
  Each remap is checked after the earlier ones; one whose keywords are gone is listed
  as blocked.
- **Writing order:** remaps first, then the photo edits, in one transaction under one
  backup.
- **In the app:**
  - right-click a keyword in the sidebar tree for Rename…, Join or replace…, Group
    under…, Move to the top level and Ungroup;
  - the dialog takes more keywords with completion, counts the photos carrying them,
    and says when the target is new;
  - Ctrl+Z undoes a tree change like any edit;
  - the Write dialog lists keyword changes first;
  - a search bar above the Keywords tree shows only matching keywords, with the
    branches above them opened.
- **Tests:**
  - five write tests: rename keeps the intervals, join, group then ungroup, an
    ungrouped group still in use stays, name swap;
  - a blocked-remap test;
  - three library tests: rename through sync and write, undoing a join, the
    grouped/ungrouped keyword list;
  - in the live app: search, rename, group, the Write dialog, two undos;
  - end to end on a catalog copy: rename, then a removal of the renamed keyword, a
    group under a new parent, and an add by the new path. Written in one go, the
    removal followed the keyword through both changes, the tree has
    drinks › cola drink, its intervals are contiguous, and `integrity_check` is ok.
- **Seen in passing:** 159 photos carry keywords only from their file (the default and
  combined layers, not the adjustment layer). The app reads the adjustment layer, as
  the Python tool does, so it does not show them, and keyword changes leave them.

### Removing a keyword takes the keywords under it

- **What was wrong:** reported on photo 64249 (`animal`, `animal|cat`, `animal|dog`,
  `street`). Removing `animal` and `animal|cat` left `animal|dog`, because a removal
  took only that exact keyword.
- **Now:** removing a keyword from photos removes everything under it as well. The
  library splits the removal into one queued removal per keyword the photo actually
  has, so undo restores exactly those, and the write to Capture One is still the exact
  per-keyword removal the differential test covers.
- The panel's × says when it will take keywords under it too.

### Tile size

- The header sets the grid's tiles: a slider (about that wide; the count per row follows
  the window), a per-row box (that many whatever the window), and 3:2 or square.
  Ctrl+wheel and Ctrl+plus/minus step one per row; Ctrl+0 resets. Remembered.
- Rescaling keeps the focused photo where it was on screen, or else the top row at the
  top, over any number of steps.
- Tiles wider than the 450 px thumbnail load the preview for what is on screen once
  scrolling stops.

### Location, GPS and caption fields; copy and paste between photos

- **Writing** (`source-c1/src/write.rs`), as the Python `cmd_meta.py` does:
  - location (`ZIMAGE_CITY`, `_STATE`, `_COUNTRY`, `_ISOCOUNTRYCODE`, `_LOCATION`) and
    caption (`ZCONTENT_DESCRIPTION`, `ZCONTENT_HEADLINE`, `ZSTATUS_TITLE`,
    `ZCONTACT_CREATOR`, `ZSTATUS_COPYRIGHTNOTICE`) go to the adjustment and combined
    metadata rows; only the columns that change are written, and a cleared field is NULL;
  - GPS goes to `ZIMAGE.ZGPSLATITUDE/LONGITUDE` as `50.0614N`/`19.9366E`, the shortest
    decimal that reads back as the same value. It is per image: every variant of it
    moves. Altitude is not stored.
- **Conflicts:** GPS compares by position only, so a position typed here reads back from
  Capture One as done, not as a conflict.
- **CLI:** `c1cat describe --description/--headline/--title`, `c1cat iptc
  --set-city/--set-state/--set-country/--set-country-code/--set-location/--set-creator/
  --set-copyright` (empty clears), `c1cat geo --lat --lon | --clear`.
- **Differential test:** ten more cases (set, clear, accented names, GPS over decimal and
  camera-written `50,2.25N` values, whole degrees, clearing): SAME as Python.
- **In the app:**
  - the details panel's Location fields (country, code, state, city, location, GPS) are
    typed in place; Enter or leaving the field saves, Escape puts it back. GPS takes
    `50.0614, 19.9366`, N/S/E/W letters or degrees-minutes-seconds. With several photos
    selected, a field typed applies to all of them;
  - **Copy…** (Ctrl+Shift+C) opens a list of the photo's fields with their values; tick
    what to copy (keywords: add to theirs, or replace theirs). **Paste** (Ctrl+Shift+V)
    puts them on the selected photos as one undoable edit, queued like any other. The
    clipboard holds the photo as it was when copied, survives restarts, and copying an
    empty field clears it on the targets (the dialog says so).
- **Tests:** four write tests, a GPS format round trip, three paste and typing tests in
  the app crate. In a second app instance on a catalog copy: typed fields, bad GPS, copy,
  paste to two photos, undo, redo, then a write checked in the copy's database.

### Filter summary and date filters (issues #1, #2)

- **Filter summary:** a bar of chips above the grid, one per active filter value, each
  with its ×, and Clear filters at its end. Only there while something is filtered.
- **Date** (second in the sidebar, under Albums): a tree of years › months › weeks with
  counts. A week is the days of one ISO week inside one month (`Dim::Week`,
  `2025-01-W05`), so a week across two months shows under each with its own days and
  the weeks add up to the month. Picking a node opens it; picking it again goes up a
  level. The tree counts as if no date were picked, so all of it stays reachable.
- **Custom range…** opens From and To (each optional) with "Last 7/30/90/365 days";
  Apply sets `captured`. A range and a tree pick replace each other.
- Index schema 4 (the week facet): rebuilt from the store on the first start, no resync.

### Opening a chosen source; providers

- **Providers** (`c1model::provider`): a `Provider` is a kind of source. It has an id
  (`capture-one`), says how a location is picked (a file of some types, or a folder),
  recognises a location, gives a stable key for the app's data about it, and opens it
  as a `PhotoSource`. The app holds a `SourceSpec { provider, location }` and the list
  of providers it was built with (`app/src-tauri/src/sources.rs`); another kind of
  source is one more provider there, nothing else in the app changes.
- **Capture One** (`source_c1::CaptureOneProvider`): a catalog is its `.cocatalogdb`
  file or the folder holding exactly one. Its data key is the one used before, so
  existing libraries, queues and backups carry over (a test pins `fiuji-ba047789`).
- **Opening:** `c1studio <path> [--provider <id>]`; else `$C1_CATALOG` (scripts, test
  instances: not remembered); else the source opened last; else a provider's usual
  place. In the app, the header's source menu shows what is open, recent sources (each
  can be forgotten), "Capture One catalog…" (system file dialog, `tauri-plugin-dialog`)
  and a typed path. Switching opens the new source's own library and settings, then the
  window reloads. Recent sources: `%APPDATA%\c1studio\sources.json`.
- **Tested** in a separate build with its own data and settings: a path on the command
  line, a typed folder, a bad path, back through Recent, and a restart reopening the
  last source.

### Older Capture One catalogs: read, and say which version

- **Version:** `ZVERSIONINFO` keeps a row per Capture One that opened the catalog
  (`ZAUTHOR` "16.5.5.2701 Pro Win", `ZVERSION` 1650). The newest row is the catalog now;
  the oldest says what made it. `source-c1/src/compat.rs` turns that into "Capture One
  16.5.5 Pro (Windows), catalog schema 1650 (created with 16.4.5)", re-read on each
  full read since a newer Capture One upgrades a catalog in place.
- **What is checked:** schemas 160906 (16.9) and 160800 (16.8) read and written; 1650 (16.5, the
  `other` catalog) read, writing off. Any other schema is tried for reading and
  marked untested, writing off. 1650 lacks `ZRETOUCHINGLAYER`.
- **Adapters** (`source-c1/src/adapter.rs`): what differs in reading between schemas sits
  behind the `Adapter` trait, and the adapter is chosen by the schema number. One adapter lists
  every schema it was checked against (16.8 and 16.9 share one; 16.5 has its own, which
  reads no retouching layers). Each method's default is the newest schema's way, so an
  adapter overrides only what differs. A schema no adapter lists is read with the
  adapter of the nearest older one, untested, and not written; its retouching layers
  are read by looking for the table in the catalog itself, since the adapter is then a
  guess. A new Capture One version is a line in an adapter's list when nothing used
  differs (after `tools/difftest` on such a catalog), a new adapter when something does.
  Writes are only switched on or off per adapter today (`compat::check_writes`, asked
  by `write.rs` for the catalog and for a backup to restore). The entity numbers
  (`Z_ENT`: `ENT_KEYWORD` and `ENT_COMBINED` in `keywords.rs`, literals in `albums.rs`
  and `extract.rs`) are outside the adapter: they are the same in every schema written
  (16.8 and 16.9), and become adapter methods when a schema changes them.
- **`Compatibility`** (c1model, in `SourceInfo`): format, read and write support
  (`Tested`/`Untested`/`Off`) and a note, so any provider can say the same.
- **In the app:** a footer badge ("read-only · 16.5", "untested version · 15.3") with the
  details on hover and in the source menu; the write dialog and autosave say why a
  catalog is not written. A read that fails names the version and the versions the app
  reads, shown in full in the empty grid ("sync failed" in the footer). Why the last
  sync failed is kept in the session, so the window shows it however late it asks.

### Editable IPTC fields

- **Fields** (the set the Python oracle writes, so the differential test checks each):

  | In the panel | Capture One section | Column |
  |---|---|---|
  | Headline | IPTC – Content | `ZCONTENT_HEADLINE` |
  | Description (several lines) | IPTC – Content | `ZCONTENT_DESCRIPTION` |
  | Title (IPTC Object Name) | IPTC – Image | `ZSTATUS_TITLE` |
  | Job ID | IPTC – Status | `ZSTATUS_JOBIDENTIFIER` |
  | Instructions | IPTC – Status | `ZSTATUS_INSTRUCTIONS` |
  | Source | IPTC – Status | `ZSTATUS_SOURCE` |
  | Copyright | IPTC – Status | `ZSTATUS_COPYRIGHTNOTICE` |
  | Creator | IPTC – Contact | `ZCONTACT_CREATOR` |

  Title is IPTC's Object Name, a short formal identifier, not a caption; Capture One
  shows it under IPTC – Image, and so does the panel, with that said on hover.
- **Model:** `Iptc` gains `job_id`, `instructions`, `source` (`#[serde(default)]`, so
  queued edits still load); `MODEL_VERSION` 3, so the library re-reads the catalog
  once.
- **Writing** as before: only changed columns, adjustment and combined rows, NULL when
  cleared. CLI `c1cat iptc --set-job-id/--set-instructions/--set-source`. The
  differential test adds Title, Headline, a two-line Description and the status
  fields, set and cleared: SAME.
- **Panel:** Location stays its own section (Country, Code, State, City, Location,
  GPS); below it IPTC – Content, Image, Status and Contact, typed in place like
  Location. Description is a text area: Enter adds a line, Ctrl+Enter or leaving
  saves. Several photos selected: a field typed applies to all. Copy/paste offers the
  same groups.

### Location tree and ISO country codes

- **Tree:** `Dim::PlaceTree` (index schema 5) holds `Country|State|City|Location` and
  every level above it, a missing level as `—` so the levels stay strict (`Poland|—|
  Kraków`: no state). Filter `place_under`; the sidebar's Location section replaces
  the flat Country list, `(no state)` and the like for missing levels.
- **Country ↔ ISO code** (`app/src/lib/countries.ts`): names from the browser's ICU
  region names in English, Polish and the user's language (retired codes such as DD
  left out), plus aliases (USA, UK, England, Hong Kong…). Typing a country fills its
  code, clearing it clears the code, an unknown name clears a code that belonged to the
  old country; a code typed with no country fills the country. Codes are never learned
  from the catalog, whose own pairs include China/HK and UK.
- **Fill in:** flag `no_country_code` counts photos with a country but no code; the
  dialog lists their countries with the code each name gives and sets them as one edit
  (`set_country_codes`). On a copy of fuji: 7,857 photos filled and written (23 s,
  debug build), none left without a code, both metadata rows, integrity ok.

### Renaming and joining places

- Right-click in the Location tree: **Rename…** / **Join into…** (**Set a name…** on a
  missing level). One primitive, `move_place(from, to, code)`: every photo at or under
  `from` takes `to`'s levels (same depth), keeping the levels below; queued as
  `SetPlace` edits, one undo. A country renamed to a known name takes its ISO code.
- Join lists the places at the same level from the whole catalog, names equal but for
  case and accents first (Krakow / Kraków / krakow), then siblings, then the most used.
- No new catalog writes: `SetPlace` is the path the differential test covers. On a copy
  of fuji: Krakow joined Kraków, USA renamed into United States (US, 3,095 photos),
  hong-kong → Hong Kong and undone; written, integrity ok.

### Several photos: shared keywords, fill and sync

- **Keywords of a selection:** with several photos picked, the panel lists every
  keyword any of them has (`keyword_counts`). One on only some is dimmed with a count
  (3/5) and a + that adds it to all; *Add to all* does so for each such keyword; ×
  removes from all. Read 80 ms after the selection settles, so Shift+arrows stay quick.
- **Fill** (Ctrl+Alt+V, or *Fill* next to *Paste*): `paste_ops(.., fill)` only sets
  fields the target leaves empty and adds the keywords it lacks; an empty source never
  clears, and *replace theirs* turns into an add. A unit test pins it.
- **Sync to N…** (Ctrl+Shift+S): the Copy dialog, opened on the focused photo, puts the
  ticked fields straight onto the rest of the selection, *Overwrite* or *Fill*
  (remembered). The choice also lands on the clipboard.
- **Range by keyboard:** Shift with arrows, Page Up/Down, Home and End extends the
  selection like Shift+click.

### Albums and smart albums

- **Two kinds, as in Capture One:** an *album* holds the photos put into it
  (`ZVARIANTINCOLLECTION` and `ZIMAGEINCOLLECTION` links); a *smart album* holds none,
  only its rule (`ZSMARTCRITERIA`). Only albums take photos: putting one into a smart
  album, a group or a project is refused (`membership_problem`), in the library, the
  plan and the write.
- **Model:** `CollectionChange` (c1model): `Create` (album, smart album with its rule,
  or group; in a group or project or at the top level), `Rename`, `SetRule` (smart
  albums), `Delete` (with everything inside). A new collection's id is
  `new:<uuid>`; the uuid is written to `ZUUID`, so later changes and photo edits in the
  same write find it, and the next sync brings Capture One's own id. `ApplyPlan.collections`
  are written after the keyword tree and before photo edits. `PhotoSource::plan_after`
  takes them; `check_collection` says why one can no longer be written.
  `CollectionChange::apply_to` is the reference behaviour (the in-memory source
  follows it, giving made albums ids of its own as a real source would).
- **Capture One's own collections:** the root names Recent Captures, Recent Imports,
  All Images and the Trash. `Collection.system` marks them (`MODEL_VERSION` 4, so the
  library re-reads once): never renamed, deleted or given albums from the app. The
  albums Capture One makes in Recent Imports are the user's. Projects are not deleted
  here.
- **Writing** (`source-c1/src/albums.rs`, ported from Python's `collections.py`): rows
  as Python makes them (`ZPROJECT` from the parent, `ZCOLLECTIONINDEX` after the
  siblings, the default search and filter blobs byte for byte); smart rules in Capture
  One's layout (`smart::criteria`, CRLF and the disabled `ANY` block, read back equal),
  `Rating {min, max}` as *is* or *at least*; membership album by album, refused if it
  would leave more links that do not match. Deleting also removes what pointed at the
  collection: `ZSELECTEDVARIANTS`, `ZCOMPAREVARIANTS`, and the document's selected
  collection (moved to All Images). The Python `delete` did not, and cleared
  `ZPRIMARYVARIANT` where it held the *collection's* pk (it holds a variant): both
  fixed in the oracle too.
- **Library:** album changes queue in `edits.redb` (table `collections`) and show at
  once (`Library::collections` lays them over the store; smart rules follow). Deleting
  an album drops the queued edits that put photos into it, kept with the change so
  undoing it brings them back. Undoing a new album takes what was queued for it since:
  changes to it, albums made in it, photos put into it. Photo membership edits queue
  per album (`collection:<id>`) like keywords.
- **CLI:** `album create|rename|delete|add|remove`, `group create`, `smart create|rule`,
  named and flagged as the Python ones.
- **In the app:**
  - the + beside Albums and a right-click on an album: New album / smart album /
    group, Put the N selected photos here, Edit rule… (match all or any of *Keyword
    contains*, *Rating is*, *Rating is at least*, *Captured in year*: the conditions
    every smart album in the fuji catalog uses), Rename…, Delete… (lists what goes);
  - the details panel's Albums: × takes photos out, *Put in an album* completes from
    the albums, *New album…* can take the selected photos; with several selected, an
    album holding only some shows 3/5 and + puts the rest in;
  - queued albums show in blue; the Write dialog lists album changes before photo
    edits, with *Drop these* for ones that can no longer be written; Ctrl+Z / Ctrl+Y.
- **Tests:**
  - model: changes and paths, what is refused, membership queue keys;
  - write level (run with Capture One open): albums made, filled and emptied, a group
    deleted with its album, links and selected collection; Capture One's own left alone;
  - source level (Capture One closed): the same through `PhotoSource`;
  - library: made here, filled, a smart album by its rule, written and back under
    the source's ids; delete and undo; undoing a new album takes its queue.
  - differential: `writetest.py` adds groups, albums, filling, emptying, `--create`,
    rename, two smart albums (all and any, `&` escaped), adding to and taking from an
    album Capture One made, and deleting a group with an album in it. ZCOLLECTION:
    SAME. The link tables were compared by rowid and differed only in insertion order
    (Python inserts in its selector's order, Rust album by album); they are now
    compared as sets, since nothing points at a link row's `Z_PK`. On a copy of fuji:
    SAME (111 changes, every table).
  - end to end on a copy of fuji in a second instance: a new album filled with three
    photos from the panel, a smart album *street* ∧ ★★★★+ (5,086 photos, the same as
    Capture One's own "street 4+"), a smart album refusing a photo, rename with undo
    and redo, written (own ids #907 and #908 after the sync), then a photo taken out
    and the smart album deleted, written; the album row matches Capture One's fields
    and `integrity_check` is ok.

### Backups and restore

- **Contract:** `PhotoSource::backups()` (newest first) and `restore(id)`, which
  returns the backup of what it replaced; `BackupInfo` (id, path, time, size, note).
  Defaults: none, and restore unsupported.
- **Capture One** (`write::restore`): the backup is checked first (`quick_check`, and the
  schema this build writes; anything else is refused before the catalog changes). Then
  the catalog as it is now is backed up *fresh* (a backup only covering an earlier
  state, which ordinary writes may share, does not do), noted *before restoring the
  backup of …*, and never prunes the backup being restored. The backup is copied over
  the catalog with SQLite's backup API (`Connection::restore`), and the result checked.
  Refused like a write while Capture One or anything else holds the catalog.
- **App:** *Backups…* in the source menu: the list (when, how long ago, size, note) and
  *Restore…* with a confirmation that says what is undone and that it can be undone.
  After a restore the catalog is read in; queued edits stay queued.
- **CLI:** `c1cat backups [--json]`, `c1cat restore BACKUP [--apply]`.
- **Tests:** restore and undo of it (keeping one backup, the one restored survives the
  backup made first); a backup of another schema is refused with the catalog unchanged.
  In the app, on a copy of fuji: restoring the backup from before the albums were
  written took them away, the replaced catalog showed at the top, and restoring it
  brought them back.

### Albums in the left panel, drag and drop, moving

- Asked for (2026-10-11): album management in the left panel, photos added by drag and
  drop, taken out from the photo's album list or the album itself.
- **Left panel:** *+ Album*, *+ Smart album*, *+ Group* under the title (the + menu went),
  and a hint line. The details panel keeps the photo's albums with × (and 3/5 with +
  for several); its *Put in an album* field and *New album…* went.
- **Drag and drop** (`dragDropEnabled: false` in the Tauri window, which otherwise takes
  drops for files on Windows): grid tiles onto an album put them in (the picked photos
  if the tile is picked); an album or group onto a group or project moves it, onto
  the Albums title to the top level. Drop targets light up.
- **Delete** while the grid shows an album takes the picked photos out of it.
- **Moving:** `CollectionChange::Move` (model: not into itself or what is under it, not
  where it is, not a project or a group holding one, not Capture One's own). Capture One:
  `ZPARENT`, `ZCOLLECTIONINDEX` after the new siblings, and `ZPROJECT` set again for it
  and everything under it (into a project and out tested). Menu: *Move to…* (a dialog
  with the places it can go) and *Move to the top level*.
- **Fixed:** the album menu's *Put the N selected photos here* (and the new *Move to the
  top level*) did nothing: the menu was closed before the album was read, and Svelte 5's
  `{@const}` then read an empty menu.

### Copy and paste like Capture One

- Reported: "copying properties between photos does not work". The paste itself worked
  (checked in the sandbox with real keys and clicks); what failed was silence. A paste
  onto photos already holding the values changed nothing and said nothing, and Ctrl+C /
  Ctrl+V did nothing (only Ctrl+Shift+C / V did).
- **Tiles** show ↑ (copy at once) and ↓ (Paste from …) on hover, as Capture One's do.
- **Paste…** (↓, the panel, Ctrl+Shift+V) chooses the fields and **Overwrite** or
  **Merge** (was "Fill": empty fields filled, keywords added); the choice is
  remembered for Ctrl+V. Ctrl+C copies, Ctrl+V pastes, Ctrl+Alt+V merges.
- The footer says what a paste did ("Pasted onto 3 photos") or that nothing changed.
- **Tested** in the sandbox on the fuji copy: ↑ and ↓, the paste dialog with Merge,
  two photos dragged onto an album, an album dragged into a group and moved back from
  the menu, Delete in an album; all written, `integrity_check` ok.

- **Changed after:** the user wanted one big button that copies from a photo into the
  selected ones, not tile buttons. The tile ↑/↓ went; **⇉ Copy to N selected** in the
  header (shown with several picked) opens the field choice with Overwrite or Merge
  and puts the focused photo's fields on the rest (what *Sync to N…* did, renamed
  *Copy to N…* in the panel too).

## Stage 3: local analysis

### Measuring photos

- **`crates/c1analysis`** (pure functions over pixels, `image` only): from a render at
  most 512 px long, which Capture One's thumbnails about are:
  - shape (width, height of the render: crop and rotation included);
  - main colours: k-means (k 5) in CIE Lab over a 64 px copy, started from pixels
    spread through the lightness range so the same picture gives the same palette;
    mean Lab chroma for black and white;
  - tones: mean and spread of luminance, shares clipped at either end;
  - sharpness: the variance of the Laplacian in the best of a 4×4 grid of tiles, so a
    sharp subject on a soft background counts;
  - a difference hash (64 bits).
  Classes (`shape`, `hues`, `light`, `focus`) are made from these at index time;
  `VERSION` re-measures, `CLASSES` only rebuilds the index.
- **Groups** (`groups.rs`): duplicates are different images (not variants of one) taken
  at the same instant whose hashes are at most 3 bits apart (found through four 16-bit
  bands; featureless hashes, near all 0 or all 1, are left out). Series: one camera,
  each photo within 4 s of the one before and at most 22 bits from it, three or more.
- **Library:** results in `analysis.redb` (by photo key, with the render's size and
  modification time, so a photo is measured again only when Capture One renders it
  again; kept apart from the store, which is dropped when its format changes). In
  memory with each photo's groups (`dup:<row>`, `series:<row>`, named after the
  group's first row); every document is built with them. New dimensions `shape`,
  `hue`, `light`, `focus`, `group`; flags `analysed`, `duplicate`, `series`; fast
  fields `sharpness`, `brightness`. Filter fields to match, and a sharpness range.
- **Runner** (`c1index::analyse::run`): stats each photo's thumbnail, measures the ones
  that changed in batches of 1000 across threads, commits each batch, then regroups.
  The app runs it after every sync on half the cores (footer: *measuring photos N /
  M*), stops it when another catalog opens; `c1cat analyse [--threads] [--stats]`.

### Tuned on the fuji catalog

- **Speed:** 95,704 thumbnails (all there are) in 4 min 9 s on 11 threads, 2.6 ms a
  photo, none unreadable. Release build; dev builds optimise `c1analysis` too.
- **First thresholds were wrong for this catalog** (`--stats` and contact sheets drawn
  in the app):
  - focus: grain and JPEG noise lift the Laplacian everywhere (median 4,141); 99.6%
    were "sharp". Looked at by eye, below ~300 is motion-blurred or missed, up to
    ~700 soft or low in detail (fog): blurry < 300 (1.6%), soft < 700 (3.8%);
  - light: a low-key catalog (median brightness 0.31); dark < 0.2, bright > 0.55;
  - colour: black and grey dominated the colour photos; colour names now leave out
    black, white and grey (*muted* when no colour shows);
  - duplicates: "alike within 3 bits" chained unrelated dark frames into one group of
    100+, and caught burst frames; requiring the same instant leaves real ones
    (1,629 photos, checked on a contact sheet: the same frame twice).
- **Result:** black & white 40,290; landscape 92,041, portrait 3,660; series 14,718.
- **Tests:** shapes, colours and their names, black and white, light, sharp and soft
  (and a sharp patch on a plain background), hashes of alike pictures, duplicates
  (not variants, not burst frames), series; library: filters, groups by regroup,
  analyses outliving the store.

## Stage 4: the map

- **`c1index::geo`:** `Library::map(filter, view)` takes the photos the filter selects
  that have a position (lat, lon, rating, sharpness from fast fields), and clusters
  those in the view in Web Mercator pixels: 72 px cells laid on the whole world, so a
  marker keeps its photos while the map pans; from zoom 17 only photos at the same spot
  (about 1 m) share a marker. A cluster carries its centre, count, best photo (rating,
  then sharpness) and bounds. A filter's own `within` is set aside, so the map keeps
  showing the places around the area it picked. Tauri command `map`.
- **App:** `MapPane.svelte` (MapLibre GL 6, OpenFreeMap positron turned dark by a CSS
  filter on the canvas only, HTML markers with thumbnails: discs below zoom 5). Header
  *Map* toggle; *grid follows map* sets `filter.within` to the view (debounced), chip
  *Map: area in view*. Single markers are draggable and photos can be dropped from the
  grid onto the map: both are `Edit::Geo` through the normal queue. The view is
  remembered. CSP allows tiles.openfreemap.org and workers; the MapLibre worker is
  bundled with Vite (`?worker&url`).
- **Tested** on a fuji backup copy: 809 photos with a position, clusters at 3 zooms,
  click-to-zoom, grid following, marker drag and drop from the grid queued `SetGeo`.
  Unit tests for clustering and `Library::map`.

- **Tabs** (the user's request): *Photos | Map | Analysis* in the header, one filter for
  all. Map = full map with a 190 px strip of the grid under it (the strip is where photos
  are dragged from); leaving the map tab keeps the area, so it can be looked at in
  Photos. Analysis (`AnalysisPane.svelte`) replaces the sidebar's Look section: measuring
  progress, bar charts of shape / colour / light / focus (click to filter), and the
  duplicate groups and series as rows of thumbnails (`Library::groups`, command
  `groups`; click shows the group). The tab is remembered. (The viewer's `.stage` CSS
  class once collided with a layout wrapper of the same name: the wrapper is `.pane`.)

- **Box select** (Shift+drag on the map → `filter.within`, grid stops following), **place
  search** (Nominatim from the page; CSP allows it; *Put N picked photos here*), **GPX
  import** (`c1index::gpx`: hand-scanned trkpt/rtept with times, interpolation within a
  gap; commands `pick_gpx`, `gpx_plan`, `gpx_apply`; `GpxDialog.svelte`). The camera
  clock's UTC offset is asked for because Capture One keeps camera time. Tested with a
  generated track on the fuji copy: offset +2 placed 78 photos, offset 0 none, origin
  Gpx, undo restored the queue.

- **Fixed:** leaving the Map tab while its clusters were still being counted left
  `TypeError: Cannot read properties of undefined (reading 'getCanvasContainer')` in the
  footer. The answer came after the map was removed and its markers were added to no map.
  Closing the pane now drops the answers still on the way (clusters and the route).

### Previews take Capture One's colours, fitted per photo

The tone curve match above left saturation, film simulations and colour edits behind.
The `.cop` is already cropped and straightened, so once rotated back it frames the same
scene as the `.cot`; shrunk to 450 px, every pixel pairs an unedited colour with
Capture One's finished one. `c1image::Lut` fits a 17³ table over 8-bit sRGB to those
pairs (`lut.rs`):

- least squares on the trilinear weights, plus smoothness that asks neighbouring nodes
  to differ as the best single colour matrix would, so colours the photo lacks follow
  that matrix instead of staying flat; solved by conjugate gradients, one thread per
  channel;
- then fitted again with each pixel weighted by 1 / (1 + (residual / 12)²), so edges and
  stale-thumbnail areas count less; thumbnail black where the preview has a picture is
  left out altogether.

The table learns the black-and-white channel mix too, so it starts from the colour
render and greys the result. When the two shapes differ by more than 2% (a thumbnail
from before a crop) or too few pixels pair, the tone curve match is used as before.
`render_preview` takes `Matching::{None, Tones, Colours}`; `load` uses `Colours`.

`lookcheck` now fits on half of each thumbnail (a checkerboard of 16 px blocks) and
scores every method on the other half (120 random photos, median, out of 255):

| | plain | + b&w | + b&w + tones | colour table |
|---|---|---|---|---|
| black-and-white (53) | 34.3 | 32.6 | 9.2 | 5.6 |
| colour (67) | 29.0 | 29.0 | 7.9 | 5.1 |

Smoothness 0.005–0.1 moves these by 0.1 at most. Render time is unchanged (~320 ms for
both): the fit takes 30–50 ms, the 450 px box shrink ~5 ms and the table ~10 ms over
2560 px.

**Against Capture One's own exports** (`exportcheck <folder>`: 22 edited photos the user
exported as 2560 px sRGB JPEGs; median absolute difference per channel at 2560 px):

| | thumbnail, upscaled | tones | colour table |
|---|---|---|---|
| all 22 | 11.2 | 12.6 | 10.1 |
| 15, without the 7 whose geometry differs (every render 20+ off) | 5.5 | 8.2 | 4.4 |

`exportcheck` finds each export's photo among those sharing its file name (up to 14) by
the closest thumbnail, and finds the export inside each render by scale and offset.

- **Framing.** 12 of the 22 exports cover only 82–98% of the cached renders (both
  `.cot` and `.cop` are framed alike there), so a crop made in Capture One does not
  always reach its cache. Some photos also have a perspective (keystone) fix that the
  thumbnail shows, with black wedges, and the `.cop` lacks. The viewer shows these
  photos uncropped and uncorrected; no colour work changes that.
- **Fits on frames that do not line up** taught the table wrong colours (one export got
  worse, 29 → 36). `Lut::residual` is the median distance of the fitted pairs; over 120
  random photos it is 5.7 at the median and 13 at the 98th percentile, and the two bad
  fits sat at 45 and 51. Above 25 the tone curve match is used instead (~1% of photos).
- Local adjustments (masks, gradients, vignetting) and detail finer than the thumbnail
  are still not carried over.

### Framing: straightening and crop

The exports showed the viewer framing photos unlike Capture One. Over 600 sampled
variants (400 cropped):

- **`.cop` previews are the whole sensor image**, with no crop, straightening or
  perspective fix: every one has the sensor's shape. (The note above that they come
  cropped and straightened held for one sample only.)
- **`.cot` thumbnails are straightened and perspective-fixed, on a canvas grown to hold
  the turn** (a 3:2 frame turned 1.67° gives 450×307), **but not cropped**.
- **`ZCROP`** is `centreX;centreY;width;height` in sensor pixels: the centre in the
  sensor's orientation, the size in the displayed one (a portrait crop of a turned
  photo only fits that way round). It is applied after the turn and straightening.
- **Straightening without a crop** shows the largest frame of the picture's shape that
  the turned picture fills: 1 / (long/short · sin θ + cos θ) of it, 96% at 1.43°.

So `render_preview` now turns the preview by the full `ZROTATION` onto a grown canvas
(`geometry::straighten`, bilinear), which frames it like the thumbnail, fits colours
there, and `c1image::frame` cuts the crop (`ImageRef::{straighten, crop}`, `c1model::Crop`
as offsets and sizes in fractions of the picture). Thumbnails get the same crop measured
on their grown canvas (`config::on_canvas`); `source-c1` reads all of them in one query
and again when the catalog file changes, and the app cuts and re-encodes only the
thumbnails that have one.

`exportcheck` gained an *as shown* column: the framed preview against the export with
no search. On the 22 exports its median is 9.6, as good as the searched-for match
(9.6, from 10.1 before straightening). Straightening fixed most of the worst: DSCF1893
34 → 15, DSCF5614 23 → 15, untitled-1506 40 → 20.

Still not done:

- **Perspective (`ZGEOMETRYKEYSTONE*`).** DSCF5376_1 (tilt 21) and untitled-0245-2 (tilt
  11) stay 28–32 off; the thumbnail has the fix, so the colour fit falls back for them.
- **Lens distortion correction** (`ZLENSDISTORTION`: `radius,shift;…|amount|…`, on when
  the amount is 100) zooms the picture a few percent: untitled-0395-3 is 40 off.
- **Portrait crops** follow the rule above but no export checked them yet.

### Catalog history: the change log

Time travel needs to know what changed and when. History builds up only from the day it
is recorded, so it is recorded before its views. The log is the `events` table in
`edits.redb`, which a `MODEL_VERSION` bump never wipes. Values are JSON, so entries
written before the kinds below existed still read.

- **`c1index::Event { at, origin, what }`.** `Origin` is `App`, `Source`, `Gpx` or
  `Restore` (a backup put back from the app). `What` is one of:
  - `Change(Change)`: one field of one photo;
  - `Added` / `Removed`: the photo id and its file name, so the entry still reads after the
    photo is gone;
  - `Collection { change, label }`: an album made, renamed, moved, given a new rule or
    deleted;
  - `Remap(KeywordRemap)`: a keyword tree change;
  - `Written { photos, changes, albums, keywords }`: a write reached the source. Edits the
    source already held are not counted; nothing written, nothing logged.
  - `Undone { label }`: a queued album or keyword tree change taken back.
- **Per photo:** the multimap table `events_by_photo` (photo key → sequence numbers).
  `Library::photo_events` reads it. A `meta` entry says how far the log has been looked
  up, so entries added by a build from before the lookup are picked up on the next open.
  An entry this build cannot read (a newer kind) is skipped with a line on stderr; it does
  not stop the library opening.
- **Album names:** the table `album_names` keeps each album's path as last seen. The
  History section uses it for albums deleted since, and for albums made here whose app id
  the source has replaced.
- **Sync logs Capture One's side:**
  - `c1model::diff` now covers IPTC, place and GPS. A position counts as changed only when
    it moves.
  - Photos added and removed are logged.
  - `collection_diff` compares the albums with the stored list.
  - The first fill of a source logs none of this; `imported_at` dates those photos.
  - What the app did is not credited to Capture One:
    - album changes the app wrote are kept in the table `written_collections` until a sync
      that saw the source's albums commits, so a failed sync or a restart in between does
      not lose them. Each matches once. A new album is matched by name, kind and parent,
      with app ids read as the source's; albums made inside albums made in the same write
      are matched once their parent is;
    - photos are not logged as moving from the app's album id to the source's, nor as
      leaving an album the app deleted (or anything under it);
    - photos re-read after a keyword tree change was undone (fingerprint 0) are logged as
      `App`;
    - `Library::sync_as(source, origin)`: restoring a backup syncs first as `Source`, then
      reads the restored catalog back as `Restore`, holding the sync lock throughout.
  - The source is read before the edit lock is taken (a separate lock keeps syncs one at a
    time), so a refresh reading a changed catalog does not hold up edits for seconds.
- **App side:**
  - `Library::edit_as(changes, origin)`; GPX placements pass `Gpx`.
  - Album and keyword tree changes are logged when queued, and again when undone.
  - `Library::log_written` after a write; the write holds the sync lock until it is read
    back.
- **Noticed sooner:** the app reads Capture One again when its window comes back into
  focus (at most every 10 s) and every 5 minutes. An unchanged catalog costs a file stat.
  A refresh is skipped while another sync or a write holds the lock (a poisoned lock is
  taken over). `SyncReport::changed` is false for a full read in which nothing differed:
  Capture One touches its file often. Thumbnails and analysis are looked at again only
  when something changed.
- **First view:** a collapsible **History** section at the bottom of the details panel. It
  shows the date, who made the change (here / Capture One / GPX / backup) and a one-line
  description (`eventText` in `lib/format.ts`). Commands `photo_history(row)` (entries and
  album names) and `change_log(limit)`. After a sync the open section keeps its list until
  the new one is in; only the newest read is shown, and a failed read says so. The details
  panel also reads the photo again after a sync that changed something; before, it kept
  showing the old values.
- **Review fixes** (PR #8): each is covered by a test in `crates/c1index/tests/library.rs`:
  an album deleted here, albums written then a restart, two new albums of one name, a
  restore, a touched source with nothing new, captions and places written and read back.
  `edits.rs` tests old-build and unreadable entries.
- **Tested** with a second instance on a copy of the newest fuji backup:
  - the first fill of 99k photos logged nothing;
  - a rating set here showed as *here*;
  - a caption and colour set with `c1cat` on the copy showed as *Capture One* after the
    5-minute refresh;
  - writing the queue logged one `Written` entry and nothing else.

  The focus refresh was not driven: it would have taken the user's focus.
- **Known limit:** what Capture One changed between the last sync and a store wipe shows
  up as a fresh state, not as changes.

### Time travel, part 1: the History tab

The log is read as history. The next part (state on a date, restore) builds on what is
recorded here, so recording came first.

- **The log keeps what a change replaced.** `Event` has `has_before` (only written when
  true) and a `before: Before` that is not part of the entry's JSON: it is stored in its
  own table `event_before`, by sequence number. So reading the log does not read it (reads
  ask for it: a photo's history, a keyword tree change in a compare, picking an entry's
  photos), and a copy this build cannot read (a later `Photo` shape) costs only itself:
  the entry still reads, with `before` empty and a line on stderr. An old entry is read
  and written back byte for byte, and a build from before reads a new one as the entry it
  was (a test holds a copy of the 0.5 `Event`).
  - **Size:** a read of a source that finds more than 5,000 photos gone in one go (a drive
    unplugged, a catalog that failed to open) keeps the first 5,000 whole; the rest are
    logged without a copy. The count covers photos removed one by one and those missing
    from a full read alike. Nothing prunes the log.
  - **Entries from the first History builds** held `before` in the entry itself. It is
    still read (into `inline_before`, then decoded leniently like the table's copy), so a
    log written by those builds keeps what it kept.
  - **It can be turned off:** *Settings › History* (per catalog, on by default) calls
    `Library::set_history`, which keeps it in the edits file itself, in `meta`:
    `history_off` (1 off, 0 or absent on) and, while off, `history_off_from` (the first
    entry logged since). Every opener of the library (the app, `c1cat` and the plugin
    through it) reads it in `Edits::open`, each `EditsBatch` reads it again in its own
    transaction, and it is stored before it takes effect. Turning it back on moves the
    stretch into the `history_off_spans` table (first seq → one past the last), so
    `Compare::logged_off` and a photo's history (`Library::history_off`) can say a range
    includes entries that kept nothing. The first builds kept the flag as `history` in
    `settings.json`: off there is carried into the library once and the key dropped;
    `settings.json` (autosave only now) is written to a temp file and renamed, and one that
    does not parse is set aside as `settings.json.bad` and reported rather than read as the
    defaults silently. Off, `Edits` logs entries as 0.5 did (no
    `has_before`, nothing in `event_before`; the library does not even gather albums'
    members or a remap's old keywords), `log_page`, `compare`, `growth` and `log_days`
    refuse, `resolve_history` sets a pick aside, and the caches are dropped. The UI hides
    the tab, leaves it, and clears a pick.
  - **Compare says what it cannot count:** `Compare.keywords_unkept` is the number of keyword
    tree changes in range that kept no photos (logged while History was off, or before it
    existed); the pane says the keyword numbers fall short. A remap that rewrote no photo
    still keeps an empty list, so it is not mistaken for one. An `Entries` pick reads the
    kept copy only for album and keyword tree entries: the others name their photos.
  - **`at` never goes down along the log:** `EditsBatch::log` raises an entry's time to the
    newest's, so a clock set back cannot break `seq_after`.
  - `Before::Photo` for a removed or deleted photo (the sync's `Removed`, a full read that
    no longer has it, `emptied`);
  - `Before::Albums { albums, members }` for an album renamed, moved, given a rule or
    deleted: the albums as they were (the subtree for a delete) and, for a delete made
    here, who was in each (trashed, hidden and binned photos too). A delete seen in the
    source keeps the albums only: the photos leaving it are logged one by one;
  - `Before::Keywords` for a keyword tree change: each rewritten photo's keywords before.
  - `Event::photos()` lists the photos an entry is about, those in `before` too, so
    `events_by_photo` (and a photo's History section) now shows a keyword tree change or an
    album delete that touched it. The UI gets `EventView` (no `before`, a `has_before` flag).
- **Reading the log** (`edits.rs`): `last_seq`, `seq_after(ms)` (a binary search: keys have
  no gaps and `at` never goes down along them), `range`, which skips what it cannot read.
  Times are inclusive in the API (`from ≤ at ≤ to`).
- **`c1index::history`** (pure, unit-tested):
  - `Grouper`: consecutive entries with the same time, origin and kind are one `LogGroup`
    ("rating changed on 1,240 photos"). Album, keyword tree, written and undone entries
    stand alone;
  - `Net`: what a run of entries came to. Set fields compare the first base with the last
    value (a rating set and set back is nothing); keywords and albums add +1/−1 per
    photo and keyword or album; a photo's presence is judged by its first and last entry
    (added then removed is nothing). `Net::compare` is the numbers of the compare panel
    (the 20 keywords most photos gained and lost, photos in and out of each album,
    album and keyword tree changes as lists).
- **`Library`** (`library/history.rs`): `log_page` (groups, walking back a chunk at a time,
  with the album names and the cursor for the next page), `compare(from, to)`,
  `growth(filter)` (photos per import day, the `imported` fast column), `log_days()`
  (entries per day and where the log starts, counted once and then only what was added
  since).
- **A pick filters the grid.** `Filter.history: Option<HistoryPick>` (`Changed { from, to,
  what }` or `Entries { first, last, kind }`) is the only field the UI sends; the library
  turns it into `Filter.rows` (a `TermSetQuery` over the indexed `row` field; `rows_not`
  is the same under `must_not`) at the top of `query`, `compile` and `smart_counts`,
  nested filters too. The rows of the last 8 picks are kept; a pick of entries, or of days
  that are over, stays good, the others last until the log grows, and a sync forgets them
  all (the first read of a source adds photos without logging them). A pick of entries
  also keeps the origin, as the list may have left other origins between a batch's first
  and last entry. Compare and picks count a keyword tree change's effect on the photos it
  rewrote, and leave out photos removed since.
- **UI:** a **History** tab. `GrowthChart` (import bars on a square-root scale, the
  running total, a tick row for log activity, a "log starts" marker; drag to pick days),
  the compare panel (every number is a button that sends a `Changed` pick) and `LogList`
  (origin and kind chips, paged, a row picks its entries). The pick shows as a chip
  (`pickText`). `lib/dates.ts` holds the bar and unit choice the timeline shares.
- **Tauri:** `change_log_page`, `history_compare`, `growth`, `log_days`, `history_enabled`, `set_history`.
- **Known limits:** `log_page` still reads every entry of a group to its end (one big
  sync is one group), and a filter that matches rarely reads the log to find a page: no
  timing was measured on a large log. A batch id in the entry would make a group one
  lookup. The `rows` of a pick are rebuilt into a term set for each query.
- **Not done yet** (part 2): state on a date (`state_at`), `Existed` picks, restore.

### Settings: sidebar sections, main colour, offline map

- **Settings dialog** (⚙ in the header, or right-click a sidebar section's title):
  - the sidebar's sections can be hidden and put in any order (drag, or ↑↓); *Reset
    sidebar* brings back the default. Right-click a title for *Hide this section*;
  - *Use online map services* (on by default).
  - Kept in the webview's storage under `settings` (`lib/settings.svelte.ts`), the same for
    every catalog. `lib/sections.ts` merges a stored list with sections added since: a new
    one goes after the section it follows by default.
- **Hidden sections cost nothing:** a query counts only the groups something shows
  (`SECTION_DIMS`, plus those the analysis tab and the Location fill-in need). Smart albums
  are not counted while Albums is hidden. Showing a section again re-runs the query. A
  filter set from a section that is then hidden keeps its chip.
- **Main colour** section: the analysis' colour names (`hue`), with swatches. Picks add up
  (any of them), as in the analysis tab. It shows once photos are measured.
- **Offline map:** with online services off, the map draws a plain ground with a 10° grid
  (made locally) instead of OpenFreeMap's tiles; the place search is hidden; place hints
  in the details panel don't ask Nominatim (`allowPlaceLookups` in `lib/placeHints.ts`).
  Pins, tiles, Shift+drag, dragging photos onto the map and GPX still work. Switching
  changes the map's style in place.

### Trips, the timeline and route replay

- **Detection** (`c1index::trips`): each day with photos is home, away or unknown by its
  photos' places, or by positions near or far from home (the middle of the photos placed
  at home that have one) when they have no place. Days join while the gap between photos
  stays under `gap_hours` (36), or `bridge_days` (4) when the country on both sides is the
  same; a day at home ends a stretch. A stretch with a day away (and at least `min_photos`)
  is `Found`; one with no place at all, `suggest_days`/`suggest_photos` (2, 100) or more,
  is `Suggested`. Time decides membership: a trip is a span from its first photo to its
  last, and `Filter::trip` picks that span (kept apart from `captured`, so days picked in
  a trip narrow it).
- **Home** is set once (`TripSettings::home`, country and optional city). Until then
  nothing is found and `guess_home` offers the city seen on the most days (Kraków on
  fuji).
- **The user's edits stay:** `trips.redb` (beside the store, which a model change wipes)
  holds every trip. `reconcile` keeps `Kept` and `Dismissed` ones, drops findings over
  them, stretches a kept trip over a finding that runs past it alone (photos imported
  later), and replaces untouched trips with the new findings, keeping the id of the one
  each overlaps. `TripEdit`: rename, keep, dismiss, forget, merge, split, create.
- **Library:** `trips(filter)` (worked out again only when the index generation changed;
  counts and covers per trip under the filter), `timeline(filter)` (photos per local day),
  `route(filter)`. Detection reads the index's columns, not the store; `schema::LocalDays`
  asks the time zone once or twice per day, not per photo (3 µs each on Windows, a third
  of a second over the library). On fuji: about 100 ms when the library changed, 40 ms
  for a filter change.
- **Tuned on fuji** with a prototype over all 100k photos, folder names used only to check
  the result: 43 trips and 62 suggestions; every trip folder with places came out as one
  trip (Tokyo + Hong Kong 2025, Sicily, Istanbul, both Berlins), and untagged ones as
  suggestions (Iceland 2022, Lofoten 2025 in two halves). Weekends at home without
  places are suggested too; ✓ and × deal with them. Trips under 10 photos are dropped (a
  few photos with a wrong clock made one-day "trips" to Tokyo in March 2018).
- **App:** a Trips section (by year, covers, counts, quick ✓/× on suggestions, a menu for
  the edits, home and gap settings), a timeline strip above the grid and map (day, week
  or month bars by room; drag or click picks days; trip bands pick trips; a picked trip
  zooms it), and route replay on the map (a line layer drawn in colours chosen for the
  inverted canvas, a moving head with the photo). *Make an album of it* queues a new
  album with the trip's photos. `c1cat trips` lists them.
- **Tested** in a second instance on a copy of the newest fuji backup: home from the
  guess, 101 trips and suggestions, picking Tokyo/Hong Kong (7,423 photos, timeline
  zoomed to it), a merge, an album from a trip (252 photos queued), and the route of
  Belgrade 2017 (6 positions). Only 809 photos on fuji have a position, so most trips
  have no route yet.

### Places without GPS on the map, and placing photos

Only 809 of fuji's 100k photos have a position; about 31k have a place typed (city, region,
country) and 68k have neither.

- **Gazetteer** (`crates/c1geo`): GeoNames (CC BY 4.0) countries, first-level divisions
  and every place of 1000+ people, 165k rows, 3.8 MB gzipped in the binary
  (`data/gazetteer.tsv.gz`, built by `tools/gazetteer/build.py` from the GeoNames dump;
  rerun to refresh). Read on first use (~0.3 s). Names are folded (case, diacritics,
  spacing). `locate(place)`: country by ISO code or any of its names; state by name or a
  shared start (`Malopolska` ↔ `Małopolskie`, `Lower Silesian` ↔ `Lower Silesia`); city in
  that country by any name (`Cracow`, `Tokio`), one typo away (`Istambul`), or typed as
  the location (`Germany|—|—|Berlin`); a whole city before a district (`D` rows: places
  well inside a city ten times bigger). A country's and a state's point is the
  population-weighted median of its cities. `reverse(lat, lon)`: the city whose reach
  (1 + √pop/40 km) covers the point best, else state and country of the nearest within
  60 km. `parse_point`: coordinates as written (`44°58′N 14°45′E`, `N44°58' E14°45'`,
  `44 58 N 14 45 E`, decimal, longitude first); `app/src/lib/coords.ts` is the same parser.
- **Library** (`library/placing.rs`, `places.redb`):
  - `map` also returns photos with only a place, at its position, clustered apart
    (`PlaceCluster`), shown only up to the zoom their level reaches (country 5, state 8,
    city 11, location 14; `geo::max_zoom`), with counts in view, hidden, place-only,
    unresolved and unplaced. Places at one point (a city and spots in it known no better)
    carry their paths. 80 ms on fuji at world zoom.
  - `Filter.placed` (an exists query on `place_tree`, no index change).
  - Online fallback: `unresolved_places` lists places named more finely than the
    gazetteer knows them; the app asks Nominatim (`pointFor`, one request a second, all
    names then fewer) and `set_place_points` keeps the answers, misses included, in
    `places.redb` (it outlives the store).
  - `promote` / `promote_rows`: photos get their place's position (`GeoOrigin::Geocoded`),
    recorded in `places.redb` as coarse, so the map keeps them ≈ and neighbours never take
    them as fixes. Moved by hand, they count as placed (the stored point no longer holds).
  - `fill_plan` / `fill_places`: empty place fields from the position, written in the
    catalog's own spelling (the name the catalog uses most for that gazetteer place:
    `Malopolska`, not `Lesser Poland`); a photo whose place disagrees is left alone.
  - `neighbour_plan` / `neighbour_apply`: positions from GPS photos taken before and after
    (`gpx::locate`, or the nearest within half the gap), places from the place both
    neighbours share. On fuji with 30 min: 397 positions, 10,923 places, 150 ms.
- **App:** dashed ≈ markers (cards hang below their point so GPS pins stay visible); a click
  shows the place's photos in the grid, zooms in, or gives them its position (asked
  first). A tray under the map lists photos with no position (tabs: no location, only a
  place) to drag on or type coordinates for. `Neighbours…` dialog. A footer offer to fill
  places after a placement (Settings: always). Details panel: *Fill place from GPS*,
  *GPS from place ≈*. The place search takes coordinates, online or not. Chips for
  `gps` and `placed`. `c1cat geo --at`.
- **Spelling and speed:** name resolution is remembered per place path; the catalog's
  spellings are built once per call, not per index generation (the background analysis
  bumps it all the time: the first version took 120 s to plan 300 photos).
- **Tested** in a second instance on a copy of the newest fuji backup: world view shows
  26.5k photos by place in 11 ≈ clusters; Kraków at zoom 13 hides them all (2,910), at
  zoom 10 shows them below the GPS pins; 30 places looked up online (Hotel Forum,
  Wasilewskiego found as spots in Kraków); two tray photos placed by typing
  `44°58′N 14°45′E`, offered *Baska, Primorje-Gorski Kotar, Croatia*, filled; Hotel Forum's
  113 photos given its position. Written to the copy (117 edits) and read back: GPS and
  place in `ZIMAGE`/`ZVARIANTMETADATA`, and the 113 still drawn as ≈.

### Photo folders: a second source (issue #14)

- **Definition** (`source-folders/src/definition.rs`): a `*.c1folders` JSON file with the
  name, the roots (each with an 8-hex id), the excludes, the image store and the XMP
  options. Its path is the source's location. The data key is `folders-<id8>`, from the
  file's `id`, so renaming or moving the file keeps the data.
- **Scanning** (`scan.rs`, `snapshot.rs`): the roots are walked on open and on `rescan`. A
  file is unchanged when its path, size and modification time match, and is not read
  again. A new path is first matched by content against the records whose path is gone,
  so a moved file keeps its id. A root that cannot be reached, or an empty one that held
  photos, marks its photos offline and keeps them.
- **Ids** (`ids.rs`): size plus xxh3 of the first and last 64 KB. The whole file is hashed
  only where two files share that key.
- **Metadata** (`meta/`): EXIF (date with its offset, camera, lens, exposure, GPS); XMP,
  embedded or in a sidecar (`{stem}.xmp` or `{name}.xmp`); IPTC. Hierarchical keywords come
  from `lr:hierarchicalSubject`. Read once and kept in `folders.redb`.
- **Edits** (`layer.rs`, `write.rs`): the app's layer in `folders.redb` is the truth.
  Albums, groups and smart albums are kept there; folders are read-only collections.
  Originals are not changed unless `modify_originals` is set.
- **XMP export** (`export.rs`, `meta/embed.rs`): merged sidecars for raw files; JPEG, TIFF
  and DNG are embedded only with `modify_originals`; PNG is never written. A failed export
  does not undo the store write.
- **Images** (`images.rs`, `pattern.rs`): thumbnails of 450 px, made after a scan; previews
  of 2000 px, made on view. A JPEG up to 3 MB with a long edge up to 2560 px is its own
  preview. Four stores: central (trimmed to 90% of its limit, least recently used first,
  previews before thumbnails; 4 GB by default), per root, beside the file, and custom
  patterns. Custom patterns are checked for shared image files and for writes over a file
  the source did not make. Changing the store moves or regenerates the images (`Migrate`).
- **Backups** (`write.rs`): before each write, the source's layers and albums are saved
  under the work folder's `backups/`, newest five kept. A write with nothing new since the
  last backup reuses it.
- **App**: source menu entries *New photo folders…*, *Open photo folders…*, *Edit folders…*
  and *Rescan*; `FoldersDialog.svelte`; footer progress and offline roots; an offline tag
  and dimmed tiles.
- **Shared crate**: `crates/sources` (`c1sources`) opens any source for the app and the
  CLI. `c1cat` takes `--source PATH` (`--catalog` still works) and `--provider` on every
  command, and adds `rescan`, `folders init | show | add-root | remove-root | set-store`
  and `idbench DIR`.
- **Model and index** (for developers): `FileInfo.offline` (`MODEL_VERSION` 5);
  `ImageFormat::{Png, Tiff}`; `PhotoSource::{make_image, rescan, progress, as_any}`;
  `Capabilities.rescan`; `ApplyReport.warnings`; `c1model::change::{plan_after_with,
  apply_with}`; `KeywordNode::tree`; conformance `check_incremental` and `check_backup`.
  c1index `SCHEMA_VERSION` 6 → 7 for the offline flag, so the index is rebuilt once on the
  first start.
- **Tested**:
  - the conformance suite (read, write, incremental, backup) on the folders provider;
  - scan tests: moves, renames, copies, offline roots, an empty mount point, a root removed
    and added back, a reopen that reads nothing again, excludes;
  - metadata, embedding and export on synthetic files;
  - image store tests: moves, the overwrite guard, eviction;
  - `c1cat` tests.
- **Not yet**:
  - the stable-id hash was not tried on a real library of 100k raws; measure it with
    `c1cat idbench` before relying on the ids;
  - the UI was not exercised in a running window;
  - the 10k-photo browse, search and map check was not done by hand.

### Feature page and recorded clips

- **`docs/FEATURES.md`:** one section per feature (search, browsing, editing, keyword
  tree, albums, analysis, map, trips and the timeline, writing with history and backups),
  each with a GIF and a link to the guide. The README links to it.
- **`tools/record`:** the clips are recorded by scripts. `start.ps1` runs a second instance
  on a copy of the newest fuji backup (CDP on 9223, a junction to the live `Cache`);
  `drive.mjs` drives it over CDP and records screencast frames with their times, with a
  drawn pointer and captions (`overlay.js`); one scenario per clip in `scenarios/`;
  `assemble.py` makes the GIF with Pillow, `to_mp4.py` an MP4 with ffmpeg from the same
  frames. `record.ps1` runs them all. Scenarios undo their edits; `history` writes to the
  copy.
- Recording found the map's `getCanvasContainer` error after leaving the Map tab quickly
  (fixed separately).

### Map: finding places, the 180° meridian, trips, following (#21, #23, #24, #25)

- **Find a place** (`lib/mapview.ts` `hitView`): the map centres on the place's own point.
  Nominatim's box covers every part of a place (Tokyo's runs to Minamitorishima, France's
  to the Pacific, Fiji's round the world), so it sets the zoom only when the point lies
  in its middle 60 % and it spans less than 180°; else the zoom comes from the place's
  `addresstype` (country 5, region 7, county 9, city 10, village 13, street 16), or its
  `place_rank`.
- **Across 180°:** maplibre keeps longitudes unwrapped after a pan (a centre of 499.77),
  and `view()` clamped west 422 / east 578 to nothing. On `moveend` the centre is
  wrapped back (a jump, not seen) and stored wrapped; a remembered unwrapped one is
  wrapped on start. A view still across 180° sends every longitude (`viewBox`): the
  filter takes one box. Two boxes, or a box with west > east in `filter.rs` and
  `geo.rs`, would keep it to the view.
- **Trips:** an edit no longer fits the route again, moves the playhead to the end and
  stops the playback; only another trip does (`routeStep`).
- **Following:** turning *grid follows map* on, *Clear filters*, or dropping the filter
  that kept the grid off the map applies the map's current view at once (`shouldFollow`,
  in `run()` and an effect), not at the next move. Dropping the *Map: area* chip turns
  following off, or it would come straight back.
- `tools/record/checks/21.mjs`, `23.mjs`, `24.mjs`, `25.mjs` measure each on the recording
  instance.

### Edits no longer blank the grid and the panel (#33, #34)

- **Pages kept through a refresh:** after an edit, an undo or a sync, `run(true)` read
  only the first page again and dropped the rest, so past position 500 the grid's tiles
  and the details panel went blank for 25-100 ms (65 of 70 thumbnails made again, focus
  and the panel's scroll lost). Now the pages on screen and the focused photo's are read
  again into a new map, swapped in with the result in one go (`lib/pages.ts`); the old
  ones show until then. The focused photo's row is kept in its own state (`focusRow`),
  so the panel and the viewer never see a gap.
- **Look stays:** the panel's Look was cleared and read again on every edit (the fields
  below jumped 139 px and back). It is read again only for another photo, or when the
  analysis has measured photos again (`analysis-done`).
- `tools/record/checks/`: scenarios that measure it on the recording instance (33: nodes
  replaced, focus and scroll through edits past position 500; 34: field positions each
  frame). CI runs the app's TypeScript tests (`pnpm test`).
### Analysis: whole groups under a filter, honest empty charts (#27, #32)

- **Groups:** `Library::groups` counted only a group's matching photos and kept groups
  of 1, so with *red* picked one frame of a 7-photo burst showed as a "series" of 1.
  `Group` now has `size` (the whole group, counted as the details panel counts it: one
  facet count over `Dim::Group`) and `matched`; a group with fewer matching than it
  needs (2, `SERIES_MIN` for a series) is left out. The badge says *2 of 7*. The card
  and the panel's link both show the group within the other filters (`showGroup`).
- **Empty charts:** *Nothing matches the filter* when the filter picks nothing, *Not
  measured yet (N photos)* when nothing it picks is measured; the *0 of 0 photos
  measured* line is gone.
- Tested with a burst of four and a duplicate pair split by colour and shape
  (`groups_split_by_a_filter_count_whole_and_drop_what_is_no_group`).
  `tools/record/checks/27.mjs` measures it on the recording instance.

### Editing several photos: a fixed block, one read, feedback (#35, #36, #37)

- **One read for the selection:** `Library::selection` (`library/selection.rs`) reads the
  picked photos in one transaction and returns their keywords, albums and places with
  counts, and each editable field merged (`Merged { same, values, empty }`: rating, colour,
  GPS, every IPTC field). The `selection_summary` command replaces `keyword_counts`,
  `album_counts` and `place_counts`, and the app's three effects with their 80 ms timers.
  One read runs at a time; picks changing faster are read once it is done, newest only.
  A reply for the pick before stays, dimmed and inert, until the new one is in; the
  fields wait (read-only, "…") so nothing typed is overwritten. `Merged.top` lists the
  most used values with their counts, for the fields' tooltips.
- **The panel with several picked** opens with an *Edit N photos* block in a fixed order and
  height (rating, colour, keyword field, Location fields, GPS, IPTC), merged values in
  placeholders and tooltips (`lib/batch.ts`), never the focused photo's values as the
  selection's. Below it: a one-line badge for waiting edits, the lists cut to 8 (partial
  first, *+N more*), then the focused photo's EXIF, Look and File. If the layout above a
  focused field still changes, the panel scrolls by as much. The Code field is wide enough
  for its placeholder.
- **Header:** *⇉ Copy to N selected* has its own slot, shown or hidden; the count has a fixed
  width. **Footer:** *Editing N photos…* while an edit, undo or redo runs, with a busy cursor.
- `tools/record/checks/batch-fields.mjs` samples the block's fields and the header every
  frame through edits, undos and Ctrl+A.
### Map: room for the find box, the tray and the pins (#22)

- **Padding:** fits and flights used one padding on all sides (90 px, 80 for a route), so
  pins went under the find box and cards under the open tray. The map's padding now
  follows what covers it (`lib/mapview.ts` `mapPadding`): at the top the find box's
  bottom (its list of places too) plus 80 px for a pin standing above its point (card,
  stem, dot and count reach 79); at the bottom the highest of the note, the tray (open or
  not) and the route bar, plus 60 px for a ≈ card hanging below its point; 34 px each
  side for half a card and its count; 8 px to spare. A small map keeps a quarter of each
  side free. The sizes are measured (`bind:offsetHeight`; the tray's through a bindable
  `height`).
- `map.setPadding` is kept current (while the map moves, once it stops: setting it stops
  a move) and the map stays where it is on screen: the new centre is what is under it,
  and `moved()` skips that jump. `fitBounds` gets no padding of its own (it adds to the
  map's); `easeTo`/`flyTo` centre in what is left. A place found is zoomed to fit what is
  left (`hitView` with the free size) once its list has closed; a new trip's route is
  fitted once the route bar is in. `getBounds()` ignores padding: the grid still follows
  the whole map.
- `tools/record/checks/22.mjs` counts cards under the find box, the tray and the route
  bar, and past the edge, after each zoom and flight.

### Analysis: photos in a strip, every group (#26, #28)

- **Photos on the tab:** the Analysis tab unmounted the grid, so a bar's photos showed
  only on *Photos*. The grid now stays as a 190 px strip under the charts and groups, as
  under the map (`.pane.strip`): the same result as the Photos grid, so the counts
  agree; a click shows the photo in the details panel and the arrow keys move through
  it. A group's card and the panel's group link stay on the Analysis tab (the card shown
  is outlined); from another tab the link opens *Photos* as before.
- **Every group:** the lists stopped at 300 groups (*300+ groups*) and every filter
  change drew up to 600 cards of six thumbnails. `Library::groups` takes an offset and
  a limit and returns a `GroupPage` with the exact total (the order ends on the id, so
  pages follow on). The tab reads 60 of each, the header gives the total, and *Show
  more (N left)* adds the next 60; another filter starts again from the first page,
  while an edit or new measurements read as many as are shown, so an opened list stays
  open. *Show more* waits while the lists are read again. Thumbnails load lazily. On the
  Analysis tab the page keys scroll the charts; the arrows move in the strip.
- Tested with three pairs and a three paged two at a time
  (`groups_page_with_an_exact_total`). `tools/record/checks/26-28.mjs` measures it on
  the recording instance.

### Choosing the kinds of source in the installer

- The installer has a *Photo sources* page after the folder page, with Capture One
  catalogs and Photo folders, and writes the choice to `%APPDATA%\c1studio\providers.json`
  (`c1sources::Offered`). Everything stays built in. No file offers every kind, so dev
  builds, upgrades and `c1cat` are unchanged. On a reinstall the page starts from the
  file there. Passive and silent installs skip the page. `/KINDS=` sets the choice
  for them, and without it the file is kept.
- The app's source menu, its recent list and the source opened at start only use the
  kinds offered. *Kinds of source…* in the menu turns them on and off (`set_providers`).
  A path on the command line and `$C1_CATALOG` still open any kind.
- `app/src-tauri/windows/installer.nsi` is tauri-bundler 2.12.1's template with one
  `Page custom` line added. The page itself is in `windows/hooks.nsh`. A test in
  `c1sources` checks that every provider id is on the page.

## Stage 5: AI suggestions

### Describing photos with Claude (first slice)

- **`crates/c1ai`:** `VisionProvider` (one photo per call → `Reply`: a checked
  `Suggestion`, warnings, and a `RunRecord` of tokens, cost, time and the raw answer).
  The prompt and the answer's fields come from the legacy `vision.py` (caption EN/PL,
  headline, subject, keywords from the catalog's vocabulary plus at most three new ones,
  rating, quality, composition, confidence, a place guess). `validate` maps keyword
  names onto the catalog's own paths (the most used path for a name), drops ones with a
  comma or a pipe, keeps scores in range.
- **Claude** (`claude.rs`): the Messages API over `ureq` (no official Rust SDK). The
  instructions and the vocabulary (400 most used names) are a cached system prompt; the
  photo goes as a base64 JPEG of its preview at 1568 px. The answer is held to a JSON
  Schema by structured output (`output_config.format`), not a forced tool: Opus 5.5 and
  Sonnet 5.5 refuse a forced `tool_choice`. Effort `low` by default. Opus and Sonnet ask
  for server-side fallbacks on a declined photo (`fallbacks: "default"`); a refusal or a
  cut answer is an error for that photo. 408, 429, 5xx and network errors are tried
  again (four times, after `retry-after` or 2, 4, 8 s). Cost from the list prices
  (cache writes ×1.25, reads ×0.1), at the price of the model that answered.
- **Keys** (`keys.rs`): the Windows Credential Manager (`keyring`, service `c1studio`),
  never a file; `$ANTHROPIC_API_KEY` overrides it.
- **Claude plan** (`claude_code.rs`): the same prompt, schema and photo through Claude
  Code (`claude -p`) signed in with a Pro/Max plan, so runs count against the plan's
  limits instead of an API bill. One process per photo: the photo as a stream-json user
  message on stdin, the answer as `structured_output` of the final `result` event
  (`--json-schema`), the system prompt from a file (`--system-prompt-file`), no tools,
  `--safe-mode` (none of the user's hooks, plugins, MCP servers or CLAUDE.md). An
  `ANTHROPIC_API_KEY` in the environment is removed for the child so the plan is used.
  The API is not called with the plan's own token: Anthropic allows those only in
  Claude Code and claude.ai. `claude auth status` shows the plan in the settings; a 429
  (the plan's limit), a sign-in error or a missing CLI stops the run. Cost recorded as
  0. `cargo run -p c1ai --example describe -- photo.jpg [model] [--api]` checks either
  way live.
- **Library:** suggestions in `ai.redb` (newest per photo, status proposed / accepted /
  rejected) and every call's record, apart from the store like the analyses. Accepting
  queues keywords, caption, headline and rating through `edit_photos_as` as
  `Origin::Ai` (shown as "AI" in the history), made from the photo as it is then; new
  keywords are added to the catalog. The place guess is taken level by level as ticked
  (and its position, as ≈, for a photo with none); see below for names corrected first.
- **What is asked:** Settings > AI ticks the fields a description holds (caption,
  headline, subject, keywords, new keywords, rating, quality and composition, place
  guess); the schema and the prompt's list of fields follow (`Fields`). The opening
  instructions can be rewritten (kept as `instructions`, `null` for the default), with
  the full prompt and schema shown; fields, language and vocabulary are always appended,
  so the answer fits the review whatever the instructions say. Any change gives a new
  prompt hash, so photos can be described again.
- **What the photo has:** its title, headline, caption, rating and keywords go with it as
  context; the default instructions tell the model to build on them and not to repeat
  keywords. Each review card shows the photo's current values ("Now") beside the
  suggestion; a caption or headline it already has is not taken unless ticked (struck
  through when it would be replaced, with "replaces the … it has now" by Accept), keywords
  it has are dimmed, its rating shown beside the suggested one. Bulk accept follows the
  cards, so it never overwrites what is there.
- **Progress:** the run's state is sent as it starts, with the photos at work (shown
  pulsing in the AI tab), the start time, elapsed and, once a photo is back, the time
  left; the footer counts the photos at work too.
- **App:** `ai.rs` commands. Settings per catalog in `ai.json` (access: API key or
  Claude plan, model, caption language, effort, photos at once, fields, instructions). A run first shows its estimate (photos × ~2.3k input, ~0.7k
  output tokens) and leaves out photos described with the same model and prompt unless
  *again* is ticked. Up to 8 calls at a time; each answer is stored as it comes, so a
  stopped run keeps what it got; a refused key stops the run.
- **AI tab:** the run's bar (Describe N photos… → estimate → Describe; Stop), the
  settings, and the review: a card per photo with the headline and caption editable,
  keywords to tick (known ticked, new ones dashed and not ticked), the rating offered
  but not taken, confidence, quality, composition, the place guess, the call's cost.
  Accept / Reject per card, *Accept N* above a confidence, *Reject all*. The grid is a
  strip under the tab, as on the map; a card's thumbnail shows its photo in the panel.
  Accepting is one undo step.
- Deferred: an `/ai/` facet for the grid, the Gemini/agy provider (sheets, port of
  `sheets.py`), search over AI captions.
- Tests: `c1ai` (answer reading, cost, the request's shape, validation) and
  `accepted_suggestions_are_queued_as_the_model_s_edits`.

### The selection through filters, filters that follow edits, Back and Forward

- **The selection stays:** a new filter (any pick in the sidebar, a chip dropped, the
  search, the sort, Clear filters) no longer drops the picked photos. `run()` takes them
  (`pickedNow`) before it asks, and `keepPicks` looks for them in the new result with
  `positions` (the backend returns only the picks it shows, with their places; the pure
  part is `keptPicks` in `lib/batch.ts`). Picks a run still looks for when a newer one
  overtakes it (`carried`) are the newer one's to look for. Those still in it stay picked, the
  focus stays on the focused one or goes to the first of them, scrolled to the middle
  (`Grid.center`); with none left, the grid starts at the top as before. The map is not
  moved to the photo (`holdMap`).
- **Picked photos left out:** with several picked, the footer says "2 of 5 picked photos
  are outside this filter · Show them", which goes Back.
- **A filter follows an edit that empties it** (`lib/follow.ts`): when an edit (a key, the
  panel, a paste, AI accepted, undo and redo, places filled, positions given) leaves the
  filter with no photos (counted before it runs again, so no empty grid shows first), the
  fields its photos no longer match take the values they have now, read with
  `selection_summary`: the place (the levels they share, no deeper than the filter's),
  the rating (just the stars they have: `≥ 4` set to 2 is `= 2`, not `≥ 2`),
  the colour, the country, a keyword (only for keywords the edit added), an album (the
  one they were put into). The new filter is used only if it shows at least one of them;
  it opens the Location tree to the place, keeps them picked and says so, with Back, and
  how many it does not show. Hiding and the trash never follow: taking photos out of
  view is what they are for. It never
  follows a work list (no keywords, no place, no location, no GPS, no code, not in an
  album, any "not" pick, not analysed, the search, a History pick, the trash), Match any,
  or a field no value of theirs can mend (a place cleared, a keyword removed): emptying
  those is the point. A single photo leaving a filter that still has others moves on to
  the next, as before.
- **Back and Forward** (`lib/navigation.ts`, ‹ › in the header, Alt+← Alt+→): every new
  filter keeps the one it leaves (filter, sort, Match, the trash or hidden photos shown,
  a map tile or drawn area) with its picks (10,000 at most, else only the focus), 50 at
  most; going back shows it with them picked again. A run that shows the same filter is
  no step, and a search typed or tiles clicked one after another are one step.
- Tests: `test/follow.test.ts`.

### Photos around a photo in time

- **Around** under Captured in the details panel: **shoot**, ±15 min, ±1 h, ±3 h, **day**.
  A click sets the filter's dates to that span (dropping a year, month, week or trip
  pick, as a custom range does); the photo stays picked in it (the selection survives the
  filter) and Back returns. Shift+click picks those photos among the ones shown instead,
  within the filter's own dates (`within`); with none of them shown, the picks stay.
  `t` shows the focused photo's shoot, Shift+T picks it (not in the viewer). The shoot
  is the library's, not the filter's: with ★ 5 picked it shows the shoot's five-star
  photos.
- **The shoot** (`Library::session_around`, `sessions::session`): the library's photos in
  time order (capture times only, sorted, the photo found by binary search), from the
  photo back and forward while two in a row are no more than the gap apart (30 minutes,
  1 to 1,440; *Settings › Map & places*). Hidden, binned and deleted photos take no part,
  so they join no shoots; for a photo that is one of them, all photos do. A photo with
  no capture time says so. Spans and the day are worked out in the window
  (`lib/around.ts`, with `dayOf`/`dayStart` moved there from App.svelte); the day is the
  local one, 23 or 25 hours on a clock change.
- The Dates chip shows times for a span that is not whole days, one time for a one-photo
  shoot.
- Tests: `sessions::tests`, `a_photo_s_session_is_the_photos_taken_around_it_without_a_long_gap`,
  `a_session_leaves_out_hidden_photos_unless_it_is_one`, `test/around.test.ts` (with a
  fixed time zone for the clock changes).

### Correcting suggestions, and lessons for the prompt

- **On the card:** each place level is a box with the model's name, to write another; the
  level's list offers the catalog's names (`place_tree`), those under the levels above
  first (`levelOptions`), and a name picked fills the levels above from the catalog's
  most used place with it (`aboveOf`). The country taken gets the model's code for its
  own country, else the code its name is known by (`codeFor`). Keywords the model missed
  are added in a box (the catalog's keywords offered; a new one is added to the catalog,
  marked dashed). The stars are clicked to give another rating.
- **What was reviewed is kept** (`ai.redb`, table `reviews`, JSON so fields can be added):
  each suggestion accepted (with what was taken: keywords, caption, headline, rating,
  place levels, the position) or rejected while under review, until the user removes it.
  `Library::reviews` / `delete_reviews`.
- **AI › Reviewed:** the list, newest first, each with what changed (`lib/reviews.ts`
  `changes`): a level renamed, keywords added and taken off (a known keyword unticked),
  a caption or headline rewritten, the rating changed, or rejected; filtered by All,
  Corrected, Rejected, Accepted as suggested; ticked ones removed.
- **Refine the prompt** (on demand): the corrections ticked, or all listed, go a line each
  (`digest`), with how many were accepted as suggested, to Claude (`c1ai::refine`, text
  only: the API key if there is one, else Claude Code on a plan; Gemini access uses
  them too). It answers with at most 15 lessons and why; the user edits them and keeps
  them, or not. **Lessons** (`AiSettings.lessons`, also edited in *Settings › AI ›
  Prompt*) follow the instructions in the prompt, and are left out of the prompt's hash,
  as the vocabulary is: photos described before still count as described.
- After review (#83): a photo keeps one review, its last (reviewed again, the new one
  replaces it, written with the status in one transaction); a name picked in a place box
  takes the catalog's spelling and fills only the levels still holding the model's names
  (`chooseName`); quoted text in the digest is one line, quotes escaped, and the model is
  told corrections are data; at most the 200 newest corrections go, those made before
  the lessons in use were saved (`lessons_at`) set apart; the refine call is recorded, so
  its cost counts in the total spent; the AI tab says which way it asks Claude (a key is
  billed even with Gemini access). `Claude::ask` and `ClaudeCode::ask` share describe's
  retries (`send`); the question's prompt file goes when the provider does
  (`PromptFile`). Lessons are lines marked as list items, cut ones counted; hand-written
  lessons are limited to 4,000 characters.
- Tried on the fuji copy with Haiku on the plan: "Lesser Poland Voivodeship" corrected to
  the catalog's "Małopolska" and "autumn" added gave "Write Polish region names in
  Polish: "Małopolska", not "Lesser Poland Voivodeship"" and a season-keyword lesson.
- Tests: `refine` and `lessons_follow_the_instructions_and_keep_the_hash` (c1ai), the
  reviews in `accepted_suggestions_are_queued_as_the_model_s_edits`, `test/reviews.test.ts`.

### UX: keywords, lenses, finding, keys, tiles, feedback, the photo menu

Eight stacked PRs, each on its own.

- **Several keywords at once** (`lib/keywordEntry.ts`): `;`, Tab or a pasted list make
  chips in the details panel's field; Enter adds them as one `AddKeywords` edit. Ctrl+K
  opens the panel and waits for the field. The keyword tree's menu adds to the selection.
- **Keywords by use** (`tree.ts`: `byCount`, `usesWithin`, `hideRare`): sort by the
  counts shown; hide keywords used fewer than 2/5/10 times, counted across the catalog
  with those under them (`api.keywords`), so the tree does not change with the filter.
  Picked keywords and the find box are never hidden from. Kept with `readChoice`.
- **Find boxes** (`lib/treeFind.svelte.ts`) on Albums, Folders and Location past 15
  entries, as on Keywords; Camera and Lens show their top ten plus picked ones, with
  *Show all*. Ctrl+F goes to the search box.
- **Lens names** (`c1model::lens`): the index lists `lens_name(make, model, raw)`
  (SCHEMA_VERSION 12): the maker off Fujifilm lenses, a compact's lens as
  `<camera> built-in`, `-- mm f/--` as none; `lens_pick` lets old picks and `lens:` match.
  On the fuji catalog 17 lens values became 10. The photo keeps the file's name.
- **Keys**: `lib/shortcuts.ts` holds every key; `?`/F1 lists them. Ctrl+I inverts the
  pick, Ctrl+Shift+A drops back to the focused photo.
- **Tile marks**: `QueryResult.marks` (stars, colour) from the `rating_sort` and
  `color_sort` fast fields; drawn bottom right, ★ by the tile size turns them off.
- **Edit feedback** (`describeEdit`): the footer says what an edit did, with Undo (and
  Redo after an undo); a rating, colour or Delete key reaching over 500 photos asks first.
- **Photo menu**: stars, seven colours, Add keywords, Add to album (a find box, no drag),
  Take out of the album shown, Hide, Compare, Copy, Paste, Move to trash.
- In Svelte 5 a `{@const}` from a menu's state is gone once the menu closes: handlers
  read what they need before closing it (three such slips were found trying the build).
- Tried on a copy of the fuji catalog (106k photos) over CDP. Tests: `keywordEntry`,
  `tree` (sort, hide, album search), `shortcuts`, `batch` (`describeEdit`), `lens.rs`,
  `a_lens_is_one_entry_however_files_name_it`, `a_page_marks_its_rated_and_labelled_photos`.

### Preview colours: lining up before fitting

The user sent 7 photos exported from Capture One whose previews still looked wrong
(`C:\tmp\fix_colors`). `exportcheck --dump` now says how each was fitted, where the
preview is off by brightness band, and how far preview and thumbnail sit apart block by
block. It writes a sheet per export. It also finds a second variant's export
(`DSCF7077_1`, `untitled-0066-2`) under its image's name.

- **Every one had the same signs**: shadows 6–30 levels too light, highlights 15–115 too
  dark. C1's thumbnail had almost no bias against the export (±3), so the target was
  right and the table was wrong, already at the thumbnail's size.
- **Cause: misaligned pairs.** Blocks of the preview sat 3 to more than 10 thumbnail px
  from the thumbnail on 6 of the 7. The gap varied across the frame, which points to
  lens and perspective corrections that only the `.cot` has. Least squares on pairs from
  slightly different spots predicts the average of neighbours, a flatter curve.
- **Fix: `c1image::align`.** NCC block matching, coarse to fine with sub-pixel peaks,
  then a quadratic warp fitted with outliers dropped. The shrunk preview is resampled
  onto the thumbnail before `Lut::fit_pairs`, and the table is applied to the unwarped
  preview. Lined up, shapes may differ by 6% (2% before). `c1image::colour_fit` returns
  the decision (`ColourFit`).
- **Measuring colour without framing**: the pairs had the same problem; framing
  differences turned into a brightness bias. `exportcheck` now also lines the preview
  up with the export (*colour only*).
- **After review**:
  - When the lined-up fit fails its residual, the pairs as they are are tried, so no
    table the old way found is lost.
  - The frame's shift is found first at quarter size (±48 px), then each block ±20 px
    around it. A block whose match lies at the edge of its reach is dropped; the first
    version capped the search at ±28 px, and untitled-0219-2 was cut off there.
  - A warp moving any part more than 60 px is refused.
  - Blocks are searched on several threads.
  - `Aligned::resample` returns `None` for an image of the wrong size.

| export | as they are | lined up | thumbnail |
|---|---|---|---|
| DSCF3468 | 17.9 | 10.0 | 5.0 |
| DSCF7077_1 | 3.5 | 1.4 | 1.7 |
| R0015727 | 11.8 | 11.8 | 7.3 |
| untitled-0066-2 | 9.0 | 5.4 | 6.2 |
| untitled-0219-2 | 11.3 | 7.6 | 3.8 |
| untitled-0268-2 | 9.1 | 4.8 | 4.5 |
| untitled-0403 | 20.0 | 9.7 | 10.0 |

`lookcheck` (now scored lined up too) is unchanged at the median, since most photos are
already in line (largest shift: median 0.1 px, 90th percentile 4.7 px). Colour renders
cost about 45 ms over tones. Not done: the shown preview still lacks perspective and lens
corrections (DSCF3468 and untitled-0403 sit differently in the frame), and local
adjustments. The whole pipeline is written up in `docs/PREVIEW-COLOURS.md`.

### Choosing the best of alike photos (first slice: no model)

The groups were there (duplicates, series, Stack, Compare for four); what was missing was
going through them and deciding. *Best of…* (`b`) does that: one group at a time, a
suggestion, Enter keeps and deals with the rest.

- **Ranking: `c1analysis::rank`** (pure; "edited" counts only where some frame is not). A model's verdict on the whole group first
  (not asked for yet), then a higher rating, then a score: sharpness as a log-ratio to
  the group's sharpest (8× less scores nothing), 0.5 off a blurry frame when the group has
  one that is not, up to 0.15 off for clipped tones, 0.1 on for an edited frame. A per-photo
  aesthetic (not measured yet) is half the score when every frame has one and they
  differ by 0.04 or more. The order goes by the unclamped score; `close` says the two
  best are within 0.03.
- **Picks: `cull.redb`** (`c1index::cull::CullBook`, table `keepers`), kept apart from the
  store like hidden and bin marks. `Library::set_kept` marks, and `restack` works out
  again which photos of the groups touched stay on show: the picks when a group has any,
  else the sharpest not in the trash. Only those groups are walked (and the other groups
  of their photos, as a photo is stacked away if either of its groups says so); the
  grouping itself is not run again. `grouping` follows the picks too, so a regroup agrees.
- **One step: `cull_apply` / `cull_revert`** (app `cull.rs`). A step is the rating and
  colour ops (one `edit_photos`), the rows binned, hidden and picked. `cull_revert` turns
  a step round and returns the step that turns it round again, so undo and redo are the
  same call; the frontend's `Done` gains `{ cull, what, group }`.
- **Variants.** Capture One trashes whole images, and a duplicate group can hold two
  variants of one: rest rows whose image a kept photo is a variant of are skipped
  (`spared`) and said in the footer.
- **Screen: `Cull.svelte`** wraps `Compare.svelte` rather than copying it. Compare gained
  `embedded`, `hint`, `onkeyfirst` (Cull's keys come first: the arrows move through the
  whole group, not only the four panes) and a `badge` snippet for the caption. The logic
  is in `lib/cull.ts`: which four of a big group are shown (`shownRows`), the keys, the
  settings and what a pick is called.
- **Not in**: a per-card button on the Alike tab (a card is one button already); groups
  picked from are remembered for the session only.

Tests: `rank` (7), `cull` book, `a_pick_stands_for_its_group_when_stacked_until_taken_back`
(c1index), `spared` (app), `cull.test.ts` (7), and `tools/record/checks/cull.mjs` end to end.

### Choosing the best: the local model's view (second slice)

*Look* (`r`) and *Look at all* (Shift+R) put the group's photos through SigLIP 2.

- **`c1ai::siglip::Embedder`**: the image tower alone (`image(&RgbImage)`), and sentences
  through the text tower with the keywords' cache (`texts`). `Siglip` (keywords) puts its
  photos through an `Embedder` of its own; its text embedding moved into
  `text_embeddings`, shared by both. The 24 sentences are embedded in one call, so the
  text tower loads once at most.
- **`c1ai::aesthetic`**: four axes (composition, moment, mood, technical), three sentences
  each way. Per axis, `sigmoid(scale × (mean cos to the good − mean cos to the bad))` with
  the model's own scale (112.7); the bias falls out of the difference. `overall` weighs
  them 0.3, 0.3, 0.25, 0.15. `Aesthetic::as_array` / `From<[f32; 4]>` are the one place
  that ties a field to its place in `AXES`.
- **Kept in `cull.redb`** (table `views`): version, the analysis' stamp of the render,
  the 768 numbers and the four scores, 3 KB a photo, only for photos looked at. A view of
  another render is dropped (`Library::views`); one of another scoring version is scored
  again from its embedding, without the model.
- **`rank_group`**, and the run `start_ranking` / `stop_ranking` / `ranking_state` with
  `ranking` events: one at a time, groups oldest first, stopped when another catalog
  opens. One `RankJob` (app `cull.rs`) holds the run's flags, its state with the session
  it is of (another catalog is told of no run), and the model: loaded by the first photo
  that needs it, outside the slot's lock, and let go when the screen is closed and no run
  goes on. The run reads thumbnails and previews there are (`pixels_at_hand`) and makes
  none; a look by hand makes them. A photo that cannot be looked at is logged and counted,
  and `CullGroupView.unseen` says how many of a group have no view.
- **In the rank** the view is half the score when every frame has one and they differ by
  0.04; the caption says *best composition / moment / mood* by the axis the frame is
  furthest above its group's mean on, when that is 0.05 at least, else *best picture*.

Measured on the fuji copy (105,844 photos, 3,822 series), debug build, no graphics card:
the first group took 5.1 s with the model's load (6 frames), a group seen before 76 ms,
about 0.4 s a frame after that (7 groups in 12 s). On 14 series spread over the catalog
the frames of a group came 0.006 to 0.23 apart overall; 4 of the 14 fell under the 0.04
line and stay with sharpness. Looked at by eye in two (a street performer with a hoop: it
put the frame facing the camera first and the one bent away last; a man walking into a
shaft of light over two men standing) the order was one a person would give. Frames of
one series are 0.88 to 0.99 alike by cosine, so that is not used to tell them apart.
Not done: sharing one loaded image tower between a local Describe run and this (the code
is one, but each loads its own); more than one picture per run of the tower (the export's
batch axis is not checked).

### Choosing the best: asking a model (third slice)

*Ask AI* (`a`) and *Ask about all…* (Shift+A): the model the AI settings choose sees a
group's frames together and orders them.

- **`c1ai::pick`**: the system prompt (compare the frames with each other; moment, then
  composition, mood and light, then the technical side), the message, the schema
  (`order`, `frames[{frame, reason}]`, `note`) and `read`, which drops numbers that name
  no frame and repeats, and lets frames the order leaves out follow.
- **How it is sent.** `Claude::ask_images` and `ClaudeCode::ask_images` send each frame as
  an image block after its number ("Frame 1:"), 1024 px, which shows far more of a face
  than a cell of a sheet; `VisionProvider` is untouched. agy takes one file:
  `Agy::asking(..).ask_image` with `c1image::frames_sheet` (up to 4 × 4 on 2000 px;
  `scene_sheet` now shares `sheet_of`), its frames loaded at the cell's size
  (`frames_cell`). The message's image blocks are built in one place
  (`c1ai::frames_content`).
- **Who is asked** is `ai::asker`: an `Asker` (Claude, Claude Code or agy) made once for
  a run from the same key, sign-in and program checks as `provider` (`api_key`,
  `plan_program`, `agy_program`), before a picture is loaded. The local model is refused
  there with a sentence.
- **Kept in `cull.redb`**: `answers` (number → verdict) and `asked` (photo key → the
  answer it was last shown for). An answer stands for a group as shown now (`stands`)
  while it covers two of its photos and the model saw every photo shown, or 16; so a
  narrower filter, or a frame trashed or hidden, keeps it, and a photo never shown asks
  again. An answer nothing points to is removed. (First it was kept under all the keys of
  the group as the filter showed it, table `verdicts`: any other filter paid again. That
  table is read into the new ones once.) `Library::verdict` gives each row its place and
  reason, `Library::asked` tells of many groups from one read; `rank` already put a
  verdict first. At most 16 frames go: of a bigger group the 16 best so far, in the
  order taken (`best_frames`; only such a group is ranked for it).
- **The run** is `start_ranking(.., cloud: true)`: the same job and events as the local
  run, `RankState.cloud` telling them apart, `RankState.group` naming the group answered.
  `ask_each` asks about `settings.parallel` groups at a time and holds the rules, with a
  stand-in for the model in its tests: a group's own trouble (`NoAnswer::Group`: no image
  to send) is counted and passed over; three calls in a row with no answer
  (`NoAnswer::Model`), a `stops_run` error or an answer that cannot be kept end it.
- **What is counted.** `ask`, `ask_images` and `ask_image` return `Failed` with the
  call's record when a call was made and gave nothing to use (declined, cut off, no
  JSON), as `describe` does; `record_ask` keeps every record under `ask:<group>`, so the
  AI tab's totals have it whatever becomes of the photos.
- **`ask_estimate`** counts the groups no answer stands for from one read of the filter's
  photos (a read per group took 86 s over 3,822 groups in a debug build; this takes
  0.3 s) and prices them with `claude::estimate_frames` (950 tokens in and 70 out per
  frame, 450 in and 250 out per call, as at effort low): about $100 for the fuji copy's
  3,822 series (14,226 frames) on Opus, 4 cents for a group of six. It also says when no
  model can be asked (`unable`), and gives no price for a model it has none for.
- **The question** (*Ask about all…*) takes every key in the capture phase
  (`askPlanKey`): the app's window listener is added before the screen's and would rate
  or trash the photo behind it. `runToggle` keeps Shift+A from stopping the local run and
  Shift+R from stopping a paid one.

Left as it is: a group whose call fails three times in a row at the head of the list
ends every run at the same place (it stays unasked), until it is asked about by hand or
picked from; frames of one group are loaded one after another; a single *Ask AI* cannot
be stopped; there is no notice the first time *Ask AI* is pressed (its tooltip and the
guide say where the frames go).

Not checked: no call to a model was made from the test instance (it would send photos
through the stored API key). The requests are covered by unit tests of their shape, and
`which_of_two_frames_live` (ignored) asks Claude Code about two made-up pictures.

### Next

1. Time travel, part 2: the state on a date (counts rewound from the log), photos that
   existed then, and restore a past state as a set of `Change`s. The History tab, the
   growth chart and compare two dates are in.
2. Trips found by positions alone could be named with `c1geo::reverse`.
3. Stage 4, rest: photo direction, lasso.

## Projects: sequences, versions, books and walls

The plan is in [PLAN.md](PLAN.md#projekty-sekwencje-wersje-i-ich-historia). P0 (#139)
took the shared pieces out of the frontend.

### P1a: the core (model, history, storage), no UI yet

- **`crates/c1projects`**, pure (serde, uuid): a version is a document (`Doc`: pool of
  candidate photos, sections of slots; a slot is a photo with its alternates, a
  placeholder or a text). It changes only through `Op`s, applied as an atomic batch;
  positions are "after an id", never an index. An op or slot kind a newer build wrote
  reads as `Unknown` and opens the document read-only.
- **History** (`c1projects::history`): a tree of revisions per version, a snapshot at
  revision 0 and every 64 revisions down any path; undo, redo and restore only move the
  head; batches with the same `coalesce` key within 2 s join the head's revision.
- **`ProjectBook`** (`library/projects.redb`, JSON records): projects, heads, revisions,
  snapshots. Every change is one write transaction. `Library::project_photos` tells
  whether each photo is still there (missing, trashed, in the app's trash, hidden,
  offline).
- **Tauri commands** `project_list` … `project_add_rows`, typed in `api.ts` for P1b.

### Gate: passed (release build, i7-1365U, `c1cat bench projects`)

A version of 1000 slots in 10 sections (every fifth a stack of three, 1400 photos
pooled). Edits are a mix of moves of 1–5 slots, notes and choosing an alternate, each
read back at its head as a window would.

| | p50 | p95 | max | Budget |
|---|---|---|---|---|
| `project_edit` (apply + redb commit) | 3.7 ms | 12.8 ms | 17.2 ms | p95 < 20 ms ✓ |
| Open a version at its head | 1.7 ms | 9.8 ms | 12.2 ms | < 50 ms ✓ |
| Open after the file is opened again | 23 ms | | | |

5000 random moves (one slot or several, within and across sections) kept one by one
took 15.6 s (3.1 ms each); opened again, the version held all 1000 slots, none lost or
repeated, and was the document as edited. 5417 revisions took 25 MB, most of it the 85
snapshots (JSON, ~0.3 MB each at this size).

The first run failed the gate (edit p95 36 ms, open p50 15 ms): replaying a history
copied the whole document for every batch, to keep each batch atomic. Replay now applies
in place and reads again from the snapshot only when a batch fails, which only a newer
build's op or a broken history makes happen.

### P1b: the Projects tab (#147)

- **Pools across versions.** `VersionMeta.receives_pool_updates` and the project's
  `pool_scope` (*every version* or *this version*); `c1projects::pool` holds the rules as
  pure functions, `ProjectBook::edit_many` writes one pool edit to several versions in one
  transaction (one revision per version that changes). Adding reaches every version's
  pool, never its sequence; removing skips a version whose sequence uses the photo; a note
  replaces another version's note only where it was the same, otherwise it asks.
- **The tab:** `ProjectsPane`, `Storyboard`, `PoolPanel`, `ProjectBar`, `AddToProject`,
  logic in `lib/storyboard.ts` and `lib/projects.ts` with node tests. Drags with a drop
  bar between the nearest tiles, stacking as alternates, keys and menus for every drag,
  Missing photo and text slots, *unused only*, Ctrl+B / Ctrl+J / `f` for room, zoom from
  the whole sequence to one tile.

### P2: versions (tree, history, diff and cherry-pick)

- **Version tree.** A version forks from any revision of another (*Branch from here…*),
  with the same slot ids and `from: (version, rev)`; *New version with alternates…* forks
  with `Choose` ops as its first revision; versions can be deleted (one is always kept).
  Setting a version *For review* or *Final* names its head revision so, unless named.
- **History panel.** Every revision (label, time, name), newest first; *Restore* moves the
  head (back along its path as undos, so Ctrl+Y walks forward again), *Name…*, a
  read-only look at any revision (`project_doc_at`), *Branch from here…*.
- **`c1projects::diff`.** Slots matched by id, or by photo when two versions share none;
  moves are the slots off the longest increasing run of positions; `to_ops` turns any
  subset of the changes into ops anchored after the previous common slot. Property
  tests: every change carried makes `a` into `b` (and diffing again finds nothing), and
  any subset applies. `ProjectBook::cherry_pick` writes the picked changes as one
  revision.
- **Compare view.** Two strips marked + − ↔ ≈, the list of changes with checkboxes,
  *Apply selected to A* (one Ctrl+Z), said to a screen reader.
- CDP check `tools/record/checks/versions.mjs`.

### Gate: passed (release build, i7-1365U, `c1cat bench projects`)

The P1a version (1000 slots, 5417 revisions after the 5000 moves) and a copy of it
changed by 300 random edits: 407 changes between them, by id and by photo alike. Run
after the review of #148 (the machine busier than in P1a: compare the edit row).

| | p50 | p95 | max | Budget |
|---|---|---|---|---|
| Diff of two versions of 1000 slots (ids) | 0.66 ms | 0.93 ms | 0.95 ms | < 50 ms ✓ |
| The same, no id in common (matched by photo) | 1.44 ms | 1.56 ms | 1.79 ms | < 50 ms ✓ |
| Every change carried over (`to_ops`) | 1.47 ms | 2.04 ms | 2.15 ms | |
| `project_compare` (both read at their heads, and the diff) | 4.47 ms | 6.10 ms | 6.19 ms | |
| `cherry_pick` of all 407 changes, one revision | 12.5 ms | 14.4 ms | 15.2 ms | |
| History panel: the newest 100 revisions | 1.79 ms | 2.38 ms | 2.56 ms | < 20 ms ✓ |
| History panel after an edit (what is new) | 1.60 ms | 2.06 ms | 2.89 ms | < 20 ms ✓ |
| The whole history listed (5418 revisions) | 11.9 ms | 14.8 ms | 14.8 ms | |
| Restore back to revision 1 (a path of 5417) | 14.8 ms | 20.4 ms | 20.5 ms | |
| Restore forward to the head again | 2.05 ms | 5.14 ms | 5.63 ms | |
| `project_edit`, as in P1a | 3.13 ms | 13.6 ms | 18.5 ms | p95 < 20 ms ✓ |
| Open a version at its head | 1.35 ms | 10.4 ms | 15.1 ms | < 50 ms ✓ |

The history panel read the whole history after every edit at first (14.8 ms p95 at this
size, growing with it); it now reads the newest page once and then only what is new.

### P3: a version as a Capture One album (#149)

- **Gate facts** (16.9.1, by hand on a catalog copy): `ZCOLLECTION.ZSORTORDER = '-'` is a
  manual sort, ordered by `ZIMAGEINCOLLECTIONPROPERTIES.ZMANUALSORTINDEX` (one row per
  image, not per variant); rows written by us are read.
- **`CollectionChange::SetOrder`**, `Capabilities.ordered_albums`,
  `PhotoSource::album_order` and a conformance check; `source-c1` writes it for 16.8 and
  16.9 after the membership changes of the same write (checking the table at write time),
  `source-folders` refuses it.
- **Plan and queue** (`library/export.rs`): what goes in, is there already, or is in the
  album and not in the version; what is skipped and why; variants sharing an image; slot
  notes as captions. The target is remembered per source. The `ExportAlbum` dialog, and
  `c1cat album order` / `album show --order`.
- CDP check `tools/record/checks/export.mjs` on a catalog copy; what Capture One itself
  shows for an exported album is still to be seen by hand.

### P4a: the book core (editions, flow, crop, preview cache), no UI yet

- **Editions** (`c1projects::edition`): a project's books, each laying out one version.
  An edition keeps only what the user changed: pinned spreads (template, frames in
  fractions of a page, the slots they hold), per-slot crops (with the photo they were set
  for), captions of its own, alternates shown, and the format (mm, bleed, margins
  outer/inner/top/bottom). Everything else is laid out from the sequence on every read,
  so the book follows the sequence at once.
- **Flow** (`c1projects::flow`, shared with walls in P5): pinned units stand where their
  first slot is, else after their anchor; free slots flow around them, each once.
  Pinned spreads are never rewritten; they are marked for review when the format
  changed, a slot of theirs left the sequence, or their slots are no longer together.
  A pinned spread holding no slot whose anchor slot was deleted goes back before its
  chapter when it shows the chapter's title, else to the end, marked missing.
- **Layout** (`c1projects::book`): chapter openers as `chapter_start` says, the first
  page as `first_page` says (an inside cover when it is the right; a pinned spread that
  comes first is never drawn on it, unless its left page is empty), photos on the
  prototype's rhythm, a caption frame per photo with its number. The window's actions
  (`set_template`, `move_frame`, `swap_frames`, `set_crop`, `set_caption`, `choose`,
  `reset_spread`, `reviewed`, `set_format`, `set_version`, `set_text`) become
  `EditionOp`s; an action on a spread laid out from the sequence pins it first, a crop
  pins nothing. A template with fewer frames sends photos on; one with more takes the
  next, up to the next chapter or pinned spread.
- **History**: `c1projects::history` is now generic over the document, so an edition has
  the versions' undo, redo, snapshots and joining. A pin and the drags after it are one
  step; undo unpins.
- **Crop**: zoom (1 covers the frame) and the photo point at the frame's centre, centred
  on `Framing.subject`. Rust and TypeScript (`app/src/lib/bookCrop.ts`) are checked
  against the same 47 vectors (`crates/c1projects/crop_vectors.json`, from the
  prototype's formulas).
- **Storage**: `editions`, `edition_revs`, `edition_snaps` in `projects.redb`; an action
  is one write transaction (edition, version and project settings read, planned, kept).
  Tauri commands `project_editions` … `project_edition_caption_to_source`, typed in
  `api.ts`; frame snapping in `lib/book.ts`. *Zapisz do C1* queues the caption
  (`Op::SetIptc`); the edition keeps its own text until the catalog has it (when the
  write is settled), then follows the catalog again. A queued edit discarded loses nothing.
- **Previews kept** (`c1index::previews`): `/preview` and `/large` are kept on disk with
  a note of what they were made from (the file's size and time, looked at before it was
  decoded and checked again after: one Capture One rewrote meanwhile is shown, not kept)
  and the renderer's version (`RENDER`, bumped with any change to what a preview looks
  like), and made again only when that changes; 2 made at once, one making per photo,
  the oldest used let go past 1 GB. The image protocol answers as a future: a kept
  preview is sent from the blocking pool, and one to make waits for its turn
  (`app/src-tauri/src/turns.rs`) without holding a thread, the viewer's `/large` before
  the book's and the grid's `/preview`. A request the window gave up on still waits:
  Tauri's responder does not say when its request goes.

### Gate: passed (release build, i7-1365U, `c1cat bench projects`)

The P1a version (1000 slots in 10 sections), and a book of it: 557 spreads laid out
from the sequence. 300 changes as the book window makes them: half drag on the frame
moved last 0.4 s later (joined to its step, as the window's drags are), the others are
frames moved, templates set on either page or crops 30 s apart. Only changes the book
takes are timed (none was refused here). They pinned 130 spreads, and every slot was
laid out exactly once after. Then every spread was pinned (885), and the book read and
300 changes timed again (*).

| | p50 | p95 | max | Budget |
|---|---|---|---|---|
| `book::layout` of 1000 slots, in memory | 0.59 ms | 0.65 ms | 0.65 ms | |
| `project_edition_layout` (edition and version read at their heads, laid out) | 1.68 ms | 1.75 ms | 1.80 ms | < 50 ms ✓ |
| the same, every spread pinned * | 6.90 ms | 7.13 ms | 7.44 ms | < 50 ms ✓ |
| `project_edition_act` (read, plan, keep: one write transaction) | 3.42 ms | 4.63 ms | 8.55 ms | p95 < 20 ms ✓ |
| the same, every spread pinned * | 9.43 ms | 13.1 ms | 17.4 ms | p95 < 20 ms ✓ |
| `project_edit`, as in P1a | 1.77 ms | 5.35 ms | 14.4 ms | p95 < 20 ms ✓ |

The first count (act p50 6.56 ms, p95 11.9 ms) timed refused changes too, and joined
none. A book with every spread pinned is the slow end: each act reads the
edition and lays the book out with every pinned spread, so the cost grows with them.

### Previews kept (release build, `c1cat bench previews`, a scratch copy of fuji)

40 photos with a Capture One preview (`.cop`), 0.9 MB of JPEG each:

| | p50 | p95 | max |
|---|---|---|---|
| Before: made on every request, as the app did | 613 ms | 1428 ms | 1467 ms |
| After, first request: made and kept | 587 ms | 1393 ms | 1446 ms |
| After, every later request: read back | 6.2 ms | 24.5 ms | 28.9 ms |

The window keeps a preview for 10 minutes (`max-age=600`); after that, and in every new
session, the viewer and Compare paid the whole making again. A book of a hundred spreads
asks for hundreds of previews, so this is the cost P4b's spreads would have paid.

### P4b: the book's window (spreads, frames, crop, captions)

- **Where:** `app/src/BookEditor.svelte` (the Projects tab's *Spreads* view), pure helpers
  in `app/src/lib/bookView.ts` (templates as the Rust lays them, format presets and
  checks, the strip's window, caption source, alternates' cycle) with
  `app/test/bookView.test.ts`. Keys in `lib/shortcuts.ts` (place *Spreads*) and the guide.
- **Prototype variant B** in all three: frames (templates, move and resize with snapping,
  Alt+drag swap, pin, *Reset to template*), crop mode (double-click, ghost, pan, corners,
  Fill/Fit/Centre from C1, Enter/Esc, a click outside keeps), captions as frames with
  the number marker and a grip, typed in place, *Restore from C1* / *Save to C1*.
- **Drags:** the frame is drawn from a rect held in the window (one `requestAnimationFrame`
  a frame), with no IPC while the pointer moves; one `act` on pointerup. The CDP check
  counts the calls in the middle of a drag (0). Arrow nudges are sent once, 400 ms after
  the last key.
- **Images:** the strip draws thumbnails only, and only the spreads near the screen
  (11 of 546 drawn for 1,000 slots); a frame drawn bigger than a thumbnail takes the
  preview after the spread has been still 300 ms, through P4a's preview cache.
- **Layout fix found by the check:** a template set on the spread holding a chapter's
  first photo marked the chapter open without laying its title out, so the title page
  vanished and the pinned spread was drawn on the inside cover. `book::layout` now opens
  such a chapter (its title page, on a new spread when the project says so) before the
  pinned spread (`a_pinned_spread_with_a_chapters_first_photo_keeps_the_title_before_it`;
  `a_pinned_spread_opens_its_chapters_in_every_case` adds the first page on the left, an
  untitled chapter, two chapters opened by one pinned spread and a pinned spread whose
  first photo is mid-chapter: each title once, before its chapter's first photo).
- **Check:** `tools/record/checks/book.mjs` (with `tools/record/drive.mjs`): makes a book,
  goes between spreads, applies a template (pins), swaps by Alt+drag and Alt+←, moves a
  frame (no call mid-drag; pins), nudges, resizes to the 15 mm minimum, crops (Enter,
  Esc, Fill and a click outside), alternates, types and restores a caption, moves a
  caption, changes the format (review marks, *Mark reviewed*), undo and redo, *Reset to
  template*, button names and the live region; then times a 1,000-slot book. After the
  review (#151) it also cancels drags (Esc, `pointercancel`: nothing sent, the frame back),
  has one change refused (the frame put back), picks a frame by Tab alone and undoes a
  nudge at once, queues *Save to C1* and *Restore from C1* right after typing (the words
  typed are the ones acted on), and renames the book (the spread shown stays). It counts
  the backend's calls at the IPC's `fetch` (Tauri's `invoke` cannot be replaced), waits
  on conditions rather than fixed sleeps, and fails the timing only past 3× its budget.

| 1,000 slots, 546 spreads (debug build) | measured | budget |
|---|---|---|
| *Spreads* clicked → spread, strip and its images drawn | 99–113 ms | 300 ms |
| `project_edition_layout` | 30–33 ms | |
| End → the last spread drawn | 40–54 ms | |

### P4r-a: the story and a book's own changes (#152)

- The story (a version's sequence) holds photos, *Missing photo*, texts and chapters; a
  book (edition) follows it live and keeps changes of its own: left out, local moves,
  inserted blank and text pages, breaks, *Chapter start* and *First page*
  (`c1projects::overlay`: the effective order, `changes()`, `apply_to_story()`,
  re-anchoring when an anchor slot leaves the story).
- **Migration**, once per `projects.redb` (META flag `layout_moved`): Blank page and Pause
  slots move into each book of their version as inserts, one revision *Layout moved to
  editions* per version and per book; undo restores.
- Tests: 5,000 random story edits interleaved with edition actions keep the invariants;
  the migration round-trips across the Pairs settings.

### P4r-b: tabs per book, the story strip, drag scope (#153)

- `EditionTabs`: *Story* and a tab per book with its count of changes, *+ Book*, a tab
  menu (duplicate, rename, lays out, delete), books of other versions one click away.
- `StoryStrip` under the spreads (logic in `lib/strip.ts`): the book's order by chapter,
  marks for moved, left out, own pages and missing photos. A drag changes the story, Alt
  only this book (`dropHint`: blue story, amber book); the same for the pool.
- *Book settings*: First page, Chapter start and **Pairs** (`Book.pairing`: facing pages
  or one photo per spread). Ctrl+Z in a book tab undoes the tab's last change, story or
  book. CDP checks: a 500-slot book tab opens with its strip in 84 ms, 1,000 slots in
  162 ms.

### P4c-1: page layouts (#154)

- The layout bar (*Full (bleed)*, *Margin*, *Window*, *2 tall*, *2 wide*, *4 grid*,
  *Text*, *Blank*, *Spread*): more frames pull in the next photos up to a chapter start,
  break or inserted page. A page's own layout is kept by page number (`Book.pages`) and
  dropped, and named, when a change moves the page off a photo.
- **Default layout** (`Book.default_layout`): Margin for new books, Full bleed, Window,
  Varied; books from before read as *Classic rhythm* and lay out as they did (160 random
  legacy books recorded on the base commit lay out identically).
- Several pages at once (Ctrl+click, Shift+click across spreads, the whole chapter or
  book), one change for one Ctrl+Z.

### History as sessions, versions as cards (#155)

- `HistoryTimeline` (replaces the P2 panel): sessions newest first (a pause over 20 min,
  a day or a named revision closes one), each with its net change and first photos;
  checkpoints; undone edits in a row of their own; a past state previewed read-only and
  marked against now, or within its session; *Restore this* as a new step. A tree from
  the keyboard (`role="tree"`).
- `VersionsPopover`: the versions as cards (cover, status, count, when edited, where from).

| `c1cat bench projects`, release, 5,027 revisions in 235 sessions | budget | p50 / max |
|---|---|---|
| History open (newest 30 sessions) | < 150 ms | 51.5 / 62.8 ms |
| 8 glances (thumbnails) | < 80 ms | 5.8 / 7.4 ms |
| 10 version cards | < 100 ms | 7.9 / 11.4 ms |

### 0.13.0 (2026-12-09)

Projects released: P0 to P4c-1 and the History timeline. Clips for the feature page:
`tools/record/scenarios/{projects,versions,compare-versions,book,book-story,layouts,export-album}.mjs`
on one project made off camera (`tools/record/project.mjs`). Next: P4c-2 (template
designer, covers, clips).

### H2: changes picked from a past state

- `ProjectBook::cherry_pick_at(target, source: At, seen, keys, label, at)`: `source` at its
  head or at a past revision (of `target` itself too); `cherry_pick` is the head case.
  `seen.1` is checked against the past revision as read, so only `target` moving makes it
  `CHANGED_SINCE`; a revision the version lacks is an error. One revision, books
  re-anchored, as before.
- `project_cherry_pick` takes `source: At` and an optional `label`; Compare takes B as a
  past state (`past`, chip *as of …*, ✕ back to the head, no swap), opened from the History
  banner (*Pick changes…*) and the row menu (*Pick changes from here…*).
- Tests: Rust (a slot back from before its removal, from an undone branch, from another
  version's past with its head moved on, a missing revision, books re-anchored),
  `comparedAs` with B's revision, `bringLabel`, and `checks/versions.mjs` (banner and menu).

### P5a: walls, the core (no UI yet)

- `c1projects::walls`: `Layout::Walls` with the hang, walls, breaks (the book's `Insert`,
  `Break` only) and print sizes; layout (row, balanced rows, grid, symmetric; the story
  flowing across walls, pinned walls as barriers, unplaced prints with a reason); actions
  and nine new `EditionOp`s. `overlay::move_local` and the inserts part of
  `overlay::changes`/`reanchor` now serve both kinds.
- `EditionHead.kind`, `create_edition_of`, `edition_kind`, `edition_layout(id, shapes)`,
  `act_walls`; `Library::shapes` cached by index generation; `project_edition_create`
  takes `kind`, `project_edition_act` reads actions by the edition's kind; `api.ts` types.
- Tests: 10 in `walls_tests.rs` (geometry, the rows split against brute force, flow,
  barriers, hand moves and their coalescing, swaps and *Apply to story*, breaks moved to a
  neighbour, walls added/moved/removed), one store test, `Library::shapes`.

| `c1cat bench projects`, release, 1000 slots on 20 walls of 25 m (983 hung) | budget | p50 / p95 / max |
|---|---|---|
| walls read (`project_edition_layout`) | max < 50 ms | 9.9 / 11.1 / 11.4 ms |
| walls read, every wall pinned | max < 50 ms | 10.1 / 11.8 / 12.2 ms |
| walls act (555 taken) | p95 < 20 ms | 6.8 / 11.1 / 23.1 ms |

The book's act gate (p95 < 20 ms) fails on this machine today on the base build as well
(the 2026-12-09 build: p95 15.2 ms, every spread pinned 22.4 ms): not from P5a.

### P5b: the walls' window

- `WallsEditor.svelte`: the room's strip over the wall drawn big (or *One wall* with tabs),
  the wall bar (name, size, arrangement, align, gap, move, remove, Reset wall), the print
  bar (frames standard or custom, Reset print, Break after, Leave out), *Hang ▾*, *Print
  list ▾* with Copy, chips for the changes vs story, slots left out and prints without a
  wall. The book's pointer machine: one action on release, no call while dragging, nudges
  sent once they stop. The print bar is always there, so picking a print does not rescale
  the wall under the pointer.
- `lib/walls.ts`: snapping in mm (the centre line first, the wall's middle, other prints'
  edges and centres, else a 1 cm grid), cm entry, the print list and frame counts.
- `ProjectsPane`: the tab picks the book's or the walls' editor by the edition's kind; menus
  say *these walls*; `EditionTabs`: *+ Walls*, *Walls:* tabs; `strip.ts`: `editionInserts`.
- Checks: `test/walls.test.ts`; `tools/record/checks/walls.mjs` (ALL OK on a release
  build: + Walls, + Wall, rows, a drag with no call mid-drag snapped to the centre line and
  pinning the wall, nudges and one Ctrl+Z, Alt+drag trade and Apply to story, standard and
  custom frames in the print list, a break, One wall and End); `book.mjs` ALL OK.

| `checks/walls.mjs`, release, the fuji copy | budget | measured |
|---|---|---|
| a walls tab of 500 slots (14 walls, 286 hung) opened | < 300 ms | 168 to 192 ms |

### P5d: a simpler walls screen

Chosen on a clickable mock-up: the bars keep what is always wanted, the rest is a click away.

- The bar over the walls: *View ▾* (Room / One wall, Dimensions, Fit marks), *Hang ▾*,
  *Frames ▾*, *Print list ▾*. The wall's bar: its name, size, layout ▾ and ⚙, which opens
  `WallPopover.svelte` (name, size, layout, align, gap, its place in the room) over the wall.
  The print's bar: name, outer size, *Frame ▾*, *Adjust*.
- A right-click on a print (or Shift+F10) has the rest, with `Submenu.svelte` (*Frame ▸*: by
  hover, click or →; `fitSub` puts it on the side with room). `Menu.svelte` takes ↑ ↓. A menu
  or a card closed gives the focus back to the wall: on nothing, Ctrl+Z and Delete would be
  the photo grid's.
- The frame used last comes first in the Frame menu (`frameUsed`, read from the actions made,
  however a print was given it), and one item gives it to every print of the wall.
- New walls (a new exhibition's two, and *+ Wall*) are as *Settings › Walls › New walls* has
  them: `walls::NewWall`, checked as any wall is.
- Checks: `walls.mjs` (the steps above in the app) and `book.mjs` ALL OK; a 500-slot walls
  tab opens in 71 to 149 ms (278 ms just after the PC started; budget 300).

### Export: a book as a folder of HTML (#189, step 1)

- `c1projects::publish`: `Publication` (pages in mm, items with `rect` and `window`),
  `from_book`, `impose` (pages, spreads, booklet). Unit tests: a photo across the gutter
  split in halves that join, a crop zoomed out smaller than its frame, a crop and a window
  cut to the page, captions (own, catalog, empty), what is left out and warned about,
  the inside cover skipped and every page's number, newer values read as defaults, and the
  booklet for 4, 8 and 6 (padded) pages, both bindings, and spreads for both first pages.
- `crates/c1publish` (new): `export` (was `claim`/`mark`, see the review fixes below). `print.html`, `booklet.html` and
  `index.html` share one markup per page. Pictures are cut from the source once per photo,
  named by a hash of (key, window, size). Tests: halves that add up to the source's width,
  no upscaling, equal items sharing a file, the same bytes on a second export, escaping
  (`<script>`, `&`, quotes, Polish letters), the three files' pages, `@page` sizes, a
  folder that is refused unless empty or an export's.
- `Library::book_publication`; the Tauri commands `project_edition_export`,
  `project_export_pick_folder`, `project_export_open`; `ExportBook.svelte` and
  `lib/exportBook.ts` (`test/exportBook.test.ts`). Pictures come from
  `Previews::get`, the large previews the book shows; `c1image::decode` reads them.
- Checked in Chromium on an A5 book of 13 pages made by `examples/sample.rs`: the PDF of
  `print.html` has 13 pages of 420 × 595 pt, that of `booklet.html` 8 sheet sides of
  839 × 595 pt (Chromium rounds the 148 × 210 mm page to 419.5 × 595 pt up to 420; two
  pages are 296 mm, not A4 landscape's 297); the zine has no errors or failed requests, the
  arrow keys, taps and `#p=` work at 1280 × 800 and 390 × 780, and the photo across the
  gutter joins.

### Export: review fixes (#189, step 1)

- The folder: `c1publish::export` builds in a folder beside the target and moves the files
  in when whole; a failure leaves the earlier export and no stray folder. `c1-export.json`
  now holds the book (`edition`, `title`) and the files written; only those are removed on a
  re-export (plain relative paths, no `..`, no links followed), `img/` only when empty, and
  the user's own files stay. A marker with anything missing is no marker. Another book's
  export is replaced only with `replace` (`project_export_holds` asks first).
- `impose` Booklet puts a blank first for a book that starts on the left page; a test folds
  the booklet and checks every pair of facing pages is a spread of the editor (3, 4, 7, 8, 9
  pages, both bindings and starts).
- `Item::Photo.aspect`: a picture of another shape than the window was worked out for is cut
  centrally to it first. Text and captions across the gutter are whole on both pages
  (the page clips them), with a warning. `Publication.names` gives file names for the
  warnings; a missing photo across the gutter is warned once; `Content::Unknown` has its own
  warning. A deleted version is warned in the editor's words.
- Zine: the number badge has a 16 px minimum. The dialog keeps every key to itself, keeps
  Tab inside it, and each book remembers its folder.
