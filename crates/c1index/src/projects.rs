//! Projects (books, exhibitions, photo stories) and their history, in `projects.redb`.
//! Like the other books, it is the user's work and outlives the store; photos are named by
//! key. Not Capture One's own projects (`CollectionKind::Project`), which are albums.
//!
//! Each version of a project is a document with a history of its own (`c1projects::history`):
//! its revisions, a snapshot every so many of them, and where its head is. Every change
//! is one write transaction, so a version never shows half an edit.
//!
//! Records are JSON, as trips are: a document or op a newer build wrote still reads, and
//! opens read-only.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, anyhow, bail};
use c1projects::diff::{self, Change, Entry, Matching};
use c1projects::history::{self, Batch, Head, Rev, Revision, Revisions, Write};
use c1projects::overlay;
use c1projects::pool::{self, Use};
use c1projects::{
    ChapterStart, Doc, FirstPage, Op, PoolScope, Project, ProjectId, ProjectMeta, SCHEMA, SectionId, Status, Version,
    VersionId, VersionMeta,
};
use redb::{Database, ReadableDatabase, ReadableTable, Table, TableDefinition};
use serde::{Deserialize, Serialize};

use crate::db::OpenControl;

/// project id → JSON [`Project`].
const PROJECTS: TableDefinition<u128, &[u8]> = TableDefinition::new("projects");
/// version id → JSON [`DocHead`].
const HEADS: TableDefinition<u128, &[u8]> = TableDefinition::new("heads");
/// (version id, revision) → JSON [`Revision`].
const REVS: TableDefinition<(u128, u64), &[u8]> = TableDefinition::new("revs");
/// (version id, revision) → JSON [`Doc`]: the document at revision 0, and every
/// [`history::SNAPSHOT_EVERY`] revisions down a path.
const SNAPS: TableDefinition<(u128, u64), &[u8]> = TableDefinition::new("snaps");
/// The book's own settings: the schema it was written with, and whether the stories' blank
/// pages and pauses were moved into their books ([`LAYOUT_MOVED`]).
const META: TableDefinition<&str, &str> = TableDefinition::new("meta");
/// The [`META`] key set once every version's blank pages and pauses (from before books had
/// pages of their own) were moved into its books.
const LAYOUT_MOVED: &str = "layout_moved";
/// What that move is called in each history.
pub const LAYOUT_MOVED_LABEL: &str = "Layout moved to editions";

/// Where a version's history stands, and whose version it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct DocHead {
    project: ProjectId,
    head: Head,
}

/// A version's document at its head, as the app shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DocView {
    pub project: ProjectId,
    pub version: VersionId,
    /// The revision shown.
    pub rev: Rev,
    pub doc: Doc,
    /// Why this build cannot change it, if it cannot: undo and redo still move about it.
    pub read_only: Option<String>,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// A revision, as the history lists it: its ops are left out.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RevisionInfo {
    pub rev: Rev,
    pub parent: Option<Rev>,
    pub at: i64,
    /// When its first batch was made (it is `at` for one batch).
    pub begun: i64,
    pub label: String,
    pub name: Option<String>,
    /// How many ops it holds.
    pub ops: usize,
    /// On the head's path: the head itself or a revision undo reaches.
    pub on_path: bool,
    /// The revision it restored, for a restore (`history::restored`).
    pub restored: Option<Rev>,
}

impl RevisionInfo {
    fn of(rev: Rev, r: Listed, on_path: bool) -> Self {
        RevisionInfo {
            rev,
            parent: r.parent,
            at: r.at,
            begun: if r.begun > 0 { r.begun } else { r.at },
            label: r.label,
            name: r.name,
            ops: r.ops.len(),
            on_path,
            restored: r.restored,
        }
    }
}

/// Which revisions [`ProjectBook::history_page`] reads: those after `after` and before
/// `before` (each left out when none), the newest `newest` of them (all for none), the
/// named ones only when `named`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct HistoryPage {
    pub after: Option<Rev>,
    pub before: Option<Rev>,
    pub newest: Option<usize>,
    pub named: bool,
}

/// A version's history: every revision, oldest first, and where the head is.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HistoryView {
    pub head: Head,
    pub revisions: Vec<RevisionInfo>,
}

/// What became of a photo a project holds ([`crate::Library::project_photos`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum PhotoState {
    /// In the library and shown.
    Ok,
    /// No longer in the library: the source deleted it, or it is another catalog's.
    Missing,
    /// In the source's own trash (Capture One's).
    Trashed,
    /// In the app's trash.
    Binned,
    /// Hidden by the user.
    Hidden,
    /// Its file cannot be reached now (a drive not plugged in).
    Offline,
}

/// A photo a project holds, as the library has it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProjectPhoto {
    pub key: String,
    /// Its row, for its thumbnail; none when it is missing.
    pub row: Option<u64>,
    /// Its file's name now; none when it is missing.
    pub name: Option<String>,
    pub state: PhotoState,
}

/// What to change of a project: what is left out stays.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ProjectUpdate {
    pub name: Option<String>,
    pub note: Option<String>,
    /// The version to open the project on.
    pub current: Option<VersionId>,
    pub version: Option<VersionUpdate>,
    /// Where new candidates go by default.
    pub pool_scope: Option<PoolScope>,
    /// Where chapters start in pairs.
    pub chapter_start: Option<ChapterStart>,
    /// Which page of the first spread the sequence starts on, in pairs.
    pub first_page: Option<FirstPage>,
}

/// What to change of one version: what is left out stays.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct VersionUpdate {
    pub id: VersionId,
    pub name: Option<String>,
    pub status: Option<Status>,
    pub note: Option<String>,
    pub receives_pool_updates: Option<bool>,
    /// Where the version was exported to: replaces the album remembered for its source.
    pub export: Option<c1projects::AlbumExport>,
}

/// The versions a change to one version's pool reaches.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Only the version it is made in.
    This,
    /// Every version of the project that takes pool updates, and the one it is made in.
    #[default]
    All,
    /// These versions, and the one it is made in.
    Some(Vec<VersionId>),
}

impl From<PoolScope> for Scope {
    fn from(scope: PoolScope) -> Self {
        match scope {
            PoolScope::This => Scope::This,
            PoolScope::All => Scope::All,
        }
    }
}

/// A change to the pool made in one version and spread to others, as one write: see
/// `c1projects::pool` for what each version takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoolEdit {
    /// The version the change is made in.
    pub source: VersionId,
    pub scope: Scope,
    /// Pool ops only: adding, taking out and noting photos.
    pub ops: Vec<Op>,
    /// Ops for the source alone, after its pool ops: the photos added put in its sequence.
    pub then: Vec<Op>,
    /// A note overwrites another version's note even where it differs from the source's
    /// before.
    pub overwrite: bool,
    pub label: String,
    pub at: i64,
}

/// What a version took of a [`PoolEdit`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PoolOutcome {
    pub version: VersionId,
    /// Whether it changed: one revision, undone on its own.
    pub changed: bool,
    /// Photos it was asked to take out of its pool and kept, as its sequence holds them.
    pub kept: Vec<String>,
    /// Photos whose note it kept, as it differs from the source's before.
    pub conflicts: Vec<String>,
    /// Why it took nothing, when it could not (a version a newer build wrote).
    pub error: Option<String>,
}

/// A [`PoolEdit`] made: the source version now, and what every version reached took.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PoolEdited {
    pub view: DocView,
    /// The source first.
    pub versions: Vec<PoolOutcome>,
}

/// How a photo is used across a project's versions ([`ProjectBook::usage`]).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhotoUsage {
    pub key: String,
    /// The versions whose sequence holds it, and how; none for a photo no version uses.
    pub uses: Vec<(VersionId, Use)>,
}

mod editions;
mod timeline;

pub use editions::{EditionInfo, EditionLayout, EditionView};
pub use timeline::{
    At, GLANCES_MAX, Glance, Made, More, Origin, SESSION_GAP_MS, SESSION_REVISIONS_PAGE, SESSIONS_PER_PAGE, Session,
    SessionRange, SessionRevisions, Summary, Timeline, TimelineQuery, VersionCard,
};

/// The name a project's first version gets.
const FIRST_VERSION: &str = "Version 1";

pub struct ProjectBook {
    db: Database,
    /// The schema of a book a newer build wrote: it is read, and nothing is written to it.
    newer: Option<u32>,
}

/// A version's revisions and snapshots, as one transaction sees them.
struct Stored<'t, T> {
    version: u128,
    revs: &'t T,
    snaps: &'t T,
}

impl<T: ReadableTable<(u128, u64), &'static [u8]>> Revisions for Stored<'_, T> {
    type Error = anyhow::Error;

    fn revision(&self, rev: Rev) -> anyhow::Result<Revision> {
        let bytes = self.revs.get((self.version, rev))?.ok_or_else(|| anyhow!("revision {rev} is missing"))?;
        serde_json::from_slice(bytes.value()).with_context(|| format!("reading revision {rev}"))
    }

    fn snapshot(&self, rev: Rev) -> anyhow::Result<Option<Doc>> {
        let Some(bytes) = self.snaps.get((self.version, rev))? else { return Ok(None) };
        Ok(Some(serde_json::from_slice(bytes.value()).with_context(|| format!("reading the snapshot at {rev}"))?))
    }

    fn parent(&self, rev: Rev) -> anyhow::Result<Option<Rev>> {
        let bytes = self.revs.get((self.version, rev))?.ok_or_else(|| anyhow!("revision {rev} is missing"))?;
        let listed: Listed =
            serde_json::from_slice(bytes.value()).with_context(|| format!("reading revision {rev}"))?;
        Ok(listed.parent)
    }
}

/// A revision as the history lists it, read without building its ops (they are skipped,
/// and counted).
#[derive(Default, Deserialize)]
#[serde(default)]
struct Listed {
    parent: Option<Rev>,
    at: i64,
    begun: i64,
    label: String,
    name: Option<String>,
    ops: Vec<serde::de::IgnoredAny>,
    restored: Option<Rev>,
}

impl ProjectBook {
    pub fn open(path: &Path, ctl: &OpenControl) -> anyhow::Result<Self> {
        let db = crate::db::open(path, "projects", ctl)?;
        let tx = db.begin_write()?;
        tx.open_table(PROJECTS)?;
        tx.open_table(HEADS)?;
        tx.open_table(REVS)?;
        tx.open_table(SNAPS)?;
        tx.open_table(editions::EDITIONS)?;
        tx.open_table(editions::EDITION_REVS)?;
        tx.open_table(editions::EDITION_SNAPS)?;
        let newer = {
            let mut meta = tx.open_table(META)?;
            let stored = meta.get("schema")?.map(|v| v.value().parse::<u32>().unwrap_or(u32::MAX));
            match stored {
                Some(schema) if schema > SCHEMA => Some(schema),
                Some(schema) if schema == SCHEMA => None,
                _ => {
                    meta.insert("schema", SCHEMA.to_string().as_str())?;
                    None
                }
            }
        };
        if newer.is_none() && tx.open_table(META)?.get(LAYOUT_MOVED)?.is_none() {
            let (moved, all) = move_layout(&tx, crate::edits::now_ms())?;
            if moved > 0 {
                eprintln!("projects: blank pages and pauses of {moved} version(s) moved into their books");
            }
            if all {
                tx.open_table(META)?.insert(LAYOUT_MOVED, "1")?;
            }
        }
        tx.commit()?;
        Ok(Self { db, newer })
    }

