# Changelog

## Unreleased

### New

- **Projects: put photos in order.** A new *Projects* tab lays out a book, an exhibition or a photo story as a storyboard: chapters with a title and a note, slots in order, tiles from large down to the whole sequence on one screen. Drag photos in from the grid under it or from the project's pool, drag tiles to move them (a drop always goes between the two tiles nearest the pointer, shown by a thick bar with the tiles moved apart; several at once keep their order; the list scrolls at its edges), or hold a photo still on a tile's middle (or hold Alt) to stack it there as an alternate: the tile counts them (*1/3*), the counter opens a strip to choose one, `[` `]` switch in place, `s` stacks the picked slots and *Unstack* splits them again. Every drag has a key or a menu item too: Alt+← → move, *Move to position…*, *Move to chapter ▸*, Ctrl+X and Ctrl+V; Delete takes slots out of the sequence and `n` inserts the next unused photo. A *Missing photo* keeps room for a photo still to be found (drop a pool photo on it, or *Fill from pool…*, to fill it), and texts for words. Each change is one step for Ctrl+Z, and a screen reader hears each move (*Moved 12 → after 07*). *Add to project…* in the photo menu, and *Add its photos to a project…* in an album's, add photos from any tab. These are the app's own projects, not Capture One's, and nothing in them is written to the catalog (#147).
- **Versions of a project, each with its own pool.** *New version (copy of this one)* starts a variant to try another order. Photos added to one version's pool reach the other versions' pools too (*New photos go to: every version*, or this version only; *Add to project…* can pick versions each time), but never their sequences. Taking a photo out of the pools leaves it where a version's sequence still uses it, and says where; a note on a photo replaces another version's own note only once asked. A version can be kept out of these updates. The pool marks each photo *in sequence* or *alternate* and names the other versions that use it, and *unused only* shows the rest (#147).
- **A project's versions as a tree, their history, and changes brought from one to another.** *Versions* in the Projects bar shows each version under the one it was made from (*from “Version 1”, revision 12*), with its status, and the open version's history, newest first: every change with its label and time. *Restore* goes back to any revision without deleting anything (Ctrl+Z and Ctrl+Y go on from there), *Name…* names a revision to find it again (*named only*), a click looks at one read-only (Esc goes back), and *Branch from here…* makes a new version of the sequence as it was then. Setting a version to *For review* or *Final* names the revision it stands at. *New version with alternates…* makes a version in which other alternates are the photos shown, picked slot by slot. *Compare* shows the open version and another as two strips, marking what the other has added, removed, moved or changed, with the list of those changes: tick some and *Apply selected* brings them over as one step, which one Ctrl+Z takes back. The strips zoom as the sequence does, to a size of their own (the slider in their head, Ctrl+wheel, Ctrl+plus and minus, Ctrl+0 to fit), big tiles sharp from the preview; they scroll together, and Enter or a double-click opens a tile's photo in the viewer (`f` gives the comparison the whole window). A version can now be deleted (a project keeps one at least).
- **A project's version as a Capture One album, in its order.** *Export to Capture One album…* in the version menu puts the version's photos into a new album, another one or the one it went to last, and sorts the album by hand (*Sort: Manual*) in the version's order. The window shows the plan first: how many go in, which are left out and why (missing, in a trash, offline), and the album's photos that are not in the version, which stay after the others unless you choose to take them out (asked once more). Placeholders and texts are left out; a slot with alternates gives the photo shown; two variants of one image share one place in Capture One, and the window says so. *Also write captions* writes the slots' notes as captions. It is queued like any edit and written with *Write to Capture One…*; exporting again updates the order and the album's photos. Capture One 16.8 and 16.9 catalogs (checked on 16.9.1). `c1cat album order` and `album show --order` do the same from the command line.
- **A project's version as a book.** A book's tab lays a version out as a book of spreads, chapters opening with their titles, the pool still docked beside it (a project can have several books, each laying out the version it is told to). The strip under the spread shows them all, pinned and to-review ones marked. *Template* sets a page or the whole spread; a click picks a frame, a drag moves it or resizes it by a corner, snapping to the margins, the middle of a page and the other frames (pink lines) or a 5 mm grid, 15 mm at least; Alt and a drag onto another frame swaps the photos. Such a change pins the spread, which then stays as made whatever the sequence does, until *Reset to template*. A double-click crops a photo in its frame (the rest of it shown faint; drag to move, corners or the wheel to zoom, *Fill*, *Fit*, *Centre from C1*; Enter or a click outside keeps it, Esc does not), without pinning. Each photo's caption is a frame of its own with the photo's number, typed in place: Capture One's caption until changed, which the bar says, with *Restore from C1* and *Save to C1*. *Format…* sets the page size (20×25, 24×30, 30×30, 30×21, A4 or any), bleed and margins, after which the pinned spreads are marked to review (*Mark reviewed*); *Bleed and margins* shows their guides, and a photo too small for its frame shows its ppi. `[` `]` show another alternate in this book only. *Chapter start* in *Book settings* opens chapters with a *Title spread*, a *Title page* or none (*Continue*), and *First page* starts the book on the left or the right, each book its own; *Remove chapter page* (or Delete) on a chapter's title page takes it out of this book alone. A chapter with no title is called *Part N*. Every drag has keys: the arrows move the picked frame 1 mm (Shift 5 mm), Ctrl+arrows resize it, Alt+← → swap it with its neighbour; ← → and Page Up/Down go between spreads. The book has its own Ctrl+Z and Ctrl+Y. A drag draws on the screen alone and is saved once, when it ends; a book of 1,000 slots opens in about a tenth of a second.
- **A book follows its story, with changes of its own.** A book follows the version's sequence (its story) live and keeps its own changes on top, from a page's right-click menu: *Insert blank page* or *text page* before or after, *Break here* (the next page starts a new spread), *Leave out of this book*, *Delete page*. Each is anchored to the story's slots, so it stays in place as the sequence changes, and moves next to the nearest slot left when its slot leaves the sequence. *N changes vs story ▾* lists them, with *Apply to story* (a slot moved or left out becomes the sequence's, for every book) and *Follow story* (dropped). Blank pages and pauses are no longer part of a sequence: those put in one before moved into the version's books, at the same places, the first time this build opened the projects (one undoable step, *Layout moved to editions*); a book keeps the chapter pages it showed (*Title + photo* or *Title only* on new spreads became *Title spread*, running on *Title page*, *None* became *Continue*).
- **The story and its books as tabs, with the story under each book.** Under the Projects bar, *Story* and a tab per book of the version (*Book: Zine*, *Book: Hardcover*), each counting its changes against the story, replace the *Sequence* / *Spreads* switch and the *Book ▾* picker; *+ Book* makes one, and a book tab's right-click menu duplicates (with its changes), renames, points it at another version or deletes it. Books of other versions are one click away (*N in other versions ▾*). A book's tab docks a **story strip** under its spreads: the story in the book's order, chapter by chapter, marking what the book does of its own (↔ moved, struck through when left out, its own pages and breaks, missing photos dashed). A drag there changes the story, so every book follows; with Alt it changes this book only, and the words by the pointer say which. Ctrl+← → move in the story, Ctrl+Shift+← → in this book; a tile dropped on the pool leaves the story (with Alt, this book); a pool photo dropped between tiles joins the story, or fills a missing photo; Delete leaves tiles out of this book; the tile menu has *Leave out of* / *Restore in this book*, *Follow story order*, *Apply order to story*, *Insert blank* / *text page after*, *Break after*, *Fill from pool…*, *Next alternate* and *Remove from story*, each marked *story* or *this book*. Picking a tile shows its page; clicking a photo on a spread picks its tile. Ctrl+Z in a book's tab undoes the last change made there, the story's or the book's. The book bar's *N left out ▾* restores slots left out (one, or all), and *Book settings ▾* holds *First page*, *Chapter start* and the new **Pairs**: *Facing pages* or *One photo per spread* (each photo on a right page, the left one blank), per book. The Story tab's own *Pairs* view is gone: pages pair in a book.
- **More room to work.** Ctrl+B (or *Sidebar* in the top bar) hides the sidebar in every tab. In *Projects*, Ctrl+J (or *Photo strip*, or the ⌄ on the splitter) hides the grid under the sequence, leaving a thin bar that brings it back at its height or opens it by a drag up; Ctrl+Alt+B (or ») folds the pool to a narrow rail with its count; and `f` (*Focus*) hides all three at once until `f` or Esc. Ctrl+wheel over the sequence, Ctrl+plus and Ctrl+minus size its tiles, up to one tile as big as the board, sharp from the preview; Ctrl+0 fits them to the board (#147).

## 0.12.0 — 2026-11-28

### New

- **C1 Studio is on its way to the Microsoft Store.** Installed from there, the app is signed by Microsoft (no *unknown publisher* warning) and the Store keeps it up to date. It shares its settings and libraries with the installer's, so either can be used. The installer on GitHub stays, still unsigned for now (#133).
- **Best of the photos you picked.** With two photos or more picked in the grid, `b` (or *Best of…*, or *Best of N…* in the right-click menu) chooses among exactly those, as one group: they need not be a burst, nor measured yet (a photo not measured is measured on the way). Keep, the rest, Ctrl+Z, *Look* and *Ask AI* work as for a series; *Picked* beside *Series* and *Duplicates* goes back to them. Keeping from the photos picked is not remembered as the pick of the series they are in. Up to 200 photos (#127).
- **Composition decides first.** *Best of…* now measures how each photo is framed, from its pixels and with no model: where the subject sits (on a third, in the middle; balanced when it fills the frame), whether the edge of the frame cuts it, busy edges, a tilted horizon. Where the frames of a group are framed differently, that orders them, with the local model's view of composition weighed in once it has looked; your rating still comes first and a blurry frame last, and sharpness, clipping and edits decide between frames composed alike. The caption gives each photo's composition (its parts in the tooltip) and names what tells them apart (*subject cut off*, *tilted horizon*, *best composition*); a second bar in the strip shows it. Measured once per render, with the rest of what the Look tab measures; a photo measured before this is framed when *Best of…* first shows it, in a fraction of a second (#127).
- **Several photos suggested to keep.** *Keep: 1 · 2 · 3 · Auto* in the *Best of…* bar (and *Settings › Culling › Suggest keeping*) marks the photos to keep when a group is shown. *Auto*, the default, adds to the best up to two more that are as good and are other pictures (framed otherwise, another moment), never a blurry one or one rated lower, so a burst of copies still keeps one. `g` goes back to the suggestion; `k` marks or unmarks as before. *2* and *3* never mark the whole of a group: one photo at least is left to go (#127).
- **Capture One 16.9 catalogs** are read and written. 16.9 upgrades a catalog when it opens it (schema 160906: a table of faces, and new columns for skin retouching); the app showed such a catalog as an untested version, with writing off (#128).

### Fixed

- **Flat previews of photos with Clarity or Structure,** black and white most of all: blacks lifted, highlights dull and texture soft beside Capture One's own export. Capture One applies both at full size, where its thumbnail, which the preview takes its colours from, hardly shows them. The preview now adds them itself from the photo's settings. On seven exports from Capture One the preview's local contrast came to within about one level of the export's (out of 255), where it was 2–4 short; the two photos with the strongest Structure were the flattest before. Black-and-white photos take half the strength, as Capture One's own black-and-white exports show (21 exports in all), and a straightened photo gets no bright band along the edge of its crop. How it works: [docs/PREVIEW-COLOURS.md](docs/PREVIEW-COLOURS.md) (#126).

### Install

Run `C1.Studio_0.12.0_x64-setup.exe`. It installs over 0.11.x for the current user and keeps your settings and your library: the search index is not rebuilt and the catalog is not read again. Photos are framed for *Best of…* the first time it shows them. On Linux, install the `.deb` or run the `.AppImage`.

## 0.11.0 — 2026-11-22

### New

- **Choose the best of a burst.** *Best of…* in the header (or `b`) goes through the series and duplicate groups among the photos shown, one group at a time: its photos side by side with the comparison's zoom, all of them in a strip below, and one suggested (a higher rating first, then the sharpest, less for clipped tones, a little more for a frame already edited). Enter keeps the active photo, and any marked with `k`, and moves the rest of the group to the trash, then shows the next group; ↑ ↓ move between groups without picking. *The rest* in the bar, and *Settings › Culling*, choose what happens to the others instead (hide, a rating, a colour tag, nothing) and whether the photos kept get a rating or a tag. Each pick is one step for Ctrl+Z. Picking again from a group replaces the earlier pick, and it opens at the first group not picked from yet. A photo you keep stands for its group when *Stack* is on, in place of the sharpest. Where trashing an image takes all its variants (Capture One), a variant of a photo you keep is left alone. The Analysis tab's *Alike* list opens it too (*Choose the best of each…*) (#122).
- **Composition, moment and mood in the suggestion.** In *Best of…*, *Look* (`r`) has the local model (SigLIP 2, from *Settings › AI*, run on this computer) look at the group's photos; *Look at all* (Shift+R) does every group in the background, and can be stopped. Each photo is held against pairs of sentences (well composed or badly, the right moment or the wrong one, a strong mood or a dull one, sharp or blurry), and where the frames of a group differ by it, that counts for half the suggestion beside sharpness; the caption gives the four scores, and names one (*best moment*) where the best frame clearly stands out on it: they are rough scores, so otherwise it says *best picture*. It tells frames apart, it is no rating: a group whose frames it scores alike is still decided by sharpness. Under half a second per photo without a graphics card, and kept, so a photo is looked at once. *Look at all* looks at the thumbnails and previews there are and makes none; the bar counts the photos it could not look at, and says when a group is still decided by sharpness because of one (#123).
- **Ask AI which frame to keep.** In *Best of…*, *Ask AI* (`a`) shows the group's frames together to Claude or Gemini (whichever *Settings › AI* has chosen) and asks which to keep: it puts them in order and says in a few words what sets each apart (*eyes closed*, *hand hides the face*, *best gesture, slightly soft*), with a line on how clear the choice is. Its order becomes the suggestion; Enter still keeps the photo you choose. The frames are sent to Anthropic or Google: Claude gets each as its own image at 1024 px, Gemini one numbered sheet; at most 16 frames go, of a bigger group the best so far. *Ask about all…* (Shift+A) first says how many calls and photos that is, that they leave the computer, and what it costs with an API key (under 1 cent a frame on Opus at effort *low*), then runs in the background, several groups at a time, until done or stopped; a group that gets no answer is counted and passed over. Answers are kept and hold for the photos the model saw: a narrower filter or a frame trashed since does not ask again, a photo it never saw does. Every call counts in the AI tab's totals (#124).
- **Keywords from a model on your own computer.** *Settings › AI › Access › Local model* downloads SigLIP 2 once (about 1.5 GB) and runs it with no account, no cost and no photo leaving the machine: about a quarter of a second per photo without a graphics card. Keywords only: captions, ratings, new keywords and Locate still take Claude or Gemini (#119).
- **The local model learns from the photos you keyworded.** *Settings › AI › Your keywords › Learn from the rest* has it look once at every keyworded photo (about four a second, in the background; it can be stopped and resumed). A photo is then offered the keywords of the keyworded photos most like it, which is how the model comes to know your names, places and private words. On 1,200 hand-keyworded photos of one catalog, about six such suggestions in ten were right and over half of the keywords given by hand were found; scoring each keyword's name against the photo, the only way before, got fewer than one in ten right. That way stays for keywords few photos have yet, from 3 % up. The review shows which way each suggestion came (#125).
- **The C1 Studio artwork** heads the dialog shown while a library opens (#116).
- **Several keywords at once.** In the details panel's keyword field, end a keyword with `;` (or Tab) and it waits as a chip; Enter adds them all to the selected photos as one edit, and one Ctrl+Z takes them back. Pasting a list, one per line or split by `;`, makes the chips. A keyword's right-click menu in the sidebar adds it to the selected photos. Ctrl+K opens the details panel when it is closed, instead of doing nothing (#108).
- **Keywords by use.** Right-click the sidebar's *Keywords* heading to sort the tree by most used, or to hide keywords used fewer than 2, 5 or 10 times in the catalog. A row under the tree counts the hidden ones and shows them again; finding a keyword still finds them, and picked keywords always show (#109).
- **Find an album, folder or place.** Albums, Folders and Location get a find box like Keywords' once they hold more than 15 entries: typing narrows the tree to the matches, with their groups opened. Camera and Lens show *Show all N* below their ten most common, with a find box for long lists; a value picked further down always shows. Ctrl+F goes to the search box (#110).
- **One name per lens.** *Fujifilm Fujinon XF23mmF2 R WR* and *XF23mmF2 R WR* are one Lens entry; a compact's built-in lens is *X100VI built-in* or *GR IV built-in*, whether the file gives a focal length or the camera's name; *-- mm f/--* counts as no lens. The details panel's tooltip gives the file's own name. A filter or `lens:` search by a Fujifilm lens's old name (with the maker, or just `lens:fujinon`) or by *50 mm f/--* still works; one saved with a built-in lens's old name (*23 mm f/2*, *Ricoh GR IV*) finds nothing now: pick the lens again. The library's index is rebuilt once on the first start (#111).
- **Stars and colour tags on the tiles,** so culling needs no trip to the details panel. *★* next to the tile size turns them off and on (#113).
- **Every edit says what it did,** in the footer, with an *Undo* button (and *Redo* after an undo): *★★★★ on 1,240 photos*, *“people › family” added to 3 photos*. A rating, colour, Delete or Ctrl+Delete key that would reach more than 500 photos asks first (#114).
- **More in the photo menu.** Right-click photos to rate them, tag them in any of the seven colours, add keywords, add them to an album found by typing (no drag needed), take them out of the album shown, hide, compare, copy, paste or move them to the trash; each item names its key, and like its key asks first when it would reach more than 500 photos (#115).
- **The keys, in the app.** `?` or F1 lists every key, by where it works. Ctrl+I inverts the pick within the result, Ctrl+Shift+A goes back to the focused photo alone, and the viewer's hint names the rating and tag keys (#112).

### Fixed

- **A burst gone from the grid under *Stack*** once its sharpest photo was moved to the trash, until the next sync. The sharpest of the others stands for it at once now (#122).
- **Writing an edit on every photo of a large catalog** (the author on all 105,000 photos of the fuji catalog) no longer hangs on *Write to Capture One*. Matching each queued edit to the write plan compared it with every other one, billions of comparisons, before anything was written; it now looks them up by photo and takes a moment (#121).
- **Colour photos under *black & white*.** A muted colour photo (an overcast street, a night scene, a grey waterfall with one small red jacket) has as little colour on average as a black and white one, and that average was all the class looked at. Now the whole photo must also keep one tint: in the fuji catalog about 9,500 colour photos leave *black & white*, and every photo Capture One renders black and white, toned ones included, stays. *…and below tint spread* in Settings › Analysis moves the line. Every photo is measured again once, in the background (#118).
- **Flat, hazy previews** of some Capture One photos: shadows too light, highlights too dark, colours washed out. The preview takes its colours from Capture One's thumbnail, pixel by pixel, and where the thumbnail has lens or perspective corrections the preview lacks, pixels from slightly different spots were paired, which flattens the colours. The two are lined up first now. On seven exports from Capture One the colour error fell from 11.3 to 7.6 out of 255 (median), and three are now closer to Capture One's own export than its thumbnail is. How it works: [docs/PREVIEW-COLOURS.md](docs/PREVIEW-COLOURS.md) (#117).
- **"Sync failed: the catalog kept changing while it was copied"** when no one was changing it. A rollback journal that SQLite left next to the catalog with its header zeroed (a transaction ended, the file kept) was taken for a write under way, so every read of the catalog, and every write to it, was refused until something deleted the file. Only a journal that holds a transaction counts now, and when that is what holds a read up, the message says so (#107).
- **Settings out of view** on a narrower window. The header's right end (Hidden, Timeline, Details, Settings) now always stays in view: the search box and the count give way first, then the room kept for Copy and Compare, then the view's tools are cut off at their end (#107).

### Install

Run `C1.Studio_0.11.0_x64-setup.exe`. It installs over 0.10.x for the current user and keeps your settings and your library. The first time the library opens, the search index is rebuilt once, for the new lens names, and every photo is measured again once, in the background, for *black & white*. On Linux, install the `.deb` or run the `.AppImage`.

## 0.10.0 — 2026-11-16

### New

- **Or across sections:** Shift+click Kraków, then *black & white*, for the photos taken in Kraków or black & white; the rest of the filter still narrows both. The filter bar brackets them (*either … or …*); click its *and* / *or* to add a pill or take it out. The `?` beside the search box now says how filters work, and [FEATURES](docs/FEATURES.md#filters-only-add-leave-out-or) has a clip (#105).
- **Search by camera, lens, exposure, file and shape:** tokens in the search box (`camera:` `make:` `lens:` `iso:` `f:` `focal:` `shutter:` `format:` `size:` `mp:` `width:` `height:` `orient:`), with ranges such as `iso:>1600`, `f:<=2.8` or `size:>30mb`; `-format:` and `-orient:` leave out. Enter makes them filters; a token that cannot be read is outlined in red and says why; `?` lists them all. The sidebar gains Lens, Format and Orientation, the details panel links the lens and format, and *As shown* gives the size after turning and cropping. `c1cat` takes `--make`, `--shutter`, `--size-mb`, `--megapixels` and `--orientation` (#104).
- **Show on map:** right-click photos in the grid or the strip and choose *Show on map*: the Map tab opens on where they are, by GPS or, for photos with only a place name, at the place's level. Photos with neither are counted in the menu (#100).
- **AI Locate says why:** when the model places a photo nowhere, or only in part, it says what kept it from doing so; the review card, the AI tab's log and events.log show the reason with its clues and landmark. A locate card's *Show on map* opens the map on the guess, or on the place it names. Positions accepted from AI Locate as approximate are drawn as violet pins (*Settings › Map* can hide them). Photos located before are offered again, as the prompt changed (#101).
- **Linux and WSL:** C1 Studio builds and runs on Ubuntu 22.04 or newer, and under WSL 2 through WSLg. Releases add a `.deb` and an `.AppImage`. Under WSL a catalog on Windows opens from its drive mount, originals are found through `/mnt/<drive>`, and writes wait while Capture One runs on Windows. On other Linux machines `~/.config/c1studio/volumes.json` says where each Windows volume is. API keys go to the desktop keyring (#103).

### Changed

- **One click, one meaning in the sidebar.** A click on a value shows only it in its section; Ctrl+click adds it beside the others, Alt+click leaves it out (red, struck through). A picked value is in bold. Albums, places and keywords have the same in their right-click menu. Before, a click added to some sections, replaced in others and cycled in → out → off in the rest (#105).
- **The filter bar reads as a sentence.** One pill per section, in the sidebar's order, with *and* between them: *Camera: X-T5 or X100VI except GFX*, *Place: Poland except Kraków*, *Keyword: Food and Kraków*. Click a value in it to leave it out, or show it again (#105).
- **Keywords and albums: all or any.** Several keywords or albums ask for every one, as before; *Photos with all / any of these* above the tree, or the *and* in the filter bar, switches to any one. This replaces the global *Match all / any*, which covered only some sections (#105).
- **Several places** can be picked, and places left out: *Poland except Kraków*, *not Poland, but Kraków*. A city's *(no location)* is a place like the others (#102).

### Install

Run `C1.Studio_0.10.0_x64-setup.exe`. It installs over 0.9.x for the current user and keeps your settings and your library. The first time the library opens, the catalog is read again and the search index is rebuilt once, for the new camera, file and shape fields: a few seconds on a 100,000-photo catalog. On Linux, install the `.deb` or run the `.AppImage`.

## 0.9.0 — 2026-11-12

### New

- **AI Locate: where a photo was taken.** The AI tab's **Describe | Locate** switch runs a search for the place alone. The model gives it level by level with how likely each is, a position with how far off it may be, what it rests on (a landmark, the scene, the catalog, the region), the landmark recognised and its clues. Clues from the catalog go with each photo: its place as written, the nearest photos with GPS before and after and the line between them, places on photos around it, its trip and home. A point the photographer could not have reached in time is capped at 50%. Only photos with no position of their own, or only a ≈ one, are located, and real GPS is never overwritten. A landmark at least 90% likely and within 0.5 km starts ticked as the photo's own position; *Settings › AI* holds both thresholds. Places found are kept apart from descriptions (#93).
- **Scenes located together:** photos taken one after another at one place (at most 10 minutes apart, an hour in all, same trip) go to the model on one numbered sheet and come back as one card. *Accept N* places them all, and each keeps any name and position of its own. *Settings › AI* holds the gap, the span and how many photos are sent (#95).
- **AI guesses on the map:** *AI guesses* shows a purple pin per photo or scene, with a circle as wide as the guess may be off, shaded by how likely it is. Click a pin for its card (Accept, Reject, Show photo), or drag it to where the photo was taken: a dragged pin is taken as the photo's own position. Names come in the catalog's own script (#96, #97).
- **Photos without a Capture One preview:** the viewer shows the original when its drive can be reached (a raw's embedded JPEG, without your edits) instead of a stretched thumbnail, and says which image it shows. The footer counts them, with **Select** to pick them so Capture One can make their previews (#94).

### Fixed

- **An AI guess accepted as ≈ vanished from the map:** it was drawn like a position taken from a place's name, so it was hidden when zoomed in past its place's level and when *places by name* was off. It is now drawn where the guess put it, at every zoom, and stays ≈. Guesses accepted before this fix are recognised when the library opens (#98).
- **Place photos from their neighbours** forgot its choices: what is ticked and the minutes are now kept for next time (#98).
- **A dialog closed while editing a field** when the mouse button was released outside it, for example after selecting a field's text by dragging. A dialog now closes only on a click that starts and ends outside it (#98).
- **The Neighbours dialog jumped while a minutes box was retyped:** emptying it hid the counts, the dialog shrank and moved, and the next click could land outside it and close it. The dialog now stays at the top, and the last counts stay, dimmed, until the number is valid again (#98).

### Install

Run `C1.Studio_0.9.0_x64-setup.exe`. It installs over 0.8.x for the current user and keeps your settings and your library: the search index is not rebuilt and the catalog is not read again. AI suggestions are moved to a new format the first time the library opens, so a 0.8.x build opened afterwards does not see suggestions made before.

## 0.8.0 — 2026-11-06

### New

- **Compare 2 to 4 photos:** with photos picked, `c` or *⧉ Compare* shows them side by side. The wheel zooms about the pointer, dragging moves, `z` or a double-click goes to 1:1 of the preview, and *Zoom together* (`l`) keeps them in step. Ratings, colour tags, `h` and Delete go to the active photo (Tab or ← → to choose; in an album, Delete takes it out of the album and Ctrl+Delete moves it to the trash). With two photos: **Split** (`w`), **Overlay** (`o`), **Difference** (`d`) and **Blink** (`b`), each shown once both previews have loaded (#89).
- **A composition grid in the viewer:** `g` lays thirds, the golden ratio, quarters, diagonals, golden triangles or the Fibonacci spiral over the photo, Shift+G goes back, and `o` turns the triangles and the spiral. The grid stays for the next photos and sessions (#90).
- **Variants:** a number at the top left of a tile says how many variants its image has in Capture One. The header's **Variants** button shows one tile per image (of its variants that match, the lowest-numbered; with Stack on, the one stacking kept). Click the number, press `v` or use *show all* in the details panel to see all of an image's variants; Esc goes back (#91).
- **Opening a library can be stopped:** the start-up dialog says which part it is on, shows a repair with a percentage, and has **Abort** (or Esc), with *Try again* and *Open…* after. The event log says how long opening took and which parts were slow (#86).
- **Backups:** *Delete…* for one backup, and *Open folder* to see them in the file manager (#87).

### Fixed

- **Enter opened the photo last clicked**, not the one the arrows had moved to, when a clicked tile kept the keyboard focus. Enter and Space no longer act on a tile behind an open dialog (#88).

### Install

Run `C1.Studio_0.8.0_x64-setup.exe`. It installs over 0.7.x for the current user and keeps your settings and your library: the search index is not rebuilt and the catalog is not read again.

## 0.7.0 — 2026-10-24

### New

- **The selection stays through a filter:** a new filter (a sidebar pick, a chip, the search, the sort, Clear filters) keeps the picked photos it still shows, and the focus stays on the focused one or moves to the first of them, scrolled to the middle. With several picked, the footer says how many are outside the filter, with **Show them** (#81).
- **A filter follows an edit that empties it:** when an edit leaves the filter with no photos (say, Kraków photos given Warszawa as their city), the filter takes the values the photos have now (the place, the rating, the colour, the country, a keyword just added, the album they were put into), keeps them picked and offers Back. Work lists (no keywords, no place, not in an album, "not" picks, the search, History, the trash) and Match any are never followed: emptying those is the point (#81).
- **Back and Forward** through filters, with their picks: ‹ › in the header, or Alt+← and Alt+→, up to 50 steps (#81).
- **Photos around a photo:** *Around* under *Captured* in the details panel shows the photo's **shoot** (the photos taken one after another around it, no more than 30 minutes apart; *Settings › Map & places*), ±15 min, ±1 h, ±3 h or its **day**. The photo stays picked and Back returns; Shift+click picks those photos among the ones shown instead. `t` shows the focused photo's shoot, Shift+T picks it. The Dates chip shows times for a span shorter than whole days (#82).
- **Correct AI suggestions before accepting them:** each place level on a card is a box to write another name in, offering the catalog's own names (those under the levels above first); a name picked fills the levels above from the catalog, and the country code follows the country. **+ keyword** adds keywords the model missed, and a click on the stars gives another rating (#83).
- **AI › Reviewed:** every suggestion accepted or rejected is kept, with what you changed (a place renamed, keywords added or taken off, a caption rewritten, the rating changed), filtered by Corrected, Rejected or Accepted as suggested, until you remove it (#83).
- **Lessons for the prompt:** **Refine the prompt** (under *Reviewed*) sends the corrections (text only, no photos) to Claude, which proposes up to 15 lessons, such as writing region names the way the catalog does. You edit them and keep them, or not; they are added to the prompt (and can be edited in *Settings › AI › Prompt*), and photos already described still count as described (#83).

### Fixed

- **Albums made or moved in C1 Studio did not show in Capture One:** a group made here, or an album moved into one, looked empty there, because its albums were numbered before their group and Capture One leaves those out. New and moved albums are numbered as Capture One numbers them, and the next write of any kind repairs the ones earlier builds wrote (#84).

### Install

Run `C1.Studio_0.7.0_x64-setup.exe`. It installs over 0.6.x for the current user and keeps your settings and your library: the search index is not rebuilt. To repair albums hidden by an earlier build, make any edit and write it with Capture One closed.

## 0.6.0 — 2026-10-23

### New

- **Describe photos with AI:** the **AI** tab sends the picked photos to a vision model and shows what it suggests: a caption (English, Polish or both), a headline, the subject, keywords chosen from the catalog's own (and at most three new ones), a rating, quality and composition, and the place level by level (country, region, city, location, a position), each with how likely it is. What a photo already has goes along as context. Each photo gets a card to review: tick what to take, then **Accept** or **Reject**, or accept every card above a confidence at once. Accepted suggestions are edits in the queue like any other, marked *AI* in the history and undone with Ctrl+Z; a caption, rating or place the photo already has is replaced only when ticked. The estimate before a run says how many photos and calls it takes, and what it costs on the API. Photos are sent only when you start a run (#68, #73).
- **Three ways to reach a model** (*Settings › AI › Access*): Claude with an Anthropic API key, billed per token (the key is kept in the Windows Credential Manager); Claude on your Claude plan, through Claude Code; or **Gemini through agy**, the Antigravity CLI, on your Google account's quota. Gemini can take **contact sheets**: up to 36 numbered photos in one call, which takes far fewer calls for a first pass over many photos (#68, #74).
- **The photo sent** (*Settings › AI › Photo sent*): Capture One's own thumbnail, its render of your edits (the default), or the larger preview, whose colours the app matches and which can be off (#74).
- **See what a run is doing:** the run line names the sheet (or photo) at work, its step (making its image, waiting for the answer, trying again) and how long it has taken; the bar counts sheets. **Details** shows each call at work with its photos and, for a sheet, **Show sheet**, the image as sent; and a log of the run, which stays after it ends, so a failure can be read later. The footer shows the sheet too (#77).
- **Keywords offered** (*Settings › AI*): the keyword tree with a box each, to leave keywords out of what the model may choose, with all below them. Keywords named only with numbers (01, 02, 2023) are left out by default; one box brings them back. A keyword left out is not suggested as new either (#78).
- **History:** a **History** tab with the catalog over time: photos imported per day and the change log's days. Drag across it to compare two dates: photos changed, added and removed, per field, keywords gained and lost, albums. Every number shows its photos in the grid. The change log now also keeps what a change replaced. *Settings › History* turns the tab off for a catalog (#67).
- **No location:** *Places › No location* shows the photos with nothing in the Location field (and click again, those with one), also per city. With a city known, the Location field offers only that city's locations (#69).
- **Map and grid in sync:** a single photo's pin picks the photo in the grid and scrolls to it; with *sync grid and map* on, the map centres on the photo picked in the grid. **Google plus codes** are taken wherever GPS is typed (full codes, short ones near the photo or the map's middle, or short code + town), and the details panel shows a photo's plus code (#69).

### Changed

- **Neighbours… is one dialog:** the *Fill missing* and *Refine* tabs are gone. **Position** gives photos with no position, or only their place's (≈), one from the GPS photos taken around them (30 minutes by default): between two, or at the nearest within half the window, but not between two taken from a plane, and only if it lies in the photo's own place, which *Fill missing* did not check. A ≈ position now moves like a missing one, no longer only to GPS taken within 2 minutes. **Place** gives photos with no place, or no location, the place of a neighbour that says the same and more (15 minutes). It now looks past neighbours that only repeat the photo's place, so a city's photos get the location of a photo taken at a named spot nearby, not just the one next to it. Both sides must agree: a neighbour somewhere else, on either side, gives nothing.
- **Each kind of source names itself:** dialogs, the footer and messages say *catalog* and *Capture One* for a catalog, *library* and *the photo folders* for folders, and no longer mention Capture One where it does not apply. While a photo folders source starts, the start-up dialog shows its scan ("Scanning folders 12,345") (#70, #71).
- **Photo folders do less work:** a rating or caption change no longer rebuilds the folder and keyword trees, a scan reads each file's size and time once, and thumbnails are kept across restarts (#70).

### Fixed

- **"Capture One: open" in the footer** after the first read of a catalog, while the app made thumbnails or measured photos: its own reads of the catalog counted as another program holding it, and a write in that time was refused. Only other programs count now (#76, closes #72).
- **Offline photos** were not dimmed after a restart in which the scan found nothing new. They are dimmed straight away now (#71).
- **Errors in the footer** clear after 10 seconds or a click, instead of staying until the next edit (#69).

### Install

Run `C1.Studio_0.6.0_x64-setup.exe`. It installs over 0.5.x for the current user and keeps your settings and your library: the search index is not rebuilt. Describing photos needs one of: an Anthropic API key, Claude Code signed in with a Claude plan, or agy signed in with a Google account (*Settings › AI* says which is ready).

## 0.5.0 — 2026-10-21

### New

- **Trash:** **Delete** moves the picked photos (or the one in the viewer) to C1 Studio's trash, out of every view and count; Ctrl+Z brings them back. In an album, Delete still takes photos out of the album and **Ctrl+Delete** trashes them. **Trash** at the bottom of the sidebar shows them, with **Restore**, **Delete for good…** and **Empty trash…**. Emptying sends a photo folder's files (and their own `.xmp` sidecars) to the Windows Recycle Bin; in a Capture One catalog it marks the images deleted, so they show in Capture One's own Trash, after a backup and with Capture One closed. Nothing reaches the source before the trash is emptied (#64).

### Fixed

- **Editing in the full-screen viewer:** after ← or →, the first rating, colour or keyword went to the photo just left, so stars took two presses and keywords seemed not to be added. Edits now land on the photo shown (several picked photos stay picked). ← → and Escape typed in a field of the details panel stay in the field instead of changing photo or closing the viewer, keys no longer reach the viewer behind an open dialog, quick arrow presses are no longer lost, and the viewer's bar shows a rating or keyword as soon as it is set (#65).

### Install

Run `C1.Studio_0.5.0_x64-setup.exe`. It installs over 0.4.x for the current user and keeps your settings and your library: the search index is not rebuilt.

## 0.4.0 — 2026-10-19

### New

- **Photo folders:** open plain folders of JPEG, PNG, TIFF and raw files as a source, the same way as a Capture One catalog (**Source > New photo folders…**). EXIF, XMP and IPTC are read; your edits are kept in C1 Studio's own store and written to the files only if XMP export is on. A photo keeps its id and edits when its file is moved or renamed. A drive that is not connected marks its photos offline instead of losing them; **Rescan** looks at the folders again. Thumbnails and previews go to a central folder (with a size limit), a `.c1studio` folder under each root (they travel with an external drive), a `.previews` folder beside each photo, or a pattern of your own. `c1cat` opens folders too (`--source`, `rescan`, `folders …`) (#14, #44).
- **Choose the kinds of source:** the installer has a *Photo sources* page: Capture One catalogs, photo folders, or both. The source menu then offers only those; **Kinds of source…** at its bottom changes it later. A silent install takes `/KINDS=capture-one,folders` (#62).
- **Refine places from neighbours:** **Neighbours…** on the map has a **Fill missing | Refine** switch. Refine gives a photo placed only roughly its neighbour's more specific place (Kraków → Kraków › Stare Miasto, within 15 minutes), and moves a ≈ position to the GPS of a photo taken within 2 minutes, if it lies in the photo's own place. The dialog shows the counts and every from → to first; Ctrl+Z undoes it (#61).

### Fixed

- **GPS edits that could not be written:** moving some photos on the map queued an edit listed under *Cannot be written*, because a camera position read back from the edit queue one digit off. Positions now read back exactly. An edit already queued that way stays blocked: *Drop these* and move the photo again (#56).

### Install

Run `C1.Studio_0.4.0_x64-setup.exe`. It installs over 0.3.x for the current user and keeps your settings, and asks which kinds of photo source to offer. On first start the search index is rebuilt once. Edits, trips, places and hidden photos are kept.

## 0.3.0 — 2026-10-18

### New

- **Hidden photos:** press **h**, or **Hide** in the details panel, to keep photos (sensitive, private) out of every view: the grid, the map, the timeline, trips, the analysis and every count. **Hidden** in the header shows them again, dimmed and labelled on their tiles, and **h** or **Unhide** brings them back for good; undo works. The mark is C1 Studio's own: nothing is written to Capture One, and it survives a rebuilt library. It is not encryption: the photos stay in the catalog and in the thumbnail cache (#51).
- **Analysis settings:** Settings > Analysis sets when a photo counts as a colour, as dark, bright, clipped or low contrast, as soft or blurry, as square or panorama. The numbers beside each group show how many photos each class would get; Apply sorts the measured photos again without measuring them. Kept per library (#29).
- **Colour by patch:** a colour can count when it *covers* a share of the photo (now measured per pixel, so a small vivid area is no longer swallowed by its neighbours) or when the photo *has a vivid patch* of it (a red coat on a grey street). A grey photo with a vivid patch is no longer black & white (#29).
- **Why a photo is red, dark or soft:** the details panel's Look section names the palette's colours, marks black, white and grey as not counting, and under each class gives the measure and the line: "red 19% · counts from 16.7%", "brightness 31% (dark below 20%, bright above 55%)", "detail 1,240 (soft below 700, blurry below 300)" (#30).
- **Charts that explain themselves:** each Analysis card says what it measures, each bar gives its rule, and a note says how picks combine. Light is split into *Brightness* and *Light problems*. Main colour and Light problems have an any/all switch: "all" asks for photos that are red **and** blue (#31).
- **Analysis tabs:** *Look* holds the charts and a **Stack bursts & duplicates** toggle (also in the header) that shows one photo per group, its sharpest; with a filter on, a frame is hidden only when the sharpest frame of its group matches too, so no burst disappears. *Alike* holds duplicates and series in one sortable list, with sliders for what counts as a duplicate or a series.
- **Sorting:** a *Sort by* box (Date taken, Rating, Colour label, Imported, File name, Sharpness, Brightness, Best match) and a direction button that says what it does ("Newest first", "Lowest first", "Z to A"). **Best match** ranks photos by how well they fit the colours, light and focus you picked; it is offered only while such a filter is picked. Photos not measured yet come last.
- **Splitter:** drag the line between the map (or the charts) and the photo strip to resize it; arrow keys move it, double-click resets.

### Improved

- **Settings:** a wider dialog with categories (Sidebar, Map & places, Analysis).
- **Start-up dialog:** while a catalog opens, a dialog shows the step and the time so far, instead of an empty window; the window is no longer blocked while the library opens.
- **Header:** the map's own tools (grid follows map, GPX…, Neighbours…) are in a row above the map, and on a narrow window the search box shrinks first, so the view buttons are never squeezed.
- **Library open in another window:** the window says so and has a **Try again** button, instead of staying stuck after the other window is closed.

### Install

Run `C1.Studio_0.3.0_x64-setup.exe`. It installs over 0.2.x for the current user and keeps your settings. On first start the search index is rebuilt and every photo is measured once more in the background (about 4 minutes per 100,000 photos) to know its colour patches.

## 0.2.0 — 2026-10-15

### New

- **Trips:** trips are found from capture times and places and listed in a sidebar section, with a timeline strip and route replay on the map. Your edits to a trip (renames, dismissed spans) are kept (#16).
- **Places by name, offline:** photos without GPS are placed on the map from their location names, using a bundled GeoNames gazetteer. A tray lists photos that are not on the map, and places can be set from neighbours' positions (#17, #18).
- **Settings:** reorder and hide sidebar sections, a Main colour filter, an offline map option (#15).
- **Analysis:** photos in a strip under each chart, and every group shows an exact total (#43).
- **Feature page:** [docs/FEATURES.md](docs/FEATURES.md) has a recorded clip per feature; the clips are recorded by scripts in `tools/record` and are refreshed for this release (#20).

### Improved

- **Batch editing:** a fixed "Edit N photos" block in the details panel, one selection read, feedback after each edit (#41).
- **Edits and undo:** the grid and the details panel stay where they are through edits and undo (#38).
- **Map:** found places are centred, the view wraps across 180°, the trip view is kept, and following the grid is immediate (#39); room for the find box, the tray and the pins (#42); answers that arrive after the map pane closed are dropped (#19).
- **Analysis counts:** whole groups are counted, things that are no group are dropped, empty charts say so (#40).
- **Show in grid** works for photos placed by name, and with the grid following the map (#18).
- Cheaper per-photo place lookups; queued Nominatim requests keep their pace after a wait.

### Install

Run `C1.Studio_0.2.0_x64-setup.exe`. It installs over 0.1.x for the current user and keeps your settings and index.

## 0.1.1 — 2026-10-14

- First start opens nothing: choose a catalog from the source menu (#11).
- Release builds no longer contain file paths from the build machine (#11).
- Installer: publisher, description and Start menu entry; per-user install; fetches WebView2 if missing (#12).

## 0.1.0 — 2026-10-13

First release: search, details, viewer, analysis, map, history and the `c1cat` CLI.
