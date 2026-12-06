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

use std::path::Path;

use anyhow::{Context, anyhow, bail};
use c1projects::history::{self, Batch, Head, Rev, Revision, Revisions, Write};
use c1projects::{Doc, Project, ProjectId, ProjectMeta, SCHEMA, SectionId, Status, Version, VersionId, VersionMeta};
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
/// The book's own settings: the schema it was written with.
const META: TableDefinition<&str, &str> = TableDefinition::new("meta");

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
    pub label: String,
    pub name: Option<String>,
    /// How many ops it holds.
    pub ops: usize,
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
}

/// What to change of one version: what is left out stays.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct VersionUpdate {
    pub id: VersionId,
    pub name: Option<String>,
    pub status: Option<Status>,
    pub note: Option<String>,
}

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
}

impl ProjectBook {
    pub fn open(path: &Path, ctl: &OpenControl) -> anyhow::Result<Self> {
        let db = crate::db::open(path, "projects", ctl)?;
        let tx = db.begin_write()?;
        tx.open_table(PROJECTS)?;
        tx.open_table(HEADS)?;
        tx.open_table(REVS)?;
        tx.open_table(SNAPS)?;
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
            meta: ProjectMeta { name: name.to_owned(), note: String::new() },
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

    /// Changes what `update` names of the project `id`. None of it is part of a history.
    pub fn update(&self, id: ProjectId, update: ProjectUpdate, at: i64) -> anyhow::Result<Project> {
        let tx = self.begin_write()?;
        let project = {
            let mut projects = tx.open_table(PROJECTS)?;
            let mut project = read_project(&projects, id)?;
            let ProjectUpdate { name, note, current, version } = update;
            if let Some(name) = name {
                project.meta.name = name;
            }
            if let Some(note) = note {
                project.meta.note = note;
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
                let VersionUpdate { name, status, note, .. } = change;
                version.meta.name = name.unwrap_or_else(|| version.meta.name.clone());
                version.meta.status = status.unwrap_or(version.meta.status);
                version.meta.note = note.unwrap_or_else(|| version.meta.note.clone());
            }
            project.modified = at;
            write_project(&mut projects, &project)?;
            project
        };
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
    pub fn edit(&self, version: VersionId, batch: Batch) -> anyhow::Result<DocView> {
        let at = batch.at;
        let tx = self.begin_write()?;
        let view = {
            let mut heads = tx.open_table(HEADS)?;
            let (mut revs, mut snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
            let mut stored = read_head(&heads, version)?;
            let v = version.0.as_u128();
            let edited = history::edit(&Stored { version: v, revs: &revs, snaps: &snaps }, &stored.head, batch)?;
            let Some(write) = edited.write else {
                // Nothing changed: nothing to keep.
                return Ok(DocView::new(&stored, version, edited.doc, None));
            };
            keep(&mut revs, &mut snaps, v, &write)?;
            stored.head = edited.head;
            write_head(&mut heads, version, &stored)?;
            touch(&mut tx.open_table(PROJECTS)?, stored.project, at)?;
            DocView::new(&stored, version, edited.doc, None)
        };
        tx.commit()?;
        Ok(view)
    }

    /// Moves the head back a revision; the version as it was when nothing is left to undo.
    pub fn undo(&self, version: VersionId) -> anyhow::Result<DocView> {
        self.move_head(version, |stored, head| history::undo(stored, head))
    }

    /// Moves the head forward to the revision last undone.
    pub fn redo(&self, version: VersionId) -> anyhow::Result<DocView> {
        self.move_head(version, |_, head| Ok(history::redo(head)))
    }

    /// Moves the head to the revision `rev`, any of the version's history.
    pub fn restore(&self, version: VersionId, rev: Rev) -> anyhow::Result<DocView> {
        self.move_head(version, |_, head| Ok(Some(history::restore(head, rev)?)))
    }

    /// Moves a version's head where `to` says (nowhere for none), and reads it there.
    fn move_head(
        &self,
        version: VersionId,
        to: impl FnOnce(&Stored<'_, Table<'_, (u128, u64), &'static [u8]>>, &Head) -> anyhow::Result<Option<Head>>,
    ) -> anyhow::Result<DocView> {
        let tx = self.begin_write()?;
        let view = {
            let mut heads = tx.open_table(HEADS)?;
            let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
            let mut stored = read_head(&heads, version)?;
            let revisions = Stored { version: version.0.as_u128(), revs: &revs, snaps: &snaps };
            if let Some(head) = to(&revisions, &stored.head)? {
                stored.head = head;
                write_head(&mut heads, version, &stored)?;
            }
            view(&revisions, version, &stored)?
        };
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
        let tx = self.db.begin_read()?;
        let stored = read_head(&tx.open_table(HEADS)?, version)?;
        let v = version.0.as_u128();
        let mut revisions = Vec::new();
        for entry in tx.open_table(REVS)?.range((v, 0)..=(v, u64::MAX))? {
            let (k, bytes) = entry?;
            let rev = k.value().1;
            let r: Revision =
                serde_json::from_slice(bytes.value()).with_context(|| format!("reading revision {rev}"))?;
            revisions.push(RevisionInfo {
                rev,
                parent: r.parent,
                at: r.at,
                label: r.label,
                name: r.name,
                ops: r.ops.len(),
            });
        }
        Ok(HistoryView { head: stored.head, revisions })
    }

    /// A new version of the project, called `name`: the version `from` as it is at `rev`
    /// (at its head for none), with the same section and slot ids, so the two can be
    /// compared slot by slot. Its history starts there.
    pub fn fork(&self, from: VersionId, rev: Option<Rev>, name: &str, at: i64) -> anyhow::Result<(Project, VersionId)> {
        let tx = self.begin_write()?;
        let out = {
            let source = read_head(&tx.open_table(HEADS)?, from)?;
            let rev = rev.unwrap_or(source.head.rev);
            history::restore(&source.head, rev)?;
            let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
            let opened = history::materialise(&Stored { version: from.0.as_u128(), revs: &revs, snaps: &snaps }, rev)?;
            drop((revs, snaps));
            if let Some(why) = opened.read_only {
                bail!("this version cannot be copied here: it {why}");
            }
            let id = VersionId::new();
            start(&tx, source.project, id, opened.doc, at)?;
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

/// Starts the history of the version `version` of `project` with `doc` as revision 0.
fn start(tx: &redb::WriteTransaction, project: ProjectId, version: VersionId, doc: Doc, at: i64) -> anyhow::Result<()> {
    let (write, head) = history::start(doc, at, "Made");
    let v = version.0.as_u128();
    keep(&mut tx.open_table(REVS)?, &mut tx.open_table(SNAPS)?, v, &write)?;
    write_head(&mut tx.open_table(HEADS)?, version, &DocHead { project, head })
}

/// Keeps a revision, and its snapshot when it has one.
fn keep(
    revs: &mut Table<(u128, u64), &[u8]>,
    snaps: &mut Table<(u128, u64), &[u8]>,
    version: u128,
    write: &Write,
) -> anyhow::Result<()> {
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
