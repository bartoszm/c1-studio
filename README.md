# C1 Studio

**A fast companion app for Capture One catalogs, and now for plain photo folders.**
Browse, search and tidy 100,000 photos in milliseconds, then send your edits back to
Capture One when you choose.

**New in 0.14.0:** a project's story [hung on the walls of a room](docs/features/walls-for-an-exhibition.md),
drawn to scale, with frames from your own library, the measurements and a print list; a
book [printed at home as a booklet or written as a PDF](docs/features/a-book-on-paper-or-as-a-pdf.md),
from previews or your final files, or [put online as a zine](docs/features/a-book-as-an-online-zine.md)
to page through in a browser and on a phone, with [text styles, captions and page numbers](docs/features/text-in-a-book.md)
set as on paper; [part of a past state brought back](docs/features/bring-back-part-of-a-past-state.md)
from a version's History; a project's pool to widen, with bigger photos; [album grades](docs/features/albums-and-smart-albums.md), a
rating within one album; and [the map with numbers only](docs/features/on-the-map.md),
circles with counts instead of thumbnails.

**New in 0.13.0:** [Projects](docs/features/projects-photos-in-order.md) put photos in
order for a book, an exhibition or a photo story: a storyboard of chapters, alternates
stacked on a slot, a pool of candidates, and versions to try another order, each with
[its history as sessions of work](docs/features/versions-and-their-history.md) and
[compared side by side](docs/features/compare-versions.md). A version goes to Capture One
as [an album in its order](docs/features/a-version-as-a-capture-one-album.md), or is laid
out as [a book](docs/features/a-version-as-a-book.md) that follows the story, with spreads,
page layouts, crops and captions of its own.

**New in 0.12.0:** [*Best of…*](docs/features/choose-the-best-of-a-burst.md) chooses
among the photos you picked, judges composition from the pixels first, and suggests
several photos to keep when a burst holds more than one good picture. Capture One 16.9
catalogs are read and written. Previews of photos with Clarity or Structure no longer look
flat. And C1 Studio is on its way to the Microsoft Store, signed by Microsoft.

**New in 0.11.0:** [choose the best of a burst](docs/features/choose-the-best-of-a-burst.md):
*Best of…* shows each series or duplicate group side by side with one photo suggested, by
sharpness, by the local model's eye for composition, moment and mood, or by Claude or
Gemini comparing the frames. [Keywords from a model on your own computer](docs/features/describe-photos-with-ai.md)
(SigLIP 2: free, no account, no photo leaves the machine), which learns your own keywords
from the photos you keyworded by hand. Several keywords typed at once,
the [keyword tree](docs/features/the-keyword-tree.md) sorted by use, find boxes for albums,
folders and places, stars and colour tags on the tiles, an *Undo* for every edit, a fuller
photo menu and every key listed under `?`. Truer previews, and muted colour photos no
longer count as black & white.

