# C1 Studio user guide

C1 Studio is a fast browser for a Capture One catalog. It finds photos by any mix of
album, date, folder, keyword, rating, colour, camera, place and free text, shows them
in a grid and a full-screen viewer, and edits ratings, colour tags, keywords, the
keyword tree, location and GPS. Edits wait in a queue and go to Capture One when you
write them, or by themselves with Autosave on.

For the command-line tool see [CLI.md](CLI.md).

## Starting

Install it with `C1.Studio_<version>_x64-setup.exe` from the
[latest release](https://github.com/bartoszm/c1-studio/releases/latest) and start
*C1 Studio* from the Start menu. The installer is not code-signed, so Windows may warn
about an unknown publisher: choose *More info* → *Run anyway*. The first time, nothing
is open: choose a catalog from the source menu (see below).

On Linux (Ubuntu 22.04 or newer, and WSL 2 on Windows) install the `.deb` from the same
release, or run the `.AppImage`. Under WSL, open a catalog on Windows from its drive mount
(`/mnt/c/…`); originals are found the same way (`H:\` is `/mnt/h/`). On another Linux
machine, map each Windows volume to a folder in `~/.config/c1studio/volumes.json`, for
example `{"H:": "/media/photos"}`. Writes to a catalog wait while Capture One is open on
Windows, as they do on Windows. The README's *Linux and WSL* section has the rest.

The installer asks which kinds of photo source to offer: *Capture One catalogs*, *Photo
folders*, or both. The source menu then offers only those. Change the choice later
under *Kinds of source…* at the bottom of the source menu, where at least one kind stays
on. Turning a kind off leaves the source that is open as it is, and hides that kind's
recent sources from the menu. A silent install (`/S`) keeps the choice made before.
`/KINDS=capture-one,folders` sets the choice instead. The choice is kept in
`%APPDATA%\c1studio\providers.json`. Without that file every kind is offered. `c1cat`
always opens every kind.

**Which build is this.** *Settings › About* gives the app's version and commit, with *Copy
version* for a bug report; the start-up dialog says it in a corner, and `events.log` with
each open. The version comes from git: `0.14.0` for a release, `0.14.0-5-gabc1234` for a
build five commits past it. `c1cat --version` says the same.

To build it from source instead:

```powershell
cd app
pnpm install
pnpm tauri build --debug --no-bundle    # then run target\debug\c1studio.exe
pnpm tauri dev                          # or a live-reloading window while developing
```

## Opening a catalog

On start the app opens the first of:

1. a path on the command line: `c1studio.exe D:\Catalogs\Mine` (the `.cocatalogdb`
   file, or the folder holding exactly one);
2. `C1_CATALOG` (for scripts and test instances; not remembered);
3. the catalog opened last.

The first time, nothing is open: choose a catalog from the source menu.

**The source menu** (*C1 Studio ▾* at the top left, showing the open catalog's name)
opens another one: pick one from *Recent* (× takes it off the list), browse with
*Capture One catalog…*, or type a path and press Enter. The window reloads on the new
catalog, with its own library, queue and settings. If nothing could be opened, the menu
opens by itself.

To open plain photo folders instead of a catalog, see [Photo folders](#photo-folders).

**Versions.** The menu shows which Capture One made the catalog, and whether reading and
writing are checked for it. Catalogs from Capture One 16.8 and 16.9 are read and written; 16.5
catalogs are read only; any other version is tried for reading only, untested. A
read-only or untested catalog shows a badge in the footer ("read-only · 16.5"); you can
still edit, and the edits stay queued in the app. When a catalog cannot be read at all,
the grid says why.

**One window per catalog.** A second C1 Studio window cannot open a library another
window has open: it says so ("This library is open in another C1 Studio window"). Close
the other window and press *Try again* (in the window, or in the source menu).

## Syncing

On start the app reads what changed in the catalog since last time. The first start
indexes the whole catalog; after that it takes a moment, and the footer says "syncing…"
until it is done. Capture One can stay open while you browse and edit.

The app reads the catalog again when you open *Write to Capture One…*, when it writes,
and when you undo a keyword tree change. Changes made in Capture One at other times show
up at the next of these, or on the next start.

`c1cat` and the app share the library and cannot run on the same catalog at once.

## The window

- **Header:** the source menu, the search box, the *Photos*, *Map*, *Analysis* and *Projects* (see [Projects](#projects)) tabs, the
  sort box (see [Sorting](#sorting)), *Stack* (see [Look](#look)), *Variants* (see
  [Variants](#browsing)), tile size controls,
  *Hidden* (see [Hidden photos](#hidden-photos)), the *Timeline* and *Details* toggles, ⚙
  Settings, and the number of matching photos with how long the query took. On a narrow
  window the search box gives way first; the map's own tools sit in a row above the map.
- **Settings** (⚙): *Sidebar* (which sections show, in what order), *Map & places*
  (online map services, places by name), *Analysis* (the lines between classes; see
  [Look](#look)) and *History* (the History tab on or off; see [History](#history)).
- **Sidebar** (left): Albums, Date, Folders, Keywords, then Rating, Colour, Camera,
  Lens, Format, Orientation and Country. Click a section's title to fold it. Which
  sections are folded and which branches are open is remembered.
- **Filter bar:** above the grid while anything is filtered, one pill per section, in
  the sidebar's order, with *and* between them: *Camera: X-T5 or X100VI except GFX*,
  *Keyword: Food and Kraków*, *Place: not Germany*. The × at a pill's end drops the
  section; hover a value for its own ×. Click a value to leave it out, or to show it
  again (*Camera: X-T5 or X100VI* → *Camera: X-T5 except X100VI*). Between keywords or
  albums, *and* / *or* is a switch (see the sidebar). Pills that are alternatives to each
  other sit in a blue bracket, *either … or …* (see [Or across sections](#finding-photos));
  click the *and* before a pill to add it to them, or an *or* to take it out. *Clear
  filters* drops them all.
- **Grid:** the matching photos, newest first unless the sort box says otherwise.
- **Details panel** (right): everything about the focused photo. `i` or *Details*
  shows and hides it.
- **Footer:** the catalog (with a badge if it is read-only or untested), how many photos the library holds, whether Capture One is
  open, sync and autosave messages, the Autosave switch and, when edits are waiting,
  *N edits waiting · Write to Capture One…*.

## Finding photos

Every filter narrows the result; the grid and every count update as you go.

**Search.** Type in the header box to search keywords, captions, places and
filenames. Words must all match; `"a phrase"` matches the words together and `a OR b`
either.

Tokens search the camera's and the file's fields: `camera:` `make:` `lens:` (any part of
the name, as the sidebar lists it: see [Lens names](#lens-names)), `iso:` `f:` `focal:` `shutter:` `size:` `mp:` `width:` `height:` (a number or a
range: `iso:>1600`, `f:<=2.8`, `focal:35-50`, `shutter:>1/30`, `size:>30mb`), `format:`
(`raw`, `jpeg`, `tiff`, `heif` or extensions such as `raf,dng`) and `orient:` (`landscape`,
`portrait`, `square`, `panorama`, or enough of one to tell it apart). `-format:` and
`-orient:` leave those out. Megapixels, width, height and orientation are of the picture
as shown, turned and cropped. The photos follow the tokens as you type; **Enter** (or
leaving the box) turns them into filters, and the words stay in the box. A token that
cannot be read gets a red outline, says why on hover, and is not searched for. `?`
beside the box says how filters work and lists every token; clicking a token adds it.

**Sidebar.** Click a value to show only it (in its section), click it again to let go.
A picked value is in bold; one left out is red and struck through. Where a section can
hold several values (Albums, Location, Keywords, Colour, Main colour, Camera, Lens,
Format, Orientation):

- **Ctrl+click** adds the value to the section's picks, or takes it away again.
- **Alt+click** leaves a value out; Ctrl+click, or a click on it in the filter bar, shows
  it again. Smart albums and main colours cannot be left out. Places inside a picked
  place show in italics: Alt+click one to leave it out (*Poland except Kraków*).
- **Shift+click** adds it as an alternative to other sections (see below).
- The right-click menu of an album, a place or a keyword has the same: *Show only this*,
  *Add to the filter*, *Leave out*, *Or with other sections*.

**Or across sections.** Shift+click Kraków in Location, then *black & white* in Main
colour: the photos taken in Kraków **or** black & white, whatever else is picked (*★ ≥ 4*
still narrows both). The sections in it show an *or* beside their title, and the filter
bar brackets them: *either Place: Kraków or Main colour: black & white*. Shift+click works
on rating, colours, the *No …* rows and the Analysis bars too. A section let go leaves
the group, and a group of one is no choice.

Sections always narrow together. In one section, values are alternatives (*X-T5 or
X100VI*: a photo has one camera), but keywords and albums, which a photo has several
of, ask for every one picked: *Food and Kraków*. With two or more picked, *Photos with
all / any of these* above the tree (or the *and* / *or* in the filter bar) switches.
Rating, Date, Trips and Folders hold one value: a click replaces it.

Each group counts as if its own pick were not made, so the alternatives stay visible:
with *2025* picked, the Date tree still shows every year.

- **Albums:** albums, smart albums and their groups. Smart albums are counted by their
  own rules. *+ Album*, *+ Smart album* and *+ Group* under the title, drag and drop, and
  a right-click on an album make and change them (see [Albums](#albums)).
- **Date:** years › months › weeks. Picking one opens it; picking it again goes up a
  level. A week is the days of one ISO week inside one month, so a week that spans two
  months shows under each with its own days. *Custom range…* takes a From and a To day
  (either can stay empty) or *Last 7, 30, 90 or 365 days*. A range and a pick in the
  tree replace each other.
- **Location:** Country › State › City › Location, each including everything below it.
  A level the photos have no value for keeps its place as *(no state)*, *(no city)* and
  so on, so a city without a state is not mixed in with the states. Several places can
  be picked: they add up (Poland and Germany), and one inside another picked place is
  that place (Kraków added to Poland is Poland). The deepest pick decides, shown faintly
  on the places it covers: leaving out a place inside an included one gives *Poland
  except Kraków*, adding one inside a left-out place *not Poland, but Kraków*. A city's *(no location)* is a place like
  the others, its photos without a location. Below the tree,
  *N without an ISO country code · Fill in…* lists those photos' countries with the code
  each name gives (change it or untick a row) and fills them as one edit.
  Right-click a place to **Rename…** it (Krakow → Kraków; USA → United States, with
  its ISO code) or **Join into…** another place at the same level (similar names such
  as Krakow / Kraków / krakow are offered first). Every photo at or under it changes,
  keeping the levels below, as one edit; a rename to a name that exists joins them.
  On a missing level (*(no state)*) it is **Set a name…**: e.g. give all of Poland's
  photos without a state one.
- **Look:** what each photo looks like, measured from its thumbnail: see the
  **Analysis** tab and [Look](#look).
  Several main colours show photos with any of them (the Analysis tab's *all* switch
  asks for every one).
- **Folders:** the folder tree; a folder includes everything below it.
- **Keywords:** the keyword tree; a keyword includes the keywords below it. The *Find a
  keyword* box above it shows only matching keywords, with their branches open. Esc
  clears it. Right-click a keyword to change the tree (see [Keyword tree](#keyword-tree)).
- **Rating:** one value, compared by the ≥ / = / ≤ above the stars.
- **Colour, Camera, Lens, Format, Orientation:** the colour label, the camera, the lens,
  the file type and the shape as shown (landscape, portrait, square, panorama). Camera
  and Lens show their ten most common, and any picked further down; *Show all N* below
  them lists the rest, with a box to find one when there are many.

<a id="lens-names"></a>**Lens names.** Files name the same lens in more than one way, so
the sidebar, the details panel and `lens:` use one name for each:

- The maker goes from a Fujifilm lens: *Fujifilm Fujinon XF23mmF2 R WR* and
  *XF23mmF2 R WR* are both **XF23mmF2 R WR**.
- A compact's built-in lens is named after the camera, whether the file gives a focal
  length (*23 mm f/2*) or the camera's name (*Ricoh GR IV*): **X100VI built-in**,
  **GR IV built-in**.
- *-- mm f/--* or nothing means no lens is known; *50 mm f/--* is **50 mm**.

The details panel's lens tooltip says what the file calls it. Capture One and the file
keep their own name.

A pick or `lens:` search by a Fujifilm lens's old name still finds it (`lens:fujinon`
or `lens:Fujifilm XF23` too), and so does *50 mm f/--*. A built-in lens's old name
(*23 mm f/2*, *Ricoh GR IV*) only becomes **X100VI built-in** with the camera known, so a
saved filter or search by it finds nothing now: pick the lens again from the sidebar.

**Finding in a long tree.** Albums, Folders and Location get a find box, like
Keywords, once they hold more than 15 entries. Typing shows only the matches, with the
groups, folders or countries above them opened; Esc clears it, and the tree opens as it
was. Ctrl+F jumps to the search box at the top.

**From the details panel.** The camera, the lens, the format, each keyword (or any level
of it), each album and the folder are links: clicking one shows only it in its section,
as a click in the sidebar does. *As shown* gives
the picture's size after turning and cropping, when it differs from the sensor's: that
is the size `mp:`, `width:`, `height:` and `orient:` search.

**Photos around a photo.** *Around*, under *Captured*, sets the filter's dates to the
photos taken near the focused one: its **shoot** (the photos taken one after another
around it, no two more than 30 minutes apart; the gap is set in *Settings › Map &
places*), ±15 min, ±1 h, ±3 h or its **day**. It replaces a year, month, week or trip
pick, as a custom range does, and the photo stays picked. Shift+click picks those photos
among the ones shown instead, leaving the filter as it is. `t` shows the focused photo's
shoot, Shift+T picks it. The shoot is the library's: with ★5 picked, it shows the
shoot's five-star photos. Hidden and trashed photos take no part in shoots.

**The selection through a filter.** A new filter (a sidebar pick, a pill in the filter
bar, the search, the sort, *Clear filters*) keeps the picked photos it still shows; the focus stays on the
focused one or moves to the first of them. With several picked, the footer says how many
are outside the filter, and **Show them** goes back to the one before.

**A filter that follows an edit.** When an edit leaves the filter with no photos, for
example photos filtered by Kraków given Warszawa as their city, the filter takes the
values they have now (the place, the rating, the colour, the country, a keyword the edit
added, the album they were put into), keeps them picked and says so, with Back. Work
lists are never followed, since emptying them is the point: no keywords, no place, no
location (or a city's *(no location)*), no GPS, not in an album, any "not" pick (a
camera, lens, format, orientation or place left out included), the search words, a
History pick, the trash, and keywords or albums on *any*. Of several places picked, none
is followed.
Neither are hiding and the trash.

**Back and Forward.** ‹ and › in the header, or Alt+← and Alt+→, go through the filters
shown, each with the photos that were picked in it (up to 50 steps). A search typed or
map tiles clicked one after another are one step. Tokens still in the search box count
as the filter they make: going back or forward to them brings them back as filters.

## Browsing

**Selecting.** Click a photo to focus it. Ctrl+click adds or removes one, Shift+click
adds a range (so do Shift+arrows, Page Up/Down, Home and End), Ctrl+A picks the whole
result, and Esc goes back to the focused photo alone. Picked photos are outlined; edits
apply to all of them.

**Moving.** Arrow keys, Page Up/Down, Home and End move the focus.

**Viewer.** Enter or a double-click opens the focused photo full size. ← and → step
through the result, Esc or a click closes it. Capture One's thumbnail shows at once and
the sharp preview replaces it when ready; the next one loads in the background. With
the details panel on, it shows beside the photo. `g` lays a grid over the photo, to judge
its composition: thirds, the golden ratio (lines at 38.2% and 61.8%), quarters,
diagonals (corner to corner, with a perpendicular from each other corner), golden
triangles (one diagonal and its two perpendiculars) or the Fibonacci spiral (the golden
rectangle cut into squares, stretched to the photo). `g` again goes to the next,
Shift+G back, and the button at the bottom right names the one shown. `o` turns the
triangles to the other diagonal and takes the spiral round the four corners. The grid and
its turn stay for the next photos and the next session.

**Compare.** With 2 to 4 photos picked, `c` or *⧉ Compare* in the header shows them next
to each other, the focused one first (with more picked, the focused one and the first
picked, up to four). The wheel zooms about the pointer, dragging moves, `z` or a
double-click goes between the whole photo and 1:1 of the preview, and *Zoom together*
(`l`) keeps every photo at the same zoom and place. One photo is active, outlined in
blue: a click, Tab or ← → choose it, and ratings, colour tags and `h` go to it alone.
Under each photo: its name, time, exposure, stars, colour and the focus measured, with
the sharpest marked. With three or four photos, × on a caption takes that photo out of
the comparison (`x` the active one); **Delete** moves the active photo to the trash (in an
album, as in the grid, takes it out of the album; Ctrl+Delete still trashes it) and out of
the comparison, which closes when one is left. Ctrl+C copies from the active photo.
Two photos can also be shown over each other: *Split* (`w`, a line to drag),
*Overlay* (`o`, with a slider for how see-through the second is), *Difference* (`d`:
what is the same is black, what moved or changed is bright) and *Blink* (`b`: one at a
time, Space for the other). *Split*, *Overlay* and *Difference* wait until both sharp
previews are in, so a thumbnail is never compared with a preview; *Blink* says when they
are not. With two photos Space swaps A and B; Esc closes. Messages
that would show in the footer show in the comparison's bar. Zooming beyond 1:1 only
magnifies the preview, not the original file, and *Split* and *Difference* line the two
photos up as they fit the pane: photos of different shapes do not line up.

**Tile size.** The header slider sets about how wide the tiles are, and the count per
row follows the window. Typing a number in *per row* keeps that many whatever the
window. *3:2* switches to square tiles and back. *★* beside it shows each tile's stars
and colour tag at its bottom right (on unless you turn it off). Ctrl+wheel over the grid, Ctrl+plus and
Ctrl+minus step one tile per row; Ctrl+0 resets. Tiles bigger than the thumbnail load
the sharp preview once scrolling stops.

**Variants.** Capture One can keep several variants of one image, and each is a photo in
the grid. A number at the top left of a tile says how many variants its image has. The
header's *Variants* button shows one tile per image: of its variants that match the
filters, the lowest-numbered (variant 1 when it matches; with *Stack* on too, the variant
stacking kept). Its number then shows a card behind it. Click the number, press `v`, or
use *show all* in the details panel to see every variant of the image, within the other
filters; Esc or its × in the filter bar goes back. Edits reach the variant you see, not the ones
collapsed behind it, except those that belong to the image: a position moves every
variant, and deleting a photo from a Capture One catalog takes the whole image. The
number counts every variant the library holds, hidden, trashed and deleted ones too, so
*show all* can show fewer. Like *Stack*, *Variants* changes the grid and its count; the
map, the timeline and the trips count every variant.

For a Capture One catalog the app shows Capture One's thumbnails and previews, never the
original files. Capture One's preview is unedited, so its colours are matched to Capture
One's own finished thumbnail; [How previews get Capture One's colours](PREVIEW-COLOURS.md)
says how, and what it cannot carry over (masks and other local adjustments). A photo folders source makes its own; see [Photo folders](#photo-folders).

### Sorting

The sort box in the header picks what the photos are ordered by: *Date taken*,
*Rating*, *Colour label*, *Imported*, *File name*, *Sharpness*, *Brightness* or *Best
match*. The button beside it says which way in words that fit the field (*Newest
first*, *Highest first*, *A to Z*, *Sharpest first*…); click it to turn the order round.
A new field starts the usual way. Photos not measured yet (see [Look](#look)) and photos
without a colour label come last either way. The order applies to the grid and to the
strip under the map and the analysis, and is remembered.

**Best match** is offered while you pick a colour, light or focus value (in the
Analysis tab or the sidebar's Look). It puts first the photos that fit the picks best:
for *red* and *blue*, the photo with the most red or blue in it; for *dark*, the darkest;
for *sharp*, the sharpest; with picks in several cards, the scores are averaged. With a
card set to *all* (red **and** blue), a photo is as good as its weakest colour. *Worst
match first* turns it round. Without such a pick it is not offered, and clearing the
picks goes back to *Date taken*.

**The strip's height.** On the Map and Analysis tabs, drag the line between the map (or
the charts) and the photo strip under it; the arrow keys move it once it has focus,
Shift for bigger steps, and a double-click or Home resets it. Remembered.

## Editing

Edits apply to the picked photos, or the focused one if only one is picked. They show
at once everywhere (grid, counts, panel), with the grid, the panel's scroll and the field
being typed in left where they were, and are queued for Capture One; a blue dot marks
photos with edits not yet written, and the panel lists which fields.

| Edit | How |
|---|---|
| Rating | `1`–`5`; `0` clears. Or click a star in the panel; clicking the current one clears it. Or right-click the photos. |
| Colour tag | `-` red, `+` green, `*` yellow. Or click a dot in the panel (all seven tags); clicking the current one clears it. Or right-click the photos. |
| The photo menu | Right-click a photo (one of several picked acts on all of them): stars, colour tags, *Add keywords…*, *Add to album…* (type to find the album, Enter takes the first), *Take out of* the album shown, *Hide*, *Compare*, *Copy…* (from the photo clicked), *Paste*, *Move to trash* and *Show on map*. Each says its key; stars, tags, *Take out of* and *Move to trash* ask first for more than 500 photos, as the keys do. |
| Add keywords | Ctrl+K (it opens the panel if it is closed), or the *Add keywords* field in the panel. It completes from the catalog, most used first. Nested keywords are typed with `\|`: `trips \| japan`. A keyword that does not exist yet is created. For several at once, end each with `;` (or Tab) and it waits as a chip; Enter adds them all, as one edit that one Ctrl+Z undoes. `travel; people \| family` then Enter adds both, and pasting a list (one per line, or split by `;`) does the same. Backspace in the empty field drops the last chip, Esc drops them all. In the sidebar's keyword tree, right-click a keyword and choose *Add to the selected photos*. |
| Remove a keyword | × next to it in the panel. Keywords under it go too; the × says so. |
| Keywords of several photos | With several picked, the panel lists every keyword any of them has. One on only some is dimmed, with how many carry it (3/5); + adds it to all, *Add to all* does so for every such keyword, and × removes it from all. Long lists show their first 8 (those on only some first); *+N more* shows the rest. |
| Location | Type in the panel's Country, Code, State, City and Location fields. Enter or leaving the field saves, Esc puts the old value back, an empty field clears it. A country fills its ISO code (English, Polish or your language's name, and USA, UK, England, Hong Kong…); clearing the country clears the code; a code typed where there is no country fills the country. |
| GPS | The panel's GPS field: `50.0614, 19.9366`, with N/S/E/W, or degrees, minutes and seconds. Empty clears it. GPS belongs to the image, so every variant of it moves. |
| Albums | Drag the photos onto an album in the sidebar (several picked go together), or right-click them and choose *Add to album…*. The panel lists the albums a photo is in; × takes it out. With several picked, an album holding only some shows how many (3/5), and + puts the rest in. While the grid shows an album, Delete takes the picked photos out of it. Only albums take photos; see [Albums](#albums). Ctrl+Delete moves the photos to the [trash](#trash). |
| IPTC fields | Typed in the panel's IPTC sections, grouped as in Capture One: **Content** (Headline, Description), **Image** (Title), **Status** (Job ID, Instructions, Source, Copyright), **Contact** (Creator). Enter or leaving saves, Esc puts the old value back, empty clears. Description takes several lines: Enter adds a line, Ctrl+Enter saves. |

**Several photos picked.** The panel opens with an *Edit N photos* block: rating, colour,
the keyword field, Country, Code, State, City, Location, GPS and the IPTC fields, always in
that order and at the same height, so a field you are typing in never moves. A field shows
the value all of them share; otherwise its placeholder says how they differ (*3 values*,
*on 4 of 10*, *empty on 10*), with more in its tooltip. Below the block: how many of them
have edits waiting, the keyword, album and place lists, then the focused photo's details
(EXIF, Look, File). While a new pick is read, the lists from before stay, dimmed. The
footer says *Editing 20,559 photos…* while a big edit or an undo runs.

**Title is not a caption.** Capture One follows the strict IPTC meaning: Title is the
*Object Name*, a short formal identifier of the image (a file or job code), and sits
under IPTC – Image. The caption is the Description.

**Copy to the selected photos.** Pick several photos and focus the one to copy from
(click it last). **⇉ Copy to N selected** in the header (Ctrl+Shift+S) lists its fields
with their values: tick what to copy, choose **Overwrite** (their values are replaced)
or **Merge** (only what they leave empty is filled, and keywords are added; nothing of
theirs is replaced or cleared), and it goes onto the other N photos as one edit. The
choice is remembered.

**Copy and paste**, for photos not picked together: *Copy…* (Ctrl+C, or Ctrl+Shift+C) lists the focused photo's
rating, colour, keywords, location, GPS and IPTC fields with their values to tick; for
keywords, choose *add to theirs* or *replace theirs*. *Paste* (Ctrl+V) puts the chosen
fields on the picked photos, overwriting, *Merge* (Ctrl+Alt+V) merges, and *Paste…*
(Ctrl+Shift+V) asks first. With Overwrite, a ticked field that is empty on the source
clears it on the targets. The footer says what a paste did, or that the photos already
held those values. The clipboard keeps the photo as it was when copied, and survives
restarts.

What *Copy to N selected* copied also lands on the clipboard, for pasting elsewhere.

**Undo.** Ctrl+Z undoes the last edit, however many photos it touched; Ctrl+Y or
Ctrl+Shift+Z redoes it. Editing a field back to what Capture One holds takes it out of
the queue. After an edit the footer says what it did (*★★★★ on 1,240 photos*) with an
**Undo** button; after an undo, *Undone: …* with **Redo**. The button is for the change it
names: once another change comes, it no longer undoes (Ctrl+Z undoes the last one).

**Many photos at a keystroke.** A rating or colour key, Delete or Ctrl+Delete, that would
reach more than 500 photos asks first (*Rate 1,240 photos ★★★★?*): a slip after Ctrl+A is easy.
Enter says yes, Esc no. The details panel's stars and dots do not ask.

## Hidden photos

Photos you would rather not show (sensitive, private) can be hidden: press `h`, or
*Hide* in the details panel (for the picked photos too). They leave every view and every
count at once: the grid, the sidebar, the map, the timeline, trips, the analysis and its
groups. Nothing is written to Capture One and nothing is queued: the mark is C1 Studio's
own, kept with the library (it survives a rebuilt index), and not in the change log.

*Hidden* in the header shows them again, marked *hidden* on their tiles and in the
details panel; it is off whenever the app starts. With them shown, `h` or *Unhide* on
hidden photos brings them back for good. Ctrl+Z undoes a hide or an unhide.

Hiding is not encryption: the photos stay in the catalog, in Capture One and in its
thumbnail cache.

## Trash

**Delete** moves the picked photos (or the one in the viewer) to C1 Studio's trash; so
does *Delete* in the details panel. While the grid shows an album, Delete takes the photos
out of the album instead, and **Ctrl+Delete** moves them to the trash. They leave every
view and count at once, as hidden photos do, and nothing reaches the source yet: Ctrl+Z
brings them back.

*Trash* at the bottom of the sidebar shows them, with its count. There, the bar above the
grid has:

- **Restore**: the picked photos go back into every view.
- **Delete for good…**: the picked photos are deleted at their source now.
- **Empty trash…**: every photo in the trash is.

Both ask first, and say what happens; it cannot be undone in C1 Studio:

- **Photo folders:** the files go to the Windows Recycle Bin, with the photo's own `.xmp`
  sidecar (one another photo shares, as `X.RAF` and `X.JPG` share `X.xmp`, stays). Their
  edits in C1 Studio go too. A photo whose drive is not connected, or whose file changed
  since the last scan, stays in the trash. A file another program holds open is moved
  later, at the next delete or scan; it is never found again as a new photo.
- **Capture One:** the photos are marked deleted in the catalog, as Capture One's own
  Delete does, and show in its Trash, where it can restore them or empty them for good.
  Every variant of the same image goes with them: Capture One trashes images, not
  variants, so deleting one variant puts its siblings in the trash too. The catalog is
  backed up first, and Capture One must be closed, as for any write. Their queued edits
  are dropped.

Hidden photos you delete show in the trash too, marked hidden, so they can be restored.
Photos already in Capture One's own Trash stay out of every view, the app's trash
included. The trash is kept with the library (`library\bin.redb`), so it survives a
restart and a rebuilt index.

## Keyword tree

Right-click a keyword in the sidebar:

- **Rename…**: a new name; the keyword keeps its place in the tree.
- **Join or replace…**: every photo with these keywords gets the target instead, and
  they leave the tree; keywords under them move along. Add more keywords to join with
  *Add another keyword*. The target can be an existing keyword or a new one. With one
  keyword this is a replace.
- **Group under…**: these keywords, with everything under them, go under a parent,
  existing or new. Empty puts them at the top level.
- **Move to the top level**, for a nested keyword.
- **Ungroup**, for a keyword with children: they move up a level, and the keyword goes
  if no photo carries it itself.

The dialog says how many photos carry the keywords, and when the target is new. The
change shows at once, is queued like any edit, written before the photo edits, and
undone with Ctrl+Z.

The same menu has **Add to the selected photos**.

**Sorting and rarely used keywords.** Right-click the *Keywords* heading:

- **Sort by name** (the default) or **Sort by most used**. Most used orders each level by
  the count beside it, so it follows the filter.
- **Hide keywords used fewer than** 2, 5 or 10 times. This counts across the whole
  catalog, with the keywords under a keyword included, so the tree does not change as
  you filter. A row under the tree says how many are hidden; *Show* brings them back
  until you hide them again. Finding a keyword searches the hidden ones too, and a
  keyword you picked or left out always shows.

Both choices are remembered.

## Albums

Capture One has two kinds of album, and so does the app:

- An **album** holds the photos put into it, by hand. Its count is its photos.
- A **smart album** holds no photos of its own: it is a rule (keyword contains *street*,
  rating at least ★★★★, captured in 2025), and shows whatever photos match it now and
  later. Photos cannot be put into one or taken out of it; change its rule instead. Its
  icon differs, and its count is what the rule selects.

**Groups** hold albums, smart albums and other groups; **projects** (made in Capture One)
hold them too.

A click on a group only opens it, unless **Settings › Sidebar › Clicking an album group
shows the photos of all its albums** is on. Then a group is picked like an album: a click
shows the photos of every album and smart album under it, at any depth; Ctrl+click adds
it to the other picks, and Alt+click leaves out the photos of its albums (smart albums
in it are not left out, as no smart album can be). The filter bar names it *(group)*.
The group is looked up as the albums under it when the grid is filled, so this is as
fast as picking those albums, and it follows albums moved in or out of the group. Turning
the setting off lets go of a group picked.

*+ Album*, *+ Smart album* and *+ Group* under the Albums title make one at the top
level (or choose a group in the dialog). In the tree:

- **Drag photos** from the grid onto an album to put them in it (all the picked photos,
  if the one dragged is picked).
- **Drag an album or group** onto a group (or project) to move it there, with what is
  inside; onto the Albums title for the top level.
- While the grid shows an album, **Delete** takes the picked photos out of it (**Ctrl+Delete**
  moves them to the [trash](#trash)).

Right-click an album, smart album or group for:

- **Put the N selected photos here** (albums).
- **Edit rule…** (smart albums): match *all* or *any* of the conditions; each is
  *Keyword contains* (any level of a keyword's name, ignoring case), *Rating is*,
  *Rating is at least* or *Captured in year*. These are the conditions Capture One's
  own smart albums in your catalogs use; a smart album with another kind of condition
  is shown greyed out and edited in Capture One.
- **New album / smart album / group…**, in the group (or beside the album) clicked.
  A new album can take the selected photos at once.
- **Rename…**, **Move to…** (a group, project or the top level), **Move to the top
  level**, and **Delete…**. Deleting a group takes everything in it. The photos stay in
  the catalog; only their place in the album goes.

Capture One's own *Recent Captures* and *Recent Imports* are left alone: they cannot be
renamed or deleted here, nor given new albums (the albums Capture One made in Recent
Imports can). Projects are moved and deleted in Capture One, and so is a group with a
project in it.

Every album change shows at once (in blue until written), is queued like any edit,
written before the photo edits, and undone with Ctrl+Z.

### Album grades

A rating is the photo's own: the same in every album. An **album grade** (1 to 5 ◆) is
given within one album, so a photo can be a 5 in *Portfolio* and a 2 in *Japan*. Album
grades are C1 Studio's own: they are never queued, never in *Write to Capture One…*, and
never written to the catalog. They are kept beside the library (`grades.redb`), so a
rebuilt index keeps them.

While the grid shows one album:

- **Alt+1**–**Alt+5** grade the picked photos in it, **Alt+0** clears their grade; the photo
  menu and the details panel (the ◆ beside the stars) do the same. Each is one Ctrl+Z.
- The tiles show the grade in green ◆ beside the stars.
- The **Grade** row under the Albums tree shows the photos by their grade in the album,
  compared as the Rating section's *Stars* switch says (≥, =, ≤), each with how many photos
  it would show; *none* shows those not graded, a second click those graded. The filter
  goes when another album is shown.
- **Sort › Album grade** puts the best graded first (or the worst), those not graded last.
  It is offered only while an album is shown, and the next start sorts by date again.

A photo taken out of an album keeps its grade there, hidden, and shows it again when it is
put back. An album made here keeps its grades when it is written and Capture One gives it
its own id; an album deleted in Capture One takes its grades with it, and so does an album
made here and deleted before it was written (at the next read of the catalog). A smart
album or a group has no grades of its own. From the command line, `find --grade '>=4'
--album NAME` and `--sort -album-grade` do the same (see [CLI](CLI.md)).

## Map

The **Map** tab fills the area with a map and keeps a strip of the photos below it (OpenFreeMap tiles, so it needs a
network; everything else works without one).

- It shows the photos the filters select that have a position. Far out, a disc with the
  number of photos; closer, a tile with the best photo of each cluster (highest rating,
  then sharpest) and the count in its corner; at street level, single photos.
- Click a cluster to zoom to its photos; click a single photo to show it in the
  details panel.
- Zooms and flights (to a cluster, a place found, a trip's route) fit the photos, pins and
  all, in what the find box, the *Not on the map* tray (open or not) and the route bar
  leave free; the map doesn't move when these open or close.
- **Grid follows map** (on by default) makes the grid show only the photos in view: pan
  and zoom to filter. It applies at once: when you tick it, after *Clear filters*, and
  when a filter that kept the grid off the map (photos with no position, or placed only
  by name) is dropped. Removing *Map: area* from the filter bar turns it off. Off, the grid keeps
  its own filter. A view across the 180° meridian (the middle of the Pacific) takes in
  every photo in its latitudes.
- **Show on map:** right-click a photo in the grid or the strip (or one of several
  picked, for all of them) and choose *Show on map*. The Map tab opens on where they
  are: close in for positions of their own, and no closer than the least precise place
  for those placed only by name (a city's photos at a city's zoom, a country's at a
  country's), so their ≈ marker stays in view. Places come from the built-in gazetteer
  or a lookup made before, nothing is asked online. Photos with no position and no
  known place are left out, and the menu says how many; with none known, the item is
  greyed out. With *Grid follows map* on, the grid then follows the new view as usual.
- **Pick an area:** Shift+drag a box on the map. The grid then shows just its photos
  (and stops following the map); *Map: area* in the filter bar drops it.
- **Find a place:** the box at the map's top left searches OpenStreetMap's Nominatim by
  name and flies there, with the place in the middle: zoomed to its outline when that
  is around it, else by what it is (a country, a region, a city, a street), so far-off
  islands (Tokyo's, France's) don't pull the view away. With photos picked in the strip, *Put N picked photos here*
  places them at the place found.
- **GPX…** (Map tab) gives photos a position from a recorded track by when they were
  taken. Choose the file, then say what the camera's clock showed against UTC (hours
  east: Poland is 1 in winter, 2 in summer; Capture One keeps the camera's own time).
  The dialog counts the photos in view the track places, as you change the offset; a
  wrong offset places none. Photos in a gap longer than the limit (15 minutes) are left
  alone, as are photos that already have a position unless you tick *Also move…*.
  Positions between two points are interpolated. One undoable edit.
- **Neighbours…** (Map tab) places the photos the filter selects from the photos taken
  just before and after them, by any camera. It has two parts, each with its own window
  and a box to leave it out. *Position* (30 minutes) gives photos with no position, or
  only a ≈ one from their place's name, a position between two neighbours with GPS, or
  the nearest one's if within half the window; not between two taken from a plane, and
  only if it lies in the photo's own place. *Place* (15 minutes) gives photos with no
  place, or no location, the place of a neighbour that names it more specifically
  (London › Barbican for London), looking past neighbours that only say London again.
  Both sides must agree: a neighbour somewhere else, on either side, gives nothing. The
  dialog shows the counts and every from → to before anything changes; **Apply N
  changes** queues one undoable edit.
- **Setting a position:** drag a single photo's tile to a new place, or drag photos
  (one or several picked) from the grid onto the map. This is a Location edit like any
  other: queued, undoable, written with *Write to Capture One*. A position belongs to
  the image, so every variant of the photo moves.
- **AI guesses** (top right) shows AI Locate's guesses not reviewed yet: a pin with a
  dashed violet card and the circle it may be off by. Click one to accept or reject it, or
  drag it where the photo was. *Show on map* on a locate card in the AI tab comes here on
  its guess (see [Locate](#describing-photos-with-ai)).
- **Numbers only** (under *AI guesses*) shows photos as circles with their count at every
  zoom, a single photo as a circle with 1, so the map under them stays in sight. Photos
  placed by name, AI guesses and the head of a trip's route lose their thumbnails too.
  Zoomed in, a circle of one photo, or of several at one spot, can be dragged to move them:
  its centre is where they go. Zoomed out, circles only pick and zoom. The switch is kept
  between visits.
- **Positions placed by AI:** a photo given an AI guess's position, accepted as
  approximate, shows with a solid violet card, in clusters of its own, apart from photos
  with GPS. *Settings › Map › Positions from AI Locate, accepted as approximate*
  shows them in this colour (the default) or not at all. The note at the bottom counts
  them either way: *2 placed by AI*, or *5 placed by AI, not shown (Settings)*, also when
  they are the only photos with a position. Dragging one gives it a position of its own.
  Positions accepted as precise show as the photo's own.

## Trips and the timeline

**Trips** (left panel, under Date) are found from when and where photos were taken.

- **Home first.** The section asks where home is and offers the city photographed on the
  most days. Photos taken at home are never part of a trip. With only a country as home,
  only trips abroad are found. *Home: …* at the bottom of the section changes it, and
  sets how long a gap without photos starts a new trip (36 hours by default).
- **How a trip is found.** Each day is home, away or unknown, by the places (country,
  city) of its photos, or by their positions (near home or far from it) when they have no
  place. Days follow one another into one trip while the gap between photos stays under
  the limit, or up to 4 days when both sides are in the same country. A day at home ends
  it. A stretch with a day away is a trip, named after its main places (*Tokyo, Hong
  Kong*). A trip with places named in none of its photos is *Unnamed trip*.
- **Suggested** (in grey, *No place*): a busy stretch (2 days or more, 100 photos or more)
  where no photo has a place. Trips nobody tagged look like that, and so do some weekends
  at home. Hover a suggestion: ✓ keeps it as a trip, × dismisses it. *N suggested* at the
  bottom hides or shows them; *N dismissed* shows the dismissed ones, ↺ brings one back.
- **Click a trip** to show its photos (*Date: Trip …* in the filter bar). Each trip
  counts its photos under the other filters, and shows the best one.
- **Right-click a trip:** *Rename…* (or double-click it), *Keep as a trip*, *Merge with*
  the trip before or after it, *Split before the focused photo* (focus the first photo of
  the second part in the grid first), *Make an album of it* (a new album at the top level
  holding its photos, written with *Write to Capture One* like any album), *Not a trip*,
  and *Forget my changes*.
- **What stays:** trips are found again whenever the catalog changes, but a trip you
  renamed, kept, merged, split or dismissed stays as you left it; a kept trip only grows
  over new photos taken right after (or before) it. Trips live in C1 Studio
  (`library\trips.redb`), not in Capture One.

**The timeline** (header button *Timeline*) is a strip above the grid and the map: photos
per day, week or month, as room allows, with the trips as bands under the bars.

- It counts the photos the other filters select, whatever dates or trip are picked, so the
  rest of the time stays in view.
- **Drag** across it to pick those days; **click** a bar to pick its day, week or month.
  Its × in the filter bar drops the pick, as does the Date section.
- **Click a band** to pick that trip. With a trip picked the strip shows just its days
  (and a little either side); *⤢ all* goes back to every day.

**Route** (Map tab, with a trip picked): the trip's photos that have a position, joined in
the order they were taken. ▶ plays it photo by photo, about twenty seconds for the whole
way (no faster than three photos a second): the way travelled is drawn in amber and the
photo of the moment rides at its head. The slider moves along it by hand; ⤢ shows the
whole route. A trip needs two photos with a position for a route.

## History

The **History** tab shows the catalog over time. It needs the change log, which starts the
day the app first read the catalog: the chart marks where it starts, and anything before
is not known.

- **The chart.** Photos imported per day (the bars grow with the square root of the count,
  so one big import does not flatten the rest), a green line for the running total, and
  under the bars a row of marks for the days with log entries. It follows the filters
  (picks from the sidebar narrow it). Drag across it to pick days, or click a bar; *⤢ all*
  lets go.
- **Compare.** With days picked, the panel says how many log entries there are (by who
  made them), and how many photos ended up different: changed, added, removed, deleted
  for good, per field, the 20 keywords gained and lost the most, and per album the photos
  put in and taken out. Changes that cancelled out do not count. Click any number to show
  those photos in the grid; *History: …* in the filter bar drops the pick.
- **The log.** Newest first. Entries made together (a rating on 1,240 photos from one
  action, or one read of Capture One) are one row. The chips limit it by who (here,
  Capture One, GPX, backup) and by kind; *More* reads the next page. Click a row to show
  its photos. A keyword tree change or an album delete shows the photos it touched, when
  the app recorded them (from this version on).
- Each photo's own history, in the details panel, now also shows keyword tree changes and
  album deletes that touched it.

For the tab, the change log also keeps what a change replaced: a photo as it was when it
was removed or deleted, an album as it was before a rename, move or delete (and who was
in it), and the keywords a keyword tree change rewrote. One read of the catalog keeps at
most 5,000 removed photos whole; past that, they are logged without it, so a catalog that
comes back empty for a moment does not fill the log.

**Turning it off.** *Settings › History › Show the History tab* (on unless you turn it
off) is kept per catalog, in the catalog's library itself, so `c1cat` (and the Claude
plugin through it) follows it too. Off, the tab is hidden and a pick from it leaves the
grid; the change log goes on as before this version, every change logged but nothing of
what it replaced, and the app does no history work (no compare, no log pages, no day
counts). The details panel still shows each photo's history. Entries logged so far stay
as they are, so turning it back on finds them; what happened while it was off is in the
log too, only without what those changes replaced.

That leaves a gap: a keyword tree change or an album delete made while History was off
counts as a change when two dates are compared, but not by the photos it touched (their
keywords gained and lost, who was in the album), and it is missing from those photos' own
history. The library remembers when History was off, so the History tab says how many of
the entries it compares were logged then, and a photo's history in the details panel says
when it was off. A keyword tree change logged before History existed is flagged too: the
keyword numbers fall short by what it did.

Restoring a past state is not in this version.

## Look

The app measures every photo from Capture One's thumbnail (which carries your edits and
crop) in the background: after a sync, the footer says *measuring photos N / M*. The
first time takes a few minutes for a big catalog (about four for 100,000 photos here);
after that only new photos, and photos whose thumbnail Capture One rendered again, are
measured. Updating to a version that measures something new measures every photo once
more. The results stay with the library and are never written to the catalog.

The **Analysis** tab (beside *Photos* and *Map*; all three share one filter) has two
tabs of its own, **Look** and **Alike**. Under them, a strip shows the photos the filter
picks, as the map's does: pick a bar and see its photos without leaving the tab. Click
one to see it in the details panel; the arrow keys move through them, while Page Up and
Page Down scroll the charts and groups.

**Look** has a card per measure. Each card says what it measures and where its lines
are; each bar's tooltip gives its rule. Clicking a bar filters by it.

- **Shape:** landscape, portrait, square (width ÷ height within 1.1) or panorama (2:1 and
  longer), as cropped.
- **Main colour:** a photo can have several colours (red, orange, brown, yellow, green,
  teal, blue, purple, pink). A colour counts when it *covers* a share of the photo (a
  sixth by default), or, set to *has a vivid patch* in Settings, when the photo has one
  vivid patch of it big enough (2% by default): a red coat on a grey street. When no
  colour counts, the biggest stands for the photo if it shows at all, else it is
  *muted*. *Black & white* is a photo with almost no colour, one tint throughout (a
  toned print counts) and no vivid patch, so a grey photo with one red coat is not black
  and white, nor is an overcast street whose faces and coats are faint but there. Black,
  white and grey are never colours.
- **Brightness:** dark, medium or bright by mean brightness; one per photo.
- **Light problems:** *clipped highlights* (pure white pixels), *blocked shadows* (pure
  black pixels) and *low contrast*; a photo can have several.
- **Focus:** sharp, soft or blurry, by the detail in the sharpest part of the picture
  (so a sharp subject on a soft background is sharp). Fog and plain walls have little
  detail too, and show as soft.

A photo can count in several bars of a card. A click on a bar shows only it in its card;
Ctrl+click adds it to the card's picks. Picks in one card mean *any of them*; picks in
different cards, *all of them*. *Main colour* and *Light problems* have an *any / all*
switch: *all* asks for photos that are red **and** blue. The filter bar says so (*Main
colour: red and blue*). A card goes back to *any* when it is down to one pick.

**Stack** (on the Look tab, and in the header) shows one photo per duplicate group or
series in the grid: its sharpest, or the photos you kept of it (see
[Choosing the best of alike photos](#choosing-the-best-of-alike-photos)). With a filter on, a frame is hidden only when the
sharpest frame of its group matches the filter too, so a burst never disappears; the
counts follow. Picking a group shows all of its photos. Stack and *Variants* (see
[Browsing](#browsing)) work together: stacking goes first, then each image shows by the
lowest-numbered of its variants still shown. Two variants of one image are never
counted alike to each other, but both can join the same group through a third photo.

**Alike** lists the groups of photos that look alike, *Duplicates* or *Series*:

- *Duplicates* are one picture twice: taken at the same instant and looking the same
  (imported twice, or saved again; variants of one image do not count).
- A *series* is a burst: three or more photos from one camera, seconds apart, each
  looking much like the one before.

Each group's badge is its size; under a filter that picks only part of it, *2 of 7*. A
group the filter leaves too little of is not listed. The sort box above the list orders
the groups by matching photos, size, date or sharpness, either way. The first 60 show,
and *Show more (N left)* adds the next 60. *Lines* opens sliders for what counts as a
duplicate or a series (how alike, how far apart, how many photos); the line under them
says how many photos they would group, and *Apply* groups them again without measuring.

**Settings › Analysis** (⚙ in the header) moves the lines for shape, colour, light and
focus, per library: each group shows how many photos each class would get, and *Apply*
classes the measured photos again without measuring them. *Defaults* puts the lines back.

The details panel's **Look** says why the photo is in its classes: the palette's colours
by name (black, white and grey marked as not counting); under each class the measure and
the line ("red 19% · counts from 16.7%", "brightness 31% (dark below 20%, bright above
55%)", "detail 1,240 (soft below 700, blurry below 300)"); and for a duplicate or a
burst a link to the others (*Looks like 1 other photo: show them*, *One of a series of 7:
show it*). The link and a group's card on the Alike tab show the group's photos within
the other filters, which stay; drop a filter's chip to see the whole group. A photo not
measured yet says so.

### Choosing the best of alike photos

**Best of…** in the header, `b` in the grid, or *Choose the best of each…* on the Alike
tab goes through the series (or the duplicate groups) among the photos the filter shows,
oldest first, one group at a time. *Series* and *Duplicates* in its bar switch the kind;
it opens on the kind used last, or the other when there are none of it, at the first group
you have not picked from yet: closed and opened again, it goes on where it was left.

**Best of the photos you picked.** With two photos or more picked in the grid (Ctrl+click,
Shift+click), `b` and *Best of…* choose among exactly those, as one group; so does *Best of
N…* in the right-click menu. They need not be a burst or alike, and a photo not measured
yet is measured on the way (one with no picture to read is left out, and the bar says
so). Everything below works the same, but *Look at all* and *Ask about all…* (there is
one group), and a pick from the photos you picked is not remembered as the pick of the
series they are in: a series you picked from keeps its own pick. *Picked* beside *Series*
and *Duplicates* goes back to them. Up to 200 photos at once.

- The group's photos are side by side, as in [Compare](#browsing): the wheel zooms every
  pane together, `z` is 1:1, and two photos can be split, overlaid or blinked. A group of
  more than four shows four at a time; the strip below has them all, oldest first, each
  with its place in the suggested order.
- One photo is **suggested** and starts as the active one. A higher rating wins, and a
  blurry frame never wins over one that is not. Then **composition**: how each photo is
  framed is measured from its pixels, with no model (where the subject, what stands out by
  its colour and detail, sits: on a third or in the middle, balanced when it fills the
  frame; whether the edge of the frame cuts it, less at the bottom, as a portrait is
  framed; how much busier the edges are than the rest; whether a long near-level line, a
  horizon, is a degree or a few off). Once the local model has looked at the group, its
  view of the composition is weighed in. Where the frames are composed differently,
  that orders them (*Composition* is what the bar's tooltip says the order rests on);
  frames within a few points of each other are composed alike, and between those the
  sharpest wins, marked down for clipped highlights and shadows, and up a little for a
  frame already edited. A group whose frames are all framed alike, a burst from one spot,
  is decided by sharpness as before. The caption gives each photo's *composition* (0 to
  100, its parts in the tooltip) and says why (*best composition*, *subject cut off*,
  *busy edges*, *tilted horizon*, *sharpest*, *rated ★★★★*, *edited*, *clipped*,
  *blurry*: a fault only where not every frame has it), the strip shows it as a second
  bar, and the bar says when the two best are too close to call. In a group you picked
  from before, the photo you kept then is the one suggested (*picked before*), whatever
  was measured.
- **Several to keep.** *Keep: 1 · 2 · 3 · Auto* in the bar (also *Settings › Culling ›
  Suggest keeping*) says how many are suggested; they are marked to keep when a group is
  shown, and Enter keeps them all. *2* and *3* take the best two or three, leaving out
  blurry frames, and never the whole group: of two photos one is kept, of three two. *Auto*, the default, takes the best and up to two more that are as good
  (within a few points of it, the same rating, not blurry) and are other pictures: the
  subject sits elsewhere in the frame (*worth keeping too: framed otherwise*) or the
  picture looks different (*another moment*). A burst of near copies keeps one; never
  more than half a group. `g` goes back to the suggestion, `k` marks or unmarks.
- **Look** (`r`) has the local model look at the group, so composition, moment and mood
  count too; **Look at all** (Shift+R) does every group in the background, oldest first,
  until it is done or stopped (the button counts the groups). It needs the local model
  from *Settings › AI* (about 1.5 GB, run on this computer: no photo leaves it); without
  it the bar offers *Get the local model…*. The model holds each photo against pairs of
  sentences (a well or a badly composed photograph; taken at the right moment, or too
  early or late; a strong mood, or dull; sharp, or blurry) and scores it 0 to 100 on each,
  above 50 the better side. Where the frames of a group differ by it, that is half the
  suggestion and sharpness the other half, and the caption lists the four scores. The
  scores are rough (the model reads a small picture): the caption names one (*best
  composition*, *best moment*, *best mood*) only where the best frame is at least 5 points
  above the group's average on it, and says *best picture* otherwise. Frames it scores
  alike are still decided by sharpness. The scores tell the frames of one group apart;
  they do not rate photos, and say little between different pictures. What the model saw
  is kept, so a photo is looked at once (again after it is rendered anew).
- The model's view counts only once it has seen every photo of the group. *Look at all*
  looks at the thumbnails and previews there are and makes none: a photo with neither is
  counted (*3 failed* beside the button) and its group stays decided by sharpness, with
  *1 photo not looked at* in the bar. *Look* on that group makes what is missing. Why a
  photo could not be looked at is in `events.log` in the catalog's folder. *Stop* ends
  the run after the photo it is on; the group it was in is not counted, and what was
  seen of it is kept. The model is held in memory while this screen is open or a run goes
  on, and let go after.
- **Ask AI** (`a`) shows the group's frames together to the model *Settings › AI* has
  chosen (Claude with an API key or on a plan, or Gemini) and asks which to keep. It
  answers with an order, a reason of a few words per frame (*eyes closed*, *best gesture,
  slightly soft*) and a line on how clear the choice is; its order is then the
  suggestion, the reasons are in the captions, and the bar says who suggested. You still
  choose: Enter keeps the active photo. The frames are sent to Anthropic (Claude) or
  Google (Gemini) and leave this computer: Claude gets each as an image of its own,
  1024 px on the long side; Gemini one sheet with the frames numbered. At most 16 frames
  are sent: of a bigger group the 16 best so far, and the others follow in the order.
  The button reads *Ask again* where the group has an answer: that is another call.
  The bar's line is cut to one line with …: a click on it, or `i`, shows the whole of it.
  A Gemini answer cut off before its end keeps its order and the reasons it gave in full,
  and says so; one cut off before its order was complete is no answer.
- **Ask about all…** (Shift+A) counts the groups not asked about yet and says how many
  calls and photos that is, that the photos leave this computer and for whom, and what it
  costs with an API key (nothing more on a plan or with Gemini, which count against their
  limits). The price is for effort *low*: at *medium* or *high* the model thinks longer,
  that is billed too, and the question says *or more*. While it is up it takes every key:
  Enter starts the run, Esc does not, and nothing reaches the photos behind it. Where no
  model can be asked as *Settings › AI* are (no API key, Claude Code not signed in with a
  plan, the local model chosen, which compares nothing), it says so instead.
- The run goes in the background, oldest group first, as many groups at a time as
  *Settings › AI › At once* says, until it is done or stopped: the button counts
  the groups, and Shift+A (or a click) stops it. Shift+R does not stop it, and Shift+A
  does not stop *Look at all*: one run at a time, each with its own key. A group that gets
  no answer (a photo with no image to send, an answer cut off or declined) is counted
  (*2 failed* beside the button), passed over and asked about by the next run;
  `events.log` says why. Three calls in a row with no answer, or an error no group would
  fare better with (no credit, a limit reached), end the run. *Ask AI* on one group waits
  while it goes.
- An answer is kept, and holds for the photos the model saw: with a filter that shows
  fewer of the group, or after one of them went to the trash or was hidden, the order it
  gave the others still stands, and the group is not asked about again. It is asked
  about again once it shows a photo the model never saw (a frame added, a wider filter),
  unless the model was shown 16 already. Every call counts in the AI tab's totals, one
  that gave no usable answer too.
- ← → (or Tab, or a click) move the active photo; `g` goes back to the suggested one. The
  rating, colour tag, hide and Delete keys act on the active photo.
- **Enter** (or *Keep*) keeps the active photo and deals with the rest of the group, then
  shows the next group. `k` (or a double-click in the strip) marks a photo to be kept
  too. ↑ ↓ go to the previous and next group and leave this one as it is.
- *The rest* in the bar says what happens to the photos not kept: to the trash (as
  delivered), hidden, a rating, a colour tag, or nothing. **Settings › Culling** has the
  same choice, which rating or colour, and whether the photos kept get a rating or a tag
  too. The trash is the app's own: nothing is deleted until you empty it.
- Each pick is one step: Ctrl+Z takes it back whole and shows the group again. A pick
  that cannot be made whole is not made at all.
- Picking again from a group replaces the earlier pick: the photo kept before is one of
  the rest now, and Ctrl+Z gives it its pick back.
- "The rest" are the group's photos the filter shows: a frame the filter leaves out is
  not touched. Where trashing an image takes all its variants (Capture One), a variant of
  a photo you keep is left alone, and the footer says so; the other variants of an image
  that goes to the trash go with it, shown in the group or not, and the footer counts
  them. A source with no trash has the rest hidden.
- The grid behind is read again when you close the screen, not after every pick.

A photo you keep stands for its group when Stack is on, in place of the sharpest, until
the pick is undone. A photo moved to the trash stands for no group: with Stack on, the
sharpest of the others shows in its place.

## Describing photos with AI

The **AI** tab asks a vision model to describe photos and keeps what it suggests for you to
review. Nothing is sent until you start a run, and nothing reaches the catalog until you
accept a suggestion and write it.

**Access** (*Settings › AI*, kept per catalog):

- **Anthropic API key:** billed per token. Paste the key once; it is kept in the Windows
  Credential Manager, or the desktop keyring on Linux (or comes from `ANTHROPIC_API_KEY`). Choose the model (Opus, Sonnet,
  Haiku) and the effort.
- **Claude plan, through Claude Code:** uses your plan's limits instead. Claude Code must
  be installed and signed in with the plan (`claude auth login`).
- **Gemini, through agy:** the Antigravity CLI signed in with a Google account, counted
  against its quota. *Send* chooses one photo per call or **contact sheets**: up to 36
  photos, numbered, in one call, which takes far fewer calls; each photo is seen smaller.
- **Local model:** SigLIP 2 (Google, Apache-2.0) run on this computer: free, with no
  account, and no photo leaves the machine. It suggests **keywords only**, picked from the
  catalog's own: no captions, ratings, new keywords or places, and it cannot Locate.
  *Download* fetches it once from huggingface.co (about 1.5 GB), into
  `%LOCALAPPDATA%\c1studio\models` (`~/.local/share/c1studio/models` on Linux), for every
  catalog. It needs no graphics card: about a quarter of a second per photo on a laptop.
  It suggests keywords in two ways, the first by far the better:
  - **From the photos you keyworded.** *Your keywords › Learn from the rest* has the model
    look once at every keyworded photo (about four a second; it can be stopped and goes on
    from where it was). A photo then gets the keywords of the 30 keyworded photos most like
    it, the closer counting for more: a keyword is suggested when at least *Suggest* (25 %
    unless you change it) of them have it. This is how it comes to know your names, places
    and private words. On a catalog keyworded over years, about six such suggestions in ten
    are right. Press it again after keywording more photos.
  - **From a keyword's name alone,** for keywords few photos have yet: each is scored
    against the photo, and those scoring at least *Or* (3 % unless you change it) are
    suggested too. The model is sparing with single words and often wrong under 3 %; names
    of people and events mean nothing to it. Polish names work as well as English ones. The
    first run works out every keyword once (about a minute for 600) and keeps the result.

  Eight keywords at most are suggested. The review card shows *40% alike* for a keyword
  from look-alike photos, and a bare score for one from its name alone.

**Photo sent:** Capture One's thumbnail (its own render of your edits, about 450 pixels; the
default) or the preview (up to 1568 pixels, more detail, but its colours are matched by the
app and can be off). A photo without the one chosen gets the other.

**What a description holds:** caption (in English, Polish or both), headline, subject,
keywords from the catalog, up to three new keywords, a rating, quality and composition, and
the place. **Keywords offered** chooses the keywords the model may pick from: untick one to
leave it out with all below it, and *Leave out keywords named only with numbers* (on unless
you turn it off) drops levels like 01, 02 or 2023. The 400 most used names go with each
call. **Prompt** shows the instructions, which you can change, and the full prompt sent.

**A run.** Pick photos in the strip and press *Describe N photos…*: the estimate says how
many photos and calls it takes, which were described already with this model and prompt
(left out unless *again* is ticked), and what it costs on the API. *Describe* starts it in
the background. The run line says what is happening (for a sheet: making its image,
waiting for the answer, trying again) and for how long; **Details** shows each call at work
with its photos, **Show sheet** for the sheet as sent, and a log of the run that stays
after it ends. An answer that breaks off is tried again, up to three times. *Stop* ends it;
answers already in are kept.

**Review.** Each photo gets a card: what it has now above what is suggested. Keywords from
the catalog start ticked, new ones are dashed; a caption, headline or rating it already has
is replaced only when ticked, and the card says what would be overwritten. The place comes
level by level with how likely each is; levels at or above *Settings › AI › Place* (80%
unless changed) start ticked where the photo has none, and a position is given only to a
photo without one, marked ≈. **Accept** queues the ticked parts as edits (*AI* in the
history; Ctrl+Z undoes them), **Reject** sets the card aside; *Accept N* above a confidence
and *Reject all* do every card. The tabs *To review*, *Accepted*, *Rejected* and *All* keep
them.

**Locate.** *Locate* in the AI tab asks only where photos were taken, told what the photos
taken around them say (positions before and after, places written nearby, the trip). Photos
taken one after another at one place go as a **scene** and get one card: it shows the first
nine of its photos, and *+N more* opens it to all of them (*Fewer* closes it). On a locate
card:

- **Why it wasn't placed.** A photo the model could not place says *No place found* with
  the model's reason (a generic interior, clues that disagree…), the landmark it saw and its
  clues. A photo placed only in part (a city, no location) has the reason under its levels.
  The run's log in *Details* has a line per photo, or one per sheet or scene (*Sheet 3:
  answered in 41 s, 12 located, 2 with no place found: …*). Each photo's reason, clues and
  file names are in `events.log` (in the catalog's folder, see
  [Where things are kept](#where-things-are-kept)), as `Locating photo 812: no place found:
  …`. An answer in prose instead of the form asked for is quoted in the error (*the model
  said: "…"*).
- **Show on map** opens the Map tab with the card's photos picked, in place of what was
  picked (the map's note says so), so *Put N picked photos here* and dragging work on
  them. A card to review goes to its pin with the circle it may be off by, and the pin's
  card opens: accept, reject or drag it there. An accepted or rejected card goes to the
  area of its position with no pin card (an accepted photo's own pin shows where it is
  now). A guess with no position goes to the place it names, if the built-in gazetteer
  knows it. Esc, or moving the map yourself, stops a *Show on map* still on its way.

**Correcting a card.** Each place level is a box holding the model's name: write another,
or pick one of the catalog's names from its list (those under the levels above come first).
A name picked fills the levels above from the catalog, and the country code follows the
country. *+ keyword* adds keywords the model missed (a new one is added to the keyword
tree), and a click on the stars gives another rating.

**Reviewed.** Every card accepted or rejected is kept, with what was taken, until you
remove it; a photo reviewed again keeps only its last review. *Reviewed* lists them newest
first with what you changed: a place level renamed, keywords added or taken off, a caption
or headline rewritten, the rating changed, or rejected. Show *All*, *Corrected*,
*Rejected* or *Accepted as suggested*; tick reviews to remove them.

**Lessons.** *Refine the prompt* sends the ticked corrections, or all listed (the 200
newest at most), to Claude as text, no photos: with the API key if there is one, else
Claude Code on your plan. It proposes up to 15 lessons, each with why, such as *Write
Polish region names in Polish: "Małopolska", not "Lesser Poland Voivodeship"*. Edit them
and *Use these lessons*, or leave them. Lessons follow the instructions in the prompt and
can be changed in *Settings › AI › Prompt*; photos described before still count as
described. The refine call's cost counts in the total spent.

## Writing to Capture One

Nothing is written to the catalog until you ask, or turn Autosave on.

**Write to Capture One…** (in the footer) first reads the catalog, then lists:

- **Changed in Capture One too:** fields edited both here and in Capture One. Choose
  *Keep mine* or *Take Capture One's* for each, or for all at once. Nothing is written
  until every one is settled.
- **Keyword changes:** tree changes, written first.
- **Album changes:** albums, smart albums and groups made, renamed, given a new rule or
  deleted, written next (photos put into a new album need it to exist).
- **To write:** each edit, with the old and new value.
- **Cannot be written:** edits Capture One can no longer take (the photo is gone), with
  *Drop these*.
- Edits Capture One already matches leave the queue.

*Write N edits* works only on a catalog the app can write (see
[Versions](#opening-a-catalog)) and while **Capture One is closed**: it keeps the catalog in
memory and would overwrite the changes. Close it and click *Check again*. Before
writing, the catalog is backed up; the dialog shows where. *Undo all…* throws the whole
queue away.

**Autosave** (footer checkbox, off by default, remembered per catalog) writes the queue
by itself 8 seconds after your last edit, whenever Capture One is closed, under the same
rules and backups. The footer says what it is doing: waiting for Capture One to close,
saved N edits at a time, or paused for conflicts; click it to settle them. A pause or a
failure is not retried until you edit again.

**Backups** go to `%LOCALAPPDATA%\c1studio\<catalog id>\work\backups\`. Writes in a row
within an hour share one backup as long as nothing else changed the catalog in between;
the newest five are kept.

**Restoring a backup.** *Backups…* in the source menu (click the catalog name at the top
left) lists them, newest first, with when, how long ago and how big. *Restore…* asks
first, then puts the catalog back as it was then: everything changed in it since, in
Capture One or written from here, is undone. As with a write, Capture One must be
closed. The catalog as it is now is backed up first and shows at the top of the list
(*before restoring the backup of …*), so a restore is undone by restoring that one.
Edits queued in the app stay queued, and are checked against the restored catalog when
you next write.

The queue is saved with the library and survives restarts.

## Photo folders

C1 Studio can also open plain photo folders, with no Capture One catalog. A photo folders
source is a named set of folders, scanned recursively, holding JPEG, PNG, TIFF and camera
raw files. The window is the same: search, the sidebar, the grid, the viewer and the
details panel work as they do for a catalog. This section covers what differs.

**Making a source.** Choose *New photo folders…* in the source menu. The dialog asks for:

- **Name:** what the menu and the window title show.
- **Folders:** *Add folder…* picks one, *Remove* takes it out. Every photo in a folder,
  and in the folders below it, is listed. A label, if you give one, is shown instead of
  the folder's name.
- **Leave out:** one pattern per line, matched against each path below its folder, with
  `/` between folders. `**/tmp/**` leaves out every folder called `tmp`, and `*.tmp`
  every file whose name ends in `.tmp`. A folder that matches is not entered. The
  `.c1studio` and `.previews` folders are always left out.
- **Thumbnails and previews**, and **XMP**: see below.

*Save and open* saves the definition and opens the source. The definition is a
`.c1folders` file, by default in `%APPDATA%\c1studio\sources`. Its path is the source's
location. To open one made earlier, choose *Open photo folders…* in the source menu.

**Renaming and moving.** The source keeps its data under an id stored inside the
`.c1folders` file. Renaming the source, or moving the file, keeps everything: edits,
albums and the rest of its data.

**Editing the folders.** *Edit folders…* in the source menu changes the folders, the
excludes, where images are kept and the XMP options of the open source. *Save* reads the
source again. Removing a folder keeps its photos' edits in the app; they come back if the
folder is added again.

**Rescanning.** The folders are read when the source opens, and again on *Rescan*, in the
source menu or the button in the footer. Files whose path, size and modification time are
unchanged are not read again. Between scans the library is not checked against the disk.
The footer shows the progress of a scan.

**Moved and renamed files.** A photo keeps its id when its file is moved or renamed, or
when its folder is removed and added back. So its rating, keywords, albums and places stay
with it. Files are told apart by their size and a hash of their first and last 64 KB, and
by the whole file where two files share those. A copy made while the original is still
there is a new photo. So is a file that is both moved and changed between two rescans.

**Offline drives.** A folder that cannot be reached, such as a drive that is not plugged
in, makes its photos offline. So does a folder that is empty although it held photos
before, such as an empty mount point. Nothing is removed in either case. Offline photos
keep their edits, show dimmed in the grid and carry an *offline* tag in the details
panel. The footer says how many folders are offline. When the drive is back, choose
*Rescan*.

**Thumbnails and previews.** The app makes its own. Thumbnails, 450 pixels on the long
edge, are made in the background after a scan. A preview, 2000 pixels on the long edge,
is made when a photo is opened in the viewer. A JPEG up to 3 MB, with its long edge up to
2560 pixels, is shown from the original, with no copy made. A raw file is shown through
the JPEG its camera embedded.

**Where they are kept** is set in the dialog:

- **Central** (the default): in the app's data folder,
  `%LOCALAPPDATA%\c1studio\folders-<id>\work\images`. It has a size limit of 4 GB by
  default; leave the field empty for no limit. Over the limit, the least recently used
  images go first, previews before thumbnails.
- **Per root:** in a `.c1studio` folder under each root, so the images travel with an
  external drive.
- **Beside the file:** in a `.previews` folder next to each photo.
- **Custom:** patterns of your own, for thumbnails and previews. The tokens are `{data}`,
  `{root}`, `{dir}`, `{relpath}`, `{name}`, `{stem}`, `{ext}`, `{hash}` (or `{hash:N}` for
  its first N digits), `{tier}` and `{size}`. A pattern must end in `.jpg`. Save stays off
  while the patterns would give two photos one image file, or put an image on a photo;
  the dialog says which.

Only the central store is trimmed. The other stores are yours and are never trimmed.
If the source is open and the place of the images changes, the dialog asks whether to
*Move existing images* or to *Make them again*, which deletes the old ones to be made as
photos are shown. Changing only the size limit asks nothing.

**XMP export.** Edits are kept in the app whatever the XMP options. Both options are off
by default.

- **Write XMP:** after each write, a Lightroom-style sidecar is written next to each raw
  file: `DSCF0001.xmp`, or `DSCF0001.RAF.xmp` if *Sidecar file name* is set to the second
  form (used by darktable). The sidecar gets the rating, colour label, keywords, IPTC
  fields, place and GPS. An existing sidecar, such as one from another program holding
  develop settings, is merged, so what is in it stays. An existing sidecar that cannot be
  merged is left alone.
- **Allow changing original JPEG, TIFF and DNG files:** the XMP goes into those files
  rather than a sidecar. This needs *Write XMP*. Raw files still get sidecars. Without
  this option, original JPEG, TIFF and DNG files are never touched. PNG files never get
  XMP.

Lightroom reads XMP only when it imports a photo, or when you choose *Read Metadata from
Files*. So this is an export for another program to pick up, not a sync. A file that
cannot be written does not undo the edit.

**Edits.** Edits are queued as they are for a catalog. They are written with *Write to the
photo folders…* in the footer, or by themselves with Autosave on. They go to the app's own
store for the source, and the original files change only as the XMP options allow. Ratings,
colour tags, keywords, IPTC fields, place, GPS and albums can all be edited. Albums,
groups and smart albums work as they do for a catalog. The folders show in the Albums
section as read-only collections.

**Backups.** Before each write, the app saves its own edits for the source in
`%LOCALAPPDATA%\c1studio\folders-<id>\work\backups\`. The newest five are kept. Restore one
from *Backups…* in the source menu, as for a catalog. A backup holds the app's edits, not
the photo files.

**The command line.** `c1cat folders init` makes a definition, and `c1cat --source FILE`
opens one. See [CLI.md](CLI.md#photo-folders).

**Not in this version.**

- Moving, renaming or deleting files on disk.
- More than one source open at once.
- Full raw development: a raw file shows the JPEG its camera embedded.
- HEIC, video and CR3 files: they are not read.
- A file watcher: changes on disk show up at the next rescan.

## Projects

New to projects? [Projects, step by step](projects/README.md) walks through the whole
process, from a story to a book or an exhibition, with a clip for each step.

The **Projects** tab puts photos in order: a book, an exhibition, a photo story. These are
the app's own projects, kept in the library (`library\projects.redb`). They are not
Capture One's projects (the groups of albums in the Albums tree), and nothing in them
changes the catalog until you export a version as an album (see below).

A project has **versions**. Each version has a **pool** of candidate photos and a
**sequence** of chapters, and each chapter holds slots. A slot holds a photo (with any
alternates stacked under it), a *Missing photo* (room for a photo still to be found or
taken, with a description) or a text. Blank pages and breaks are a book's own (see *A book:
the spreads*); a blank page or pause put in a sequence before 0.13 moved into the
version's books, at the same place, the first time 0.13 opened the projects (one step
*Layout moved to editions* in the version and in each book; Ctrl+Z in the version puts
them back in the sequence, and the books that took them over still show them once). A
version with a book this build cannot change keeps them in its sequence. Every change to a version is one step of its history: Ctrl+Z and Ctrl+Y
(or ↶ ↷ in the tab's bar) undo and redo it, version by version.

**The bar.** *Project ▾* opens, makes, renames or deletes a project (deleting asks
first). The version button (*Version 1 · Draft ▾*) shows every version as a card (see
below). *History* and *Compare* beside it are below. The slider
sets the tile size of the Story tab, and so do Ctrl+wheel over the sequence, Ctrl+plus and
Ctrl+minus; at its left end, with *Fit* or with Ctrl+0, the whole sequence is on screen,
and at its right end one tile is as big as the board. Big tiles show the preview, as the
grid does, a moment after scrolling stops.

**Tabs: the story and its books.** Under the bar is a tab for the **Story** (the version's
sequence, which every book follows) and one for each book laying the version out (*Book:
Zine*, *Book: Hardcover*), each with an amber count of the changes it has of its own
against the story. *+ Book* makes a book of the version: it asks for its name and whether it is a *Zine* or a
*Photo book*, with the page size, the binding and whether it has a cover. Right-click
a book's tab (or Shift+F10 on it) to *Duplicate* it (a copy with its changes, which then
goes its own way), *Rename…* it, point it at another version (*Lays out ▸*: its tab moves
to that version, and the app goes with it) or *Delete…* it (asked first). The books of the
project's other versions are under *N in other versions ▾* at the right: one picked opens
its version and its tab. The ← → keys move between the tabs, as in any tab list, and the
tab open is kept per project. How pages pair on spreads is each book's (*Book setup*),
so the Story tab is the sequence as tiles alone.

**Room to work.** Books and exhibitions open with room for the page or wall. *Browse
library* (Ctrl+J) shows or hides the library grid below the editor. *Project photos* (Ctrl+Alt+B)
toggles the pool of candidates. The library sidebar stays hidden in Book and Walls.
These choices are remembered separately from Story. In
Story, drag the bar above the grid to change its height or click the thin bar to reopen
it. *Focus* (F) hides surrounding panels temporarily. F again or Esc returns to your
previous layout. Your library selection is still there when you return to Photos.

**Adding photos.** In an empty Story, choose photos in the grid, then click *Add selected
photos* to put them in the first chapter. *Keep as candidates* adds them to the pool
without placing them. Ctrl+Z undoes the addition. Drag photos from
the grid into the sequence (between two tiles, or onto a chapter's end) or onto the pool. Or
right-click photos in any tab and choose *Add to project…*: pick the project and version,
whether they also go at the end of its sequence, and which other versions' pools get them
too. An album's right-click menu has *Add its photos to a project…*.

**The sequence.** Click, Ctrl+click and Shift+click pick tiles; the arrows move the focus.
Drag tiles to move them: a drop always goes between two tiles, the ones nearest the
pointer (in the gap between them too), and a thick bar there, with the two tiles moved
apart, shows where. To stack them onto a photo as alternates instead, hold the pointer
still on the middle of its tile for half a second, or hold Alt: the tile dims under
*+ Alternate*. Several picked tiles move together and keep their order. The list scrolls
when you drag near its top or bottom. Without the mouse:

- Alt+← Alt+→ move the picked slots one place; at a chapter's edge they cross into the
  next one first.
- Right-click › *Move to position…* and *Move to chapter ▸*.
- Ctrl+X, then Ctrl+V after another slot.
- Delete takes the picked slots out of the sequence; their photos stay in the pool.
- `n` inserts the pool's next unused photo after the focused slot; right-click › *Insert
  after this ▸* inserts a *Missing photo* or a text.
- A *Missing photo* is filled from the pool: drop a pool photo on it (more than one: the
  first is shown, the others are its alternates), or right-click it › *Fill from pool…*,
  pick a photo in the pool and press Shift+Enter. It is filled in the version's sequence,
  so every book of the version shows the photo.
- Enter opens the focused photo in the viewer; ← → step through the sequence's photos.

A chapter's title and note are edited in place (one with no title is called *Part 1*,
*Part 2* and so on); its ⋯ menu moves it, adds one after it or deletes it. Right-click › *New chapter from here* splits a chapter. After each move the
status line says what happened (*Moved 12 → after 07*), and so does a screen reader.

**Alternates.** A slot with alternates shows a counter (*1/3*). Click it to see them in a
strip under the tile and choose one; × takes one out of the slot (it stays in the pool),
*Unstack* gives each a slot of its own. `[` and `]` switch the focused slot's photo
without opening the strip. `s` stacks the picked photo slots onto the first of them.

**The pool** is labelled *Project photos*. With several versions, *New photos go to* sets which pools receive additions. Each photo says how this version uses it (*in
sequence*, *alternate*) and which other versions use it (*in Version 2*); *Unused in Story*
leaves out the photos the sequence uses. Its photos can be made bigger: drag the pool's
left edge to widen it (the arrow keys move the edge too, Home or a double-click resets
it), and make its photos bigger or smaller, 1 to 5 a row, as the grid's tiles are sized in
the header: − and + around a slider (bigger to the right), the number per row beside them,
Ctrl+wheel over the pool, or Ctrl+plus and Ctrl+minus (Ctrl+0: 3 a row again). Both are kept.
Double-click a photo (or Enter) to open it in the viewer; ← → step through the photos the
pool shows, Esc comes back. Drag a photo into the sequence, or press Ctrl+Enter (or
right-click › *Add after the focused slot*) to put it after the focused slot. Shift+Enter (or right-click › *Add as
alternates of …*) stacks it onto the focused slot, as a drop on the tile's middle does;
photos from the grid get there through the pool. Drop a tile on the pool to take it out of
the sequence. Delete (or right-click › *Remove from the pool…*) asks first.

**Versions and their pools.** Each version keeps a pool of its own. A photo added to one
goes to the others too, by the project's setting *New photos go to: every version* (or
*this version*), at the top of the pool; *Add to project…* can choose otherwise each time.
Only their pools: their sequences stay as they are. A version whose *Receives pool
updates* is off (in the version menu) is left out of *every version*. Removing photos from
the pool or changing a photo's note asks which versions it is for, and:

- a photo a version's sequence uses (shown or as an alternate) stays in that version's
  pool, and the status line says where it was kept;
- a note reaches a version only where its note on the photo is still what this version's
  was; where it differs, the app asks before replacing it.

**Versions.** The version button in the bar opens the project's versions as cards: each
with its cover, name, status (*Draft*, *For review*, *Final*), how many photos it shows,
when it was last edited and where it came from (*from Version 1 · 3 Dec*; *from Version 1
(deleted)* once that one is gone), under the version it was made from. The open one is
outlined. Click a card to open its version; its ⋯ opens it, compares it with the open
one, duplicates it, renames it, sets its status or deletes it (asked first; a project
keeps one version at least). Below the cards: **+ New version** (a copy of the open
version as it is now, which then changes on its own), *New version with alternates…*,
and the open version's own *Export to Capture One album…* and *Receives pool updates*.
Esc closes the cards.

**History.** *History* in the bar shows the open version's history at the left, newest
first under day headings, as **sessions** of work: the edits made with no pause longer
than 20 minutes, on one day. A session says when it was (*14:05–14:40*), how many edits it
had, what it changed in the end (*3 moved · 2 added · 1 alternate chosen*: a move and its
move back count as nothing) and the first photos as it left them. *NOW* marks the state
the version is in.

- **Checkpoints.** *Save checkpoint…* at the top (by *Now*) names the state the version is
  in (*before the printer*); the session ends there, and shows as a checkpoint: a
  bookmark, its name and a bigger cover. *Rename…* there renames it; a blank name takes it
  off. Setting a version to *For review* or *Final* names the state it is in so, unless it
  has a name already. Names are not undone.
- **Looking back.** Click a session (or ↑ ↓ to it) and the board shows the version as that
  session left it, read-only, marked against now: − gone now, ↔ moved, ≈ another
  alternate shown now, ✎ a note or text changed, and the photos added since in a row of
  their own above. *Within this session* marks what the session itself changed instead:
  + added, ↔ moved, and the photos it removed above. Read-only means the keys too: Ctrl+Z,
  Ctrl+Y and the keys that edit do nothing there (the status line says so) until Esc or
  *Back to now*.
- **Restore this** (above the board, or *Restore to here* in a change's ⋯) makes the version
  as it was then the version's state, as a new step at the top of the history (*Restored
  to “before the printer”*): nothing is deleted, the steps between stay in the history,
  and one Ctrl+Z goes back to the state before the restore.
- **Save as new version…** makes a new version from the state looked at; the version
  itself stays as it is. It works on a version this build cannot change, too.
- **Each change.** ▸ (or →) opens a session to its changes, one per row, each with one ⋯:
  *Preview*, *Restore to here*, *Name…*, *New version from here…*. *Show every change*
  opens every session.
- **Undone edits** stay in a row of their own by their session (*3 undone edits*), which
  opens to them: each can be looked at, restored or made a version, as any other.
- *Show older sessions* at the bottom reads 30 more; the oldest row, *Made*, is the version
  as it was made (from which version, for a copy).

**Alternates as a version.** *New version with alternates…* (in the panel or the version
menu) lists the slots with alternates, each with its photos; click the one to show in
the new version, name it and *Make the version*. It is a copy in which those slots show
the photos picked; one Ctrl+Z there shows the ones of the version it came from.

**Comparing two versions.** *Compare* in the bar puts two strips in place of the
sequence: A, the open version, and B, the one it was made from at first (any other from
the list). A tile B added is marked +, one it took out −, one it moved ↔ and one whose
photo, alternates, text or note it changed ≈, on both strips. Under them, *What B has that
A does not* lists each change; click a marked tile to tick its change. Tick the ones to
bring over (or *select all*) and *Apply selected to A*: they become one change in A's
history, which one Ctrl+Z takes back; B stays as it is. A slot leaves A only by its own
*Removed* change: a chapter B removed, ticked alone, goes, and its slots stay, in the
chapter before it. If A or B changed since they were compared (in another window, say),
nothing is brought over: they are compared again, and the ticks stay only on changes that
are still what they were; check them and apply again. Versions made from one another
are matched slot by slot; two that share no slot, by their photos. Changing A opens that
version, ⇄ swaps the two, and Esc or *Compare* again goes back to the sequence.

The strips zoom as the sequence does, to a size of their own (kept apart from the
sequence's): the slider in the comparison's head, Ctrl+wheel over it, Ctrl+plus and
Ctrl+minus, and *Fit* or Ctrl+0 for both strips across the view (or as near as tiles that
still show their mark get). At most the two strips and the list under them fill the view;
the list keeps a few lines and scrolls on its own. `F` (or *Focus*) gives the comparison
the whole window, for bigger tiles still. Big tiles show the preview rather than
the thumbnail, as the sequence's do. The strips scroll together (the wheel over one scrolls
it across), so a position in A stays over the same position in B. The arrows move between
tiles (↑ ↓ to the other strip), Space or a click ticks a marked tile's change, and Enter
or a double-click opens the tile's photo in the viewer; Esc comes back to that tile.

**What became of a photo.** A photo trashed, hidden or offline since it was added is marked
so on its tile and in the pool. One no longer in the library keeps its file's name, shown
in place of the thumbnail.

**Exporting a version as a Capture One album.** *Export to Capture One album…* in the
version menu puts the version's photos into an album, in the version's order, and sorts
the album by hand (*Sort: Manual* in Capture One). A slot with alternates gives the photo
it shows; placeholders and texts are left out, and a photo in two slots goes where it comes
first. Choose where it goes: the album the version went to last (remembered per catalog,
and offered only while it is still there under the same name and place; renamed, moved or
deleted, the window says it is not found, to choose again), another album, or a new one
(at the top level or in a group or Capture One project).
Before anything is queued the window shows the plan: how many photos go in and how many
are there already, the ones left out and why (no longer in the catalog, in Capture One's
trash or the app's, file offline; hidden photos are exported), and the photos in the
album that are not in the version. Those stay, after the version's photos, unless you
choose *take them out of the album*, which asks once more and lists them; just those are
taken out, and if the album has changed since, the export stops and asks you to look
again. A photo of the version that is left out (trashed, offline) but is in the album
stays where it is. *Also write captions* writes the slots' notes as those photos'
captions in Capture One (the project has no caption of its own yet); the window says how
many captions there it would replace, and a note that is the caption already is left
alone. Nothing is queued unless all of it can be.

The export is queued like any edit: *Write to Capture One…* (or autosave) writes it, with
Capture One closed, the album and its order in one write. Exporting again later puts the
album in the version's new order, adds what is new and (if asked) takes out what is no
longer in it. Capture One keeps one place per image, so two variants of one image share it,
where the first of them goes; the window warns when a version has both. Dragging photos in
the album in Capture One afterwards changes only Capture One's order, not the version.
This works with Capture One 16.8 and 16.9 catalogs; the order was checked in Capture One
16.9.1 only (16.8 catalogs have the same tables and are written the same way). On older
ones, and with photo folders, the window says the order cannot be written. The album's
other photos keep the order the app gives them: by number if it is sorted by hand, else
by date (undated photos last, oldest or newest first as the album is sorted) or by file
name, ties by file name; that Capture One shows an album sorted by date or name in just
that order was not checked.

**A book: the spreads.** A book's tab lays the version out as a book: the spreads above,
the **story strip** under them and the pool docked at the right. A book keeps only what
you changed in it; every other spread is laid out from the story each time, so a slot
moved in the story moves in the book at once. The strip of small spreads under the spread
shows every spread (a pin on the ones you changed, a mark on the ones to look at again); a
click, ← →, Page Up, Page Down, Home and End go from one to another.

Changes in *Book setup* take effect immediately. Choose *Done* to close it. In
*Format…* and *Room settings*, choose *Apply* to keep changes or *Cancel* to discard them.

*Book setup ▾* in the book bar holds what is this book's alone: *First page* (right, as
a book opens, the inside cover facing it, or left), *Chapter start* (below) and *Pairs*:
*Facing pages* (photos on both pages, as the template rhythm lays them) or *One photo per
spread* (each photo on a right page of its own, the left one blank). A book made before
this setting lays out facing pages, as it did. *Default layout* is the layout of every photo page
that has none of its own (below): *Whole photo* (new books: all of the photo, as large as
the margins allow), *Margin* (fills the page within the margins, cutting what does not
fit), *Full bleed*, *Window*, or
*Varied* (Whole photo, Window, Whole photo, Full in turn, by each photo's shape: Window
only for a landscape photo, and Window or Full only where it cuts a quarter of the photo
or less, else Whole photo). A book on the Varied of 0.14.0 or before keeps it as *Varied (classic)*
(Margin, Window, Margin, Full in turn, whatever the shape) until you pick another; then it
is gone from the list. A book made before page layouts shows
*Classic rhythm* there and looks exactly as it did: spread by spread, on the old rhythm of
templates (Blank facing Window, 2 tall facing Margin, a photo across the spread, Margin
facing Blank, 2 wide facing Full, Window facing Window; a run too short for the next one
gets a spread that fits it; the first photo of a title spread full; one photo per spread
on Margin). Once you pick another
default, Classic rhythm is gone from the list. The bar also says whether the book follows the
story (*✓ follows the story*) or how it differs (*N changes vs story ▾*, below), and *N
left out ▾* lists the slots this book leaves out: *Restore* one, or *Restore all*.

**The story strip.** Under the spreads, the strip shows the story in this book's order,
chapter by chapter, each under its title. What the book does of its own is marked on it: ↔
on a slot it puts elsewhere, a slot it leaves out struck through and dimmed, its own blank
and text pages (□, T) and breaks (⤓) as small dashed markers between the tiles (a click
shows the page), and a *Missing photo* dashed. Click a tile and the spreads show its page;
click a photo on a spread and its tile is picked.

- Expand **Story order** if folded. Choose **Reorder by dragging** before moving tiles.
  **Shared Story** updates the version and its following layouts. **This book only** or
  **This exhibition only** keeps the move local. Each layout remembers this choice while
  the project pane is open. Alt+drag always moves locally. The hint follows the pointer.
  New photos join the shared Story. Dropping on a chapter title goes to its start.
- Ctrl+← Ctrl+→ move the picked tiles in the story; Ctrl+Shift+← Ctrl+Shift+→ in this
  book only.
- A tile dropped on Project photos leaves the story in shared mode. In local mode or
  with Alt it is left out of this layout only. Delete leaves the picked tiles out of this book (when they
  all are already, it brings them back).
- A pool photo dropped between tiles joins the story there; dropped on a *Missing photo* it
  fills it (in the story, so every book shows it).
- Right-click a tile: *Leave out of this book* or *Restore in this book*; *Follow story
  order* and *Apply order to story* on a slot the book moved; *Insert blank page after*,
  *Insert text page after*, *Break after*; *Fill from pool…*; *Next alternate*; *Remove
  from story*. Each says what it changes: *story* or *this book*.

A slot moved in the story from the strip goes where the story puts it in this book too:
the book's own move of it, if any, is dropped in the same step. Ctrl+Z in a book's tab
undoes the last change made from the tab, the story's or the book's (a strip drop that did
both is one step); with none left, it goes back through the book's own history. Changes
made in the Story tab are undone there.

**Preview.** Click *Preview* to review the spread without editing marks. Preview is
read-only: use the arrows to turn pages and Esc to return. In the editing view, select a
frame to crop, fit or fill it, and cycle through a photo's alternates. *More typography*
reveals detailed text controls.

**Chapter start.** *Chapter start* in *Book setup* says how this book opens its
chapters: *Continue* (no title pages: the chapter runs on from the one before), *Title
page* (the title on a page where the chapter comes) or *Title spread* (a new spread, the
title on its left page and the chapter's first photo full facing it; the page before is
left blank when needed). A chapter with no title never gets a title page; the app calls it
*Part 1*, *Part 2* and so on. A book from before 0.13 shows what it showed: *Title +
photo* or *Title only* with chapters on new spreads became *Title spread*, with chapters
running on *Title page*, and *None* became *Continue*. To take one chapter's page out of
this book alone, click its title page (the bar says *Chapter page*) and press *Remove
chapter page*, or Delete; *changes vs story* (below) brings it back. Another template on a chapter's title page takes the page out too, and the
chapter starts with that spread; *Reset to template* puts the page back on it, and
*Restore* puts it back on a page of its own before that spread, keeping the spread as you
made it. A title page on a pinned spread, taken out, leaves its page blank until restored.
The sequence and its titles stay as they are.

**A book's own changes.** A book follows its *story*, the version's sequence, as it
changes, and keeps a few changes of its own on top. Right-click a page: *Insert blank page
before*, *after*, *Insert text page before*, *after* (double-click it to type), *Break
here* (the next page starts a new spread) or *Remove break*, *Leave out of this book* (the
page's slots; the story and the other books keep them) and, on a page of the book's own,
*Delete page* (or Delete). Each is put next to the story's slots, so it stays in place as
the sequence changes; when a slot it was next to leaves the sequence (an edit, a change
brought from Compare, an undo), it moves next to the nearest slot left in the book (one step in the book, *Pages kept in place*). *N changes vs story ▾* in
the book bar lists them: *Apply to story* makes a slot moved or left out the story's (the
sequence changes, and every book with it; it is one step of the book tab's Ctrl+Z;
the book's order stays as it was, and a move that only holds with another move of the
book is refused until that one goes to the story first), *Follow story* drops a change from this book, and *Follow story everywhere* drops them
all.

**Page layouts.** The *layout bar* under the spread gives the page shown (*left*,
*right*, or a click on it) a layout of its own: *Whole photo*, *Full (bleed)*, *Margin*,
*Window*, *2 tall*, *2 wide*, *3 wide*, *4 in a column*, *4 grid*, *Text-only page*,
*Blank* or *Spread*. *Whole photo*, *3 wide* and *4 in a column* never cut a photo: each
frame takes its photo's shape, on a pinned spread too, unless you resized it to another
shape. The bar says *Layout · p.N*, and
*own* when the page has one. A layout with more frames pulls the next photos onto the
page; it stops at a chapter's start, a break or a page of the book's own, and the frames
left over stay empty. *Text-only page* and *Blank* on a photo page push its photo on to the next
page. *Spread* lays the photo across a spread that starts on a left page (a blank page
before it when needed). The status line says how many photos were pulled in or moved on,
and how many pages the book gained or lost. *Book default* gives the page the book's
Default layout again. Right-click a page for the same as *Layout ▸*. Layouts of more than
one photo keep room under each frame for its caption, so a caption never lands on the
photo below it or on another caption.

**Photos cut a lot.** A photo that loses more than a quarter to its frame has a mark with
the share cut (*✂ 47%*), and so has its spread in the strip (the most any of its photos
loses). Give the page *Whole photo* to show all of it, or set the crop by hand
(double-click): a crop of your own is not marked. The mark is never exported.

A photo page's own layout is kept by the photo that leads the page, so it follows that
photo when pages move (a blank page inserted before it, a photo taken out of the story).
When its photo leaves the story the layout waits, unused, and comes back with an undo of
the story. A text or blank page's own layout is kept by its page number, and is dropped
when that page no longer holds such a page; the status line says so. *N changes vs story
▾* lists each (*Layout of the page of DSCF2731: 4 grid*, or *Layout of p.N: …*); *Follow
story* gives the page the book's default again. A book saved before 0.14.0 moves its
layouts to their photos at its next edit.

To give several pages one layout, pick them: Ctrl+click a page to pick it (or let go of
it), Shift+click picks every page from the last one picked to this one, across spreads;
the page menu has *Pick all photo pages of this chapter* and *of the book*. The bar then
says *Layout · N pages* and gives them all the layout in one change (one Ctrl+Z); each
page follows the photo it started with, so the pick stays on the same photos. *Book
default* gives them all the default again. The spreads in the strip with pages picked
are marked ✓; Esc or × lets go of the pick. Shift+F10 (or the Menu key) opens the page
menu from the keyboard. Pages on a pinned spread keep their templates and are not picked.

On a pinned spread, or a page that takes no layout (a title page, a page of the book's
own), the bar sets a *Template* for the page instead, which pins the spread: photos that
no longer fit go on to the next spreads, and empty frames take the next photos.
Click a frame to pick it; drag it to move it, or drag a corner to resize it. It snaps to
the margins, the middle of a page and the other frames' edges (shown by pink lines),
otherwise to a 5 mm grid, and stays 15 mm at least. Alt and a drag onto another photo
swaps the two (their captions go along). A change like these *pins* the spread: it stays
as you made it whatever happens to the sequence, and *Reset to template* lets it follow
the sequence again. The arrows move the picked frame 1 mm (with Shift 5 mm), Ctrl+arrows
resize it, Alt+← → swap its photo with the one before or after it, Esc lets it go. Tab
and Shift+Tab pick the frames in turn from the keyboard. Esc during a drag cancels it.
Some Linux window managers take Alt+drag for moving the window: there, Alt+← → swap.

A double-click on a photo (or Enter) crops it: the whole photo shows, faint, around the
frame; drag to move it, drag a corner (or the wheel, `+` `-`) to zoom. The bar shows the
zoom and offers *Fill*, *Fit* and *Centre from C1* (centred on the photo's subject).
Enter or a click outside keeps the crop, Esc leaves it as it was. A crop belongs
to the photo, not to the page: it does not pin the spread. A photo smaller than its frame
needs is marked with its resolution (orange under 300 ppi, red under 200). `[` `]` show
the slot's other alternates in this book only (*1/3*), leaving the version as it is.

Each photo has a caption frame with the photo's number, moved by its ⠿ grip. Click it to
type: the text starts as the photo's caption in Capture One, and the bar says whose it
is (*from Capture One*, *changed in this book*, *no caption in Capture One*). *Restore
from C1* goes back to Capture One's; *Save to C1* queues the book's text as the photo's
caption, written with the other edits. A text page takes its words by a double-click.
While typing, Enter keeps the words, Shift+Enter starts a new line and Esc leaves them as
they were; spell check marks words as you type.

**Captions.** A picked caption's box has corners: drag one (or Ctrl+arrows) to size the
box, which pins the spread. The box grows down when its words need more room, so a
caption is never cut off; it is marked only when it runs off the page or over a photo.
All captions share the size set for them in *Text styles*; one caption set to *Auto*
fits its box, but never under 6 pt (its box grows instead). A caption on a photo gets a
light box behind its words. *Book setup › Captions*, the Captions kind in *Text
styles*, and *Hide all captions* in the text bar choose between Capture One's captions,
only those typed in this book, and none.

**Texts.** *Book setup › Text styles…* sets the look of each kind of text: *Chapter
titles*, *Text pages*, *Added texts*, *Captions* and *Page numbers*. For each: the font,
the size in points (empty: the book window's size, which follows the page), colour,
**B** bold, *I* italic, a weight menu for families with more than regular and bold,
letter spacing (in thousandths of the size), **AA** capitals (whatever case was typed),
alignment across and up and down, line spacing, and **Box**: a colour behind the words
and how solid it is. Titles, text pages and added texts have a default box too, dragged
on the small page. The font list takes a search (arrows and Enter pick): the fonts this
book uses come first, then faces made for books, then *Serif*, *Sans serif*, *Script*,
*Display* and *Monospace*, each name shown in its face. Each change goes to the book at
once, and a run of changes is one step to undo.

Clicking a text on a spread (a caption, a title, a text page, a text frame) puts the
**text bar** above the page, beside *Text*, with the same controls for that text only, over
its kind's look (*Box* puts a colour behind the words): it is then marked *own*, and *As its kind* goes back. A size can be
*Auto*: as large as fits the text's box, growing as well as shrinking. *Hide*, or the eye
at a text's corner, leaves the text out of this book and its exports; *Hidden texts*
shows hidden ones faint and hatched. To add a text, press **T** (or *Text* in the bar above
the page), click where it goes and type; drag instead of clicking to draw its box. A
double-click on an empty place starts one there too, and so does *Add text here* in a
page's right-click menu. Enter keeps it, Shift+Enter starts a new line, Esc leaves no
text. It is in the *Added texts* look, white over a photo. Delete (or *Remove
text*) takes it away, and it stays when its page takes another layout. A frame being
moved snaps to the pages' centres, to other frames' centres and to equal gaps between
frames (the gaps matched are marked in pink); texts can be made as small as 5 mm. A
double-click (or Enter) on a missing photo's frame types its note, which every book of
the version shows.

A text nearer the trim than 5 mm, or reaching past it, is outlined in orange, and the bar
says why (*It is 2 mm from the page's edge: keep texts 5 mm in, the cut may wander*);
the export warns about it too. The book's own layout keeps captions 5 mm in.

**How many pages.** The book's bar says how many pages the book has. With *Book setup ›
Binding* on *Stapled* it also says how many a booklet still lacks, as a folded sheet has
four pages (*35 pages · 1 more for a stapled booklet*); on *Glued* pages come in twos.
Click it to add the blank pages at the end, or to go to the pages too many. You can also
leave it: *Export…* adds blank pages when it makes a booklet.

**The cover.** *Book setup › Cover* (or *Cover* when the book is made; a zine starts with
one) puts four pages round the book: the front cover, the inside front, the inside back and
the back cover. The strip shows them in reading order, the front first and the back last;
the inner two are on the first and the last spread where those have an empty page, else on
their own. Click one and the layout bar offers what it shows: *Photo and title*, *Full
(bleed)*, *Whole photo*, *Title only* or *Blank*. The front and the back also have *Around
the cover*: one photo across both, shown as they lie open, the back on the left; on a
booklet it is printed whole on the outer sheet. *Choose photo…* takes any photo of the
project (without a choice, the front shows the book's first photo and the back its last),
*Crop* moves and scales it. Double-click the words on the page to type them: the front shows
the book's name until you type another. Click them to change how they look, and drag them
to put them anywhere on the page; *Put back* returns them to the layout's place. *Text*
(T) adds more texts to any page of the cover, as on the book's pages: drag one, or move it with the
arrows (Shift for 5 mm), drag a handle to change its box, Delete to take it out. Tab and
Shift+Tab pick the texts in turn from the keyboard, and Enter types in the one picked.
The cover has no page numbers and counts as no pages of the book. Exports take it: a PDF
and an online zine open with the front and end with the back, and the outer sheet of a
booklet is the cover, any blank pages going inside it.

**Page numbers.** *Text styles › Page numbers* turns them on or off, leaves them off
photos to the edge, chapter title pages and blank pages (new books start so), puts them
at the *Foot* or the *Head*, and says what number the *First page is*; the others count on
from it. The small foot under a page's number shows or hides that page's number by hand,
which wins over the rules and is marked ✋.

*Book setup › Format…* sets the page size (presets A5, B5 JIS, B5 ISO, 20×25, 24×30, 30×30, 30×21 and A4, or any size in
mm), the bleed and the margins (a preset brings margins that fit it, unless you set your
own); *Bleed and margins* shows or hides their guides. Frames
are kept relative to the page, so a new format keeps the layout; pinned spreads are then
marked to look at again, and *Mark reviewed* takes the mark off. Every change in the
book is a step for Ctrl+Z and Ctrl+Y (the book's own, apart from the version's), and a
screen reader hears what each did. Nothing in a book is written to Capture One except a
caption sent with *Save to C1*.

**Walls: an exhibition.** *+ Walls* beside *+ Book* makes an exhibition: the version's story
hung on the walls of a room, drawn to scale (its tab says *Walls:*). It starts with two walls
of 5 × 3 m (*Settings › Walls › New walls* sets their size, layout and gap). The story flows across them as across a book's pages: each wall takes what its
arrangement fits inside its clear room (30 cm at the sides, 20 cm under the ceiling, 60 cm
above the floor), and the next wall goes on; a new chapter starts a wall (*Room settings ▾ › Chapters*,
or *Run on*), and so do a pause in the story and a *Break after* of the walls' own. Prints
that fit on no wall are counted in the bar (*N without a wall ▾*, which says why): add a
wall, make one wider, or let a pinned wall go.

- **The room and the wall.** A strip of the whole room sits on top, every wall at one scale;
  a click picks the wall drawn big below. *View ▾ › One wall* shows the walls one at a time,
  with tabs (*Room* goes back); ← → (nothing picked), Page Up/Down, Home and End go between
  walls either way. *+ Wall at end* appends a wall. *Insert after* places one immediately
  after the selected wall. Automatic placement can move prints onto it. Check the summary
  or use Ctrl+Z to restore the previous arrangement. Wall names stay the same as positions change.
- **Inspect a print.** Hold Ctrl and scroll over the wall, or choose *Zoom in* or
  *Zoom out* in *View*. The menu changes the zoom in steps of 25 percentage points,
  from 100% (the whole wall) to 300%. Drag empty wall space to pan without moving
  prints. Drag a print itself to reposition it. *View › Fit wall* restores the full view.
- **The wall's settings.** The bar over the wall says its name, size and layout, and warns
  when it is pinned or its prints do not fit. A click on its name or *Wall settings* opens its settings
  over the wall: name, size (cm), layout, how a row lines up, gap, *Move back* / *Move on* in
  the room, *Remove wall* (its prints flow onto the walls after it). Each is set as you change
  it; Esc, ✕ or a press on the wall closes them.
- **Arrangement.** Each wall hangs its prints in one of five layouts (the layout's button in
  the bar over the wall, *One row ▾*, or its settings). See *Wall layouts* below.
- **Frames.** Every print hangs in the show's frame (picked in *Room settings ▾*; *50×70, mat 5*
  unless set) or in another of the show's frames, and a show may mix them (with a mat and
  without, of any size). *Frame ▾* in the bar under the wall gives the print picked another:
  one of the show's (★ the show's own, ✓ the one it has, the one you used last first), one of
  your library's (copied into the show) or a *New frame…*; *Apply “…” to every print on this
  wall* gives its frame to the whole wall at once. *Adjust*, or a double-click on the print,
  changes its own size, mat, face or fit without a new frame (see *Frames* below).
  Ctrl+click adds a print to those picked
  (Shift+click the prints between, Ctrl+A every print of the wall): the bar then frames them
  all at once, and Delete leaves them all out. See *Frames* below. *Print list…* lists
  every print with its frame, glass and opening (and whether the photo is fitted or
  cropped), and the frames to order; *Copy* puts it on the clipboard for a spreadsheet.
- **More for a print.** A right-click on a print (or Shift+F10, with one picked) opens its
  menu: *Frame ▸* (the same list), *Adjust…*, *Break after*, *Leave out*, *Reset print* when
  it was moved by hand, *Pick all on this wall*. On one of several prints picked it acts on
  them all.
- **Moving prints.** Gestures are the book's: a drag moves the picked print, snapping its
  centre to the centre line first, then to the wall's middle and to the other prints' edges
  and centres (pink lines), else to a 1 cm grid; the arrows nudge it 1 cm (Shift 5 cm); Alt
  and a drag onto another print trades their places; Alt or Ctrl+← → move it one place in
  the order, onto the next wall too. A drag draws on the screen alone and is saved when let
  go; a drag and the nudges after it are one step for Ctrl+Z. Moving a print by hand, or
  trading, **pins** the wall: it keeps its prints in place whatever the story does, and the
  free prints before it in the story stay on the walls before it. *Reset print* puts a print
  back where the wall would, *Reset wall* lets the wall follow the story again.
- **Adding photos.** Drag photos from the pool onto the wall: they go into the story by the
  print nearest the drop (before it when dropped on its left, after it on its right; by the
  walls around on an empty wall), so every book and exhibition that follows the story gets
  them, and the walls flow on. A pinned wall keeps them where dropped. One Ctrl+Z takes them
  out again. Dropping them on the story strip under the wall works too.
- **The story.** A trade is the walls' own order, a change vs story (*N changes vs story ▾*):
  *Apply to story* makes it the story's, *Follow story* drops it. The story strip, the tile
  menu (*Leave out of these walls*, *Break after*) and Delete work as in a book's tab.

**A book as a file, or on paper.** *Export…* in a book's bar (or in its tab's right-click
menu) writes the book as a PDF, from the photos' large previews (2560 px on the long
side), kept in the file as they are, or as an online zine. First say what it is for:

- **On a screen**: a PDF to read, *Facing pages side by side*, as the book lies open, or
  *One page at a time*.
- **Online**: a zine to page through in a browser (see below).
- **On paper**: printed on both sides, at home or in a copy shop.
  - *One page on each side*, in order.
  - *Booklet, 2 pages on a side*: fold the stack in the middle and staple it. Pages up to
    about A5 on A4, and A5 at its true size on A3 or SRA3.
  - *Booklet, 4 pages on a side*: cut the whole stack across the middle, lay the upper
    half on the lower half with the fronts up, fold, staple. Pages up to about A6 on
    A4, or A5 on SRA3, on half the paper.

  *Home printer* starts with A4, the cover as the booklet's outer sheet and 5 mm left at
  the edge. *Copy shop, or cut by hand* starts with SRA3, pages at full size, the cover
  apart, cut marks and a correction for paper of 120 g/m². *Details* under them sets the paper (A4, Letter, A3 or SRA3), the cover, the
  edge and the rest below; each place remembers its own. *Cover in a file of its own* (for a booklet of a book
  with a cover) writes two PDFs, `Zine.pdf` with the pages inside and `Zine cover.pdf`
  with the cover's one sheet, to print on heavier paper and lay round the rest.

  *Cut marks* are short lines at the pages' corners, on both sides, to trim to once the
  booklet is stapled; photos at the edge run past them, so that no white shows. They need
  about 6 mm around the pages (11 mm with 5 mm left at the edge); without the room the
  window says so and there are none. *Paper weight* corrects for thickness: folded into one another, the inner
  sheets stick out, so their pages move towards the fold by as much and all are even once
  trimmed. *Blank pages* puts those a booklet needs to fold at the end, two in front (when
  it needs two or more), or before the last page, which is then the back (for a book with
  no cover).

  The pages are put on the paper in the order that comes out right once folded, with blank
  pages added where needed. The window shows each sheet's front and back, says how many
  sheets it takes and which edge the printer must flip on, and *After printing* shows the
  steps. Print at actual size (100%), not *fit to page*. *Leave 5 mm at the edge* keeps
  everything where a printer at home can print; *Full size* goes up to the paper's edge.
  Either way larger pages are made smaller to fit, smaller ones keep their size, and
  nothing is cut off. Print a few pages first: printers differ in how they turn the paper.
- **For a print shop**: one page a PDF page. *With bleed* adds the bleed around each page
  and says where to cut.

**Photos** come from the library's previews, or from **final files from a folder**: the
photos as you exported them for print (JPEG, TIFF or PNG), larger and finished. A file is
a photo's when it is named after the photo's original, without its extension
(`DSCF2731.jpg` for `DSCF2731.RAF`), or with more after a space, `_`, `-`, `.` or `(`
(`DSCF2731 bw.tif`, `DSCF2731-2.jpg`); subfolders are looked in too, and where two
originals' names both fit (`DSCF2798` and `DSCF2798_1`) the longer one has the file. A
file of another shape than the photo (cropped otherwise) is passed by. Where several
files fit, the one that looks like the photo's thumbnail is taken (black and white or
colour counts most); where none looks clearly closest, *Needs a look* shows them as cards
beside the thumbnail: click the one to use. A photo with no file there gets one with
*Find file…*, named as it may be; *Chosen among several* lets you check what was taken
by look. The folder and what you chose are kept for each book. **Export waits until every
photo has its file**: or choose the previews again. A JPEG goes in as it is, with its
colour profile, unless it has far more pixels than the print needs at 300 ppi (it is
made smaller), is to be turned (its EXIF orientation), or is CMYK (made RGB, with a note:
colours may look different). TIFF and PNG files become JPEGs, their colour profile kept.
How sharp a photo prints is then worked out from its file.

When exporting the open book, use *Review page* on a warning to close the export
window and go to the first affected page. After editing, reopen *Export…* to check again.

Pages are numbered as the book numbers them (see *Texts* above). Before it writes, the
window says how many pages and photos go in and lists what is wrong: a photo whose preview
cannot be read (its frame stays empty), a placeholder still wanted, a photo with fewer
than 200 pixels per inch or a text under 6 pt at its size on paper, a booklet of more than
15 sheets, likely too thick to staple. After, it also lists a text that does not fit its
frame, a text nearer the trim than 5 mm or past it, and letters no font on this computer
has. *Stop* ends a long export and leaves no file. Each text is set in its font, weight
and slant from the book (a family with no bold or italic face is drawn heavier or
slanted, as the book window does), with letters a font lacks taken from the nearest font
that has them (a Japanese one for Japanese), so a line can break at another word than in
the editor. Photo numbers, empty frames and placeholders are not drawn. Walls cannot be
exported yet.

**An online zine.** *Online* writes the book as a web page that shows it as it lies
open, two pages side by side, turned with the arrow keys, a click on either half, or a
swipe. On a phone, or in a narrow window, it shows one page at a time, with its captions
under the page in a size to read. `#p=7` at the end of its address opens it at page 7. With a
cover, the cover's pages count here too: the front is 1, the book's page 1 is 3.
Write it as:

- *A folder to put on a site*: `index.html`, its pictures in `img/`, and `link.jpg` for a
  link's preview. Upload the folder as it is. The folder must be empty, or one this book
  was exported to before: exporting again replaces only what the export wrote, so other
  files in it stay, and a folder of another book's zine is not written to.
- *One file to send*: one `.html` with the pictures inside, to open in any browser.

Each photo is cut to what its page shows, so what a crop hides is not in it, and made as
large as a screen needs (1600 px on the page's long side, never larger than it is), as a
JPEG without location or camera data. A photo across the gutter becomes two halves that
meet. Texts are text, so a line may break elsewhere than in the editor. The zine carries
the fonts its texts use (in `fonts/` beside the page, or inside the one file), so readers
see the book's faces, except fonts every reader has (Georgia, Times New Roman, Arial,
Verdana, Trebuchet MS, Courier New, Helvetica) and fonts it may not carry: one whose
maker forbids it, one inside a font collection (`.ttc`), or one over 4 MB. The window
names those, and readers without them see another font. It asks nothing of other sites
and works without one, opened from a disk.

*Title* (the book's name when empty) is what a browser tab and a link say; *Rights* is a
line under the pages, such as © 2026 and your name. *More for the link…* has a
*Description* a link shows, the *Author*, the *Web address* the folder will have (so a
link's picture is found by sites that need its full address) and the *Link picture*, the
book's first photo unless you pick another. The title, description, address and picture
are kept for each book, the author and rights for every book. The window says about how
large it comes out; a link shows its picture once the folder is on a site.

### Wall layouts

Every layout hangs the wall's prints in story order. *gap* is the space between prints (and
between rows); *Tops*, *Centres* or *Bottoms* line up the prints of a row. The whole block is
centred across the wall and on the *centre line* (145 cm from the floor unless set in
*Room settings ▾*), and moves up or down only as far as it must to stay inside the clear room (the
dashed line: clear of the sides, the ceiling and the floor as *Room settings ▾* sets). A wall that
follows the story takes as many prints as its layout fits there, and the next wall goes on; a
pinned wall keeps its prints whatever the layout (*Reset wall* lets the story fill it again).

| Layout | What it does | Gaps | Use it for |
|---|---|---|---|
| **One row** | Every print side by side. | Exact. | A short run, a long wall. |
| **Rows** (N rows) | The prints split, in order, into N rows as even in width as can be; each row centred. | Exact across; rows a gap under the tallest print of the row above. | A wall of mixed sizes in two or three bands. |
| **Grid** (N across) | Rows of N, each print centred in a cell the size of the **largest frame on the wall**; a short last row starts at the left. | Even between cells, not between frames: a smaller frame has more room round it. | Frames all one size, columns in line. |
| **Even gaps** (N across) | Rows of N, each print exactly a gap from the next whatever its size; each row centred. | Exact across; rows a gap under the tallest print of the row above. | Mixed sizes, N across, the spacing even; the columns do not line up. |
| **Symmetric** | One row mirrored round the middle: each print as far out as its mirror, a pair as wide as its wider print. | Even between the mirrored places. | A centrepiece flanked by pairs. |

Grid and Even gaps, three across, with a larger middle frame:

```
Grid                          Even gaps
[ ▭ ]  [▉▉▉]  [ ▭ ]           ▭ ▉▉▉ ▭
[ ▭ ]  [ ▭ ]                  ▭ ▭
```

### Dimensions

The centre line is labelled where it runs (*centre line · 145 cm above the floor*).
*View ▾ › Dimensions* draws the measurements on the wall: its width and height
(outside it), the centre line's height above the floor, and the room kept clear under the
ceiling, above the floor and at the sides (in blue, as *Room settings ▾* sets them). With a print
picked it adds what an installer measures (in pink): the frame's width and height, its top
above the floor, its bottom above the floor (or the gap to the print under it), and the gaps
to the next prints left and right (or to the wall's edge). They follow a print as it is
dragged or nudged. A measurement too short to label shows its length on hover.

### Frames

*Frames ▾* lists the show's frames and your **library** of frames. The library is yours, not
a catalog's: every show and every catalog sees it (it is kept in `library.json` in the
settings folder, and starts with the usual frame sizes). A show keeps a **copy** of each
library frame it uses, so changing or removing one in the library moves no show; *Update
from library* (by a show frame that came from one) takes the library's as it is now, and
*To library* keeps one of the show's for other shows. A frame in use cannot leave the show
until its prints are given another (Remove asks which); the show's frame changes in *Room settings ▾*.

A frame is:

- **Exact size** (w × h cm of glass): *turns with the photo* hangs it upright for an upright
  photo, else it hangs as given. A photo of another shape is **fitted** (all of it shows; the
  mat, or the paper with no mat, is wider on two sides) or **fills** the opening (the
  opening is the frame's shape and the photo is cropped). The frame says which; a print can
  say otherwise (*Frame's*, *Fit*, *Fill* in *Adjust*).
- **Long edge** (cm): the long side as given, the short side following the photo,
  rounded up to a whole cm, the mat a little wider there. It always matches the photo.
- **Mat** (0 for none) and **face** (the moulding's width).
- **Outer** or **Glass**: whether its size is the frame's outer edge, the face inside it
  (50 × 70 cm is what hangs on the wall), or the glass's, the face round it. New frames are
  outer unless *Settings › Walls* says otherwise; each frame keeps what it was made with, so a
  show never changes size with the setting. A frame sized by its
  glass is marked *glass*. The print list gives each print's outer size, glass and opening,
  and counts the frames to order by their outer size.

**A print's own framing.** *Adjust* in the print bar (or a double-click on the print) opens a card beside the wall for the
print picked (or all those picked): its size (exact or long edge), mat, face and fit. A part
changed there is the print's own, the rest stays its frame's, and the frame stays shared: a
dot marks what is the print's own and ↺ gives back the frame's; with several prints that
differ a part says *mixed*. Each change is one step for Ctrl+Z. *Reset to frame* takes back
all the print's own parts; *Save as frame…* keeps the framing as a frame of the show's (and
of the library if ticked), named from what it is (*50×70, mat 2*) unless you name it, and
the prints then hang in it. New frames in *Frames ▾* are named the same way until named.

*View ▾ › Fit marks* marks the prints a frame fits (↔ *fitted*) or crops (✂ *cropped
12%*: the share of the photo cut away); the print's tooltip and the print list always say so.

## Keyboard

| Key | Does |
|---|---|
| Arrows, Page Up/Down, Home, End | Move the focus; with Shift, pick a range |
| Click, Ctrl+click, Shift+click | Focus one; add or remove one; add a range |
| Ctrl+A | Pick the whole result |
| Ctrl+I | Invert the pick: the other photos of the result |
| Ctrl+Shift+A | Back to the focused photo alone (as Esc) |
| `?`, F1 | The list of keys |
| Esc | Back to one photo; close the viewer, a dialog or a menu; leave one image's variants |
| Enter, double-click | Open the viewer |
| ← → (viewer) | Previous, next photo |
| `g`, Shift+G (viewer) | Next, previous grid over the photo: none, thirds, golden ratio, quarters, diagonals, golden triangles, Fibonacci spiral |
| `o` (viewer) | Turn the golden triangles or the Fibonacci spiral |
| Alt+← Alt+→ | Back to the filter before, forward again |
| `t`, Shift+T | Show the focused photo's shoot; pick it among the photos shown |
| `v` | Show every variant of the focused photo's image |
| `c` | Compare the picked photos |
| `b` | Choose the best of each series or duplicate group among the photos shown |
| `i` | Show or hide the details panel |
| Ctrl+B | Show or hide the sidebar, for more room (the Sidebar button in the top bar too) |
| `h` | Hide the picked photos from every view; with hidden photos shown, unhide them |
| `0`–`5` | Rating (0 clears) |
| Alt+0–5 | [Grade in the album shown](#album-grades) (0 clears) |
| `-` `+` `*` | Red, green, yellow tag |
| Ctrl+K | Add keywords (opens the details panel) |
| Ctrl+F | Go to the search box |
| Ctrl+C (or Ctrl+Shift+C) | Copy… from the focused photo |
| Ctrl+V, Ctrl+Alt+V, Ctrl+Shift+V | Paste (overwrite), merge, Paste… (choose what and how) |
| Delete | Move the picked photos (or the one in the viewer) to the [trash](#trash); in an album, take them out of it |
| Ctrl+Delete | Move the picked photos to the trash, in an album too |
| Backspace | In an album, take the picked photos out of it (as Delete) |
| Ctrl+Shift+S | Copy to N selected: the focused photo's fields onto the other picked photos |
| Ctrl+Z; Ctrl+Y or Ctrl+Shift+Z | Undo; redo |
| Ctrl+wheel, Ctrl+plus, Ctrl+minus, Ctrl+0 | Bigger, smaller, default tiles |
| Wheel, `z` (compare) | Zoom; 1:1 and back |
| Enter (cull) | Keep the active photo (and the ones marked), deal with the rest, go to the next group |
| `k` (cull) | Mark the active photo to keep it too, or unmark it |
| ↑ ↓ (cull) | Previous, next group, leaving this one as it is |
| ← → Tab (cull) | Previous, next photo of the group |
| `g` (cull) | Go to the suggested photo |
| `r`, Shift+R (cull) | Have the local model look at this group; at every group, in the background |
| `a`, Shift+A (cull) | Ask AI (Claude or Gemini) which frame of this group to keep; of every group, after saying what it takes |
| `i` (cull) | Show the whole line of what the suggestion rests on (the AI's answer and its note), or one line again |
| Arrows, Home, End (projects) | Move the focus between slots; with Shift, pick a range. Comparing versions: between tiles, ↑ ↓ to the other strip |
| Alt+← Alt+→ (projects) | Move the picked slots one place back or on |
| `[` `]` (projects) | Show the focused slot's previous, next alternate |
| `s` (projects) | Stack the picked photo slots into one, as alternates |
| `n` (projects) | Insert the pool's next unused photo after the focused slot |
| Shift+Enter (projects) | In the pool: add the picked photos as alternates of the focused slot |
| Ctrl+Enter (projects) | In the pool: add the picked photos after the focused slot |
| Delete, Backspace (projects) | Take the picked slots out of the sequence; their photos stay in the pool |
| Enter (projects) | Open the focused slot's photo in the viewer (in the pool, the focused photo's; comparing versions, the focused tile's); Esc comes back to it |
| Ctrl+X, Ctrl+V (projects) | Cut the picked slots; put them after the focused slot |
| Ctrl+A, Ctrl+Z, Ctrl+Y (projects) | Pick every slot; undo, redo in the version shown |
| `f` (projects) | Focus: only the story, a book, a wall or two versions compared, without the sidebar, the photo strip and the pool; `f` again or Esc brings them back |
| Ctrl+wheel, Ctrl+plus, Ctrl+minus, Ctrl+0 (projects) | Bigger, smaller tiles; Ctrl+0 makes them fit the board. Comparing versions, the strips' tiles, a size of their own. Over the pool, fewer or more photos per row (1 to 5). Ctrl+0 resets to 3. Over a wall, Ctrl+wheel zooms. Drag empty space to pan when zoomed in. |
| Ctrl+J (projects) | Show or hide the library grid below Story, Book or Walls |
| Ctrl+Alt+B (projects) | Show or hide project photos |
| ↑ ↓ Home End (history) | Move between the sessions (and the changes shown); the board shows the one reached a moment later |
| → Enter (history) | Show the session's changes, one by one (on a change: look at it) |
| ← (history) | Hide the session's changes; on a change, back to its session |
| Space (history) | Look at the focused row now, read-only (again: back to now) |
| Esc (history) | Back to the version as it is now |
| Shift+F10 (history) | The row's menu: *Preview*, *Restore to here*, *Name…*, *New version from here…* |
| ←, →, Page Up, Page Down, Home, End (spreads) | Previous, next spread; the first, the last (with a frame picked, ← → move the frame) |
| Click, drag (spreads) | Pick a frame; move it, or resize it by a corner, snapping to the margins, the middle and the other frames |
| Tab, Shift+Tab (spreads) | Pick the spread's next, previous frame (past the last, on to the captions); on a cover, its texts |
| Arrows, Shift+arrows (spreads) | Move the picked frame 1 mm, 5 mm; cropping, move the photo in its frame |
| Ctrl+arrows (spreads) | Resize the picked frame by its lower right corner, 1 mm (with Shift 5 mm) |
| Alt+drag, Alt+← Alt+→ (spreads) | Swap two photos: drop one frame onto another; the picked photo with the one before, after it |
| `[` `]` (spreads) | Show the picked photo slot's previous, next alternate, in this book only |
| Enter, double-click (spreads) | Crop the picked photo, or type in a text frame; cropping, keep the crop |
| T (spreads) | Text: click where it goes and type, on a page or the cover (a double-click on an empty place types right there; Enter: in the middle of the page) |
| Wheel, `+` `-` (spreads) | Cropping: zoom the photo in its frame |
| Delete, Backspace (spreads) | On a chapter's title page: take the chapter page out of this book; on a page of the book's own: delete it |
| Ctrl+click, Shift+click (spreads) | Pick a photo page for a layout, or let go of it; pick the pages from the last one picked to this one, across spreads |
| Shift+F10, Menu (spreads) | The page menu of the page shown: pages and breaks of the book's own, its layout, picking pages |
| Esc (spreads) | Cancel a drag; cropping, leave the crop as it was; else let go of the picked frame, then of the picked pages; close a menu |
| Ctrl+Z, Ctrl+Y, Ctrl+Shift+Z (spreads) | Undo; redo the last change made in the book's tab (the story's or the book's, the strip's included); with none, in the book's history |
| Click, Ctrl+click, Shift+click (strip) | Pick a tile, and the spreads show its page; add or remove one; add a range |
| ←, →, Home, End (strip) | Move the focus between tiles, in the book's order; with Shift, pick a range |
| Ctrl+← Ctrl+→ (strip) | Move the picked slots one place in Shared Story and following layouts |
| Ctrl+Shift+← Ctrl+Shift+→ (strip) | Move the picked slots one place in this book or exhibition only |
| drag, Alt+drag (strip) | Use the selected drag scope to reorder tiles or remove them by dropping on Project photos. Alt always targets this layout only |
| Delete, Backspace (strip) | Leave the picked slots out of this book (all left out already: bring them back) |
| `[` `]` (strip) | Show the focused slot's previous, next alternate, in the story |
| Enter, double-click (strip) | Open the focused slot's photo in the viewer |
| Ctrl+A (strip) | Pick every tile |

Keys do not act while you type in a field. `?` shows this list in the app.

## Where things are kept

- The library, the edit queue, the analysis and its lines (`library\analysis.redb`),
  hidden photos (`library\hidden.redb`), the trash (`library\bin.redb`), the photos kept of their groups, what the local model saw of photos and what a model said of a group (`library\cull.redb`), trips and their settings (`library\trips.redb`), projects and their history (`library\projects.redb`),
  the autosave setting and backups: `%LOCALAPPDATA%\c1studio\<catalog id>\`. AI suggestions
  and calls are in `library\ai.redb` there, the AI settings in `ai.json`. What happened in
  the background and what failed (AI runs, and why a photo was placed nowhere, included) is
  in `events.log` there, with every error the window showed (in red in the footer, in a
  window of its own, or one nothing caught), the tab or window it was shown in and the
  action that failed; the same error again within a few seconds is written once, then
  counted.
- Recent catalogs: `%APPDATA%\c1studio\sources.json`.
- The kinds of source offered: `%APPDATA%\c1studio\providers.json`.
- Photo folders: the same, under `%LOCALAPPDATA%\c1studio\folders-<id>\`, where `<id>` is
  the first eight characters of the source's `id` in its `.c1folders` file.
- The sidebar layout, tile size, sort order, stacking, collapsed variants, the strip's height and the copy
  clipboard: the app's own browser storage.