    /// A transaction to change the book in; an error for a book a newer build wrote.
    fn begin_write(&self) -> anyhow::Result<redb::WriteTransaction> {
        if let Some(schema) = self.newer {
            bail!(
                "the projects were saved by a newer C1 Studio (schema {schema}, this build reads {SCHEMA}): they can be looked at, not changed"
            );
        }
        Ok(self.db.begin_write()?)
    }

    /// Every project, the one changed last first. One this build cannot read is left out
    /// (and logged) rather than failing the list; it can still be deleted.
    pub fn list(&self) -> anyhow::Result<Vec<Project>> {
        let tx = self.db.begin_read()?;
        let mut out: Vec<Project> = Vec::new();
        for entry in tx.open_table(PROJECTS)?.iter()? {
            let (id, bytes) = entry?;
            match serde_json::from_slice(bytes.value()) {
                Ok(project) => out.push(project),
                Err(e) => eprintln!("project {} left out of the list: {e}", uuid::Uuid::from_u128(id.value())),
            }
        }
        out.sort_by_key(|p| std::cmp::Reverse(p.modified));
        Ok(out)
    }

    pub fn project(&self, id: ProjectId) -> anyhow::Result<Project> {
        let tx = self.db.begin_read()?;
        read_project(&tx.open_table(PROJECTS)?, id)
    }

    /// A new project called `name`, with one version: an empty pool and one section.
    pub fn create(&self, name: &str, at: i64) -> anyhow::Result<Project> {
        let version =
            Version { id: VersionId::new(), meta: VersionMeta { name: FIRST_VERSION.into(), ..Default::default() } };
        let project = Project {
            schema: SCHEMA,
            id: ProjectId::new(),
            meta: ProjectMeta { name: name.to_owned(), ..ProjectMeta::default() },
            created: at,
            modified: at,
            current: version.id,
            versions: vec![version.clone()],
        };
        let tx = self.begin_write()?;
        start(&tx, project.id, version.id, Doc::new(SectionId::new()), at)?;
        write_project(&mut tx.open_table(PROJECTS)?, &project)?;
        tx.commit()?;
        Ok(project)
    }

    /// Changes what `update` names of the project `id`. None of it is part of a history:
    /// but a version set *for review* or *final* names its head revision so (unless it has a
    /// name already), to be found again in its history.
    pub fn update(&self, id: ProjectId, update: ProjectUpdate, at: i64) -> anyhow::Result<Project> {
        let tx = self.begin_write()?;
        let mut named: Option<(VersionId, &str)> = None;
        let project = {
            let mut projects = tx.open_table(PROJECTS)?;
            let mut project = read_project(&projects, id)?;
            let ProjectUpdate { name, note, current, version, pool_scope, chapter_start, first_page } = update;
            if let Some(name) = name {
                project.meta.name = name;
            }
            if let Some(note) = note {
                project.meta.note = note;
            }
            if let Some(scope) = pool_scope {
                project.meta.pool_scope = scope;
            }
            if let Some(start) = chapter_start {
                project.meta.chapter_start = start;
            }
            if let Some(page) = first_page {
                project.meta.first_page = page;
            }
            if let Some(current) = current {
                if !project.versions.iter().any(|v| v.id == current) {
                    bail!("the project has no version {current}");
                }
                project.current = current;
            }
            if let Some(change) = version {
                let version = project
                    .versions
                    .iter_mut()
                    .find(|v| v.id == change.id)
                    .ok_or_else(|| anyhow!("the project has no version {}", change.id))?;
                let VersionUpdate { name, status, note, receives_pool_updates, export, .. } = change;
                if let Some(export) = export {
                    version.meta.remember(export);
                }
                if status.is_some_and(|s| s != version.meta.status) {
                    named = match status {
                        Some(Status::Review) => Some((version.id, "For review")),
                        Some(Status::Final) => Some((version.id, "Final")),
                        _ => None,
                    };
                }
                version.meta.name = name.unwrap_or_else(|| version.meta.name.clone());
                version.meta.status = status.unwrap_or(version.meta.status);
                version.meta.note = note.unwrap_or_else(|| version.meta.note.clone());
                version.meta.receives_pool_updates =
                    receives_pool_updates.unwrap_or(version.meta.receives_pool_updates);
            }
            project.modified = at;
            write_project(&mut projects, &project)?;
            project
        };
        if let Some((version, name)) = named {
            let head = read_head(&tx.open_table(HEADS)?, version)?.head.rev;
            let mut revs = tx.open_table(REVS)?;
            let key = (version.0.as_u128(), head);
            let mut revision: Revision = {
                let bytes = revs.get(key)?.ok_or_else(|| anyhow!("version {version} has no revision {head}"))?;
                serde_json::from_slice(bytes.value()).with_context(|| format!("reading revision {head}"))?
            };
            if revision.name.is_none() {
                revision.name = Some(name.to_owned());
                revs.insert(key, serde_json::to_vec(&revision)?.as_slice())?;
            }
        }
        tx.commit()?;
        Ok(project)
    }

    /// Deletes the project `id`, every version and all their history. Its versions are
    /// found from their heads, so a project this build cannot read is deleted too.
    pub fn delete(&self, id: ProjectId) -> anyhow::Result<()> {
        let tx = self.begin_write()?;
        {
            let mut projects = tx.open_table(PROJECTS)?;
            if projects.remove(id.0.as_u128())?.is_none() {
                bail!("no project {id}");
            }
            let (mut heads, mut revs, mut snaps) = (tx.open_table(HEADS)?, tx.open_table(REVS)?, tx.open_table(SNAPS)?);
            let mut versions = Vec::new();
            for entry in heads.iter()? {
                let (version, bytes) = entry?;
                let stored: Option<DocHead> = serde_json::from_slice(bytes.value()).ok();
                if stored.is_some_and(|s| s.project == id) {
                    versions.push(version.value());
                }
            }
            for v in versions {
                heads.remove(v)?;
                revs.retain_in((v, 0)..=(v, u64::MAX), |_, _| false)?;
                snaps.retain_in((v, 0)..=(v, u64::MAX), |_, _| false)?;
            }
        }
        editions::delete_of(&tx, id)?;
        tx.commit()?;
        Ok(())
    }

    /// The version `version` at its head.
    pub fn doc(&self, version: VersionId) -> anyhow::Result<DocView> {
        let tx = self.db.begin_read()?;
        let stored = read_head(&tx.open_table(HEADS)?, version)?;
        let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        view(&Stored { version: version.0.as_u128(), revs: &revs, snaps: &snaps }, version, &stored)
    }

    /// Applies `batch` to the version `version` at its head, as one revision (or joined to
    /// the head's: see `c1projects::history`). A batch that fails changes nothing.
    ///
    /// Slots taken out of the story take the pages and breaks the version's books anchored
    /// to them along to a neighbour (a revision in each book that has some).
    pub fn edit(&self, version: VersionId, batch: Batch) -> anyhow::Result<DocView> {
        let tx = self.begin_write()?;
        let (view, changed) = story_edit_in(&tx, version, batch, None)?;
        // Nothing changed: nothing to keep.
        if changed {
            tx.commit()?;
        }
        Ok(view)
    }

    /// Makes a change to the pool of `edit.source` and of the other versions its scope
    /// reaches, in one write: one revision in each version that changes, none in one that
    /// does not. What each version takes follows `c1projects::pool`: a photo a version's
    /// sequence uses stays in its pool, and a note that differs from the source's before
    /// is left (a conflict) unless `edit.overwrite`. A version that cannot take it (one a
    /// newer build wrote) is reported and the rest go ahead; the source failing fails all.
    pub fn edit_many(&self, edit: PoolEdit) -> anyhow::Result<PoolEdited> {
        let PoolEdit { source, scope, ops, then, overwrite, label, at } = edit;
        if let Some(op) = ops.iter().find(|op| !pool::is_pool_op(op)) {
            bail!("only changes to the pool reach other versions, not {op:?}");
        }
        let tx = self.begin_write()?;
        let mut changed = false;
        let edited = {
            let (stored, opened) = open_in(&tx, source)?;
            let project = read_project(&tx.open_table(PROJECTS)?, stored.project)?;
            let before = pool::notes_before(&opened.doc, &ops);
            let mut view = DocView::new(&stored, source, opened.doc.clone(), opened.read_only.clone());
            let mut versions = Vec::new();
            for version in reached(&project, source, &scope)? {
                let mine = version == source;
                let mut outcome =
                    PoolOutcome { version, changed: false, kept: Vec::new(), conflicts: Vec::new(), error: None };
                let doc = if mine { opened.doc.clone() } else { open_in(&tx, version)?.1.doc };
                let spread = pool::spread(&doc, &ops, (!mine).then_some(&before), overwrite)?;
                outcome.kept = spread.kept;
                outcome.conflicts = spread.conflicts;
                let mut batch = spread.ops;
                if mine {
                    batch.extend(then.iter().cloned());
                }
                if !batch.is_empty() {
                    let batch = Batch { ops: batch, label: label.clone(), coalesce: None, at };
                    match story_edit_in(&tx, version, batch, Some(&doc)) {
                        Ok((now, made)) => {
                            outcome.changed = made;
                            changed |= made;
                            if mine {
                                view = now;
                            }
                        }
                        // Nothing was written for it: the others go ahead.
                        Err(e) if !mine => outcome.error = Some(format!("{e:#}")),
                        Err(e) => return Err(e),
                    }
                }
                versions.push(outcome);
            }
            PoolEdited { view, versions }
        };
        if changed {
            tx.commit()?;
        }
        Ok(edited)
    }