**New in 0.10.0:** [filters](docs/features/filters-only-add-leave-out-or.md) that read
as a sentence: a click shows only a value, Ctrl+click adds one, Alt+click leaves one out
(*Poland except Kraków*), Shift+click makes sections alternatives (*Kraków or black &
white*). [Search by camera, lens, exposure, file and shape](docs/features/find-anything-instantly.md)
(`iso:>1600 f:<2 orient:portrait`); *Show on map* from any photo; AI Locate says why it
placed nothing; and C1 Studio runs on [Linux and WSL](#linux-and-wsl).

**New in 0.9.0:** [AI Locate](docs/features/find-where-photos-were-taken.md) finds where
photos were taken, with clues from the catalog, a scene at a time; its guesses show
[on the map](docs/features/find-where-photos-were-taken.md) as pins with how far off they
may be, to accept, reject or drag into place. Photos Capture One has no preview for show
their original.

**New in 0.8.0:** [compare 2 to 4 photos](docs/features/compare-photos.md) side by side,
split, overlaid, as a difference or blinking; a [composition grid](docs/features/a-composition-grid.md)
in the viewer; and Capture One [variants](docs/features/variants.md) marked in the grid
and collapsed to one per image. Opening a library can be stopped.

**New in 0.7.0:** picked photos [stay picked through a filter](docs/features/the-selection-through-filters-back-and-forward.md),
**Back and Forward** go through the filters, and a filter follows an edit instead of
emptying. *Around* shows a photo's [shoot or its day](docs/features/photos-around-a-photo.md).
AI suggestions can be [corrected and turned into lessons](docs/features/correct-the-ai-and-teach-it.md)
for the prompt. Albums made in C1 Studio now show in Capture One.

**New in 0.6.0:** [describe photos with AI](docs/features/describe-photos-with-ai.md):
Claude or Gemini suggest captions, keywords from your own vocabulary, ratings and places,
and you accept what fits. A [History](docs/features/history-the-catalog-over-time.md) tab
compares the catalog between two dates, and *No location* finds photos still to place.

**New in 0.5.0:** a [trash](docs/features/delete-with-a-trash.md): **Delete** takes photos
out of every view, and nothing leaves the catalog or the drive until you empty it. Editing
in the full-screen viewer is fixed: stars and keywords land on the photo shown.

**New in 0.4.0:** open [photo folders](#photo-folders) (JPEG, PNG, TIFF and raw files,
on any drive) like a catalog, choose in the installer which kinds of source to offer, and
[refine places](docs/features/places-from-neighbours-in-time.md) from the photos taken
moments before and after.

[![Sponsor on GitHub](https://img.shields.io/badge/Sponsor-%E2%9D%A4-db61a2?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/bartoszm)
[![Buy me a coffee](https://img.shields.io/badge/Buy%20me%20a%20coffee-ffdd00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/bartoszmics)

![C1 Studio: search, details, the viewer and the analysis view](docs/media/demo.gif)

C1 Studio reads your Capture One catalog and builds its own index next to it, so finding
and sorting photos never waits on Capture One. It never changes the catalog behind your
back: edits queue up in the app and are written only when you press *Write* (or turn
Autosave on), with a backup of the catalog made first.

Written in Rust (Tauri 2 + Svelte 5, tantivy + redb). Windows, Capture One 16.

## What it does

Each feature in motion: [docs/FEATURES.md](docs/FEATURES.md). Projects step by step, from a
story to a book or an exhibition: [docs/projects](docs/projects/README.md).

### Find anything, instantly

Combine albums, dates, folders, keywords, rating, colour tag, camera, lens and place with
free-text search over keywords, captions, places and file names. Every count in the
sidebar updates as you narrow down: below, 796 of 100,000 photos found in 12 ms. Sort by
date, rating, colour label, import, name, sharpness or brightness, either way, or put the
**best match** for the colours, light and focus you picked first.

![Searching "hong kong street": 796 photos in 12 ms, with counts per album, year and place](docs/media/search.jpg)

### Browse and edit

A resizable grid, a details panel and a full-screen viewer, showing each photo as
Capture One renders it. Edit ratings, colour tags, keywords and
the keyword tree (rename, join, group), albums and smart albums, location, GPS and IPTC
fields, or copy fields from one photo to many. Press `h` to hide sensitive photos from
every view and count; Capture One never sees the mark. Press **Delete** to move photos to
the app's trash: they leave every view at once, and nothing reaches Capture One or the
drive until you empty it.

![The portfolio album in the grid](docs/media/library.jpg)

| Details | Viewer |
| --- | --- |
| ![Details panel: rating, colour, exposure, keywords, albums, look](docs/media/details.jpg) | ![Full-screen viewer with the details panel](docs/media/viewer.jpg) |

### See what your photos look like

Every photo is measured once: shape, main colours (by share, or by a vivid patch such as
a red coat on a grey street), brightness, clipped highlights, blocked shadows and focus.
Filter by them (any or all of a card's picks), see why a photo is in each class, and move
the lines in Settings with a live preview. Duplicates (the same moment shot twice) and
series (bursts) are found across the library, and **Stack** shows one photo per burst.
**Best of…** goes through them one group at a time, or through the photos you picked, side
by side with the ones to keep suggested (by your ratings, by composition measured from the
pixels, then sharpness; by moment and mood too with the local model; or by Claude or
Gemini comparing the frames): Enter keeps the suggested photos and trashes, hides or marks
the rest, as one step to undo.

![Analysis of the search results: colour, light, focus, duplicates and series](docs/media/analysis.jpg)

### Photo folders

Not everything is in a catalog. C1 Studio also opens plain folders of JPEG, PNG, TIFF
and camera raw files, from a disk, a NAS or a cloud drive, with the same search, map,
analysis and editing. EXIF, XMP and IPTC are read from the files; your edits are kept in
C1 Studio and written to the files only if you turn XMP export on. Photos keep their
edits when files are moved or renamed, and a drive that is not connected marks its photos
offline instead of losing them. Thumbnails go where you choose: one central folder, a
folder under each root (so they travel with an external drive), beside each photo, or a
pattern of your own.

![A photo folders source on Google Drive, with a photo's details read from its file](docs/media/folders.jpg)

### Projects: books, exhibitions, photo stories

The **Projects** tab puts photos in order. A project has a pool of candidate photos and a
sequence in chapters, laid out as a storyboard: drag photos in from the grid, drag tiles
to move them, stack alternates on a slot, and every change is a step to undo. Versions
try other orders, keep their history as sessions of work to look back at and restore, and
compare side by side, bringing changes over one by one. A version is exported to Capture
One as an album sorted by hand in its order, laid out as a book of spreads that follows
the story, with page layouts, crops and captions of its own, or hung on the walls of a
room for an exhibition. Use *Preview* to turn the pages without editing. On a wall,
zoom with Ctrl+wheel and drag empty space to pan. A book is exported as a PDF to read, to print at home as a booklet
or for a print shop, or as an online zine. Projects are the app's own:
nothing in them reaches the catalog until a version is exported as an album.
[Projects step by step](docs/projects/README.md) walks through it all.

![Walls for an exhibition: + Walls, a wall in rows, prints framed, a print dragged, dimensions, zooming, panning and the print list](docs/media/features/walls.gif)

### On the map

Photos with GPS are clustered on a map that works as a filter: pan and zoom to narrow the
grid, box-select a region, search for a place or type coordinates (`44°58′N 14°45′E`), or
drag photos to set their position. Import a GPX track to place a whole trip at once.
*Numbers only* swaps the thumbnails for circles with counts, so the map under them stays
in sight.

Photos with a city, region or country but no GPS show too, marked ≈, at that place while
the map is zoomed out about as far as the name reaches. Place names are found offline in
a built-in [GeoNames](https://www.geonames.org/) gazetteer (CC BY 4.0); the few it lacks
are looked up online once. Photos with no location wait in a tray under the map to be
dragged on, or get positions from the photos taken just before and after them; the same
**Neighbours…** dialog makes rough places more specific (Kraków → Kraków › Stare Miasto)
and moves ≈ positions to the GPS of photos taken moments apart. A new position can fill in the
photo's city, region and country.

### History

<img src="docs/media/history.jpg" alt="The History section of the details panel" align="right" width="300">

Every change to the catalog is recorded from now on, whether it was made here, in
Capture One, by a GPX import or by restoring a backup. The details panel shows each
photo's history. This is the groundwork for browsing the catalog as it was on any date.

<br clear="right">

### Also

- **`c1cat`**: the same library from the command line: find, count, facets, edits and
  rendering previews to JPEG. See [docs/CLI.md](docs/CLI.md).
- **Backups**: every write is preceded by a backup of the catalog, and any backup can be
  restored from the app.

Place data from [GeoNames](https://www.geonames.org/), licensed under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

## Support the project

If C1 Studio saves you time, you can support its development on
[GitHub Sponsors](https://github.com/sponsors/bartoszm) or
[Buy Me a Coffee](https://buymeacoffee.com/bartoszmics). Thank you!

## Status

Developed against a 100,000-photo catalog. Reading is tested on Capture One 16.5, 16.8
and 16.9 catalogs; writing on 16.8 and 16.9 (other versions open read-only). Capture One may change
its catalog format in any release: keep backups, and expect rough edges.

C1 Studio is not affiliated with or endorsed by Capture One.

Licensed under the [MIT License](LICENSE).

The user guide is [docs/GUIDE.md](docs/GUIDE.md); the plan is in
[docs/PLAN.md](docs/PLAN.md) and the progress log in [docs/PROGRESS.md](docs/PROGRESS.md).

## Install

Download `C1.Studio_<version>_x64-setup.exe` from the
[latest release](https://github.com/bartoszm/c1-studio/releases/latest) and run it. It
installs for the current user (no administrator rights) and adds C1 Studio to the Start
menu. The installer is not code-signed, so Windows may say it is from an unknown
publisher: choose *More info* → *Run anyway*. Uninstall from *Settings → Apps*.

The installer asks which kinds of photo source to offer: Capture One catalogs, photo
folders or both (`/KINDS=capture-one,folders` for a silent install). The first time,
nothing is open: choose a Capture One catalog (the `.cocatalogdb` file) or photo folders
from the source menu at the top left. Catalogs from Capture One 16.8 and 16.9 are read and
written, 16.5 read only; see [docs/GUIDE.md](docs/GUIDE.md).

### Linux and WSL

On Ubuntu 22.04 or newer, install `C1.Studio_<version>_amd64.deb` from the same release
(`sudo apt install ./C1.Studio_*_amd64.deb`), or make the `.AppImage` executable and run
it. Under WSL 2 the window opens through WSLg (Windows 11, or Windows 10 with WSL from
the Store).

- **A catalog on Windows** is opened from its drive mount, such as
  `/mnt/c/c1_catalogs/fuji/fuji.cocatalogdb`. Reading through the mount is slower than
  on Windows, so opening a large catalog takes longer.
- **Originals** are found through the drive mounts (`H:\fotos` is `/mnt/h/fotos`). On a
  Linux machine, or for network shares, say where each volume is in
  `~/.config/c1studio/volumes.json`: `{"H:": "/media/photos", "\\\\nas\\photos": "/mnt/nas"}`.
  The file is read when the app starts.
- **Writes to a catalog** wait while Capture One runs on Windows; under WSL the app asks
  Windows' process list through `tasklist.exe`, and holds writes back when it cannot.
  Close Capture One first, as on Windows. On a Linux machine nothing is checked: the app
  cannot see programs on other computers, so **do not write to a catalog on a network
  share while Capture One has it open on another machine**: Capture One would overwrite
  the changes when it saves. A catalog copied onto the Linux machine is safe.
- **API keys** go to the desktop keyring (GNOME Keyring or KWallet). WSL usually has none:
  set `ANTHROPIC_API_KEY` instead.
- **Deleting files** in photo folders moves them to the desktop trash. Under WSL, files on
  a Windows drive cannot reach Windows' Recycle Bin, so the app leaves them for you to
  delete in Windows.
- Settings live in `~/.config/c1studio` and library data in `~/.local/share/c1studio`.

## Build

```powershell
cd app
pnpm install
pnpm tauri dev                          # live-reloading window
pnpm tauri build --debug --no-bundle    # target\debug\c1studio.exe
pnpm tauri build                        # the installer: target\release\bundle\nsis\*-setup.exe
```

The app opens a catalog given on the command line (`c1studio.exe C:\c1_catalogs\mine`),
then the one opened last. Library data lives in `%LOCALAPPDATA%\c1studio\<catalog id>\`.

The Microsoft Store package (MSIX, needs the Windows SDK) is made from the release exe;
the Store signs it, see [docs/CODE_SIGNING.md](docs/CODE_SIGNING.md):

```powershell
pnpm tauri build --no-bundle            # target\release\c1studio.exe
..\scripts\pack-msix.ps1                # target\msix\*.msix, unsigned, for Partner Center
..\scripts\pack-msix.ps1 -DevCert       # signed with a local test certificate, to install here
```

Installed from the Store, the app keeps its settings and libraries in the same
`%APPDATA%\c1studio` and `%LOCALAPPDATA%\c1studio` as the installer's, so the two share
them, and uninstalling it leaves them there. There is no *Photo sources* page; the Source
menu chooses what to offer.

On Linux (Ubuntu 22.04+, WSL included), install the build dependencies first, then build
the packages:

```sh
sudo apt install build-essential curl wget file pkg-config libssl-dev libwebkit2gtk-4.1-dev \
  libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev patchelf xdg-utils
cd app
pnpm install
pnpm tauri build --bundles deb,appimage   # target/release/bundle/{deb,appimage}/
```

Under WSL, keep the checkout on the Linux side (`~/…`), not on `/mnt/c`: building
through the drive mount is many times slower.

### The command line

```powershell
cargo build --release -p c1cat
$c1 = '.\target\release\c1cat.exe'
& $c1 sync                                     # first run indexes the whole catalog
& $c1 find --rating '>=4' --keyword street --limit 20
& $c1 count --year 2026 --unkeyworded
& $c1 facets --year 2026 --dims rating,camera,keyword_tree
& $c1 image --tier preview -o out --rating 5 --limit 5   # render previews to JPEG
& $c1 bench                                    # speed gate on 250k synthetic photos
```

The catalog is located from `--catalog`, then `C1_CATALOG`, then
`%APPDATA%\c1studio\config.json` (`{"catalog": "C:\\c1_catalogs\\mine\\mine.cocatalogdb"}`).

### Layout

```
crates/c1model/    canonical photo model + the PhotoSource contract + conformance checks
crates/source-c1/  Capture One catalog as a PhotoSource
crates/c1index/    the library: redb store + tantivy index, filters, facet counts, sync, change log
crates/c1image/    display-ready pixels: thumbnails, white-balanced JPEG-XL previews, raw-embedded JPEGs
crates/c1analysis/ what photos look like: colour, light, focus, duplicates, series
crates/c1geo/      places offline: a GeoNames gazetteer (tools/gazetteer builds it), typed coordinates
crates/c1ai/       photos described by a model: Claude, Gemini, or SigLIP 2 run on this computer
crates/c1projects/ projects: versions, their history, pools, books and their layout
crates/c1export/   what an export holds: pages in mm, built from a book, laid on sheets
crates/c1export-pdf/ a PDF of those sheets (krilla, parley)
crates/c1cat/      CLI over the library
app/               the desktop app: Tauri 2 (app/src-tauri) + Svelte 5 (app/src)
legacy/c1cat-py/   the original Python c1cat, kept as the oracle for differential tests
```

### Releasing

Bump `version` in `app/src-tauri/tauri.conf.json` and in `[workspace.package]` of
`Cargo.toml`, commit, then `git tag vX.Y.Z` and `git push origin vX.Y.Z`. The Release
workflow builds the installer and attaches it to a draft release; publish the draft on
GitHub. A tag that does not match the version fails the build.

### Test

```powershell
cargo test --workspace
cargo test -p source-c1 --test live -- --ignored   # against a real catalog, read-only
python tools/difftest/difftest.py                   # Rust vs the Python oracle in WSL, same catalog
```
