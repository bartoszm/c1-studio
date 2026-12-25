//! A project's editions (books and exhibitions' walls), kept beside its versions in
//! `projects.redb`. Each edition is a document with a history of its own
//! (`c1projects::edition`), kept as a version's is: its revisions, a snapshot every so
//! many, and where its head is. Its name is not part of the history.
//!
//! An edition lays out one version of its project. Spreads laid out from the sequence are
//! not kept: [`ProjectBook::book_layout`] lays the book out from the version's head and the
//! project's settings each time, so a change to the sequence reaches the book at once.

use std::collections::HashMap;

use anyhow::{Context, anyhow, bail};
use c1projects::book::{self, Action, BookLayout, Pairs};
use c1projects::edition::{CaptionMode, Content, Edition, EditionId, EditionKind, EditionMeta, EditionOp, NewBook};
use c1projects::history::{self, Batch, Head, Rev, Revision, Revisions};
use c1projects::overlay::{self, Change};
use c1projects::walls::{self, NewWall, WallsLayout};
use c1projects::{Doc, ProjectId, SlotId, VersionId};
use redb::{ReadableDatabase, ReadableTable, Table, TableDefinition};
use serde::{Deserialize, Serialize};

use super::{HEADS, Listed, PROJECTS, ProjectBook, REVS, SNAPS, Stored, keep, read_head, read_project, touch};

/// edition id → JSON [`EditionHead`].
pub(super) const EDITIONS: TableDefinition<u128, &[u8]> = TableDefinition::new("editions");
/// (edition id, revision) → JSON [`Revision`] of [`EditionOp`]s.
pub(super) const EDITION_REVS: TableDefinition<(u128, u64), &[u8]> = TableDefinition::new("edition_revs");
/// (edition id, revision) → JSON [`Edition`]: at revision 0, and every
/// [`history::SNAPSHOT_EVERY`] revisions down a path.
pub(super) const EDITION_SNAPS: TableDefinition<(u128, u64), &[u8]> = TableDefinition::new("edition_snaps");

/// Whose edition it is, what it is called, and where its history stands.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct EditionHead {
    project: ProjectId,
    meta: EditionMeta,
    /// When it was made, epoch ms.
    created: i64,
    head: Head,
    /// Whether the edition at its head has pages' own layouts (none: not known, a head
    /// kept before they were noted): a story edit that loses no slot passes over a book
    /// with none, unread.
    #[serde(skip_serializing_if = "Option::is_none")]
    own_layouts: Option<bool>,
    /// What it lays out, read without opening it (none: a book, kept before walls were).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<EditionKind>,
}

/// Whether `doc` has pages' own layouts.
fn own_layouts(doc: &Edition) -> Option<bool> {
    Some(doc.as_book().is_some_and(|b| !b.pages.is_empty()))
}

/// An edition, as a project lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EditionInfo {
    pub id: EditionId,
    pub project: ProjectId,
    pub meta: EditionMeta,
    pub created: i64,
    /// A book or walls.
    pub kind: EditionKind,
    /// The version it lays out, as its head says.
    pub version: VersionId,
    /// The version it lays out now: its own, or the project's current one when that is gone.
    pub lays_out: VersionId,
    /// How many ways it differs from that version's story (see [`overlay::changes`]).
    pub changes: usize,
}

/// An edition at its head, as the app shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EditionView {
    pub project: ProjectId,
    pub edition: EditionId,
    pub meta: EditionMeta,
    /// The revision shown.
    pub rev: Rev,
    pub doc: Edition,
    /// Why this build cannot change it, if it cannot.
    pub read_only: Option<String>,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// An edition laid out: the book as the window draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EditionLayout {
    pub view: EditionView,
    /// The version laid out: the edition's, or the project's current one when the
    /// edition's was deleted (`version_gone`).
    pub version: VersionId,
    pub version_gone: bool,
    /// The book laid out (none of it for walls).
    pub book: BookLayout,
    /// The walls hung (none for a book).
    pub walls: Option<WallsLayout>,
    /// How the edition differs from the story it lays out, change by change.
    pub changes: Vec<Change>,
    /// The story's slots in the edition's order (those it leaves out too), each with the
    /// index of the section it is in there: what the book tab's strip shows.
    pub order: Vec<overlay::Placed>,
}

/// An edition's revisions and snapshots, as one transaction sees them.
struct EditionStored<'t, T> {
    edition: u128,
    revs: &'t T,
    snaps: &'t T,
}

impl<T: ReadableTable<(u128, u64), &'static [u8]>> Revisions<Edition> for EditionStored<'_, T> {
    type Error = anyhow::Error;

    fn revision(&self, rev: Rev) -> anyhow::Result<Revision<EditionOp>> {
        let bytes = self.revs.get((self.edition, rev))?.ok_or_else(|| anyhow!("revision {rev} is missing"))?;
        serde_json::from_slice(bytes.value()).with_context(|| format!("reading revision {rev} of an edition"))
    }

