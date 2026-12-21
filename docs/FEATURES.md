# C1 Studio features

What C1 Studio does, one feature at a time, each with a short recording of the app on a
real catalog of 100,000 photos. The [user guide](GUIDE.md) has the details.

New in 0.14.0: [walls for an exhibition](#walls-for-an-exhibition),
[text in a book](#text-in-a-book), [a book on paper or as a PDF](#a-book-on-paper-or-as-a-pdf),
[a book as an online zine](#a-book-as-an-online-zine), [bring back part of a past state](#bring-back-part-of-a-past-state), [album grades](#albums-and-smart-albums),
[bigger photos in a project's pool](#projects-photos-in-order) and [the map with numbers only](#on-the-map).
New in 0.13.0: [projects: photos in order](#projects-photos-in-order),
[versions and their history](#versions-and-their-history),
[compare versions](#compare-versions), [a version as a Capture One album](#a-version-as-a-capture-one-album)
and [a version as a book](#a-version-as-a-book).
New in 0.11.0: [choose the best of a burst](#choose-the-best-of-a-burst),
[keywords from a model on your own computer](#describe-photos-with-ai),
[several keywords at once](#edit-then-write) and [the keyword tree by use](#the-keyword-tree).
New in 0.10.0: [filters: only, add, leave out, or](#filters-only-add-leave-out-or) and
[search by camera, lens, exposure, file and shape](#find-anything-instantly). New in 0.9.0:
[find where photos were taken](#find-where-photos-were-taken). New in 0.8.0: [compare photos](#compare-photos), [a composition grid](#a-composition-grid)
and [variants](#variants). New in 0.7.0: [the selection through filters, Back and Forward](#the-selection-through-filters-back-and-forward),
[photos around a photo](#photos-around-a-photo) and [AI suggestions corrected, and lessons](#correct-the-ai-and-teach-it). New in 0.6.0: [describe photos with AI](#describe-photos-with-ai),
[History](#history-the-catalog-over-time) and [plus codes, map and grid in sync](#no-location-plus-codes-map-and-grid-in-sync). New in 0.5.0: [delete, with a trash](#delete-with-a-trash). New in 0.4.0:
[photo folders](#photo-folders) and [places from neighbours in time](#places-from-neighbours-in-time).

- [Find anything, instantly](#find-anything-instantly)
- [Filters: only, add, leave out, or](#filters-only-add-leave-out-or)
- [Photo folders](#photo-folders)
- [Browse](#browse)
- [Compare photos](#compare-photos)
- [Choose the best of a burst](#choose-the-best-of-a-burst)
- [A composition grid](#a-composition-grid)
- [Variants](#variants)
- [The selection through filters, Back and Forward](#the-selection-through-filters-back-and-forward)
- [Photos around a photo](#photos-around-a-photo)
- [Sort](#sort)
- [The best match first](#the-best-match-first)
- [Edit, then write](#edit-then-write)
- [Hide sensitive photos](#hide-sensitive-photos)
- [Delete, with a trash](#delete-with-a-trash)
- [The keyword tree](#the-keyword-tree)
- [Albums and smart albums](#albums-and-smart-albums)
- [See what your photos look like](#see-what-your-photos-look-like)
- [Duplicates, bursts and stacking](#duplicates-bursts-and-stacking)
- [On the map](#on-the-map)
- [No location, plus codes, map and grid in sync](#no-location-plus-codes-map-and-grid-in-sync)
- [Places from neighbours in time](#places-from-neighbours-in-time)
- [Trips and the timeline](#trips-and-the-timeline)
- [Write, history and backups](#write-history-and-backups)
- [History: the catalog over time](#history-the-catalog-over-time)
- [Projects: photos in order](#projects-photos-in-order)
- [Versions and their history](#versions-and-their-history)
- [Bring back part of a past state](#bring-back-part-of-a-past-state)
- [Compare versions](#compare-versions)
- [A version as a Capture One album](#a-version-as-a-capture-one-album)
- [A version as a book](#a-version-as-a-book)
- [Text in a book](#text-in-a-book)
- [Walls for an exhibition](#walls-for-an-exhibition)
- [A book on paper or as a PDF](#a-book-on-paper-or-as-a-pdf)
- [A book as an online zine](#a-book-as-an-online-zine)
- [Describe photos with AI](#describe-photos-with-ai)
- [Correct the AI, and teach it](#correct-the-ai-and-teach-it)

## Find anything, instantly

Type to search keywords, captions, places and file names, and narrow down with albums,
dates, folders, keywords, rating, colour tag, camera, lens, format, orientation and
place. Tokens in the search box reach the exposure and the file: `iso:>3200 f:<2
orient:portrait format:raw size:>30mb` (`?` beside the box lists them all), and Enter
turns them into filters. Every count in the sidebar follows as you go, and the filter
bar above the grid says what is picked. Queries take milliseconds, however big the
catalog.

<img src="media/features/search.gif" alt="Searching &quot;hong kong street&quot;, then picking 2025 and four stars" width="960" height="600">

[In the guide: Finding photos](GUIDE.md#finding-photos)

## Filters: only, add, leave out, or

One click, one meaning, in every section. A click shows only that value; **Ctrl+click**
adds it (*X-T5 or X100VI*); **Alt+click** leaves it out (*Poland except Kraków*, red and
struck through); **Shift+click** makes it an alternative to other sections (*Kraków or
black & white*). The filter bar reads as a sentence, a pill per section with *and*
between them. Click a value in it to leave it out or show it again, and click *and* /
*or* to switch: two keywords, all or any of them; two pills, both or either. `?` beside
the search box has it all.

<img src="media/features/filters.gif" alt="Only a camera, another added, a third left out and taken back from the bar; two keywords and or; Kraków or black &amp; white" width="960" height="600">

[In the guide: Finding photos](GUIDE.md#finding-photos)

## Photo folders

*New in 0.4.0.* Open plain folders of JPEG, PNG, TIFF and camera raw files the way you
open a Capture One catalog: here, 1,350 photos in a Google Drive folder. EXIF, XMP and
IPTC are read from the files, and your ratings, keywords and places are kept in C1
Studio's own store. They go into the files only if you turn XMP export on. A photo keeps
its edits when its file is moved or renamed, and a drive that is not connected marks its
photos offline instead of losing them. The installer, and *Kinds of source…* in the
source menu, choose whether the app offers catalogs, folders or both.

<img src="media/features/folders.gif" alt="Photo folders on Google Drive: a folder, a photo&#x27;s details, the Folders dialog, Rescan and the kinds of source" width="960" height="600">

[In the guide: Photo folders](GUIDE.md#photo-folders)

## Browse

A resizable grid, a details panel with everything about the photo, and a full-screen
viewer, showing each photo as Capture One renders it: its thumbnails and previews, with
your edits and crop. Stars and colour tags show on the tiles; right-click photos to rate,
tag, keyword, add to an album or trash them; `?` lists every key.

<img src="media/features/browse.gif" alt="Picking a photo, the viewer, and resizing the tiles" width="960" height="600">

[In the guide: Browsing](GUIDE.md#browsing)

## Compare photos

*New in 0.8.0.* Pick 2 to 4 photos and press `c`: they show side by side, zoomed and
moved together or apart, with their exposure, stars and the focus measured under each,
the sharpest marked. Rate, tag or delete the active one without leaving. Two photos can
be **split** by a line you drag, **overlaid**, shown as their **difference**, or
**blinked** one over the other.

[In the guide: Browsing](GUIDE.md#browsing)

## A composition grid

*New in 0.8.0.* In the viewer, `g` lays a grid over the photo: thirds, the golden ratio,
quarters, diagonals, golden triangles or the Fibonacci spiral, and `o` turns the last
two. It stays on for the next photos.

[In the guide: Browsing](GUIDE.md#browsing)

## Variants

*New in 0.8.0.* A number on a tile says how many variants its image has in Capture One.
**Variants** in the header shows one tile per image; click the number, or press `v`, to
see all of one image's variants.

[In the guide: Browsing](GUIDE.md#browsing)

## The selection through filters, Back and Forward

*New in 0.7.0.* Change the filter and the picked photos stay picked, wherever the new one
still shows them; the footer says how many it leaves out, with **Show them**. When an
edit empties the filter (Kraków photos given Warszawa as their city), the filter follows
the photos to their new values instead of leaving an empty grid. **‹ ›** in the header, or
Alt+← and Alt+→, go back and forward through the filters, each with its picks.

[In the guide: Finding photos](GUIDE.md#finding-photos)

## Photos around a photo

*New in 0.7.0.* *Around* in the details panel shows the photos taken near this one: its
**shoot** (one after another, no gap over 30 minutes), ±15 minutes, ±1 hour, ±3 hours or
the whole day, with the photo still picked. Shift+click picks them in the grid instead,
and `t` shows the shoot of the focused photo.

[In the guide: Finding photos](GUIDE.md#finding-photos)

## Sort

Sort by date taken, rating, colour label, import, file name, sharpness or brightness,
with a button that says which way ("Newest first", "Lowest first") and turns it round.

<img src="media/features/sort.gif" alt="Sorting by rating, either way, then by sharpness and brightness" width="960" height="600">

[In the guide: Sorting](GUIDE.md#sorting)

## The best match first

Pick colours, light or focus and **Best match** puts the photos that fit them best
first: the reddest and bluest, the darkest, the sharpest. With picks in several cards the
scores are averaged; *worst match first* turns it round. The ranking is part of the
search, so it is as fast as any other order.

<img src="media/features/match.gif" alt="Best match for red and blue, then red, blue, dark and sharp, then the worst match" width="960" height="600">

[In the guide: Sorting](GUIDE.md#sorting)

## Edit, then write

Rate, colour-tag and keyword one photo or many, with a key or in the details panel. Type
several keywords at once, split by `;`, or paste a list: Enter adds them all as one edit.
Location, GPS and IPTC fields too, and copying fields from one photo to others. Edits
show at once and wait in a queue: nothing reaches Capture One until you write them, or
Autosave does. Ctrl+Z undoes any of them.

<img src="media/features/edit.gif" alt="Four photos rated, tagged green and given a keyword; the queue before writing" width="960" height="600">

[In the guide: Editing](GUIDE.md#editing)

## Hide sensitive photos

Press `h` to keep photos out of every view and every count: the grid, the map, the
timeline, trips and the analysis. *Hidden* in the header shows them again, marked, and
`h` brings them back. The mark is C1 Studio's own: Capture One never sees it.

<img src="media/features/hidden.gif" alt="Hiding two photos, showing hidden photos, and bringing them back" width="960" height="600">

[In the guide: Hidden photos](GUIDE.md#hidden-photos)

## Delete, with a trash

**Delete** moves photos to C1 Studio's trash, out of every view; Ctrl+Z or *Restore* brings
them back. Nothing is deleted until you empty the trash: then a photo folder's files go to
the Windows Recycle Bin, and a Capture One catalog marks the images deleted, so they show
in Capture One's own Trash.

<img src="media/features/trash.gif" alt="Deleting three photos, the trash with its count, and restoring them" width="960" height="600">

[In the guide: Trash](GUIDE.md#trash)

## The keyword tree

Find a keyword among thousands, and right-click it to rename it, join it with others,
group it under a parent, or ungroup it. Every photo carrying it follows, as one edit.
Sort the tree by most used, and hide keywords used only once or twice until you need them.

<img src="media/features/keywords.gif" alt="Grouping &quot;chess&quot; under a new keyword, &quot;games&quot;" width="960" height="600">

[In the guide: Keyword tree](GUIDE.md#keyword-tree)

## Albums and smart albums

Make albums, smart albums and groups, drag photos into albums and albums into groups.
A smart album is a rule (keyword, rating, year), so it holds whatever matches it, now and
later, and is counted by it.
With *Clicking an album group shows the photos of all its albums* on in Settings, a
click on a group shows every photo in the albums under it.
*New in 0.14.0:* *album grades* (Alt+1–5) rate a photo within one album only, so the same photo can be a 5
in one album and a 2 in another; they are C1 Studio's own and never written to the catalog.

<img src="media/features/albums.gif" alt="A smart album: keyword &quot;tokyo&quot; and at least four stars" width="960" height="600">

<img src="media/features/grades.gif" alt="Album grades: photos graded with Alt+1–5 in an album, the Grade row filtering by them, and Sort › Album grade" width="960" height="600">

[In the guide: Albums](GUIDE.md#albums)

## See what your photos look like

Every photo is measured once, from its thumbnail: its shape, main colours, brightness,
light problems (clipped highlights, blocked shadows, low contrast) and focus. Each value
is a filter, and each card says what it measures. Picks in a card mean any of them, or,
switched to *all*, every one: red **and** blue. A colour counts when it covers a share of
the photo, or when the photo has a vivid patch of it (a red coat on a grey street), as
you choose in Settings, where every line can be moved and the counts preview as you go.
The details panel says why a photo is red, bright or sharp.

<img src="media/features/analysis.gif" alt="The Look tab: red and blue, any or all, and why one photo is red" width="960" height="600">

[In the guide: Look](GUIDE.md#look)

## Duplicates, bursts and stacking

Duplicates (one moment saved twice) and series (bursts) are found across the whole
library and listed together, sorted by size, date or sharpness. **Stack** shows one photo
per burst in the grid, its sharpest, without ever hiding a frame that matches your
filter when its sharpest does not.

<img src="media/features/alike.gif" alt="Duplicates and series by size, then stacking the grid" width="960" height="600">

[In the guide: Look](GUIDE.md#look)

## Choose the best of a burst

**Best of…** (or `b`) goes through the series and duplicate groups among the photos shown,
one at a time, or, with two photos or more picked, chooses among those as one group. The
group's photos are side by side, with the comparison's zoom and modes, and the ones to
keep are suggested: a higher rating first, sharp before blurry, then the best composed
(where the subject sits, an edge cutting it, busy edges, a tilted horizon, measured from
the pixels), then the sharpest. *Keep: 1 · 2 · 3 · Auto* says how many are suggested;
*Auto* adds to the best up to two more that are as good and are other pictures. *Look* has
the local model weigh composition, moment and mood; *Ask AI* has Claude or Gemini compare
the frames and say what sets each apart. Enter keeps the active photo and the marked ones
and deals with the rest (to the trash, hidden, rated or tagged: your choice), then shows
the next group. Each pick is one Ctrl+Z, and a photo you keep stands for its group when
Stack is on.

[In the guide: Choosing the best of alike photos](GUIDE.md#choosing-the-best-of-alike-photos)

## On the map

Photos with GPS are clustered on a map that works as a filter: pan and zoom, and the grid
shows what is in view, or Shift+drag a box. Find places by name or coordinates. Photos
with only a city or country show at that place, marked ≈. Drag photos onto the map to
place them, import a GPX track, or take positions from the photos shot just before and
after. Drag the line under the map to give the photo strip more room.
*New in 0.14.0:* *Numbers only* shows photos as circles with their count instead of
thumbnails, so the map under them stays in sight; zoomed in, a circle can be dragged to
move its photos.

<img src="media/features/map.gif" alt="Finding Tokyo, opening a cluster, picking an area, and Numbers only" width="960" height="600">

[In the guide: Map](GUIDE.md#map)

## No location, plus codes, map and grid in sync

*New in 0.6.0.* **Places › No location** shows the photos with nothing in the Location
field (click again for those with one), and with a city known, the Location field offers
only that city's locations. A Google plus code is taken wherever GPS is typed: a full one,
a short one near the photo or the map's middle, or a short one with a town. With *sync grid
and map* on, a photo's pin picks it in the grid, and the photo picked in the grid centres
the map; the details panel shows a photo's plus code.

<img src="media/features/places.gif" alt="No location, a plus code typed into the map, a pin picking its photo, and the map following the grid" width="960" height="600">

[In the guide: Map](GUIDE.md#map)

## Places from neighbours in time

*New in 0.4.0.* Photos taken moments apart were taken in the same place. **Neighbours…**
gives the photos with no position, or only a ≈ one from their place's name, a position
from the GPS photos shot just before and after, if it lies in the photo's own place. A
photo placed only in *London* takes *London › Barbican* from a neighbour, even past
others that only say London, as long as no neighbour says somewhere else. You see the
counts and every from → to before anything changes, and Ctrl+Z undoes it.

<img src="media/features/refine.gif" alt="Neighbours: rough places made more specific, every change listed, applied and undone" width="960" height="600">

[In the guide: Map](GUIDE.md#map)

## Trips and the timeline

Trips are found from when and where the photos were taken, and named after their places.
Rename, merge, split or keep them, or make an album of one. The timeline shows photos per
day, week or month with the trips under the bars: drag across it to pick days.

<img src="media/features/trips.gif" alt="Picking the Tokyo, Hong Kong trip, then a few days on the timeline" width="960" height="600">

[In the guide: Trips and the timeline](GUIDE.md#trips-and-the-timeline)

## Write, history and backups

Writing makes a backup of the catalog first, and any backup can be restored from the app.
Every change to the catalog is recorded, whether it was made here, in Capture One, by a
GPX import or by restoring a backup, and the details panel shows each photo's history.
The History tab shows all of it over time: [History: the catalog over time](#history-the-catalog-over-time).

<img src="media/features/history.gif" alt="Writing a rating to the catalog, the photo&#x27;s history, and the backups" width="960" height="600">

[In the guide: Writing to Capture One](GUIDE.md#writing-to-capture-one)

## History: the catalog over time

The History tab draws the library as photos imported per day, with a line for the running
total and a row of marks for the days the change log saw changes. Drag across it to pick
days and it compares them: how many photos changed (a rating set and set back is not a
change), which fields, the keywords gained and lost, and the albums photos went into and
out of. Every number shows those photos in the grid. Under it, the change log in groups, so
"rating changed on 1,240 photos" is one row you can click.

Not wanted? *Settings › History* turns the tab off for a catalog: the change log then
keeps only the changes themselves, as before, and the app does no history work.

<img src="media/features/changes.gif" alt="The History tab: two dates compared, a number showing its photos, and the change log" width="960" height="600">

[In the guide: History](GUIDE.md#history)

## Projects: photos in order

The **Projects** tab puts photos in order for a book, an exhibition or a photo story. A
project (the app's own, not one of Capture One's, and written to the catalog only when
exported as an album) has a pool of candidate photos and a sequence in chapters, shown as
a storyboard whose tiles shrink until the whole sequence is on screen. Start with **Add selected photos** or **Keep as candidates**. Drag photos in
from the grid below or from the pool, drag tiles to move them (several at once, in
order), or hold a photo on a tile to stack it there as an alternate: `[` `]` switch in
place, and a *1/3* counter opens the strip to choose. Every drag has a key or a menu item
too (Alt+← →, *Move to position…*, *Move to chapter ▸*, cut and paste), a *Missing
photo* keeps room for one still to be found, and every change is a step for Ctrl+Z. The
pool marks each photo *in sequence* or *alternate*, and *Unused in Story* shows the rest; it
widens by its edge and shows 1 to 5 photos per row, and Enter opens a pool photo in the
viewer.
In Story, Ctrl+B toggles the sidebar and Ctrl+J toggles the library grid.
Press F to focus on the sequence and Esc to restore the previous layout.

<img src="media/features/projects.gif" alt="A photo dragged in from the grid, a tile moved, switching between stacked alternates with the bracket keys, filtering unused project photos, the zoom, the pool widened with bigger photos, and a pool photo in the viewer" width="960" height="600">

[In the guide: Projects](GUIDE.md#projects)

## Versions and their history

A version can be copied to try another order; each keeps its own pool, and new photos
reach the others' pools unless told not to. The version button shows the versions as
cards, each under the one it came from. *History* shows the open version's changes as
sessions of work, newest first: what each session changed in the end, and its first
photos. Click one to see the version as it was then, read-only and marked against now (−
gone now, ↔ moved, ≈ another alternate), or what that session itself changed. *Restore
this* makes it the version's state again as a new step, which one Ctrl+Z takes back;
*Save checkpoint…* names the state the version is in, to find it again.

<img src="media/features/versions.gif" alt="History: a checkpoint looked at, what its session changed, restored, and a new checkpoint saved" width="960" height="600">

[In the guide: Projects](GUIDE.md#projects)

## Bring back part of a past state

*New in 0.14.0.* *Pick changes…* on a state looked at in History opens *Compare* with that
state as B. What it had that the version has not now is listed and marked on both strips;
the changes ticked come back as one step (*Bring 2 changes from “Version 1” at “Before the
printer”*), which one Ctrl+Z takes back, and the rest of the version stays as it is now.
It works the same from another version's past.

<img src="media/features/pick-changes.gif" alt="A checkpoint looked at, Pick changes…, two photos taken out since ticked and brought back" width="960" height="600">

[In the guide: Projects](GUIDE.md#projects)

## Compare versions

*Compare* puts the open version and another side by side as two strips, marks what the
other has added, removed, moved or changed, and lists those changes: tick some and
*Apply selected* brings them over as one step that one undo takes back. *New version
with alternates…* makes a version in which other alternates are shown, picked slot by
slot.

<img src="media/features/compare-versions.gif" alt="The versions as cards, then Compare with a tighter edit: a move and an added photo brought over, and undone" width="960" height="600">

[In the guide: Projects](GUIDE.md#projects)

## A version as a Capture One album

*Export to Capture One album…* puts a version's photos into an album sorted by hand, in
the version's order: a new album, another one, or the one it went to last. A plan shows
what goes in, what is left out and why, and what is in the album and not in the version
(taken out only once you agree). It is queued like any edit and written with the others;
slot notes can go along as captions.

<img src="media/features/export-album.gif" alt="A version exported as a new album: the plan, then the album and its order in the Write window" width="960" height="600">

[In the guide: Projects](GUIDE.md#projects)

## A version as a book

A version can be laid out as one or more books, each a tab beside the *Story*. Frames
move and resize with snapping to the margins, the middle and each other; Alt and a drag
swaps two photos; a double-click crops a photo in its frame; each photo's caption is a
frame of its own. Use *Book setup › Format…* to change the page size,
bleed and margins. Choose *Preview* to turn spreads with the arrow keys. Press Esc to edit again.

<img src="media/features/book.gif" alt="A book: a page laid out as Window, a frame moved and resized, two photos swapped, a crop, a caption typed, a new format and a read-only preview" width="960" height="600">

A book follows its story live, with a few changes of its own. The story strip under the
spreads shows the story in the book's order. *Reorder by dragging* chooses Shared Story
or this book only. Alt always moves locally. *Browse library* and *Project photos* open
the grid and pool when needed. A page's menu inserts a text or blank
page, or leaves a photo out of this book. *N changes vs story* lists the book's own
changes, each with *Apply to story* or *Follow story*.

<img src="media/features/book-story.gif" alt="The story strip: a photo moved in the story, another in this book only, a photo left out, a text page inserted and a selected change applied to the story" width="960" height="600">

The layout bar gives a page a layout of its own (*Full (bleed)*, *Margin*, *Window*, *2
tall*, *2 wide*, *4 grid*, *Text*, *Blank*, *Spread*); a layout with more frames pulls
in the next photos. *Book setup* has a default layout for the other pages, and
Ctrl+click and Shift+click pick pages across spreads to give them one layout in one step.

<img src="media/features/layouts.gif" alt="Page layouts: 2 tall pulling in a photo, a full-bleed page, Varied as the default, and one layout for pages picked across spreads" width="960" height="600">

[In the guide: Projects](GUIDE.md#projects)

## Text in a book

*New in 0.14.0.* *Book setup › Text styles…* sets the look of chapter titles, text
pages, added texts, captions and page numbers: font, size, colour, bold, italic, letter
spacing, capitals, alignment, line spacing and a box behind the words. The font list can
be searched, the book's own fonts first, then faces made for books, then serif, sans
serif, script, display and monospace. A text picked on a spread gets the text bar, to give
it a look of its own, a size that fits its box (*Auto*), or hide it. **Add text box** puts a text
anywhere, snapping to centres and equal gaps. A caption's box is sized by its corners and
grows to fit its words. Page numbers follow rules, start from any number and stand at the
foot or the head. A text too near the trim is outlined in orange. The PDF and the online
zine set it all as the book window shows it, and the zine carries its fonts.

<img src="media/features/book-text.gif" alt="Text in a book: Text styles for chapter titles, a font found by search, a caption&#x27;s box sized by its corner, a text added and snapped to the centre, page numbers at the head from 11" width="960" height="600">

[In the guide: Projects](GUIDE.md#projects)

## Walls for an exhibition

*New in 0.14.0.* *+ Walls* hangs a version's story on the walls of a room, drawn to scale:
the room's walls in a strip on top, the wall picked big below. The story flows across the
walls, a new chapter starts a wall, and prints with no room are listed with the reason.
Use *Insert after* to add a wall beside the current one or *+ Wall at end* to append it.
*Room settings* affects the exhibition and *Wall settings* affects the selected wall.
A wall hangs its prints in one row, in rows, in a grid, with even gaps or symmetrically, on
a centre line 145 cm from the floor. Every print takes the show's frame or another one,
from *Frames ▾* and your library of frames shared by every show; Ctrl+click picks several
to frame at once, and *Adjust* gives a print a mat or a size of its own. Drag a print and
it snaps to the centre line and the other prints; Alt and a drag trades two places.
Ctrl+wheel zooms in on the wall. Drag empty space to pan, then choose *View › Fit wall*
to see the whole arrangement again. *Dimensions* draws the wall's measurements and the picked print's distances, and the
*Print list* says what to frame, ready to paste into a spreadsheet.

<img src="media/features/walls.gif" alt="Walls: + Walls, a wall added, a wall in rows, two prints given a bigger frame, a print dragged, dimensions, zooming, panning and the print list" width="960" height="600">

[Watch: preparing an exhibition, from the story to the print list (MP4)](media/features/exhibition.mp4)

[In the guide: Wall layouts](GUIDE.md#wall-layouts)

## A book on paper or as a PDF

*New in 0.14.0.* *Export…* in a book's bar writes the book as a PDF: to read on a screen,
to print at home, or for a print shop with bleed. At home it goes on A4 printed on both
sides, one page on a side or as a booklet of two or four pages on a side, in the order
that comes out right once folded. The window shows each sheet's front and back, how much
paper it takes, which edge to flip on and the steps after printing, and says first what is
wrong (a photo soft at its size, a text too small, a booklet too thick to staple). The
photos come from their large previews, or from a folder of final files found by their
originals' names. `c1cat book export` does the same from the command line.

<img src="media/features/export-book.gif" alt="Export…: Print at home as a booklet, its sheets front and back, the steps after printing, and the PDF written" width="960" height="600">

[In the guide: Projects](GUIDE.md#projects)

## A book as an online zine

*New in 0.14.0.* *Export… › Online* writes a book as a web page to page through in a
browser: facing pages turned with the arrow keys, a click or a swipe, and on a phone one
page at a time with its caption below. It is a folder to put on a site or one `.html` to
send, with a title, a rights line and what a link to it shows. Each photo is cut to what
its page shows and made as large as a screen needs, without location or camera data.
`c1cat book export --zine` does the same.

<img src="media/features/zine.gif" alt="Export… › Online: the zine&#x27;s title, rights and link, exported, then paged through in a browser and on a phone" width="960" height="600">

[Watch: making the online zine (MP4)](media/features/zine.mp4)

[In the guide: Projects](GUIDE.md#projects)

## Describe photos with AI

Pick photos and the **AI** tab asks a vision model about them: Claude (with an API key, or
on your Claude plan through Claude Code) or Gemini (through agy, on your Google account).
Each photo comes back as a card to review: a caption, a headline, keywords chosen from your
own vocabulary and a few new ones, a rating, and the place level by level with how likely
each is. Tick what fits and accept it; it becomes edits in the queue like any of yours, and
what the photo already has is replaced only when you tick it. Gemini can take contact
sheets of 36 photos in one call for a quick first pass, and **Details** shows each call as
it goes, down to the sheet that was sent.

*New in 0.11.0:* keywords from a model on your own computer. SigLIP 2, downloaded once,
looks at each photo in about a quarter of a second, with no account, no cost and no photo
leaving the machine. It offers keywords only. *Learn from the rest* has it look once at the
photos you keyworded by hand; a photo is then offered the keywords of the keyworded photos
most like it, so it comes to know your names, places and private words.

<img src="media/features/ai.gif" alt="Describing four photos with Claude, the cards, and one accepted into the edit queue" width="960" height="600">

[In the guide: Describing photos with AI](GUIDE.md#describing-photos-with-ai)

## Correct the AI, and teach it

*New in 0.7.0.* Fix a card before accepting it: rename a place level from the catalog's
own names (the levels above fill in), add keywords the model missed, give another rating.
Every card accepted or rejected is kept under **Reviewed** with what you changed. **Refine
the prompt** sends those corrections to Claude, which turns them into lessons such as
*write Polish region names in Polish*; keep the ones you like and the next run follows
them.

[In the guide: Describing photos with AI](GUIDE.md#describing-photos-with-ai)

## Find where photos were taken

*New in 0.9.0.* **Locate**, in the AI tab, asks the model only where a photo was taken:
the place level by level with how likely each is, a position with how far off it may be,
and the landmark or clues it rests on. The catalog helps: the photos with GPS taken before
and after, the places written on photos around it, its trip and home. A guess the
photographer could not have reached in time is held down. Photos taken one after another
at one place go as one scene, on one sheet, and are placed together. Only photos with no
position of their own are located; real GPS is never touched.

**AI guesses** on the map shows each guess as a purple pin with a circle as wide as it may
be off. Click one to accept or reject it, or drag it to where the photo really was. A
landmark recognised for certain becomes the photo's own position; anything less is marked
≈ and stays on the map where the guess put it.

- **Why a photo wasn't placed:** the card says *No place found* with the model's reason, the
  landmark and clues it saw; a photo placed in part says what kept the rest open. The run's
  log gives one line per photo, sheet or scene, and `events.log` each photo's reason and
  clues. An answer in prose is quoted rather than reported as unreadable.
- **Whole scenes:** a scene's card opens to show all its photos, not just the first nine.
- **Show on map** from a card opens the map on the guess with the card's photos picked: a
  guess to review at its pin, its card open to accept, reject or drag; a reviewed one at
  the area of its position; one with no position at the place it names.
- **AI-placed positions** accepted as approximate show in their own violet, clustered apart
  from GPS, or not at all (*Settings › Map*); the map's note counts them either way.

[In the guide: Describing photos with AI](GUIDE.md#describing-photos-with-ai)

---

The recordings are made by scripts that drive the app, so they can be made again when it
changes: see [tools/record](../tools/record/README.md).
