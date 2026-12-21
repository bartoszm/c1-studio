[← All features](../FEATURES.md) · [User guide](../GUIDE.md#projects)

# Projects, step by step

A **project** is a set of photos put in order to tell something: a trip, a series, a body
of work. You gather the photos that might belong, then arrange them into a **story**: a
sequence in chapters, the way you would lay prints out on a table and move them around
until they read well. When you are not sure, you keep a few **alternates** stacked on one
place in the story, or make a second **version** to try another edit, and compare the two.

From the same story you can then make:

- **a book**: spreads, page layouts, captions and text, written as a PDF to read or print
  at home, a PDF for a print shop, or an online zine;
- **an exhibition**: the story hung on the walls of a room, to scale, in frames, with a
  print list for the framer;
- **a Capture One album**: the photos in the story's order, to carry on in Capture One.

A book or an exhibition follows the story: move a photo in the story and it moves in each
of them. Each can still have changes of its own (a blank page, a photo left out of the
walls) without touching the story.

Projects are C1 Studio's own. Nothing in them changes your Capture One catalog until you
export a version as an album.

```mermaid
flowchart TD
    G["1. Gather photos"] --> S["2. Shape the story"]
    S <--> V["3. Try versions and compare"]
    S --> B["A book"]
    S --> W["An exhibition"]
    S --> A["A Capture One album"]
    B --> P["PDF: screen, home printing, print shop"]
    B --> Z["Online zine"]
    W --> L["Print list for the framer"]
```

The first three steps are the same whatever you make. Then go on to
**[Making a book](book.md)** or **[Hanging an exhibition](exhibition.md)**, or export
the story as a Capture One album (step 4 below).

---

## Step 1: Start a project and gather photos

1. Open the **Projects** tab and choose *Project ▾ › New project…*. Give it a name.
2. In the library grid below the board, pick the photos that might belong. Filters,
   albums and the map all work as usual. *Browse library* (Ctrl+J) shows or hides that grid.
3. Click *Add N selected photos to …* to put them in the story's first chapter, or *Keep
   as candidates* to keep them aside without placing them yet.
4. Later, drag more photos from the grid into the story or onto *Project photos*, the pool
   of candidates at the right. From any tab, right-click photos › *Add to project…* does
   the same.

Anything you do here is one step for Ctrl+Z.

## Step 2: Shape the story

1. **Order.** Drag tiles to move them; a bar shows where they will land. Alt+← → moves the
   picked tiles one place at a time.
2. **Chapters.** Right-click a tile › *New chapter from here* to split the story. Click a
   chapter's title to name it.
3. **Alternates.** Hold a dragged photo still over the middle of another tile (or hold Alt)
   to stack it there as an alternate. `[` and `]` switch which one shows.
4. **Gaps.** Right-click › *Insert after this ▸* adds a *Missing photo* (a photo still to
   find or take, with a note) or a text. Later, drop a pool photo on a *Missing photo* to
   fill it.
5. **Candidates.** *Unused in Story* in *Project photos* shows the photos you have not
   placed yet. Press `n` to insert the next one after the focused tile.

![A photo dragged in from the grid, a tile moved, switching between stacked alternates with the bracket keys, filtering unused project photos, the zoom and the pool widened with bigger photos](../media/features/projects.gif)

More detail: *The sequence*, *Alternates* and *The pool* in the
[user guide](../GUIDE.md#projects).

## Step 3: Try another version, and look back

A version is a copy of the story that changes on its own: a tighter edit, another order.

1. Click the version button (*Version 1 · Draft ▾*) and **+ New version**. Edit it freely:
   the first version stays as it was.
2. **History** shows each version's work as sessions. Click one to see the story as it was
   then; *Restore this* goes back to it, and *Save checkpoint…* names a state to find again
   (*before the printer*).

   ![History: a checkpoint looked at, what its session changed, restored, and a new checkpoint saved](../media/features/versions.gif)

3. **Compare** puts two versions in strips one above the other, the differences marked.
   Tick the changes you like and *Apply selected to “…”* to bring them over to the version
   open.

   ![The versions as cards, then Compare with a tighter edit: a move and an added photo brought over, and undone](../media/features/compare-versions.gif)

4. To bring back only part of an earlier state, look at it in History and choose *Pick
   changes…*: tick the photos to bring back.

   ![A checkpoint looked at, Pick changes…, two photos taken out since ticked and brought back](../media/features/pick-changes.gif)

More detail: *Versions*, *History* and *Comparing two versions* in the
[user guide](../GUIDE.md#projects).

## Step 4: Choose where the story goes

- **A book** → [Making a book](book.md): spreads, layouts, text, a PDF or an online zine.
- **An exhibition** → [Hanging an exhibition](exhibition.md): walls to scale, frames and a
  print list.
- **A Capture One album**:
  1. In the version menu, choose *Export to Capture One album…*.
  2. Pick the album: the one used last time, another one, or a new one.
  3. Read the plan (what goes in, what is left out and why), then confirm. The album is
     written with your other edits when you press *Write to Capture One…*, in the story's
     order (*Sort: Manual* in Capture One).

  ![A version exported as a new album: the plan, then the album and its order in the Write window](../media/features/export-album.gif)

  More detail: *Exporting a version as a Capture One album* in the
  [user guide](../GUIDE.md#projects).

You can do all three from one story, and as many books and exhibitions as you like.

---

Next: [Making a book](book.md) · [Hanging an exhibition](exhibition.md)