    fn snapshot(&self, rev: Rev) -> anyhow::Result<Option<Edition>> {
        let Some(bytes) = self.snaps.get((self.edition, rev))? else { return Ok(None) };
        Ok(Some(serde_json::from_slice(bytes.value()).with_context(|| format!("reading an edition at {rev}"))?))
    }

    fn parent(&self, rev: Rev) -> anyhow::Result<Option<Rev>> {
        let bytes = self.revs.get((self.edition, rev))?.ok_or_else(|| anyhow!("revision {rev} is missing"))?;
        let listed: Listed =
            serde_json::from_slice(bytes.value()).with_context(|| format!("reading revision {rev}"))?;
        Ok(listed.parent)
    }
}

impl ProjectBook {
    /// The editions of the project `id`, oldest first. Their changes against the story are
    /// counted for those laying out `count` only (every one for none), each story read once:
    /// the tabs ask after every change, and count the books of the version shown.
    pub fn editions(&self, id: ProjectId, count: Option<VersionId>) -> anyhow::Result<Vec<EditionInfo>> {
        let tx = self.db.begin_read()?;
        let (eds, revs, snaps) =
            (tx.open_table(EDITIONS)?, tx.open_table(EDITION_REVS)?, tx.open_table(EDITION_SNAPS)?);
        let (projects, heads, vrevs, vsnaps) =
            (tx.open_table(PROJECTS)?, tx.open_table(HEADS)?, tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        // Which version each lays out needs only the project: a version deleted falls back to
        // the current one, as `Laying` does.
        let project = read_project(&projects, id).ok();
        let pairs = project.as_ref().map(|p| Pairs::of(&p.meta)).unwrap_or_default();
        let mut stories: HashMap<VersionId, Option<Doc>> = HashMap::new();
        let mut out = Vec::new();
        for entry in eds.iter()? {
            let (key, bytes) = entry?;
            let Ok(stored) = serde_json::from_slice::<EditionHead>(bytes.value()) else { continue };
            if stored.project != id {
                continue;
            }
            let edition = key.value();
            // One that cannot be read is left out, so the others can still be opened; it
            // goes with its project.
            let opened =
                match history::materialise(&EditionStored { edition, revs: &revs, snaps: &snaps }, stored.head.rev) {
                    Ok(opened) => opened,
                    Err(e) => {
                        eprintln!("edition {} left out of the list: {e:#}", uuid::Uuid::from_u128(edition));
                        continue;
                    }
                };
            let id = EditionId(uuid::Uuid::from_u128(edition));
            let view = EditionView::new(&stored, id, opened.doc, opened.read_only);
            let lays_out = match &project {
                Some(p) if !p.versions.iter().any(|v| v.id == view.doc.version) => p.current,
                _ => view.doc.version,
            };
            // A story that does not read leaves the count out, not the edition.
            let changes = if count.is_none_or(|v| v == lays_out) {
                let story = stories.entry(lays_out).or_insert_with(|| {
                    story_of(&heads, &vrevs, &vsnaps, lays_out)
                        .map_err(|e| eprintln!("version {lays_out}: its story does not read: {e:#}"))
                        .ok()
                });
                story.as_ref().map_or(0, |doc| overlay::changes(&view.doc, doc, pairs).len())
            } else {
                0
            };
            out.push(EditionInfo {
                id,
                project: stored.project,
                meta: stored.meta,
                created: stored.created,
                kind: view.doc.kind(),
                version: view.doc.version,
                lays_out,
                changes,
            });
        }
        out.sort_by_key(|e| (e.created, e.id));
        Ok(out)
    }

    /// A new book of the project `project`, called `name`, laying out `version` (the
    /// project's current one for none), every spread laid out from its sequence.
    pub fn create_edition(
        &self,
        project: ProjectId,
        name: &str,
        version: Option<VersionId>,
        at: i64,
    ) -> anyhow::Result<EditionView> {
        self.create_edition_of(project, name, version, EditionKind::Book, &NewWall::default(), at)
    }

    /// A new book as [`Projects::create_edition`], started as `start` says.
    pub fn create_book(
        &self,
        project: ProjectId,
        name: &str,
        version: Option<VersionId>,
        start: &NewBook,
        at: i64,
    ) -> anyhow::Result<EditionView> {
        self.make_edition(project, name, version, at, |version| Ok(Edition::book_as(version, start)?))
    }

    /// A new book or walls, as `kind` says, of the project `project`, called `name`,
    /// laying out `version` (the project's current one for none), all of it laid out from
    /// its sequence. Walls start `like` that one (a book has none).
    pub fn create_edition_of(
        &self,
        project: ProjectId,
        name: &str,
        version: Option<VersionId>,
        kind: EditionKind,
        like: &NewWall,
        at: i64,
    ) -> anyhow::Result<EditionView> {
        self.make_edition(project, name, version, at, |version| match kind {
            EditionKind::Book => Ok(Edition::book(version)),
            EditionKind::Walls => Ok(Edition::walls(version, like)?),
            EditionKind::Unknown => bail!("this build makes books and walls"),
        })
    }

    /// A new edition of `project`, the one `make` gives for the version it lays out.
    fn make_edition(
        &self,
        project: ProjectId,
        name: &str,
        version: Option<VersionId>,
        at: i64,
        make: impl FnOnce(VersionId) -> anyhow::Result<Edition>,
    ) -> anyhow::Result<EditionView> {
        let tx = self.begin_write()?;
        let id = EditionId::new();
        {
            let mut projects = tx.open_table(PROJECTS)?;
            let p = read_project(&projects, project)?;
            let version = version.unwrap_or(p.current);
            if !p.versions.iter().any(|v| v.id == version) {
                bail!("the project has no version {version}");
            }
            let doc = make(version)?;
            let kind = doc.kind();
            let (write, head) = history::start(doc, at, "Made");
            let e = id.0.as_u128();
            keep(&mut tx.open_table(EDITION_REVS)?, &mut tx.open_table(EDITION_SNAPS)?, e, &write)?;
            let meta = EditionMeta { name: name.trim().to_owned() };
            let head = EditionHead { project, meta, created: at, head, own_layouts: Some(false), kind: Some(kind) };
            write_edition(&mut tx.open_table(EDITIONS)?, id, &head)?;
            touch(&mut projects, project, at)?;
        }
        tx.commit()?;
        self.edition(id)
    }

    /// What the edition `id` lays out, read from its head without opening it.
    pub fn edition_kind(&self, id: EditionId) -> anyhow::Result<EditionKind> {
        let tx = self.db.begin_read()?;
        Ok(read_edition(&tx.open_table(EDITIONS)?, id)?.kind.unwrap_or(EditionKind::Book))
    }

    /// A copy of the edition `id` as it is at its head, called `name`, with a history of its
    /// own that starts there: it lays out the same version, with the same changes.
    pub fn duplicate_edition(&self, id: EditionId, name: &str, at: i64) -> anyhow::Result<EditionView> {
        let tx = self.begin_write()?;
        let copy = EditionId::new();
        {
            let from = edition_in(&tx, id)?;
            if let Some(why) = &from.read_only {
                bail!("this edition cannot be copied here: {why}");
            }
            let label = format!("Copy of “{}”", from.meta.name);
            let own = own_layouts(&from.doc);
            let kind = Some(from.doc.kind());
            let (write, head) = history::start(from.doc, at, &label);
            let e = copy.0.as_u128();
            keep(&mut tx.open_table(EDITION_REVS)?, &mut tx.open_table(EDITION_SNAPS)?, e, &write)?;
            let meta = EditionMeta { name: name.trim().to_owned() };
            write_edition(
                &mut tx.open_table(EDITIONS)?,
                copy,
                &EditionHead { project: from.project, meta, created: at, head, own_layouts: own, kind },
            )?;
            touch(&mut tx.open_table(PROJECTS)?, from.project, at)?;
        }
        tx.commit()?;
        self.edition(copy)
    }

    /// Renames an edition. Not part of its history.
    pub fn rename_edition(&self, id: EditionId, name: &str) -> anyhow::Result<EditionView> {
        let tx = self.begin_write()?;
        {
            let mut eds = tx.open_table(EDITIONS)?;
            let mut stored = read_edition(&eds, id)?;
            stored.meta.name = name.trim().to_owned();
            write_edition(&mut eds, id, &stored)?;
        }
        tx.commit()?;
        self.edition(id)
    }

    /// Deletes an edition and all its history.
    pub fn delete_edition(&self, id: EditionId, at: i64) -> anyhow::Result<()> {
        let tx = self.begin_write()?;
        {
            let mut eds = tx.open_table(EDITIONS)?;
            let stored = read_edition(&eds, id)?;
            eds.remove(id.0.as_u128())?;
            forget(&tx, id.0.as_u128())?;
            touch(&mut tx.open_table(PROJECTS)?, stored.project, at)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// An edition at its head.
    pub fn edition(&self, id: EditionId) -> anyhow::Result<EditionView> {
        let tx = self.db.begin_read()?;
        let stored = read_edition(&tx.open_table(EDITIONS)?, id)?;
        let (revs, snaps) = (tx.open_table(EDITION_REVS)?, tx.open_table(EDITION_SNAPS)?);
        let opened = history::materialise(
            &EditionStored { edition: id.0.as_u128(), revs: &revs, snaps: &snaps },
            stored.head.rev,
        )?;
        Ok(EditionView::new(&stored, id, opened.doc, opened.read_only))
    }

    /// An edition's book, laid out from the head of the version it lays out, as the
    /// project's settings say (walls hang with no photo's shape known: see
    /// [`ProjectBook::edition_layout`]).
    pub fn book_layout(&self, id: EditionId) -> anyhow::Result<EditionLayout> {
        self.edition_layout(id, &|_| Ok(HashMap::new()))
    }

    /// An edition laid out from the head of the version it lays out: a book as the
    /// project's settings say, or walls, with the photos' shapes `shapes` gives.
    pub fn edition_layout(&self, id: EditionId, shapes: Shapes<'_>) -> anyhow::Result<EditionLayout> {
        let tx = self.db.begin_read()?;
        let stored = read_edition(&tx.open_table(EDITIONS)?, id)?;
        let (revs, snaps) = (tx.open_table(EDITION_REVS)?, tx.open_table(EDITION_SNAPS)?);
        let opened = history::materialise(
            &EditionStored { edition: id.0.as_u128(), revs: &revs, snaps: &snaps },
            stored.head.rev,
        )?;
        let view = EditionView::new(&stored, id, opened.doc, opened.read_only);
        let laid = Laying::read(
            &tx.open_table(PROJECTS)?,
            &tx.open_table(HEADS)?,
            &tx.open_table(REVS)?,
            &tx.open_table(SNAPS)?,
            &view,
        )?;
        let book_shapes = match view.doc.as_book() {
            Some(_) => shapes(&book::photo_keys(&view.doc, &laid.doc))?,
            None => HashMap::new(),
        };
        let book = book::layout_shaped(&view.doc, &laid.doc, laid.pairs, &book_shapes);
        let walls = match view.doc.as_walls() {
            Some(_) => Some(walls::layout(&view.doc, &laid.doc, &shapes(&walls::keys(&view.doc, &laid.doc))?)),
            None => None,
        };
        let changes = overlay::changes(&view.doc, &laid.doc, laid.pairs);
        let order = overlay::effective(&view.doc, &laid.doc);
        Ok(EditionLayout { version: laid.version, version_gone: laid.gone, book, walls, view, changes, order })
    }

    /// Makes the edition's `change` (an order, or a slot left out) in the story of the
    /// version it lays out instead, and drops it from the edition: a revision in each,
    /// called `label`. The pages of any edition anchored to a slot that leaves the story go
    /// to its neighbour.
    pub fn apply_to_story(
        &self,
        id: EditionId,
        change: &Change,
        label: String,
        at: i64,
    ) -> anyhow::Result<EditionView> {
        let tx = self.begin_write()?;
        let view = {
            let view = edition_in(&tx, id)?;
            if let Some(why) = &view.read_only {
                bail!("this edition cannot be changed here: {why}");
            }
            let laid = Laying::read(
                &tx.open_table(PROJECTS)?,
                &tx.open_table(HEADS)?,
                &tx.open_table(REVS)?,
                &tx.open_table(SNAPS)?,
                &view,
            )?;
            if laid.gone {
                bail!("the version this edition laid out is gone: there is no story to change");
            }
            let (story, own) = overlay::apply_to_story(&view.doc, &laid.doc, change)?;
            let batch = Batch { ops: story, label: label.clone(), coalesce: None, at };
            let (after, _) = super::edit_in(&tx, laid.version, batch)?;
            if let Some(why) = &after.read_only {
                bail!("the story cannot be changed here: {why}");
            }
            reanchor_in(
                &tx,
                view.project,
                laid.version,
                Some(&laid.doc),
                &after.doc,
                &label,
                at,
                Some((id, own)),
                true,
            )?;
            edition_in(&tx, id)?
        };
        tx.commit()?;
        Ok(view)
    }

    /// Applies `batch` to an edition at its head, as one revision (or joined to the
    /// head's). A batch that fails changes nothing.
    pub fn edit_edition(&self, id: EditionId, batch: Batch<EditionOp>) -> anyhow::Result<EditionView> {
        let tx = self.begin_write()?;
        let (view, changed) = edit_in(&tx, id, batch)?;
        if changed {
            tx.commit()?;
        }
        Ok(view)
    }

    /// Makes the window's `actions` in a book, as one revision called `label`: each is
    /// read against the book as laid out now (a change to a spread laid out from the
    /// sequence pins it). A run of one kind of small change (frames dragged, a crop
    /// adjusted) joins into one revision. All or nothing. Photos are taken as 3:2: for a
    /// change that pins no spread (see [`ProjectBook::act_book`]).
    pub fn act(&self, id: EditionId, actions: &[Action], label: String, at: i64) -> anyhow::Result<EditionView> {
        self.act_book(id, actions, label, at, &|_| Ok(HashMap::new()))
    }

    /// [`ProjectBook::act`] with the photos' shapes `shapes` gives, which a spread it pins
    /// keeps its frames by.
    pub fn act_book(
        &self,
        id: EditionId,
        actions: &[Action],
        label: String,
        at: i64,
        shapes: Shapes<'_>,
    ) -> anyhow::Result<EditionView> {
        let versions = actions.iter().filter_map(|a| match a {
            Action::SetVersion { version } => Some(*version),
            _ => None,
        });
        let coalesce = joined(actions.iter().map(Action::coalesce));
        self.act_with(id, versions.collect(), label, coalesce, at, |view, laid| {
            let shapes = shapes(&book::photo_keys(&view.doc, &laid.doc))?;
            Ok(book::plan_shaped(&view.doc, &laid.doc, laid.pairs, &shapes, actions)?)
        })
    }

    /// Makes the window's `actions` on an exhibition's walls, as [`ProjectBook::act`] does a
    /// book's: each read against the walls as they hang now, with the photos' shapes
    /// `shapes` gives (a print moved by hand pins its wall). Prints dragged or nudged in a
    /// run join into one revision.
    pub fn act_walls(
        &self,
        id: EditionId,
        actions: &[walls::Action],
        label: String,
        at: i64,
        shapes: Shapes<'_>,
    ) -> anyhow::Result<EditionView> {
        let versions = actions.iter().filter_map(|a| match a {
            walls::Action::SetVersion { version } => Some(*version),
            _ => None,
        });
        let coalesce = joined(actions.iter().map(walls::Action::coalesce));
        self.act_with(id, versions.collect(), label, coalesce, at, |view, laid| {
            let shapes = shapes(&walls::keys(&view.doc, &laid.doc))?;
            Ok(walls::plan(&view.doc, &laid.doc, &shapes, actions)?)
        })
    }

    /// Makes the ops `plan` gives in an edition, read at its head, as one revision called
    /// `label` (joined to the head's when `coalesce` says so); `versions` are those its
    /// actions lay out, which the project must have.
    fn act_with(
        &self,
        id: EditionId,
        versions: Vec<VersionId>,
        label: String,
        coalesce: Option<String>,
        at: i64,
        plan: impl FnOnce(&EditionView, &Laying) -> anyhow::Result<Vec<EditionOp>>,
    ) -> anyhow::Result<EditionView> {
        let tx = self.begin_write()?;
        let (view, changed) = {
            let stored = read_edition(&tx.open_table(EDITIONS)?, id)?;
            let (revs, snaps) = (tx.open_table(EDITION_REVS)?, tx.open_table(EDITION_SNAPS)?);
            let opened = history::materialise(
                &EditionStored { edition: id.0.as_u128(), revs: &revs, snaps: &snaps },
                stored.head.rev,
            )?;
            drop((revs, snaps));
            let view = EditionView::new(&stored, id, opened.doc, opened.read_only);
            if let Some(why) = &view.read_only {
                bail!("this edition cannot be changed here: {why}");
            }
            let laid = Laying::read(
                &tx.open_table(PROJECTS)?,
                &tx.open_table(HEADS)?,
                &tx.open_table(REVS)?,
                &tx.open_table(SNAPS)?,
                &view,
            )?;
            let project = read_project(&tx.open_table(PROJECTS)?, view.project)?;
            if let Some(version) = versions.iter().find(|v| !project.versions.iter().any(|p| p.id == **v)) {
                bail!("the project has no version {version}");
            }
            let ops = plan(&view, &laid)?;
            edit_in(&tx, id, Batch { ops, label, coalesce, at })?
        };
        if changed {
            tx.commit()?;
        }
        Ok(view)
    }

    /// Lets editions follow the source again where their own caption for a slot is now the
    /// caption in the source of the photo the slot shows (`written`: photo key to caption).
    /// One revision per edition that changes; how many changed.
    pub fn follow_captions(&self, written: &HashMap<String, String>, at: i64) -> anyhow::Result<usize> {
        if written.is_empty() {
            return Ok(0);
        }
        let mut owning = Vec::new();
        {
            let tx = self.db.begin_read()?;
            let (eds, revs, snaps) =
                (tx.open_table(EDITIONS)?, tx.open_table(EDITION_REVS)?, tx.open_table(EDITION_SNAPS)?);
            for entry in eds.iter()? {
                let (key, bytes) = entry?;
                let Ok(stored) = serde_json::from_slice::<EditionHead>(bytes.value()) else { continue };
                let edition = key.value();
                let revisions = EditionStored { edition, revs: &revs, snaps: &snaps };
                if history::materialise(&revisions, stored.head.rev).is_ok_and(|o| !o.doc.captions.is_empty()) {
                    owning.push(EditionId(uuid::Uuid::from_u128(edition)));
                }
            }
        }
        let mut changed = 0;
        for id in owning {
            let laid = self.book_layout(id)?;
            // A book of only its own captions never follows the source: they stay.
            if laid.book.captions == CaptionMode::Typed {
                continue;
            }
            let shown: HashMap<SlotId, &str> = laid
                .book
                .spreads
                .iter()
                .flat_map(|s| &s.frames)
                .filter_map(|f| match (&f.content, &f.key) {
                    (Content::Slot { slot }, Some(key)) => Some((*slot, key.as_str())),
                    _ => None,
                })
                .collect();
            let ops: Vec<EditionOp> = laid
                .view
                .doc
                .captions
                .iter()
                .filter(|(slot, text)| shown.get(slot).and_then(|key| written.get(*key)) == Some(*text))
                .map(|(slot, _)| EditionOp::SetCaption { slot: *slot, text: None })
                .collect();
            if !ops.is_empty() {
                let label = "Caption written to the catalog".to_owned();
                self.edit_edition(id, Batch { ops, label, coalesce: None, at })?;
                changed += 1;
            }
        }
        Ok(changed)
    }

    /// Moves an edition's head back a revision.
    pub fn undo_edition(&self, id: EditionId) -> anyhow::Result<EditionView> {
        self.move_edition_head(id, |stored, head| history::undo(stored, head))
    }

    /// Moves an edition's head forward to the revision last undone.
    pub fn redo_edition(&self, id: EditionId) -> anyhow::Result<EditionView> {
        self.move_edition_head(id, |_, head| Ok(history::redo(head)))
    }

    fn move_edition_head(
        &self,
        id: EditionId,
        to: impl FnOnce(&EditionStored<'_, Table<'_, (u128, u64), &'static [u8]>>, &Head) -> anyhow::Result<Option<Head>>,
    ) -> anyhow::Result<EditionView> {
        let tx = self.begin_write()?;
        let view = {
            let mut eds = tx.open_table(EDITIONS)?;
            let (revs, snaps) = (tx.open_table(EDITION_REVS)?, tx.open_table(EDITION_SNAPS)?);
            let mut stored = read_edition(&eds, id)?;
            let revisions = EditionStored { edition: id.0.as_u128(), revs: &revs, snaps: &snaps };
            let moved = to(&revisions, &stored.head)?;
            if let Some(head) = &moved {
                stored.head = head.clone();
            }
            let opened = history::materialise(&revisions, stored.head.rev)?;
            let own = own_layouts(&opened.doc);
            if moved.is_some() || stored.own_layouts != own {
                stored.own_layouts = own;
                write_edition(&mut eds, id, &stored)?;
            }
            EditionView::new(&stored, id, opened.doc, opened.read_only)
        };
        tx.commit()?;
        Ok(view)
    }
}

/// The edition `id` at its head, as `tx` sees it.
fn edition_in(tx: &redb::WriteTransaction, id: EditionId) -> anyhow::Result<EditionView> {
    let stored = read_edition(&tx.open_table(EDITIONS)?, id)?;
    let (revs, snaps) = (tx.open_table(EDITION_REVS)?, tx.open_table(EDITION_SNAPS)?);
    let opened =
        history::materialise(&EditionStored { edition: id.0.as_u128(), revs: &revs, snaps: &snaps }, stored.head.rev)?;
    Ok(EditionView::new(&stored, id, opened.doc, opened.read_only))
}

/// The editions of `project` that lay out `version` (those whose own version is gone lay
/// out the project's current one), at their heads, as `tx` sees them; those this build
/// cannot change left out. And whether any was left out: one of them read only, or one
/// that does not read (which may lay out `version`).
fn laying(
    tx: &redb::WriteTransaction,
    project: ProjectId,
    version: VersionId,
    wanted: impl Fn(&EditionHead) -> bool,
) -> anyhow::Result<(Vec<EditionView>, bool)> {
    let mut ids = Vec::new();
    for entry in tx.open_table(EDITIONS)?.iter()? {
        let (key, bytes) = entry?;
        if serde_json::from_slice::<EditionHead>(bytes.value()).is_ok_and(|s| s.project == project && wanted(&s)) {
            ids.push(EditionId(uuid::Uuid::from_u128(key.value())));
        }
    }
    if ids.is_empty() {
        return Ok((Vec::new(), false));
    }
    let p = read_project(&tx.open_table(PROJECTS)?, project)?;
    let (mut out, mut blocked) = (Vec::new(), false);
    for id in ids {
        match edition_in(tx, id) {
            Ok(view) => {
                let lays =
                    if p.versions.iter().any(|v| v.id == view.doc.version) { view.doc.version } else { p.current };
                if lays != version {
                    continue;
                }
                if view.read_only.is_some() {
                    blocked = true;
                } else {
                    out.push(view);
                }
            }
            Err(e) => {
                eprintln!("edition {id} passed over: {e:#}");
                blocked = true;
            }
        }
    }
    Ok((out, blocked))
}

/// Whether a story edit of `project` that moves pages may have a book's page layouts to
/// move to their photos (a book from before they were kept so, or not known to have none):
/// only then is the story before the edit needed for that. Read from the heads alone.
pub(super) fn may_migrate(tx: &redb::WriteTransaction, project: ProjectId) -> anyhow::Result<bool> {
    for entry in tx.open_table(EDITIONS)?.iter()? {
        let (_, bytes) = entry?;
        if serde_json::from_slice::<EditionHead>(bytes.value())
            .is_ok_and(|s| s.project == project && s.own_layouts != Some(false))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Follows a change of the story of `version` (from `before`, when it may have lost slots,
/// to `after`) in every edition of it, one revision in each that changes: the pages and
/// breaks anchored to slots the story lost go to their neighbours, and (`moved`: the change
/// may have moved pages) the pages' own layouts whose numbers no longer hold a photo page
/// go (layouts of photo pages are kept by their slots: they stay, and the story's undo brings them back). Makes `then`'s ops in its edition too (in the same revision). Within `tx`.
#[allow(clippy::too_many_arguments)]
pub(super) fn reanchor_in(
    tx: &redb::WriteTransaction,
    project: ProjectId,
    version: VersionId,
    before: Option<&Doc>,
    after: &Doc,
    label: &str,
    at: i64,
    then: Option<(EditionId, Vec<EditionOp>)>,
    moved: bool,
) -> anyhow::Result<()> {
    let mut then = then;
    let now: std::collections::HashSet<SlotId> = after.sequence.slots().map(|s| s.id).collect();
    let lost = before.filter(|b| b.sequence.slots().any(|s| !now.contains(&s.id)));
    // No slot lost and no page moved: nothing to follow. No slot lost: only the books with
    // pages' own layouts (or not known to have none) have something to drop.
    let views = match (lost.is_some(), moved) {
        (true, _) => laying(tx, project, version, |_| true)?.0,
        (false, true) => laying(tx, project, version, |head| head.own_layouts != Some(false))?.0,
        (false, false) => Vec::new(),
    };
    let pairs = if moved { Some(Pairs::of(&read_project(&tx.open_table(PROJECTS)?, project)?.meta)) } else { None };
    for view in views {
        let mut ops = lost.map(|before| overlay::reanchor(&view.doc, before, after)).unwrap_or_default();
        let kept = !ops.is_empty();
        let own = then.as_ref().is_some_and(|(id, _)| *id == view.edition);
        if own && let Some((_, more)) = then.take() {
            ops.extend(more);
        }
        let mut dropped = false;
        if let Some(pairs) = pairs
            && view.doc.as_book().is_some_and(|b| !b.pages.is_empty())
        {
            // A book from before layouts by photo gets them first, on the pages the story
            // had; then the layouts of pages with no photo that lose their page go.
            if let Some(before) = before {
                let migrated = book::migrate_layouts(&view.doc, before, pairs);
                ops.splice(0..0, migrated);
            }
            let mut next = view.doc.clone();
            c1projects::edition::apply(&mut next, &ops)?;
            let stale = book::drop_stale(&next, after, pairs);
            dropped = !stale.is_empty();
            ops.extend(stale);
        }
        if ops.is_empty() {
            continue;
        }
        let label = if own {
            label.to_owned()
        } else if kept {
            format!("Pages kept in place ({label})")
        } else if dropped {
            format!("Page layouts dropped ({label})")
        } else {
            format!("Page layouts moved to their photos ({label})")
        };
        edit_in(tx, view.edition, Batch { ops, label, coalesce: None, at })?;
    }
    if let Some((id, ops)) = then
        && !ops.is_empty()
    {
        edit_in(tx, id, Batch { ops, label: label.to_owned(), coalesce: None, at })?;
    }
    Ok(())
}

/// Gives every edition of `version` the blank pages and pauses of its story `doc` as pages
/// and breaks of its own, one revision in each, within `tx`; whether they all took them (and
/// the story can let them go). None does when one cannot: one this build cannot change, one
/// that took them already (the story got them back by an undo), or nothing in the story to
/// anchor them to.
pub(super) fn layout_moved_in(
    tx: &redb::WriteTransaction,
    project: ProjectId,
    version: VersionId,
    doc: &Doc,
    label: &str,
    at: i64,
) -> anyhow::Result<bool> {
    let (views, blocked) = laying(tx, project, version, |_| true)?;
    if blocked || views.iter().any(|v| v.doc.as_book().is_some_and(|b| b.layout_taken)) {
        return Ok(false);
    }
    let mut all = Vec::new();
    for view in views {
        let Some(ops) = overlay::layout_moved(&view.doc, doc) else { return Ok(false) };
        all.push((view.edition, ops));
    }
    for (edition, ops) in all {
        if !ops.is_empty() {
            edit_in(tx, edition, Batch { ops, label: label.to_owned(), coalesce: None, at })?;
        }
    }
    Ok(true)
}

/// What photos look like, as the library has them: width by height as shown, by key (a
/// photo it does not know left out).
pub type Shapes<'a> = &'a dyn Fn(&[String]) -> anyhow::Result<HashMap<String, (u32, u32)>>;

/// The kind of a run of small changes, when every action is of the same one: what joins
/// them into one revision.
fn joined<'a>(mut kinds: impl Iterator<Item = Option<&'a str>>) -> Option<String> {
    let first = kinds.next()??;
    kinds.all(|k| k == Some(first)).then(|| first.to_owned())
}

/// What an edition is laid out from: the version's document at its head, and the project's
/// settings.
/// The story of `version` at its head.
fn story_of<T: ReadableTable<(u128, u64), &'static [u8]>>(
    heads: &impl ReadableTable<u128, &'static [u8]>,
    revs: &T,
    snaps: &T,
    version: VersionId,
) -> anyhow::Result<Doc> {
    let head = read_head(heads, version)?.head.rev;
    Ok(history::materialise(&Stored { version: version.0.as_u128(), revs, snaps }, head)?.doc)
}

struct Laying {
    version: VersionId,
    gone: bool,
    doc: Doc,
    pairs: Pairs,
}

impl Laying {
    fn read<T: ReadableTable<(u128, u64), &'static [u8]>>(
        projects: &impl ReadableTable<u128, &'static [u8]>,
        heads: &impl ReadableTable<u128, &'static [u8]>,
        revs: &T,
        snaps: &T,
        view: &EditionView,
    ) -> anyhow::Result<Self> {
        let project = read_project(projects, view.project)?;
        let gone = !project.versions.iter().any(|v| v.id == view.doc.version);
        let version = if gone { project.current } else { view.doc.version };
        // A version read only in part is laid out as far as it reads.
        let doc = story_of(heads, revs, snaps, version)?;
        Ok(Laying { version, gone, doc, pairs: Pairs::of(&project.meta) })
    }
}

impl EditionView {
    fn new(stored: &EditionHead, edition: EditionId, doc: Edition, read_only: Option<String>) -> Self {
        EditionView {
            project: stored.project,
            edition,
            meta: stored.meta.clone(),
            rev: stored.head.rev,
            doc,
            read_only,
            can_undo: stored.head.can_undo(),
            can_redo: stored.head.can_redo(),
        }
    }
}

/// Applies `batch` to the edition `id` at its head within `tx`, and says whether it
/// changed: a batch that changes nothing keeps no revision.
fn edit_in(tx: &redb::WriteTransaction, id: EditionId, batch: Batch<EditionOp>) -> anyhow::Result<(EditionView, bool)> {
    let at = batch.at;
    let mut eds = tx.open_table(EDITIONS)?;
    let (mut revs, mut snaps) = (tx.open_table(EDITION_REVS)?, tx.open_table(EDITION_SNAPS)?);
    let mut stored = read_edition(&eds, id)?;
    let e = id.0.as_u128();
    let edited = history::edit(&EditionStored { edition: e, revs: &revs, snaps: &snaps }, &stored.head, batch)?;
    let Some(write) = edited.write else {
        return Ok((EditionView::new(&stored, id, edited.doc, None), false));
    };
    keep(&mut revs, &mut snaps, e, &write)?;
    stored.head = edited.head;
    stored.own_layouts = own_layouts(&edited.doc);
    write_edition(&mut eds, id, &stored)?;
    touch(&mut tx.open_table(PROJECTS)?, stored.project, at)?;
    Ok((EditionView::new(&stored, id, edited.doc, None), true))
}

/// Takes out the history of the edition `e`.
fn forget(tx: &redb::WriteTransaction, e: u128) -> anyhow::Result<()> {
    tx.open_table(EDITION_REVS)?.retain_in((e, 0)..=(e, u64::MAX), |_, _| false)?;
    tx.open_table(EDITION_SNAPS)?.retain_in((e, 0)..=(e, u64::MAX), |_, _| false)?;
    Ok(())
}

/// Deletes every edition of the project `project`, within `tx`: the project goes.
pub(super) fn delete_of(tx: &redb::WriteTransaction, project: ProjectId) -> anyhow::Result<()> {
    let mut eds = tx.open_table(EDITIONS)?;
    let mut gone = Vec::new();
    for entry in eds.iter()? {
        let (key, bytes) = entry?;
        let stored: Option<EditionHead> = serde_json::from_slice(bytes.value()).ok();
        if stored.is_some_and(|s| s.project == project) {
            gone.push(key.value());
        }
    }
    for e in gone {
        eds.remove(e)?;
        forget(tx, e)?;
    }
    Ok(())
}

fn read_edition(eds: &impl ReadableTable<u128, &'static [u8]>, id: EditionId) -> anyhow::Result<EditionHead> {
    let bytes = eds.get(id.0.as_u128())?.ok_or_else(|| anyhow!("no edition {id}"))?;
    serde_json::from_slice(bytes.value()).with_context(|| format!("reading where edition {id} stands"))
}

fn write_edition(eds: &mut Table<u128, &[u8]>, id: EditionId, stored: &EditionHead) -> anyhow::Result<()> {
    eds.insert(id.0.as_u128(), serde_json::to_vec(stored)?.as_slice())?;
    Ok(())
}

#[cfg(test)]
#[path = "editions_tests.rs"]
mod tests;