    /// How each photo in the pool of any version of the project `id` is used across its
    /// versions, read from their heads: which sequences hold it, chosen or as an alternate.
    /// A photo no version uses has no uses. Photos are in the order the pools list them.
    pub fn usage(&self, id: ProjectId) -> anyhow::Result<Vec<PhotoUsage>> {
        let tx = self.db.begin_read()?;
        let project = read_project(&tx.open_table(PROJECTS)?, id)?;
        let (heads, revs, snaps) = (tx.open_table(HEADS)?, tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        let mut out: Vec<PhotoUsage> = Vec::new();
        let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for version in &project.versions {
            let stored = read_head(&heads, version.id)?;
            let revisions = Stored { version: version.id.0.as_u128(), revs: &revs, snaps: &snaps };
            // A version read only in part is counted as far as it reads.
            let doc = history::materialise(&revisions, stored.head.rev)?.doc;
            let uses = pool::uses(&doc);
            for entry in &doc.pool {
                let key = &entry.photo.key;
                let i = *at.entry(key.clone()).or_insert_with(|| {
                    out.push(PhotoUsage { key: key.clone(), uses: Vec::new() });
                    out.len() - 1
                });
                if let Some(how) = uses.get(key.as_str()) {
                    out[i].uses.push((version.id, *how));
                }
            }
        }
        Ok(out)
    }

    /// Moves the head back a revision; the version as it was when nothing is left to undo.
    pub fn undo(&self, version: VersionId) -> anyhow::Result<DocView> {
        self.move_head(version, "Undo", |stored, head| history::undo(stored, head))
    }

    /// Moves the head forward to the revision last undone.
    pub fn redo(&self, version: VersionId) -> anyhow::Result<DocView> {
        self.move_head(version, "Redo", |_, head| Ok(history::redo(head)))
    }

    /// Moves the head to the revision `rev`, any of the version's history: back along its
    /// path as that many undos, forward as that many redos (see `history::restore`).
    pub fn restore(&self, version: VersionId, rev: Rev) -> anyhow::Result<DocView> {
        self.move_head(version, "Restore", |stored, head| Ok(Some(history::restore(stored, head, rev)?)))
    }

    /// The version `version` as it was at the revision `rev`, to look at: its head stays.
    pub fn doc_at(&self, version: VersionId, rev: Rev) -> anyhow::Result<DocView> {
        let tx = self.db.begin_read()?;
        let stored = read_head(&tx.open_table(HEADS)?, version)?;
        if rev > stored.head.last {
            bail!("version {version} has no revision {rev}");
        }
        let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        let opened = history::materialise(&Stored { version: version.0.as_u128(), revs: &revs, snaps: &snaps }, rev)?;
        Ok(DocView {
            project: stored.project,
            version,
            rev,
            doc: opened.doc,
            read_only: opened.read_only,
            can_undo: false,
            can_redo: false,
        })
    }

    /// Moves a version's head where `to` says (nowhere for none), and reads it there. Slots
    /// the story loses on the way take the pages its books anchored to them along to a
    /// neighbour, as an edit does (`label` names that step in the books).
    fn move_head(
        &self,
        version: VersionId,
        label: &str,
        to: impl FnOnce(&Stored<'_, Table<'_, (u128, u64), &'static [u8]>>, &Head) -> anyhow::Result<Option<Head>>,
    ) -> anyhow::Result<DocView> {
        let tx = self.begin_write()?;
        let (view, before) = {
            let mut heads = tx.open_table(HEADS)?;
            let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
            let mut stored = read_head(&heads, version)?;
            let revisions = Stored { version: version.0.as_u128(), revs: &revs, snaps: &snaps };
            let mut before = None;
            if let Some(head) = to(&revisions, &stored.head)? {
                if head.rev != stored.head.rev {
                    before = Some(history::materialise(&revisions, stored.head.rev)?.doc);
                }
                stored.head = head;
                write_head(&mut heads, version, &stored)?;
            }
            (view(&revisions, version, &stored)?, before)
        };
        if let Some(before) = before
            && view.read_only.is_none()
        {
            let at = crate::edits::now_ms();
            editions::reanchor_in(&tx, view.project, version, Some(&before), &view.doc, label, at, None, true)?;
        }
        tx.commit()?;
        Ok(view)
    }

    /// Names the revision `rev` of the version `version`, to find it again (a blank name, or
    /// none, takes the name off). Later small changes never join a named revision; the
    /// name is not part of the history, so naming is not undone.
    pub fn name_revision(&self, version: VersionId, rev: Rev, name: Option<String>) -> anyhow::Result<()> {
        let tx = self.begin_write()?;
        {
            let mut revs = tx.open_table(REVS)?;
            let key = (version.0.as_u128(), rev);
            let mut revision: Revision = {
                let bytes = revs.get(key)?.ok_or_else(|| anyhow!("version {version} has no revision {rev}"))?;
                serde_json::from_slice(bytes.value()).with_context(|| format!("reading revision {rev}"))?
            };
            revision.name = name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
            revs.insert(key, serde_json::to_vec(&revision)?.as_slice())?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Every revision of the version `version`, oldest first, and where its head is.
    pub fn history(&self, version: VersionId) -> anyhow::Result<HistoryView> {
        self.history_page(version, &HistoryPage::default())
    }

    /// Some of the revisions of the version `version` (see [`HistoryPage`]), oldest first,
    /// and where its head is. Read from the newest end: the newest page of a long history
    /// costs the page, not the history, so the panel reads it after every edit.
    pub fn history_page(&self, version: VersionId, page: &HistoryPage) -> anyhow::Result<HistoryView> {
        let tx = self.db.begin_read()?;
        let stored = read_head(&tx.open_table(HEADS)?, version)?;
        let v = version.0.as_u128();
        let revs = tx.open_table(REVS)?;
        let lo = page.after.map_or(0, |a| a.saturating_add(1));
        let hi = page.before.unwrap_or(u64::MAX);
        let mut revisions = Vec::new();
        if lo < hi {
            for entry in revs.range((v, lo)..(v, hi))?.rev() {
                if revisions.len() >= page.newest.unwrap_or(usize::MAX) {
                    break;
                }
                let (k, bytes) = entry?;
                let rev = k.value().1;
                let r: Listed =
                    serde_json::from_slice(bytes.value()).with_context(|| format!("reading revision {rev}"))?;
                if page.named && r.name.is_none() {
                    continue;
                }
                revisions.push(RevisionInfo::of(rev, r, false));
            }
        }
        revisions.reverse();
        // Which of them undo reaches: the head's path, walked down as far as the oldest.
        if let Some(oldest) = revisions.first().map(|r| r.rev) {
            let snaps = tx.open_table(SNAPS)?;
            let stored_revs = Stored { version: v, revs: &revs, snaps: &snaps };
            let mut path = HashSet::new();
            let mut at = Some(stored.head.rev);
            while let Some(rev) = at.filter(|r| *r >= oldest) {
                path.insert(rev);
                at = stored_revs.parent(rev)?;
            }
            for r in &mut revisions {
                r.on_path = path.contains(&r.rev);
            }
        }
        Ok(HistoryView { head: stored.head, revisions })
    }

    /// A new version of the project, called `name`: the version `from` as it is at `rev`
    /// (at its head for none), with the same section and slot ids, so the two can be
    /// compared slot by slot. Its history starts there.
    pub fn fork(&self, from: VersionId, rev: Option<Rev>, name: &str, at: i64) -> anyhow::Result<(Project, VersionId)> {
        self.fork_with(from, rev, name, None, at)
    }

    /// [`Self::fork`], and `then` made in the new version as its first revision, in the
    /// same write: the alternates promoted (`Choose` ops), so one undo there shows the
    /// version it came from.
    pub fn fork_with(
        &self,
        from: VersionId,
        rev: Option<Rev>,
        name: &str,
        then: Option<Batch>,
        at: i64,
    ) -> anyhow::Result<(Project, VersionId)> {
        let tx = self.begin_write()?;
        let out = {
            let source = read_head(&tx.open_table(HEADS)?, from)?;
            let rev = rev.unwrap_or(source.head.rev);
            if rev > source.head.last {
                bail!("version {from} has no revision {rev}");
            }
            let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
            let opened = history::materialise(&Stored { version: from.0.as_u128(), revs: &revs, snaps: &snaps }, rev)?;
            drop((revs, snaps));
            if let Some(why) = opened.read_only {
                bail!("this version cannot be copied here: it {why}");
            }
            let id = VersionId::new();
            start(&tx, source.project, id, opened.doc, at)?;
            if let Some(batch) = then {
                edit_in(&tx, id, batch)?;
            }
            let mut projects = tx.open_table(PROJECTS)?;
            let mut project = read_project(&projects, source.project)?;
            let meta = VersionMeta { name: name.to_owned(), from: Some((from, rev)), ..VersionMeta::default() };
            project.versions.push(Version { id, meta });
            project.modified = at;
            write_project(&mut projects, &project)?;
            (project, id)
        };
        tx.commit()?;
        Ok(out)
    }

    /// Deletes the version `version` and all its history. A project keeps one version at
    /// least; one opened on the version deleted opens on the version it came from (or the
    /// one before it in the list). Versions forked from it keep where they came from, and
    /// list as from a version deleted.
    pub fn delete_version(&self, version: VersionId, at: i64) -> anyhow::Result<Project> {
        let tx = self.begin_write()?;
        let project = {
            let mut heads = tx.open_table(HEADS)?;
            let stored = read_head(&heads, version)?;
            let mut projects = tx.open_table(PROJECTS)?;
            let mut project = read_project(&projects, stored.project)?;
            let i = project
                .versions
                .iter()
                .position(|v| v.id == version)
                .ok_or_else(|| anyhow!("the project has no version {version}"))?;
            if project.versions.len() == 1 {
                bail!("a project keeps one version at least: delete the project instead");
            }
            let gone = project.versions.remove(i);
            // Versions made from it say where they came from by its name from now on.
            for child in project.versions.iter_mut().filter(|v| v.meta.from.is_some_and(|(f, _)| f == version)) {
                child.meta.from_name.get_or_insert_with(|| gone.meta.name.clone());
            }
            if project.current == version {
                let parent = gone.meta.from.map(|(v, _)| v).filter(|v| project.versions.iter().any(|x| x.id == *v));
                project.current = parent.unwrap_or(project.versions[i.saturating_sub(1)].id);
            }
            project.modified = at;
            write_project(&mut projects, &project)?;
            let v = version.0.as_u128();
            heads.remove(v)?;
            tx.open_table(REVS)?.retain_in((v, 0)..=(v, u64::MAX), |_, _| false)?;
            tx.open_table(SNAPS)?.retain_in((v, 0)..=(v, u64::MAX), |_, _| false)?;
            project
        };
        tx.commit()?;
        Ok(project)
    }

    /// The versions `a` and `b` at their heads, and what `b` has that `a` has not
    /// (`c1projects::diff`).
    pub fn compare(&self, a: VersionId, b: VersionId) -> anyhow::Result<Comparison> {
        let tx = self.db.begin_read()?;
        let heads = tx.open_table(HEADS)?;
        let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        let read = |version: VersionId| -> anyhow::Result<DocView> {
            let stored = read_head(&heads, version)?;
            view(&Stored { version: version.0.as_u128(), revs: &revs, snaps: &snaps }, version, &stored)
        };
        let (a, b) = (read(a)?, read(b)?);
        if a.project != b.project {
            bail!("the two versions are of different projects");
        }
        let d = diff::diff(&a.doc, &b.doc);
        let heads = (ComparedAt::of(a.version, a.rev, &a.doc)?, ComparedAt::of(b.version, b.rev, &b.doc)?);
        Ok(Comparison { heads, matching: d.matching, changes: d.entries(), a, b })
    }

    /// Makes in `target` the changes `keys` (from [`Self::compare`]) that `source` has and
    /// it has not, as one revision called `label`: one undo takes them all back. `seen` is
    /// where the two stood when they were compared ([`Comparison::heads`]): when it is not
    /// `target` and `source`, when either version's head has moved or been changed in place
    /// since (an edit joined to the head revision keeps its number), or when a key is no
    /// longer among the changes, it is an error ([`CHANGED_SINCE`]) and nothing changes, as
    /// a key alone (`chosen:<slot>`) does not say which photo was seen chosen.
    pub fn cherry_pick(
        &self,
        target: VersionId,
        source: VersionId,
        seen: &(ComparedAt, ComparedAt),
        keys: &[String],
        label: String,
        at: i64,
    ) -> anyhow::Result<DocView> {
        self.cherry_pick_at(target, At { version: source, rev: None }, seen, keys, label, at)
    }

    /// [`Self::cherry_pick`] from any state: `source` at its head, or as it was at a past
    /// revision (of `target` itself, too), for changes picked from a comparison made by
    /// [`Self::compare_at`] with `target` at its head as `a`. A past revision never changes,
    /// so only `target` moving since makes it [`CHANGED_SINCE`]; a revision `source` does
    /// not have is an error.
    pub fn cherry_pick_at(
        &self,
        target: VersionId,
        source: At,
        seen: &(ComparedAt, ComparedAt),
        keys: &[String],
        label: String,
        at: i64,
    ) -> anyhow::Result<DocView> {
        let tx = self.begin_write()?;
        let (view, changed) = {
            let (stored, a) = open_in(&tx, target)?;
            let (theirs, rev, b) = open_at_in(&tx, source)?;
            if stored.project != theirs.project {
                bail!("the two versions are of different projects");
            }
            let now = (ComparedAt::of(target, stored.head.rev, &a.doc)?, ComparedAt::of(source.version, rev, &b.doc)?);
            if &now != seen {
                bail!("{CHANGED_SINCE}");
            }
            if let Some(why) = b.read_only {
                bail!("changes cannot be taken from that version here: it {why}");
            }
            let d = diff::diff(&a.doc, &b.doc);
            let known: HashSet<String> = d.changes.iter().map(Change::key).collect();
            if keys.iter().any(|k| !known.contains(k)) {
                bail!("{CHANGED_SINCE}");
            }
            let wanted: HashSet<&str> = keys.iter().map(String::as_str).collect();
            let ops = d.to_ops(&a.doc, &b.doc, |c| wanted.contains(c.key().as_str()))?;
            if ops.is_empty() {
                (DocView::new(&stored, target, a.doc, a.read_only), false)
            } else {
                story_edit_in(&tx, target, Batch { ops, label, coalesce: None, at }, Some(&a.doc))?
            }
        };
        if changed {
            tx.commit()?;
        }
        Ok(view)
    }
}

/// What [`ProjectBook::cherry_pick`] says when a version changed since the comparison the
/// changes were picked from: the window compares again on it.
pub const CHANGED_SINCE: &str = "the versions changed since they were compared: compare them again";

/// Two versions at their heads, and what the second has that the first has not.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparison {
    /// Where `a` and `b` stood when compared, for [`ProjectBook::cherry_pick`].
    pub heads: (ComparedAt, ComparedAt),
    pub a: DocView,
    pub b: DocView,
    pub matching: Matching,
    pub changes: Vec<Entry>,
}

/// Where a version stood when it was compared: its head revision, and a stamp of what that
/// held. An edit joined to the head revision (typing a note, a run of drags) keeps the
/// revision's number but not its stamp.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparedAt {
    pub version: VersionId,
    pub rev: Rev,
    /// A hash of the document, in hex (a number this long would not survive JavaScript).
    pub stamp: String,
}

impl ComparedAt {
    fn of(version: VersionId, rev: Rev, doc: &Doc) -> anyhow::Result<Self> {
        use std::hash::{DefaultHasher, Hasher};
        let mut hash = DefaultHasher::new();
        hash.write(&serde_json::to_vec(doc)?);
        Ok(ComparedAt { version, rev, stamp: format!("{:016x}", hash.finish()) })
    }
}

impl DocView {
    fn new(stored: &DocHead, version: VersionId, doc: Doc, read_only: Option<String>) -> Self {
        DocView {
            project: stored.project,
            version,
            rev: stored.head.rev,
            doc,
            read_only,
            can_undo: stored.head.can_undo(),
            can_redo: stored.head.can_redo(),
        }
    }
}

/// The version at its head, read from `revisions`.
fn view<R: Revisions<Error = anyhow::Error>>(
    revisions: &R,
    version: VersionId,
    stored: &DocHead,
) -> anyhow::Result<DocView> {
    let opened = history::materialise(revisions, stored.head.rev)?;
    Ok(DocView::new(stored, version, opened.doc, opened.read_only))
}

/// Applies `batch` to the version `version` at its head within `tx`, and says whether it
/// changed: a batch that changes nothing keeps no revision.
fn edit_in(tx: &redb::WriteTransaction, version: VersionId, batch: Batch) -> anyhow::Result<(DocView, bool)> {
    let at = batch.at;
    let mut heads = tx.open_table(HEADS)?;
    let (mut revs, mut snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
    let mut stored = read_head(&heads, version)?;
    let v = version.0.as_u128();
    let edited = history::edit(&Stored { version: v, revs: &revs, snaps: &snaps }, &stored.head, batch)?;
    let Some(write) = edited.write else {
        return Ok((DocView::new(&stored, version, edited.doc, None), false));
    };
    keep(&mut revs, &mut snaps, v, &write)?;
    stored.head = edited.head;
    write_head(&mut heads, version, &stored)?;
    touch(&mut tx.open_table(PROJECTS)?, stored.project, at)?;
    Ok((DocView::new(&stored, version, edited.doc, None), true))
}

/// [`edit_in`], for an edit of the story: slots it takes out take the pages and breaks the
/// version's books anchored to them along to a neighbour, and pages it moves take away the
/// books' own page layouts whose numbers then hold no photo page (a revision in each book
/// that changes). `before` is the version at its head, when the caller has read it already.
fn story_edit_in(
    tx: &redb::WriteTransaction,
    version: VersionId,
    batch: Batch,
    before: Option<&Doc>,
) -> anyhow::Result<(DocView, bool)> {
    // Ops that never take a slot out of the story need not read it first.
    let keeps = |op: &Op| {
        matches!(
            op,
            Op::AddPhotos { .. }
                | Op::NotePhoto { .. }
                | Op::AddSection { .. }
                | Op::RenameSection { .. }
                | Op::NoteSection { .. }
                | Op::MoveSection { .. }
                | Op::InsertSlots { .. }
                | Op::MoveSlots { .. }
                | Op::NoteSlot { .. }
                | Op::SetKind { .. }
                | Op::Unstack { .. }
                | Op::AddAlternate { .. }
                | Op::RemoveAlternate { .. }
                | Op::Choose { .. }
        )
    };
    // Ops that never move a page of a book.
    let still = |op: &Op| {
        matches!(
            op,
            Op::AddPhotos { .. }
                | Op::RemovePhotos { .. }
                | Op::NotePhoto { .. }
                | Op::NoteSection { .. }
                | Op::NoteSlot { .. }
                | Op::AddAlternate { .. }
                | Op::RemoveAlternate { .. }
                | Op::Choose { .. }
        )
    };
    let moved = !batch.ops.iter().all(still);
    let read;
    // A move of pages needs it too, but only where a book from before layouts by photo may
    // be laid out on it.
    let project = read_head(&tx.open_table(HEADS)?, version)?.project;
    let before = match before {
        _ if batch.ops.iter().all(keeps) && !(moved && editions::may_migrate(tx, project)?) => None,
        Some(doc) => Some(doc),
        None => {
            read = open_in(tx, version)?.1.doc;
            Some(&read)
        }
    };
    let (label, at) = (batch.label.clone(), batch.at);
    let (view, changed) = edit_in(tx, version, batch)?;
    if changed && (before.is_some() || moved) {
        editions::reanchor_in(tx, view.project, version, before, &view.doc, &label, at, None, moved)?;
    }
    Ok((view, changed))
}

/// The version `version` at its head, as `tx` sees it, with where its head is.
fn open_in(tx: &redb::WriteTransaction, version: VersionId) -> anyhow::Result<(DocHead, history::Opened)> {
    let stored = read_head(&tx.open_table(HEADS)?, version)?;
    let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
    let opened =
        history::materialise(&Stored { version: version.0.as_u128(), revs: &revs, snaps: &snaps }, stored.head.rev)?;
    Ok((stored, opened))
}

/// The version `at.version` at the revision `at.rev` (its head for none), as `tx` sees it,
/// with where its head is and the revision read. A revision it does not have is an error.
fn open_at_in(tx: &redb::WriteTransaction, at: At) -> anyhow::Result<(DocHead, Rev, history::Opened)> {
    let stored = read_head(&tx.open_table(HEADS)?, at.version)?;
    let rev = at.rev.unwrap_or(stored.head.rev);
    if rev > stored.head.last {
        bail!("version {} has no revision {rev}", at.version);
    }
    let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
    let opened = history::materialise(&Stored { version: at.version.0.as_u128(), revs: &revs, snaps: &snaps }, rev)?;
    Ok((stored, rev, opened))
}

/// Moves the blank pages and pauses of every version's story (written before books had
/// pages of their own) into the version's books, at the same places, and out of the story:
/// one revision in each book and each version that changes. An undo in the version brings
/// them back to the story, but not to its books, which took them over (see
/// `c1projects::edition::Book::layout_taken`). A version this build cannot change is passed
/// over; so is one with a book it cannot change, or with nothing but blank pages and pauses
/// (nothing to anchor them to): its story keeps them, and its books lay them out as before.
/// How many versions changed, and whether every one could be (else it is tried again on the
/// next open).
fn move_layout(tx: &redb::WriteTransaction, at: i64) -> anyhow::Result<(usize, bool)> {
    let mut todo = Vec::new();
    {
        let heads = tx.open_table(HEADS)?;
        let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        for entry in heads.iter()? {
            let (key, bytes) = entry?;
            let Ok(stored) = serde_json::from_slice::<DocHead>(bytes.value()) else { continue };
            let v = key.value();
            let Ok(opened) = history::materialise(&Stored { version: v, revs: &revs, snaps: &snaps }, stored.head.rev)
            else {
                continue;
            };
            let gone = overlay::legacy_layout(&opened.doc);
            if opened.read_only.is_none() && !gone.is_empty() {
                todo.push((VersionId(uuid::Uuid::from_u128(v)), stored.project, opened.doc, gone));
            }
        }
    }
    let (mut moved, mut all) = (0, true);
    for (version, project, doc, gone) in todo {
        if !editions::layout_moved_in(tx, project, version, &doc, LAYOUT_MOVED_LABEL, at)? {
            all = false;
            continue;
        }
        let batch =
            Batch { ops: vec![Op::RemoveSlots { ids: gone }], label: LAYOUT_MOVED_LABEL.into(), coalesce: None, at };
        if edit_in(tx, version, batch)?.1 {
            moved += 1;
        }
    }
    Ok((moved, all))
}

/// The versions of `project` a change made in `source` reaches by `scope`: the source
/// first, then the others in the project's order.
fn reached(project: &Project, source: VersionId, scope: &Scope) -> anyhow::Result<Vec<VersionId>> {
    let mut out = vec![source];
    match scope {
        Scope::This => {}
        Scope::All => {
            out.extend(project.versions.iter().filter(|v| v.id != source && v.meta.receives_pool_updates).map(|v| v.id))
        }
        // Picked by the user: they take it whether or not they take pool updates.
        Scope::Some(ids) => {
            for id in ids {
                if !project.versions.iter().any(|v| v.id == *id) {
                    bail!("the project has no version {id}");
                }
                if !out.contains(id) {
                    out.push(*id);
                }
            }
        }
    }
    Ok(out)
}

/// Starts the history of the version `version` of `project` with `doc` as revision 0.
fn start(tx: &redb::WriteTransaction, project: ProjectId, version: VersionId, doc: Doc, at: i64) -> anyhow::Result<()> {
    let (write, head) = history::start(doc, at, "Made");
    let v = version.0.as_u128();
    keep(&mut tx.open_table(REVS)?, &mut tx.open_table(SNAPS)?, v, &write)?;
    write_head(&mut tx.open_table(HEADS)?, version, &DocHead { project, head })
}

/// Keeps a revision, and its snapshot when it has one.
fn keep<D: history::Document + Serialize>(
    revs: &mut Table<(u128, u64), &[u8]>,
    snaps: &mut Table<(u128, u64), &[u8]>,
    version: u128,
    write: &Write<D>,
) -> anyhow::Result<()>
where
    D::Op: Serialize,
{
    revs.insert((version, write.rev), serde_json::to_vec(&write.revision)?.as_slice())?;
    if let Some(doc) = &write.snapshot {
        snaps.insert((version, write.rev), serde_json::to_vec(doc)?.as_slice())?;
    }
    Ok(())
}

fn read_head(heads: &impl ReadableTable<u128, &'static [u8]>, version: VersionId) -> anyhow::Result<DocHead> {
    let bytes = heads.get(version.0.as_u128())?.ok_or_else(|| anyhow!("no version {version}"))?;
    serde_json::from_slice(bytes.value()).with_context(|| format!("reading where version {version} stands"))
}

fn write_head(heads: &mut Table<u128, &[u8]>, version: VersionId, stored: &DocHead) -> anyhow::Result<()> {
    heads.insert(version.0.as_u128(), serde_json::to_vec(stored)?.as_slice())?;
    Ok(())
}

fn read_project(projects: &impl ReadableTable<u128, &'static [u8]>, id: ProjectId) -> anyhow::Result<Project> {
    let bytes = projects.get(id.0.as_u128())?.ok_or_else(|| anyhow!("no project {id}"))?;
    serde_json::from_slice(bytes.value()).with_context(|| format!("reading project {id}"))
}

fn write_project(projects: &mut Table<u128, &[u8]>, project: &Project) -> anyhow::Result<()> {
    projects.insert(project.id.0.as_u128(), serde_json::to_vec(project)?.as_slice())?;
    Ok(())
}

/// Marks the project `id` changed at `at`.
fn touch(projects: &mut Table<u128, &[u8]>, id: ProjectId, at: i64) -> anyhow::Result<()> {
    let mut project = read_project(projects, id)?;
    project.modified = at;
    write_project(projects, &project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use c1projects::{Op, PhotoRef, Slot, SlotId, SlotKind};

    fn book() -> (tempfile::TempDir, ProjectBook) {
        let dir = tempfile::tempdir().unwrap();
        let book = ProjectBook::open(&dir.path().join("projects.redb"), &OpenControl::default()).unwrap();
        (dir, book)
    }

    fn batch(ops: Vec<Op>, at: i64) -> Batch {
        Batch { ops, label: "test".into(), coalesce: None, at }
    }

    /// Adds photos `keys` to the pool and a slot for each to the first section.
    fn fill(book: &ProjectBook, version: VersionId, keys: &[&str], at: i64) -> DocView {
        let section = book.doc(version).unwrap().doc.sequence.sections[0].id;
        let photos = keys.iter().map(|k| PhotoRef { key: (*k).into(), name: format!("{k}.raf") }).collect();
        let slots = keys.iter().map(|k| Slot { id: SlotId::new(), kind: SlotKind::photo(*k), note: String::new() });
        let ops = vec![Op::AddPhotos { photos }, Op::InsertSlots { section, after: None, slots: slots.collect() }];
        book.edit(version, batch(ops, at)).unwrap()
    }

    fn chosen(view: &DocView) -> Vec<String> {
        view.doc
            .sequence
            .slots()
            .map(|s| match &s.kind {
                SlotKind::Photo { chosen, .. } => chosen.clone(),
                _ => String::new(),
            })
            .collect()
    }

    fn reopen(dir: &tempfile::TempDir) -> ProjectBook {
        ProjectBook::open(&dir.path().join("projects.redb"), &OpenControl::default()).unwrap()
    }

    #[test]
    fn projects_are_made_listed_changed_and_deleted() {
        let (dir, book) = book();
        let a = book.create("Kraków", 1).unwrap();
        let b = book.create("Walls", 2).unwrap();
        assert_eq!(a.versions.len(), 1);
        assert_eq!(a.current, a.versions[0].id);
        let names = |book: &ProjectBook| book.list().unwrap().into_iter().map(|p| p.meta.name).collect::<Vec<_>>();
        assert_eq!(names(&book), ["Walls", "Kraków"], "the one changed last first");

        let change = ProjectUpdate {
            name: Some("Kraków, 2026".into()),
            version: Some(VersionUpdate { id: a.current, status: Some(Status::Review), ..VersionUpdate::default() }),
            ..ProjectUpdate::default()
        };
        let a2 = book.update(a.id, change, 3).unwrap();
        assert_eq!((a2.meta.name.as_str(), a2.versions[0].meta.status), ("Kraków, 2026", Status::Review));
        assert_eq!(a2.versions[0].meta.name, FIRST_VERSION, "left out, so kept");
        assert!(book.update(a.id, ProjectUpdate { current: Some(VersionId::new()), ..Default::default() }, 4).is_err());

        fill(&book, b.current, &["x", "y"], 5);
        book.delete(b.id).unwrap();
        assert!(book.project(b.id).is_err());
        assert!(book.doc(b.current).is_err());
        drop(book);
        let book = reopen(&dir);
        assert_eq!(names(&book), ["Kraków, 2026"]);
        let tx = book.db.begin_read().unwrap();
        let v = b.current.0.as_u128();
        assert_eq!(tx.open_table(REVS).unwrap().range((v, 0)..=(v, u64::MAX)).unwrap().count(), 0);
        assert_eq!(tx.open_table(SNAPS).unwrap().range((v, 0)..=(v, u64::MAX)).unwrap().count(), 0);
    }

    #[test]
    fn edits_undo_redo_and_restore_last_across_opening_again() {
        let (dir, book) = book();
        let project = book.create("Story", 1).unwrap();
        let version = project.current;
        let filled = fill(&book, version, &["a", "b", "c"], 10);
        assert_eq!(chosen(&filled), ["a", "b", "c"]);
        assert_eq!(book.project(project.id).unwrap().modified, 10, "an edit marks the project changed");
        let ids: Vec<SlotId> = filled.doc.sequence.slots().map(|s| s.id).collect();
        let section = filled.doc.sequence.sections[0].id;
        let moved = book
            .edit(version, batch(vec![Op::MoveSlots { ids: vec![ids[0]], section, after: Some(ids[2]) }], 20))
            .unwrap();
        assert_eq!(chosen(&moved), ["b", "c", "a"]);
        assert!(moved.can_undo && !moved.can_redo);

        // A batch that fails changes nothing, and says why.
        let failed = book.edit(version, batch(vec![Op::RemoveSlots { ids: vec![SlotId::new()] }], 30));
        assert!(failed.unwrap_err().to_string().contains("no slot"));
        assert_eq!(book.doc(version).unwrap(), moved);

        let undone = book.undo(version).unwrap();
        assert_eq!(chosen(&undone), ["a", "b", "c"]);
        assert!(undone.can_redo);
        drop(book);
        let book = reopen(&dir);
        assert_eq!(book.redo(version).unwrap(), moved);
        assert!(chosen(&book.restore(version, 0).unwrap()).is_empty());
        assert!(!book.undo(version).unwrap().can_undo, "nothing before revision 0");
        let history = book.history(version).unwrap();
        assert_eq!(history.head.rev, 0);
        assert_eq!(history.revisions.iter().map(|r| r.rev).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(history.revisions[2].parent, Some(1));
    }

    #[test]
    fn many_edits_read_back_through_their_snapshots() {
        let (_dir, book) = book();
        let version = book.create("Long", 1).unwrap().current;
        let filled = fill(&book, version, &["a", "b"], 2);
        let slot = filled.doc.sequence.slots().next().unwrap().id;
        for n in 0..150 {
            book.edit(version, batch(vec![Op::NoteSlot { id: slot, note: format!("{n}") }], 10 + n * 10_000)).unwrap();
        }
        let tx = book.db.begin_read().unwrap();
        let v = version.0.as_u128();
        let snaps: Vec<u64> = tx
            .open_table(SNAPS)
            .unwrap()
            .range((v, 0)..=(v, u64::MAX))
            .unwrap()
            .map(|e| e.unwrap().0.value().1)
            .collect();
        assert_eq!(snaps, [0, 64, 128]);
        assert_eq!(book.doc(version).unwrap().doc.sequence.slot(slot).unwrap().note, "149");
        let at_100 = book.restore(version, 100).unwrap();
        assert_eq!(at_100.doc.sequence.slot(slot).unwrap().note, "98");
    }

    #[test]
    fn a_fork_keeps_the_ids_of_its_sections_and_slots() {
        let (_dir, book) = book();
        let project = book.create("Book", 1).unwrap();
        let first = fill(&book, project.current, &["a", "b", "c"], 2);
        let slot = first.doc.sequence.slots().next().unwrap().id;
        book.edit(project.current, batch(vec![Op::NoteSlot { id: slot, note: "later".into() }], 3)).unwrap();
        let (project, fork) = book.fork(project.current, Some(first.rev), "Shorter", 4).unwrap();
        assert_eq!(project.versions.len(), 2);
        assert_eq!(project.versions[1].meta.from, Some((project.current, first.rev)));
        let forked = book.doc(fork).unwrap();
        assert_eq!(forked.doc, first.doc, "the same document, ids and all");
        assert_eq!((forked.rev, forked.can_undo), (0, false));
        // The two go their own ways.
        book.edit(fork, batch(vec![Op::RemoveSlots { ids: vec![slot] }], 5)).unwrap();
        assert_eq!(book.doc(project.current).unwrap().doc.sequence.slot(slot).unwrap().note, "later");
        assert!(book.fork(project.current, Some(99), "none", 6).is_err());
    }

    #[test]
    fn small_changes_of_one_kind_keep_one_revision() {
        let (_dir, book) = book();
        let version = book.create("Notes", 1).unwrap().current;
        let slot = fill(&book, version, &["a"], 2).doc.sequence.slots().next().unwrap().id;
        for (n, text) in ["s", "sh", "sha", "shar", "sharp"].into_iter().enumerate() {
            let ops = vec![Op::NoteSlot { id: slot, note: text.into() }];
            let typed = Batch { ops, label: "Note".into(), coalesce: Some("note".into()), at: 10_000 + n as i64 * 500 };
            book.edit(version, typed).unwrap();
        }
        assert_eq!(book.history(version).unwrap().revisions.len(), 3);
        assert_eq!(book.undo(version).unwrap().doc.sequence.slot(slot).unwrap().note, "");
    }

    #[test]
    fn a_named_revision_is_never_joined() {
        let (_dir, book) = book();
        let version = book.create("Named", 1).unwrap().current;
        let slot = fill(&book, version, &["a"], 2).doc.sequence.slots().next().unwrap().id;
        let note = |text: &str, at: i64| Batch {
            ops: vec![Op::NoteSlot { id: slot, note: text.into() }],
            label: "Note".into(),
            coalesce: Some("note".into()),
            at,
        };
        book.edit(version, note("a", 10_000)).unwrap();
        book.name_revision(version, 2, Some(" for the publisher ".into())).unwrap();
        book.edit(version, note("ab", 10_500)).unwrap();
        let history = book.history(version).unwrap();
        assert_eq!(history.revisions.len(), 4, "a new revision after the named one");
        assert_eq!(history.revisions[2].name.as_deref(), Some("for the publisher"));
        book.name_revision(version, 2, Some("  ".into())).unwrap();
        assert_eq!(book.history(version).unwrap().revisions[2].name, None, "a blank name takes it off");
        assert!(book.name_revision(version, 9, Some("none".into())).is_err());
    }

    #[test]
    fn a_version_with_an_op_of_a_newer_build_opens_read_only() {
        let (_dir, book) = book();
        let version = book.create("Newer", 1).unwrap().current;
        fill(&book, version, &["a"], 2);
        // A newer build kept a revision this one does not know.
        {
            let tx = book.db.begin_write().unwrap();
            let v = version.0.as_u128();
            let newer = br#"{"parent":1,"at":3,"label":"Pin","ops":[{"op":"pin_spread","spread":"s"}],"depth":2}"#;
            tx.open_table(REVS).unwrap().insert((v, 2), newer.as_slice()).unwrap();
            let mut heads = tx.open_table(HEADS).unwrap();
            let mut stored = read_head(&heads, version).unwrap();
            stored.head = Head { rev: 2, last: 2, redo: Vec::new() };
            write_head(&mut heads, version, &stored).unwrap();
            drop(heads);
            tx.commit().unwrap();
        }
        let opened = book.doc(version).unwrap();
        assert!(opened.read_only.is_some());
        assert_eq!(opened.doc.pool.len(), 1, "shown as far as it reads");
        let refused = book.edit(version, batch(vec![Op::NotePhoto { key: "a".into(), note: "n".into() }], 4));
        assert!(refused.unwrap_err().to_string().contains("cannot be changed"));
        // Undo still steps back to what this build can change.
        assert_eq!(book.undo(version).unwrap().read_only, None);
    }

    #[test]
    fn an_edit_that_fails_part_way_keeps_nothing() {
        let (_dir, book) = book();
        let version = book.create("Atomic", 1).unwrap().current;
        let filled = fill(&book, version, &["a", "b"], 2);
        let slot = filled.doc.sequence.slots().next().unwrap().id;
        let history = book.history(version).unwrap();
        let ops = vec![
            Op::NoteSlot { id: slot, note: "changed".into() },
            Op::AddPhotos { photos: vec![PhotoRef { key: "c".into(), name: "c.raf".into() }] },
            Op::Choose { id: slot, key: "not in its stack".into() },
        ];
        assert!(book.edit(version, batch(ops, 3)).is_err());
        assert_eq!(book.history(version).unwrap(), history, "no revision, the head where it was");
        assert_eq!(book.doc(version).unwrap(), filled);
    }

    fn refs(keys: &[&str]) -> Vec<PhotoRef> {
        keys.iter().map(|k| PhotoRef { key: (*k).into(), name: format!("{k}.raf") }).collect()
    }

    fn pool_edit(source: VersionId, scope: Scope, ops: Vec<Op>, at: i64) -> PoolEdit {
        PoolEdit { source, scope, ops, label: "pool".into(), at, ..PoolEdit::default() }
    }

    fn pooled(book: &ProjectBook, version: VersionId) -> Vec<String> {
        book.doc(version).unwrap().doc.pool.into_iter().map(|e| e.photo.key).collect()
    }

    /// A project with three versions, A, B and C, the last two copies of the first with
    /// photos `a` and `b` in their sequence; C takes no pool updates.
    fn three(book: &ProjectBook) -> (Project, [VersionId; 3]) {
        let project = book.create("Three", 1).unwrap();
        let a = project.current;
        fill(book, a, &["a", "b"], 2);
        let (_, b) = book.fork(a, None, "B", 3).unwrap();
        let (_, c) = book.fork(a, None, "C", 4).unwrap();
        let off = VersionUpdate { id: c, receives_pool_updates: Some(false), ..VersionUpdate::default() };
        let project = book.update(project.id, ProjectUpdate { version: Some(off), ..Default::default() }, 5).unwrap();
        (project, [a, b, c])
    }

    #[test]
    fn photos_added_for_all_reach_the_versions_that_take_pool_updates() {
        let (_dir, book) = book();
        let (project, [a, b, c]) = three(&book);
        assert!(!project.versions[2].meta.receives_pool_updates && project.versions[1].meta.receives_pool_updates);
        let revs = |v| book.history(v).unwrap().revisions.len();
        let before = [revs(a), revs(b), revs(c)];

        let add = vec![Op::AddPhotos { photos: refs(&["x", "y"]) }];
        let edited = book.edit_many(pool_edit(a, Scope::All, add.clone(), 10)).unwrap();
        assert_eq!(edited.versions.iter().map(|o| (o.version, o.changed)).collect::<Vec<_>>(), [(a, true), (b, true)]);
        assert_eq!(edited.view.doc.pool.len(), 4);
        assert_eq!(pooled(&book, b), ["a", "b", "x", "y"]);
        assert_eq!(pooled(&book, c), ["a", "b"], "C takes no pool updates");
        assert_eq!([revs(a), revs(b), revs(c)], [before[0] + 1, before[1] + 1, before[2]], "one revision each");

        // Again: nothing changes anywhere, so no revision.
        let again = book.edit_many(pool_edit(a, Scope::All, add, 11)).unwrap();
        assert!(again.versions.iter().all(|o| !o.changed));
        assert_eq!([revs(a), revs(b)], [before[0] + 1, before[1] + 1]);

        // Picked by name, C takes it; this version alone, only it.
        let z = vec![Op::AddPhotos { photos: refs(&["z"]) }];
        book.edit_many(pool_edit(b, Scope::Some(vec![c]), z, 12)).unwrap();
        assert!(pooled(&book, c).contains(&"z".to_owned()) && !pooled(&book, a).contains(&"z".to_owned()));
        book.edit_many(pool_edit(a, Scope::This, vec![Op::AddPhotos { photos: refs(&["w"]) }], 13)).unwrap();
        assert!(!pooled(&book, b).contains(&"w".to_owned()));
        assert!(book.edit_many(pool_edit(a, Scope::Some(vec![VersionId::new()]), vec![], 14)).is_err());
    }

    #[test]
    fn a_photo_taken_out_stays_where_a_sequence_uses_it() {
        let (_dir, book) = book();
        let (_, [a, b, c]) = three(&book);
        book.edit_many(pool_edit(a, Scope::Some(vec![b, c]), vec![Op::AddPhotos { photos: refs(&["x"]) }], 10))
            .unwrap();
        // B drops `a` from its sequence; A and C still use it.
        let b_slot = book.doc(b).unwrap().doc.sequence.slots().next().unwrap().id;
        book.edit(b, batch(vec![Op::RemoveSlots { ids: vec![b_slot] }], 11)).unwrap();

        let out = vec![Op::RemovePhotos { keys: vec!["a".into(), "x".into()] }];
        let edited = book.edit_many(pool_edit(a, Scope::Some(vec![b, c]), out, 12)).unwrap();
        let kept: Vec<(VersionId, Vec<String>)> = edited.versions.iter().map(|o| (o.version, o.kept.clone())).collect();
        assert_eq!(kept, [(a, vec!["a".to_owned()]), (b, vec![]), (c, vec!["a".to_owned()])]);
        assert_eq!(pooled(&book, a), ["a", "b"]);
        assert_eq!(pooled(&book, b), ["b"]);
        assert_eq!(pooled(&book, c), ["a", "b"]);
        assert!(edited.versions.iter().all(|o| o.changed), "x went from all three");
    }

    #[test]
    fn a_note_that_differs_is_reported_and_kept_unless_overwritten() {
        let (_dir, book) = book();
        let (_, [a, b, c]) = three(&book);
        let note = |text: &str| vec![Op::NotePhoto { key: "a".into(), note: text.into() }];
        book.edit_many(pool_edit(a, Scope::Some(vec![b, c]), note("dusk"), 10)).unwrap();
        // C's note is its own now.
        book.edit(c, batch(note("C's own"), 11)).unwrap();

        let edited = book.edit_many(pool_edit(a, Scope::Some(vec![b, c]), note("dawn"), 12)).unwrap();
        let conflicts: Vec<usize> = edited.versions.iter().map(|o| o.conflicts.len()).collect();
        assert_eq!(conflicts, [0, 0, 1]);
        let note_of = |v| book.doc(v).unwrap().doc.pooled("a").unwrap().note.clone();
        assert_eq!([note_of(a), note_of(b), note_of(c)], ["dawn", "dawn", "C's own"]);

        let forced = PoolEdit { overwrite: true, ..pool_edit(a, Scope::Some(vec![c]), note("dawn"), 13) };
        let edited = book.edit_many(forced).unwrap();
        assert_eq!(edited.versions.iter().map(|o| o.changed).collect::<Vec<_>>(), [false, true]);
        assert_eq!(note_of(c), "dawn");
    }

    #[test]
    fn the_photos_added_go_into_the_sources_sequence_only() {
        let (_dir, book) = book();
        let (_, [a, b, _]) = three(&book);
        let section = book.doc(a).unwrap().doc.sequence.sections[0].id;
        let slot = Slot { id: SlotId::new(), kind: SlotKind::photo("x"), note: String::new() };
        let edit = PoolEdit {
            then: vec![Op::InsertSlots { section, after: None, slots: vec![slot] }],
            ..pool_edit(a, Scope::All, vec![Op::AddPhotos { photos: refs(&["x"]) }], 10)
        };
        let edited = book.edit_many(edit).unwrap();
        assert_eq!(chosen(&edited.view), ["x", "a", "b"]);
        assert_eq!(chosen(&book.doc(b).unwrap()), ["a", "b"]);
        assert!(pooled(&book, b).contains(&"x".to_owned()));
        // One revision: one undo takes the pool and the slot back.
        assert_eq!(chosen(&book.undo(a).unwrap()), ["a", "b"]);
        // Only pool ops spread; a sequence op among them fails it all.
        let wrong = pool_edit(a, Scope::All, vec![Op::RemoveSlots { ids: vec![SlotId::new()] }], 11);
        assert!(book.edit_many(wrong).is_err());
    }

    #[test]
    fn usage_says_which_versions_use_each_photo_and_how() {
        let (_dir, book) = book();
        let (project, [a, b, c]) = three(&book);
        book.edit_many(pool_edit(a, Scope::All, vec![Op::AddPhotos { photos: refs(&["x"]) }], 10)).unwrap();
        // In B, `b` becomes an alternate of `a`'s slot; C drops `a`.
        let slots: Vec<SlotId> = book.doc(b).unwrap().doc.sequence.slots().map(|s| s.id).collect();
        book.edit(b, batch(vec![Op::Stack { into: slots[0], from: vec![slots[1]] }], 11)).unwrap();
        book.edit(c, batch(vec![Op::RemoveSlots { ids: vec![slots[0]] }], 12)).unwrap();

        let usage = book.usage(project.id).unwrap();
        let of = |key: &str| usage.iter().find(|u| u.key == key).unwrap().uses.clone();
        assert_eq!(usage.iter().map(|u| u.key.as_str()).collect::<Vec<_>>(), ["a", "b", "x"]);
        assert_eq!(of("a"), [(a, Use::Chosen), (b, Use::Chosen)]);
        assert_eq!(of("b"), [(a, Use::Chosen), (b, Use::Alternate), (c, Use::Chosen)]);
        assert!(of("x").is_empty(), "pooled, used nowhere");
    }

    #[test]
    fn the_default_scope_is_kept_with_the_project() {
        let (_dir, book) = book();
        let project = book.create("Scope", 1).unwrap();
        assert_eq!(project.meta.pool_scope, PoolScope::All);
        let changed = ProjectUpdate { pool_scope: Some(PoolScope::This), ..ProjectUpdate::default() };
        assert_eq!(book.update(project.id, changed, 2).unwrap().meta.pool_scope, PoolScope::This);
        assert_eq!(book.project(project.id).unwrap().meta.pool_scope, PoolScope::This);
        assert_eq!(Scope::from(PoolScope::This), Scope::This);
    }

    #[test]
    fn where_chapters_start_is_kept_with_the_project() {
        let (_dir, book) = book();
        let project = book.create("Spreads", 1).unwrap();
        assert_eq!(project.meta.chapter_start, ChapterStart::NewSpread);
        let changed = ProjectUpdate { chapter_start: Some(ChapterStart::Continuous), ..ProjectUpdate::default() };
        assert_eq!(book.update(project.id, changed, 2).unwrap().meta.chapter_start, ChapterStart::Continuous);
        let project = book.project(project.id).unwrap();
        assert_eq!(project.meta.chapter_start, ChapterStart::Continuous);
        assert_eq!(project.meta.pool_scope, PoolScope::All, "the other settings stay");
    }

    #[test]
    fn the_first_page_is_kept_with_the_project() {
        let (_dir, book) = book();
        let project = book.create("First page", 1).unwrap();
        assert_eq!(project.meta.first_page, FirstPage::Right);
        let changed = ProjectUpdate { first_page: Some(FirstPage::Left), ..ProjectUpdate::default() };
        assert_eq!(book.update(project.id, changed, 2).unwrap().meta.first_page, FirstPage::Left);
        let project = book.project(project.id).unwrap();
        assert_eq!(project.meta.first_page, FirstPage::Left);
        assert_eq!(project.meta.chapter_start, ChapterStart::NewSpread, "the other settings stay");
    }

    #[test]
    fn a_book_a_newer_build_wrote_is_read_and_not_changed() {
        let (dir, book) = book();
        let project = book.create("Later", 1).unwrap();
        {
            let tx = book.db.begin_write().unwrap();
            tx.open_table(META).unwrap().insert("schema", "99").unwrap();
            tx.commit().unwrap();
        }
        drop(book);
        let book = reopen(&dir);
        assert_eq!(book.list().unwrap(), std::slice::from_ref(&project));
        assert!(book.doc(project.current).is_ok());
        let refused = book.create("more", 2).unwrap_err().to_string();
        assert!(refused.contains("newer C1 Studio"), "{refused}");
        assert!(book.delete(project.id).is_err());
        assert!(book.undo(project.current).is_err());
        let tx = book.db.begin_read().unwrap();
        assert_eq!(tx.open_table(META).unwrap().get("schema").unwrap().unwrap().value(), "99", "the marker stays");
    }

    #[test]
    fn a_status_for_review_or_final_names_the_head_revision() {
        let (_dir, book) = book();
        let project = book.create("Status", 1).unwrap();
        let version = project.current;
        let filled = fill(&book, version, &["a", "b"], 2);
        let status = |status| ProjectUpdate {
            version: Some(VersionUpdate { id: version, status: Some(status), ..VersionUpdate::default() }),
            ..ProjectUpdate::default()
        };
        let names = |book: &ProjectBook| {
            book.history(version).unwrap().revisions.into_iter().map(|r| r.name).collect::<Vec<_>>()
        };
        book.update(project.id, status(Status::Final), 3).unwrap();
        assert_eq!(names(&book)[filled.rev as usize].as_deref(), Some("Final"));
        // Undo leaves the status and the name: metadata is not part of the history.
        book.undo(version).unwrap();
        assert_eq!(book.project(project.id).unwrap().versions[0].meta.status, Status::Final);
        // Back to draft names nothing; for review names the head now (revision 0).
        book.update(project.id, status(Status::Draft), 4).unwrap();
        book.update(project.id, status(Status::Review), 5).unwrap();
        assert_eq!(names(&book), [Some("For review".to_owned()), Some("Final".to_owned())]);
        // A name of the user's own stays.
        book.redo(version).unwrap();
        book.name_revision(version, filled.rev, Some("for the printer".into())).unwrap();
        book.update(project.id, status(Status::Draft), 6).unwrap();
        book.update(project.id, status(Status::Final), 7).unwrap();
        assert_eq!(names(&book)[filled.rev as usize].as_deref(), Some("for the printer"));
    }

    #[test]
    fn promoting_alternates_forks_with_them_chosen_as_one_revision() {
        let (_dir, book) = book();
        let project = book.create("Promote", 1).unwrap();
        let a = project.current;
        let filled = fill(&book, a, &["a", "b", "c"], 2);
        let slots: Vec<SlotId> = filled.doc.sequence.slots().map(|s| s.id).collect();
        book.edit(a, batch(vec![Op::Stack { into: slots[0], from: vec![slots[1]] }], 3)).unwrap();
        let ops = vec![Op::Choose { id: slots[0], key: "b".into() }];
        let then = Batch { ops, label: "Promote 1 alternate".into(), coalesce: None, at: 4 };
        let (project, b) = book.fork_with(a, None, "Alternates", Some(then), 4).unwrap();
        assert_eq!(project.versions[1].meta.from, Some((a, 2)));
        let promoted = book.doc(b).unwrap();
        assert_eq!(chosen(&promoted), ["b", "c"]);
        assert_eq!((promoted.rev, promoted.can_undo), (1, true));
        assert_eq!(chosen(&book.doc(a).unwrap()), ["a", "c"], "the source as it was");
        assert_eq!(chosen(&book.undo(b).unwrap()), ["a", "c"], "one undo shows where it came from");
        // A choice that cannot be made makes no version.
        let wrong = Batch { ops: vec![Op::Choose { id: slots[0], key: "zzz".into() }], ..Batch::default() };
        assert!(book.fork_with(a, None, "No", Some(wrong), 5).is_err());
        assert_eq!(book.project(project.id).unwrap().versions.len(), 2);
    }

    #[test]
    fn a_version_is_deleted_with_its_history_and_never_the_last() {
        let (_dir, book) = book();
        let project = book.create("Delete", 1).unwrap();
        let a = project.current;
        fill(&book, a, &["a"], 2);
        let (_, b) = book.fork(a, None, "B", 3).unwrap();
        let (_, c) = book.fork(b, None, "C", 4).unwrap();
        book.update(project.id, ProjectUpdate { current: Some(b), ..ProjectUpdate::default() }, 5).unwrap();
        let left = book.delete_version(b, 6).unwrap();
        assert_eq!(left.versions.iter().map(|v| v.id).collect::<Vec<_>>(), [a, c]);
        assert_eq!(left.current, a, "opened on the version it came from");
        assert_eq!(left.versions[1].meta.from.map(|f| f.0), Some(b), "C still says where it came from");
        assert!(book.doc(b).is_err());
        let tx = book.db.begin_read().unwrap();
        let v = b.0.as_u128();
        assert_eq!(tx.open_table(REVS).unwrap().range((v, 0)..=(v, u64::MAX)).unwrap().count(), 0);
        drop(tx);
        book.delete_version(c, 7).unwrap();
        assert!(book.delete_version(a, 8).unwrap_err().to_string().contains("one version at least"));
    }

    #[test]
    fn changes_picked_from_another_version_are_one_revision() {
        let (_dir, book) = book();
        let project = book.create("Compare", 1).unwrap();
        let a = project.current;
        let filled = fill(&book, a, &["a", "b", "c", "d"], 2);
        let slots: Vec<SlotId> = filled.doc.sequence.slots().map(|s| s.id).collect();
        let section = filled.doc.sequence.sections[0].id;
        let (_, b) = book.fork(a, None, "B", 3).unwrap();
        // B: d first, b out, a note on c, and a new photo x at the end.
        let x = Slot { id: SlotId::new(), kind: SlotKind::photo("x"), note: String::new() };
        let ops = vec![
            Op::MoveSlots { ids: vec![slots[3]], section, after: None },
            Op::RemoveSlots { ids: vec![slots[1]] },
            Op::NoteSlot { id: slots[2], note: "night".into() },
            Op::AddPhotos { photos: refs(&["x"]) },
            Op::InsertSlots { section, after: Some(slots[2]), slots: vec![x.clone()] },
        ];
        book.edit(b, batch(ops, 4)).unwrap();
        let compared = book.compare(a, b).unwrap();
        assert_eq!(compared.matching, Matching::Ids);
        assert_eq!(compared.changes.len(), 4, "{:?}", compared.changes);
        let key = |kind: &str| compared.changes.iter().find(|e| e.key.starts_with(kind)).unwrap().key.clone();
        let picked = vec![key("moved:"), key("added:")];
        let revs = book.history(a).unwrap().revisions.len();
        let (ha, hb) = &compared.heads;
        assert_eq!((ha.version, ha.rev, hb.version, hb.rev), (a, compared.a.rev, b, compared.b.rev));
        let done = book.cherry_pick(a, b, &compared.heads, &picked, "Bring 2 changes from B".into(), 5).unwrap();
        assert_eq!(chosen(&done), ["d", "a", "b", "c", "x"]);
        assert!(done.doc.pooled("x").is_some());
        assert_eq!(book.history(a).unwrap().revisions.len(), revs + 1, "one revision");
        let left = book.compare(a, b).unwrap();
        assert_eq!(left.changes.len(), 2, "the two left");
        assert_eq!(chosen(&book.undo(a).unwrap()), ["a", "b", "c", "d"], "one undo takes both back");
        // A key no longer there (the versions changed since): nothing changes.
        book.redo(a).unwrap();
        let err = book.cherry_pick(a, b, &left.heads, &picked, "again".into(), 6).unwrap_err();
        assert_eq!(err.to_string(), CHANGED_SINCE);
        assert_eq!(book.history(a).unwrap().revisions.len(), revs + 1);
        let other = book.create("Other", 7).unwrap().current;
        assert!(book.compare(a, other).is_err());
    }

    #[test]
    fn the_history_is_read_a_page_at_a_time_from_the_newest() {
        let (_dir, book) = book();
        let version = book.create("Paged", 1).unwrap().current;
        let filled = fill(&book, version, &["a"], 2);
        let slot = filled.doc.sequence.slots().next().unwrap().id;
        for n in 0..10 {
            book.edit(version, batch(vec![Op::NoteSlot { id: slot, note: format!("{n}") }], 10 + n)).unwrap();
        }
        book.name_revision(version, 3, Some("three".into())).unwrap();
        // 0 made, 1 filled, 2..=11 the notes; three undone: the head at 8.
        for _ in 0..3 {
            book.undo(version).unwrap();
        }
        let revs = |page: &HistoryPage| {
            let h = book.history_page(version, page).unwrap();
            assert_eq!(h.head.rev, 8);
            h.revisions.iter().map(|r| (r.rev, r.on_path)).collect::<Vec<_>>()
        };
        let newest = HistoryPage { newest: Some(4), ..HistoryPage::default() };
        assert_eq!(revs(&newest), [(8, true), (9, false), (10, false), (11, false)]);
        let since = HistoryPage { after: Some(9), ..HistoryPage::default() };
        assert_eq!(revs(&since), [(10, false), (11, false)]);
        let older = HistoryPage { before: Some(3), newest: Some(2), ..HistoryPage::default() };
        assert_eq!(revs(&older), [(1, true), (2, true)]);
        let named = HistoryPage { named: true, ..HistoryPage::default() };
        assert_eq!(revs(&named), [(3, true)]);
        assert_eq!(revs(&HistoryPage { after: Some(5), before: Some(5), ..HistoryPage::default() }), []);
        assert_eq!(book.history(version).unwrap().revisions.len(), 12, "every one");
    }

    #[test]
    fn changes_picked_from_a_past_revision_come_back_as_one_revision() {
        let (_dir, book) = book();
        let v = book.create("Past", 1).unwrap().current;
        let filled = fill(&book, v, &["a", "b", "c", "d"], 2);
        let slots: Vec<SlotId> = filled.doc.sequence.slots().map(|s| s.id).collect();
        let before = filled.rev;
        // Since: b out, then a note on c.
        book.edit(v, batch(vec![Op::RemoveSlots { ids: vec![slots[1]] }], 3)).unwrap();
        book.edit(v, batch(vec![Op::NoteSlot { id: slots[2], note: "night".into() }], 4)).unwrap();
        let then = At { version: v, rev: Some(before) };
        let compared = book.compare_at(At { version: v, rev: None }, then).unwrap();
        assert_eq!(compared.changes.len(), 2, "{:?}", compared.changes);
        let added = compared.changes.iter().find(|e| e.key.starts_with("added:")).unwrap().key.clone();
        let revs = book.history(v).unwrap().revisions.len();
        let done = book
            .cherry_pick_at(v, then, &compared.heads, std::slice::from_ref(&added), "Bring b back".into(), 5)
            .unwrap();
        assert_eq!(chosen(&done), ["a", "b", "c", "d"]);
        let c = done.doc.sequence.slots().find(|s| s.id == slots[2]).unwrap();
        assert_eq!(c.note, "night", "the note not picked stays");
        assert_eq!(book.history(v).unwrap().revisions.len(), revs + 1, "one revision");
        assert_eq!(chosen(&book.undo(v).unwrap()), ["a", "c", "d"], "one undo takes it back");
        // The target changed since the comparison: refused, nothing changes.
        book.edit(v, batch(vec![Op::NoteSlot { id: slots[3], note: "dawn".into() }], 6)).unwrap();
        let err = book.cherry_pick_at(v, then, &compared.heads, &[added], "again".into(), 7).unwrap_err();
        assert_eq!(err.to_string(), CHANGED_SINCE);
        assert_eq!(chosen(&book.doc(v).unwrap()), ["a", "c", "d"]);
        // A revision the version does not have.
        let far = At { version: v, rev: Some(999) };
        let err = book.cherry_pick_at(v, far, &compared.heads, &[], "far".into(), 7).unwrap_err();
        assert!(err.to_string().contains("has no revision 999"), "{err}");
    }

    #[test]
    fn changes_are_picked_from_undone_edits_and_from_another_versions_past() {
        let (_dir, book) = book();
        let a = book.create("Undone", 1).unwrap().current;
        let filled = fill(&book, a, &["a", "b"], 2);
        let section = filled.doc.sequence.sections[0].id;
        let last = filled.doc.sequence.slots().last().unwrap().id;
        let x = Slot { id: SlotId::new(), kind: SlotKind::photo("x"), note: String::new() };
        let ops = vec![
            Op::AddPhotos { photos: refs(&["x"]) },
            Op::InsertSlots { section, after: Some(last), slots: vec![x] },
        ];
        let undone = book.edit(a, batch(ops, 3)).unwrap().rev;
        book.undo(a).unwrap();
        // A new edit after the undo: x is on a branch off the head's path now.
        let first = filled.doc.sequence.slots().next().unwrap().id;
        book.edit(a, batch(vec![Op::NoteSlot { id: first, note: "n".into() }], 4)).unwrap();
        let then = At { version: a, rev: Some(undone) };
        let compared = book.compare_at(At { version: a, rev: None }, then).unwrap();
        let added: Vec<String> =
            compared.changes.iter().filter(|e| e.key.starts_with("added:")).map(|e| e.key.clone()).collect();
        assert_eq!(added.len(), 1, "{:?}", compared.changes);
        let done = book.cherry_pick_at(a, then, &compared.heads, &added, "Bring x".into(), 5).unwrap();
        assert_eq!(chosen(&done), ["a", "b", "x"]);
        assert_eq!(done.doc.sequence.slots().next().unwrap().note, "n", "the newer note stays");

        // Another version's past: its head moving since does not matter, a past state never
        // changes.
        let (_, b) = book.fork(a, None, "B", 6).unwrap();
        let y = Slot { id: SlotId::new(), kind: SlotKind::photo("y"), note: String::new() };
        let y_id = y.id;
        let ops =
            vec![Op::AddPhotos { photos: refs(&["y"]) }, Op::InsertSlots { section, after: None, slots: vec![y] }];
        let with_y = book.edit(b, batch(ops, 7)).unwrap().rev;
        book.edit(b, batch(vec![Op::RemoveSlots { ids: vec![y_id] }], 8)).unwrap();
        let then = At { version: b, rev: Some(with_y) };
        let compared = book.compare_at(At { version: a, rev: None }, then).unwrap();
        let added: Vec<String> =
            compared.changes.iter().filter(|e| e.key.starts_with("added:")).map(|e| e.key.clone()).collect();
        assert_eq!(added.len(), 1, "{:?}", compared.changes);
        book.edit(b, batch(vec![Op::NoteSlot { id: first, note: "b moved on".into() }], 9)).unwrap();
        let done = book.cherry_pick_at(a, then, &compared.heads, &added, "Bring y".into(), 10).unwrap();
        assert_eq!(chosen(&done), ["y", "a", "b", "x"]);
        // B at its head (moved since) is still refused.
        let heads = book.compare(a, b).unwrap();
        book.edit(b, batch(vec![Op::NoteSlot { id: first, note: "again".into() }], 11)).unwrap();
        let err = book.cherry_pick(a, b, &heads.heads, &[], "stale".into(), 12).unwrap_err();
        assert_eq!(err.to_string(), CHANGED_SINCE);
    }

    #[test]
    fn a_pick_from_a_comparison_one_version_changed_since_is_refused() {
        let (_dir, book) = book();
        let a = book.create("Stale", 1).unwrap().current;
        let filled = fill(&book, a, &["a", "b"], 2);
        let slot = filled.doc.sequence.slots().next().unwrap().id;
        // The first slot holds a, x and y in both; B shows x: seen so. Then B shows y: the
        // key `chosen:<slot>` is the same, the change is not.
        let stacked = |at| {
            let ops = vec![
                Op::AddPhotos { photos: refs(&["x", "y"]) },
                Op::AddAlternate { id: slot, key: "x".into() },
                Op::AddAlternate { id: slot, key: "y".into() },
            ];
            batch(ops, at)
        };
        book.edit(a, stacked(3)).unwrap();
        let (_, b) = book.fork(a, None, "B", 4).unwrap();
        book.edit(b, batch(vec![Op::Choose { id: slot, key: "x".into() }], 5)).unwrap();
        let seen = book.compare(a, b).unwrap();
        let keys: Vec<String> = seen.changes.iter().map(|e| e.key.clone()).collect();
        assert_eq!(keys, [format!("chosen:{slot}")]);
        book.edit(b, batch(vec![Op::Choose { id: slot, key: "y".into() }], 6)).unwrap();
        let now = book.compare(a, b).unwrap();
        assert_eq!(now.changes.iter().map(|e| e.key.clone()).collect::<Vec<_>>(), keys, "the same key");
        let rev = book.doc(a).unwrap().rev;
        let err = book.cherry_pick(a, b, &seen.heads, &keys, "Bring".into(), 7).unwrap_err();
        assert_eq!(err.to_string(), CHANGED_SINCE);
        assert_eq!(
            (book.doc(a).unwrap().rev, chosen(&book.doc(a).unwrap())),
            (rev, vec!["a".to_owned(), "b".to_owned()])
        );
        // A change to the target since the comparison is refused too.
        book.edit(a, batch(vec![Op::NoteSlot { id: slot, note: "n".into() }], 8)).unwrap();
        assert_eq!(
            book.cherry_pick(a, b, &now.heads, &keys, "Bring".into(), 9).unwrap_err().to_string(),
            CHANGED_SINCE
        );
        let chosen_keys = |c: &Comparison| -> Vec<String> {
            c.changes.iter().filter(|e| e.key.starts_with("chosen:")).map(|e| e.key.clone()).collect()
        };
        // The two the other way round are not what was compared, whatever their revisions.
        let again = book.compare(a, b).unwrap();
        let err = book.cherry_pick(b, a, &again.heads, &[], "Bring".into(), 10).unwrap_err();
        assert_eq!(err.to_string(), CHANGED_SINCE);
        // An edit joined to B's head revision (a note typed on) keeps its number, not its
        // stamp: refused too.
        let note = |text: &str, at| Batch {
            ops: vec![Op::NoteSlot { id: slot, note: text.into() }],
            label: "Note".into(),
            coalesce: Some("note".into()),
            at,
        };
        book.edit(b, note("da", 11_000)).unwrap();
        let typed = book.compare(a, b).unwrap();
        book.edit(b, note("dawn", 11_500)).unwrap();
        assert_eq!(book.doc(b).unwrap().rev, typed.heads.1.rev, "joined to the head revision");
        let err = book.cherry_pick(a, b, &typed.heads, &chosen_keys(&typed), "Bring".into(), 12).unwrap_err();
        assert_eq!(err.to_string(), CHANGED_SINCE);
        // Compared again: what is seen now is what is made.
        let again = book.compare(a, b).unwrap();
        assert_eq!(
            chosen(&book.cherry_pick(a, b, &again.heads, &chosen_keys(&again), "Bring".into(), 13).unwrap()),
            ["y", "b"]
        );
    }

    #[test]
    fn a_past_revision_is_read_without_moving_the_head() {
        let (_dir, book) = book();
        let version = book.create("Past", 1).unwrap().current;
        fill(&book, version, &["a", "b"], 2);
        let slot = book.doc(version).unwrap().doc.sequence.slots().next().unwrap().id;
        book.edit(version, batch(vec![Op::RemoveSlots { ids: vec![slot] }], 3)).unwrap();
        let past = book.doc_at(version, 1).unwrap();
        assert_eq!((past.rev, chosen(&past)), (1, vec!["a".to_owned(), "b".to_owned()]));
        assert_eq!(book.doc(version).unwrap().rev, 2);
        assert!(book.doc_at(version, 3).is_err());
        // Restoring it, then redo, walks forward again.
        assert_eq!(chosen(&book.restore(version, 1).unwrap()), ["a", "b"]);
        assert_eq!(chosen(&book.redo(version).unwrap()), ["b"]);
    }

    #[test]
    fn a_project_this_build_cannot_read_is_left_out_and_can_be_deleted() {
        let (_dir, book) = book();
        let kept = book.create("Kept", 1).unwrap();
        let broken = book.create("Broken", 2).unwrap();
        let later = book.create("Later", 3).unwrap();
        {
            let tx = book.db.begin_write().unwrap();
            let mut projects = tx.open_table(PROJECTS).unwrap();
            projects.insert(broken.id.0.as_u128(), br#"{"versions": 7}"#.as_slice()).unwrap();
            // A status a newer build has: the project still reads.
            let mut json = serde_json::to_value(&later).unwrap();
            json["versions"][0]["meta"]["status"] = "archived".into();
            projects.insert(later.id.0.as_u128(), serde_json::to_vec(&json).unwrap().as_slice()).unwrap();
            drop(projects);
            tx.commit().unwrap();
        }
        let listed: Vec<ProjectId> = book.list().unwrap().into_iter().map(|p| p.id).collect();
        assert_eq!(listed, [later.id, kept.id]);
        assert_eq!(book.project(later.id).unwrap().versions[0].meta.status, Status::Unknown);
        book.delete(broken.id).unwrap();
        assert!(book.doc(broken.current).is_err(), "its versions went with it");
        assert!(book.doc(kept.current).is_ok());
        book.delete(later.id).unwrap();
        assert!(book.delete(later.id).is_err());
    }
}
