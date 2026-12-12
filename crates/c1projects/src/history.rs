//! A document's history: a tree of revisions, each a batch of ops on its parent.
//!
//! Revisions are numbered from 0 (the document as made) in the order they were made, and
//! nothing is ever taken out: undo, redo and restore only move the head, and an edit made
//! after an undo starts a branch beside the revisions undone. A document is read
//! ([`materialise`]) from the nearest snapshot on its path and the ops after it; a
//! snapshot is kept at revision 0 and every [`SNAPSHOT_EVERY`] revisions down any path,
//! so reading one replays at most that many batches.
//!
//! Small changes of one kind (a drag, a note typed) come one after another: a batch with
//! the same `coalesce` key as the head's revision, acting on the same slots, sections or
//! photos, and coming within [`COALESCE_MS`] of the last batch joined to it, joins that
//! revision instead of making a new one, so one undo takes back the whole gesture. The
//! window slides, so typing stays one revision while its keys keep coming, up to
//! [`COALESCE_MAX_MS`] after the revision's first batch: a new one starts then.
//!
//! A restore ([`restored`]) is a revision too: one with no ops and a snapshot of the
//! document restored, made on the head, so the history only grows and undo takes it back.
//! Any build reads it, as every build reads a revision from its snapshot first.
//!
//! Where revisions are kept is the caller's: it reads them through [`Revisions`] and
//! writes what [`edit`] returns.
//!
//! A history is of any [`Document`]: a version's sequence ([`Doc`], changed by [`Op`]s)
//! or an edition's layout (`edition::Edition`, changed by `edition::EditionOp`s). Both
//! keep their revisions the same way.

use std::collections::HashMap;
use std::fmt::Debug;

use serde::{Deserialize, Serialize};

use crate::ops::apply_in_place;
use crate::{Doc, Error, Op};

/// What a history is of: a document changed only by batches of its ops.
pub trait Document: Clone + PartialEq + Debug + Default {
    type Op: Clone + PartialEq + Debug;

    /// Applies `ops` in order, with no copy made first: on an error the document may be
    /// half changed, and is the caller's to drop.
    fn apply_ops(&mut self, ops: &[Self::Op]) -> Result<(), Error>;

    /// Why this build cannot change the document, if it cannot.
    fn unreadable(&self) -> Option<String>;

    /// What `op` acts on, by id: batches join into one revision only when they act on the
    /// same. Empty for an op that comes along with another (a pin before a move) and does
    /// not count.
    fn target(op: &Self::Op) -> String;
}

impl Document for Doc {
    type Op = Op;

    fn apply_ops(&mut self, ops: &[Op]) -> Result<(), Error> {
        apply_in_place(self, ops)
    }

    fn unreadable(&self) -> Option<String> {
        Doc::unreadable(self)
    }

    fn target(op: &Op) -> String {
        op.target()
    }
}

/// A revision's number within its document's history.
pub type Rev = u64;

/// A snapshot is kept every so many revisions down a path.
pub const SNAPSHOT_EVERY: u32 = 64;

/// A batch joins the head's revision when it comes this soon after the last batch joined
/// to it, with the same `coalesce` key and acting on the same.
pub const COALESCE_MS: i64 = 2_000;

/// ... and no later than this after the revision's first batch.
pub const COALESCE_MAX_MS: i64 = 10_000;

/// One step of a document's history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Revision<O = Op> {
    /// The revision it was made on; none for revision 0.
    pub parent: Option<Rev>,
    /// When it was made (when it was last joined, for one batches joined), epoch ms.
    pub at: i64,
    /// When its first batch was made, epoch ms: batches join it until [`COALESCE_MAX_MS`]
    /// after.
    pub begun: i64,
    /// What it did, in words, for the history list.
    pub label: String,
    pub ops: Vec<O>,
    /// The name the user gave it, to find it again.
    pub name: Option<String>,
    /// The kind of small change it is and what it acts on (the batch's key, then the ids
    /// of its ops: `note:<slot id>`), which a batch of the same kind on the same joins.
    pub coalesce: Option<String>,
    /// How many revisions there are between it and the nearest snapshot on its path: 0
    /// when it has one itself.
    pub depth: u32,
    /// The revision it restored, for one made by [`restored`]: it has no ops, and its
    /// snapshot is that revision's document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restored: Option<Rev>,
}

impl<O> Default for Revision<O> {
    fn default() -> Self {
        Self {
            parent: None,
            at: 0,
            begun: 0,
            label: String::new(),
            ops: Vec::new(),
            name: None,
            coalesce: None,
            depth: 0,
            restored: None,
        }
    }
}

/// Where a document's history stands.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Head {
    /// The revision shown.
    pub rev: Rev,
    /// The newest revision: the next one made is numbered after it.
    pub last: Rev,
    /// The revisions undone, the next to redo last. An edit or a restore empties it.
    pub redo: Vec<Rev>,
}

impl Head {
    /// Whether there is a revision before the head.
    pub fn can_undo(&self) -> bool {
        self.rev > 0
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// A change to make to a document: ops applied together, and what to call them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Batch<O = Op> {
    pub ops: Vec<O>,
    pub label: String,
    /// The kind of small change it is (`note`, `drag`): what it acts on is added to it
    /// from the ops (see [`Revision::coalesce`]).
    pub coalesce: Option<String>,
    /// When it is made, epoch ms.
    pub at: i64,
}

impl<O> Default for Batch<O> {
    fn default() -> Self {
        Self { ops: Vec::new(), label: String::new(), coalesce: None, at: 0 }
    }
}

/// What a history of `D` is read from.
pub trait Revisions<D: Document = Doc> {
    type Error: From<Error>;

    /// The revision `rev`; an error if there is none.
    fn revision(&self, rev: Rev) -> Result<Revision<D::Op>, Self::Error>;

    /// The document at `rev`, if a snapshot of it was kept.
    fn snapshot(&self, rev: Rev) -> Result<Option<D>, Self::Error>;

    /// The parent of the revision `rev`: a store can read it without reading its ops.
    fn parent(&self, rev: Rev) -> Result<Option<Rev>, Self::Error> {
        Ok(self.revision(rev)?.parent)
    }
}

/// A document as read from its history.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened<D = Doc> {
    pub doc: D,
    /// Why this build cannot change it, if it cannot: it was written by a newer build. It
    /// is then shown as far as it could be read.
    pub read_only: Option<String>,
}

/// The document at `rev`: the nearest snapshot on its path, and the ops after it. Where a
/// revision on the way holds an op this build does not know (or one that no longer
/// applies), the document is the one before it, and read-only.
pub fn materialise<D: Document, R: Revisions<D>>(revisions: &R, rev: Rev) -> Result<Opened<D>, R::Error> {
    let mut path = Vec::new();
    let mut at = rev;
    let mut doc = loop {
        if let Some(doc) = revisions.snapshot(at)? {
            break doc;
        }
        let revision = revisions.revision(at)?;
        match revision.parent {
            Some(parent) if parent < at => {
                path.push(revision);
                at = parent;
            }
            _ => return Err(Error::Broken(format!("revision {at} has no snapshot and no earlier parent")).into()),
        }
    };
    if let Some(why) = doc.unreadable() {
        return Ok(Opened { doc, read_only: Some(why) });
    }
    path.reverse();
    // Applied in place, with no copy per batch: one that fails leaves the document half
    // changed, so it is read again from the snapshot up to the batch before.
    for (done, revision) in path.iter().enumerate() {
        if let Err(e) = doc.apply_ops(&revision.ops) {
            let mut before = revisions.snapshot(at)?.unwrap_or_default();
            for revision in &path[..done] {
                before.apply_ops(&revision.ops)?;
            }
            let why = match e {
                Error::Unknown => "holds a change only a newer C1 Studio knows".to_owned(),
                e => format!("could not be read past a change that no longer applies ({e})"),
            };
            return Ok(Opened { doc: before, read_only: Some(why) });
        }
    }
    Ok(Opened { doc, read_only: None })
}

/// The documents at each of `revs` (in their order), each as [`materialise`] reads it, in
/// one pass: the walk back from a revision stops at a snapshot or at a revision of `revs`
/// read already, whichever it meets first, so revisions along one path (where the sessions
/// of a history start and end) replay each batch once.
pub fn materialise_many<D: Document, R: Revisions<D>>(revisions: &R, revs: &[Rev]) -> Result<Vec<Opened<D>>, R::Error> {
    let mut order = revs.to_vec();
    order.sort_unstable();
    order.dedup();
    let mut done: HashMap<Rev, Opened<D>> = HashMap::with_capacity(order.len());
    for &rev in &order {
        let mut path = Vec::new();
        let mut at = rev;
        let base = loop {
            if let Some(read) = done.get(&at) {
                break read.clone();
            }
            if let Some(doc) = revisions.snapshot(at)? {
                let read_only = doc.unreadable();
                break Opened { doc, read_only };
            }
            let revision = revisions.revision(at)?;
            match revision.parent {
                Some(parent) if parent < at => {
                    path.push(revision);
                    at = parent;
                }
                _ => return Err(Error::Broken(format!("revision {at} has no snapshot and no earlier parent")).into()),
            }
        };
        let read = if base.read_only.is_some() || path.is_empty() {
            base
        } else {
            let mut doc = base.doc;
            let mut failed = false;
            for revision in path.iter().rev() {
                if doc.apply_ops(&revision.ops).is_err() {
                    failed = true;
                    break;
                }
            }
            // A batch that no longer applies: read as `materialise` reads it, from the
            // snapshot up to the batch before.
            if failed { materialise(revisions, rev)? } else { Opened { doc, read_only: None } }
        };
        done.insert(rev, read);
    }
    Ok(revs.iter().map(|r| done[r].clone()).collect())
}

/// A revision that makes `doc` (the document at the revision `rev`, being restored) the one
/// shown: made on the head, with no ops and a snapshot of `doc`, so the history only grows
/// and an undo goes back to where the head was. A build that does not know such a revision
/// still reads it right, from its snapshot. Nothing is kept: the caller writes the
/// [`Write`] and the new head.
pub fn restored<D: Document>(head: &Head, doc: D, rev: Rev, at: i64, label: impl Into<String>) -> (Write<D>, Head) {
    let new = head.last + 1;
    let revision = Revision {
        parent: Some(head.rev),
        at,
        begun: at,
        label: label.into(),
        restored: Some(rev),
        ..Revision::default()
    };
    (Write { rev: new, revision, snapshot: Some(doc) }, Head { rev: new, last: new, redo: Vec::new() })
}

/// A revision to keep: new, or the head's again with a batch joined to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Write<D: Document = Doc> {
    pub rev: Rev,
    pub revision: Revision<D::Op>,
    /// The document at `rev`, when a snapshot of it is kept.
    pub snapshot: Option<D>,
}

/// What an edit came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Edited<D: Document = Doc> {
    /// The document now.
    pub doc: D,
    pub head: Head,
    /// What to keep; none when the batch changed nothing (and the head stays).
    pub write: Option<Write<D>>,
}

/// Applies `batch` to the document at `head`, as a new revision on it or joined to it
/// (see the module's notes). Nothing is kept: the caller writes [`Edited::write`] and the
/// new head. A batch that fails, or a document this build cannot change, is an error.
pub fn edit<D: Document, R: Revisions<D>>(
    revisions: &R,
    head: &Head,
    batch: Batch<D::Op>,
) -> Result<Edited<D>, R::Error> {
    edit_every(revisions, head, batch, SNAPSHOT_EVERY)
}

/// [`edit`], with a snapshot kept every `every` revisions.
fn edit_every<D: Document, R: Revisions<D>>(
    revisions: &R,
    head: &Head,
    batch: Batch<D::Op>,
    every: u32,
) -> Result<Edited<D>, R::Error> {
    let Opened { doc, read_only } = materialise(revisions, head.rev)?;
    if let Some(why) = read_only {
        return Err(Error::ReadOnly(why).into());
    }
    let mut next = doc.clone();
    next.apply_ops(&batch.ops)?;
    if next == doc {
        return Ok(Edited { doc, head: head.clone(), write: None });
    }
    let doc = next;
    let current = revisions.revision(head.rev)?;
    let coalesce = batch.coalesce.as_deref().map(|kind| scoped::<D>(kind, &batch.ops));
    if joins(head, &current, coalesce.as_deref(), batch.at) {
        let snapshot = (current.depth == 0).then(|| doc.clone());
        let mut revision = current;
        revision.ops.extend(batch.ops);
        revision.at = batch.at;
        let write = Write { rev: head.rev, revision, snapshot };
        return Ok(Edited { doc, head: Head { redo: Vec::new(), ..head.clone() }, write: Some(write) });
    }
    let rev = head.last + 1;
    let depth = if current.depth + 1 >= every { 0 } else { current.depth + 1 };
    let revision = Revision {
        parent: Some(head.rev),
        at: batch.at,
        begun: batch.at,
        label: batch.label,
        ops: batch.ops,
        name: None,
        coalesce,
        depth,
        restored: None,
    };
    let snapshot = (depth == 0).then(|| doc.clone());
    Ok(Edited { doc, head: Head { rev, last: rev, redo: Vec::new() }, write: Some(Write { rev, revision, snapshot }) })
}

/// A batch's coalesce key: its kind, then what its ops act on (`note:<slot id>`). Ops
/// with no target of their own are left out.
pub(crate) fn scoped<D: Document>(kind: &str, ops: &[D::Op]) -> String {
    let mut targets: Vec<String> = Vec::new();
    for target in ops.iter().map(D::target) {
        if !target.is_empty() && !targets.contains(&target) {
            targets.push(target);
        }
    }
    format!("{kind}:{}", targets.join(";"))
}

/// Whether a batch with the key `coalesce`, made `at`, joins the head's revision
/// `current`: it is of the same kind on the same, comes soon after the last batch joined
/// and not too long after the first, and the head is the newest revision (none was made
/// on it, so nothing rests on its ops as they were). Revision 0 and a named revision are
/// never joined.
fn joins<O>(head: &Head, current: &Revision<O>, coalesce: Option<&str>, at: i64) -> bool {
    head.rev == head.last
        && head.rev != 0
        && current.name.is_none()
        && coalesce.is_some()
        && coalesce == current.coalesce.as_deref()
        && (0..=COALESCE_MS).contains(&(at - current.at))
        && at - current.begun <= COALESCE_MAX_MS
}

/// The head moved back to the head's parent; none at revision 0.
pub fn undo<D: Document, R: Revisions<D>>(revisions: &R, head: &Head) -> Result<Option<Head>, R::Error> {
    if !head.can_undo() {
        return Ok(None);
    }
    let parent =
        revisions.revision(head.rev)?.parent.ok_or_else(|| Error::Broken(format!("{} has no parent", head.rev)))?;
    let mut redo = head.redo.clone();
    redo.push(head.rev);
    Ok(Some(Head { rev: parent, last: head.last, redo }))
}

/// The head moved forward to the revision last undone; none when nothing was.
pub fn redo(head: &Head) -> Option<Head> {
    let mut redo = head.redo.clone();
    let rev = redo.pop()?;
    Some(Head { rev, last: head.last, redo })
}

/// The head moved to `rev`, any revision of the history; an error for one there is not.
/// Nothing is taken out, and undo and redo go on from there as if the head had got there
/// by them: a revision the head came from is restored as that many undos (redo walks
/// forward to where the head was), one the head can redo to as that many redos. Any
/// other, on another branch, empties redo; the revisions left stay in the history.
pub fn restore<D: Document, R: Revisions<D>>(revisions: &R, head: &Head, rev: Rev) -> Result<Head, R::Error> {
    if rev > head.last {
        return Err(Error::Broken(format!("there is no revision {rev}")).into());
    }
    if let Some(at) = head.redo.iter().position(|r| *r == rev) {
        return Ok(Head { rev, last: head.last, redo: head.redo[..at].to_vec() });
    }
    // Back along the head's path: a parent is always older than its child, so the walk
    // stops once it is past `rev`.
    let mut redo = head.redo.clone();
    let mut at = head.rev;
    while at > rev {
        match revisions.parent(at)? {
            Some(parent) if parent < at => {
                redo.push(at);
                at = parent;
            }
            _ => return Err(Error::Broken(format!("revision {at} has no earlier parent")).into()),
        }
    }
    if at != rev {
        redo.clear();
    }
    Ok(Head { rev, last: head.last, redo })
}

/// A new document's history: revision 0, with its snapshot, and the head on it.
pub fn start<D: Document>(doc: D, at: i64, label: impl Into<String>) -> (Write<D>, Head) {
    let revision = Revision { at, label: label.into(), ..Revision::default() };
    (Write { rev: 0, revision, snapshot: Some(doc) }, Head::default())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rand::rngs::SmallRng;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::testing::{check, doc_with, random_ops};
    use crate::{SectionId, SlotId, apply};

    /// A history kept in memory.
    #[derive(Default)]
    struct Memory {
        revisions: BTreeMap<Rev, Revision>,
        snapshots: BTreeMap<Rev, Doc>,
        head: Head,
        every: u32,
    }

    impl Revisions for Memory {
        type Error = Error;
        fn revision(&self, rev: Rev) -> Result<Revision, Error> {
            self.revisions.get(&rev).cloned().ok_or_else(|| Error::Broken(format!("no {rev}")))
        }
        fn snapshot(&self, rev: Rev) -> Result<Option<Doc>, Error> {
            Ok(self.snapshots.get(&rev).cloned())
        }
    }

    impl Memory {
        fn new(doc: Doc, every: u32) -> Self {
            let (write, head) = start(doc, 0, "made");
            let mut memory = Memory { head, every, ..Memory::default() };
            memory.keep(write);
            memory
        }

        fn keep(&mut self, write: Write) {
            if let Some(doc) = write.snapshot {
                self.snapshots.insert(write.rev, doc);
            }
            self.revisions.insert(write.rev, write.revision);
        }

        fn edit(&mut self, ops: Vec<Op>, at: i64, coalesce: Option<&str>) -> Result<Doc, Error> {
            let batch = Batch { ops, label: "edit".into(), coalesce: coalesce.map(str::to_owned), at };
            let edited = edit_every(self, &self.head, batch, self.every)?;
            if let Some(write) = edited.write {
                self.keep(write);
            }
            self.head = edited.head;
            Ok(edited.doc)
        }

        fn doc(&self) -> Doc {
            materialise(self, self.head.rev).unwrap().doc
        }

        /// A revision `rev` on `parent` renaming no section: kept as is, for a history
        /// this build cannot edit.
        fn edit_unchecked(&mut self, rev: Rev, parent: Rev, label: &str) {
            let depth = self.revisions[&parent].depth + 1;
            let revision = Revision { parent: Some(parent), label: label.into(), depth, ..Revision::default() };
            self.revisions.insert(rev, revision);
            self.head = Head { rev, last: rev, redo: Vec::new() };
        }

        fn undo(&mut self) -> bool {
            undo(self, &self.head).unwrap().map(|h| self.head = h).is_some()
        }

        fn redo(&mut self) -> bool {
            redo(&self.head).map(|h| self.head = h).is_some()
        }
    }

    #[test]
    fn a_head_reads_back_as_its_batches_applied_one_after_another() {
        for seed in 0..4 {
            let mut rng = SmallRng::seed_from_u64(seed);
            let start = doc_with(&mut rng, 60, 4);
            let mut memory = Memory::new(start.clone(), SNAPSHOT_EVERY);
            let mut plain = start;
            for n in 0..300 {
                let ops = random_ops(&mut rng, &plain);
                apply(&mut plain, &ops).unwrap();
                check(&plain);
                let edited = memory.edit(ops, n * 10_000, None).unwrap();
                assert_eq!(edited, plain);
            }
            assert_eq!(memory.doc(), plain, "seed {seed}");
        }
    }

    #[test]
    fn snapshots_every_64_revisions_read_the_same_as_none() {
        let mut rng = SmallRng::seed_from_u64(7);
        let start = doc_with(&mut rng, 12, 2);
        let mut snapped = Memory::new(start.clone(), SNAPSHOT_EVERY);
        let mut bare = Memory::new(start, u32::MAX);
        for n in 0..700 {
            // Undo now and then, so the revisions branch.
            if rng.random_bool(0.1) {
                assert_eq!(snapped.undo(), bare.undo());
                continue;
            }
            let ops = random_ops(&mut rng, &snapped.doc());
            let (a, b) = (snapped.edit(ops.clone(), n * 10_000, None), bare.edit(ops, n * 10_000, None));
            assert_eq!(a, b);
        }
        assert!(snapped.snapshots.len() > 5 && bare.snapshots.len() == 1, "{}", snapped.snapshots.len());
        assert!(snapped.revisions.values().all(|r| r.depth < SNAPSHOT_EVERY));
        // Read without snapshots, a revision replays every batch from 0: a sample of them.
        for rev in (0..=snapped.head.last).step_by(7).chain([snapped.head.last]) {
            assert_eq!(materialise(&snapped, rev).unwrap(), materialise(&bare, rev).unwrap(), "revision {rev}");
        }
    }

    #[test]
    fn undo_redo_and_restore_move_the_head_and_keep_every_revision() {
        let mut rng = SmallRng::seed_from_u64(3);
        let mut memory = Memory::new(doc_with(&mut rng, 20, 2), SNAPSHOT_EVERY);
        let mut docs = vec![memory.doc()];
        for n in 0..5 {
            let ops = random_ops(&mut rng, &memory.doc());
            docs.push(memory.edit(ops, n * 10_000, None).unwrap());
        }
        assert!(memory.undo() && memory.undo());
        assert_eq!(memory.doc(), docs[3]);
        assert!(memory.redo());
        assert_eq!(memory.doc(), docs[4]);
        // An edit after an undo branches: the revision undone stays, and is restored.
        assert!(memory.undo());
        let ops = random_ops(&mut rng, &memory.doc());
        let branched = memory.edit(ops, 100_000, None).unwrap();
        assert!(!memory.redo(), "an edit empties redo");
        assert_eq!((memory.head.rev, memory.head.last), (6, 6));
        assert_eq!(memory.revisions[&6].parent, Some(3));
        memory.head = restore(&memory, &memory.head, 4).unwrap();
        assert_eq!(memory.doc(), docs[4]);
        assert!(!memory.redo(), "4 is on another branch than 6: nothing to redo");
        memory.head = restore(&memory, &memory.head, 6).unwrap();
        assert_eq!(memory.doc(), branched);
        assert!(restore(&memory, &memory.head, 7).is_err());
        while memory.undo() {}
        assert_eq!((memory.head.rev, memory.doc()), (0, docs[0].clone()));
        assert_eq!(memory.revisions.len(), 7, "nothing is taken out");
    }

    #[test]
    fn a_restore_back_or_forward_along_the_path_is_undone_and_redone_as_steps() {
        let mut rng = SmallRng::seed_from_u64(21);
        let mut memory = Memory::new(doc_with(&mut rng, 20, 2), SNAPSHOT_EVERY);
        let mut docs = vec![memory.doc()];
        let mut n = 0;
        while memory.head.last < 6 {
            let ops = random_ops(&mut rng, &memory.doc());
            n += 1;
            let doc = memory.edit(ops, n * 10_000, None).unwrap();
            // A batch that changes nothing makes no revision.
            if docs.len() <= memory.head.last as usize {
                docs.push(doc);
            }
        }
        // Back to 2: as four undos, so redo walks forward to 6 one step at a time.
        memory.head = restore(&memory, &memory.head, 2).unwrap();
        assert_eq!(memory.head.redo, [6, 5, 4, 3]);
        assert_eq!(memory.doc(), docs[2]);
        assert!(memory.redo());
        assert_eq!(memory.doc(), docs[3]);
        // Forward to 5, which redo reaches: as two redos.
        memory.head = restore(&memory, &memory.head, 5).unwrap();
        assert_eq!((memory.head.rev, memory.head.redo.clone()), (5, vec![6]));
        assert!(memory.undo());
        assert_eq!(memory.doc(), docs[4]);
        // The head itself: nothing moves.
        let head = memory.head.clone();
        assert_eq!(restore(&memory, &head, head.rev).unwrap(), head);
    }

    #[test]
    fn small_changes_of_one_kind_join_into_one_revision() {
        let mut rng = SmallRng::seed_from_u64(5);
        let start = doc_with(&mut rng, 10, 1);
        let slot = start.sequence.sections[0].slots[0].id;
        let mut memory = Memory::new(start.clone(), SNAPSHOT_EVERY);
        let note = |text: &str| vec![Op::NoteSlot { id: slot, note: text.into() }];
        memory.edit(note("a"), 1_000, Some("note")).unwrap();
        memory.edit(note("ab"), 2_500, Some("note")).unwrap();
        memory.edit(note("abc"), 4_400, Some("note")).unwrap();
        assert_eq!(memory.head.last, 1, "each within 2 s of the last");
        assert_eq!(memory.revisions[&1].ops.len(), 3);
        memory.edit(note("abcd"), 7_000, Some("note")).unwrap();
        memory.edit(note("x"), 7_100, Some("other")).unwrap();
        memory.edit(note("y"), 7_200, None).unwrap();
        memory.edit(note("z"), 7_300, None).unwrap();
        assert_eq!(memory.head.last, 5, "too late, another kind, or no kind: a revision each");
        // Not onto a head with revisions made on it: an undo, then the same kind again.
        assert!(memory.undo());
        memory.edit(note("w"), 7_400, None).unwrap();
        assert_eq!(memory.head.last, 6);
        assert!(memory.undo() && memory.undo());
        assert_eq!(memory.head.rev, 3);
        memory.edit(note("v"), 7_500, Some("other")).unwrap();
        assert_eq!((memory.head.rev, memory.head.last), (7, 7), "rev 3 has revisions on it");
        // One undo takes back a joined gesture whole.
        memory.edit(note("v1"), 7_600, Some("other")).unwrap();
        assert!(memory.undo());
        assert_eq!(memory.doc().sequence.slot(slot).unwrap().note, "x", "back at revision 3");
        assert_eq!(memory.revisions[&7].ops.len(), 2);
    }

    #[test]
    fn a_joined_revision_with_a_snapshot_keeps_its_snapshot_up_to_date() {
        let start = Doc::new(SectionId::new());
        let mut memory = Memory::new(start, 2);
        let section = memory.doc().sequence.sections[0].id;
        let title = |t: &str| vec![Op::RenameSection { id: section, title: t.into() }];
        memory.edit(title("a"), 0, None).unwrap();
        memory.edit(title("b"), 10_000, Some("title")).unwrap();
        assert_eq!(memory.revisions[&2].depth, 0);
        memory.edit(title("bc"), 10_500, Some("title")).unwrap();
        assert_eq!(memory.snapshots[&2].sequence.sections[0].title, "bc");
        assert_eq!(memory.doc().sequence.sections[0].title, "bc");
    }

    #[test]
    fn changes_of_one_kind_to_different_slots_stay_apart() {
        let mut rng = SmallRng::seed_from_u64(9);
        let mut memory = Memory::new(doc_with(&mut rng, 4, 1), SNAPSHOT_EVERY);
        let slots: Vec<SlotId> = memory.doc().sequence.slots().map(|s| s.id).collect();
        let note = |id: SlotId, text: &str| vec![Op::NoteSlot { id, note: text.into() }];
        memory.edit(note(slots[0], "a"), 1_000, Some("note")).unwrap();
        memory.edit(note(slots[1], "b"), 1_500, Some("note")).unwrap();
        memory.edit(note(slots[1], "bc"), 2_000, Some("note")).unwrap();
        assert_eq!(memory.head.last, 2, "a note on another slot is a step of its own");
        assert_eq!(memory.revisions[&2].coalesce, Some(format!("note:{}", slots[1])));
        // A named revision is never joined.
        memory.revisions.get_mut(&2).unwrap().name = Some("kept".into());
        memory.edit(note(slots[1], "bcd"), 2_500, Some("note")).unwrap();
        assert_eq!(memory.head.last, 3);
    }

    #[test]
    fn a_long_gesture_joins_for_ten_seconds_then_starts_a_new_revision() {
        let mut rng = SmallRng::seed_from_u64(13);
        let mut memory = Memory::new(doc_with(&mut rng, 2, 1), SNAPSHOT_EVERY);
        let slot = memory.doc().sequence.slots().next().unwrap().id;
        // A key every second: each comes within 2 s of the last.
        for n in 0..=15 {
            let ops = vec![Op::NoteSlot { id: slot, note: "x".repeat(n + 1) }];
            memory.edit(ops, 1_000 + n as i64 * 1_000, Some("note")).unwrap();
        }
        assert_eq!(memory.head.last, 2, "up to 10 s after the first key, then a new revision");
        assert_eq!(memory.revisions[&1].ops.len(), 11);
        assert_eq!((memory.revisions[&2].begun, memory.revisions[&2].at), (12_000, 16_000));
    }

    #[test]
    fn a_batch_that_changes_nothing_or_fails_makes_no_revision() {
        let mut memory = Memory::new(Doc::new(SectionId::new()), SNAPSHOT_EVERY);
        let section = memory.doc().sequence.sections[0].id;
        memory.edit(vec![Op::RenameSection { id: section, title: String::new() }], 0, None).unwrap();
        assert!(memory.edit(vec![Op::RemoveSlots { ids: vec![SlotId::new()] }], 0, None).is_err());
        assert_eq!(memory.head, Head::default());
        assert_eq!(memory.revisions.len(), 1);
    }

    #[test]
    fn a_batch_that_fails_part_way_leaves_no_revision_and_no_change() {
        let mut rng = SmallRng::seed_from_u64(11);
        let mut memory = Memory::new(doc_with(&mut rng, 6, 2), SNAPSHOT_EVERY);
        let slot = memory.doc().sequence.slots().next().unwrap().id;
        memory.edit(vec![Op::NoteSlot { id: slot, note: "first".into() }], 0, None).unwrap();
        let (head, revisions, before) = (memory.head.clone(), memory.revisions.clone(), memory.doc());
        let batch = vec![
            Op::NoteSlot { id: slot, note: "changed".into() },
            Op::RenameSection { id: before.sequence.sections[1].id, title: "renamed".into() },
            Op::Choose { id: slot, key: "not in its stack".into() },
        ];
        assert!(matches!(memory.edit(batch, 10_000, None), Err(Error::Invalid(_))));
        assert_eq!((memory.head.clone(), memory.revisions.clone(), memory.doc()), (head, revisions, before));
    }

    #[test]
    fn a_history_with_an_op_of_a_newer_build_opens_read_only_where_it_starts() {
        let mut memory = Memory::new(Doc::new(SectionId::new()), SNAPSHOT_EVERY);
        let section = memory.doc().sequence.sections[0].id;
        memory.edit(vec![Op::RenameSection { id: section, title: "kept".into() }], 0, None).unwrap();
        let newer: Vec<Op> = serde_json::from_str(r#"[{"op":"pin_spread","spread":"s"}]"#).unwrap();
        let revision = Revision { parent: Some(1), ops: newer, depth: 2, ..Revision::default() };
        memory.revisions.insert(2, revision);
        memory.head = Head { rev: 2, last: 2, redo: Vec::new() };
        let opened = materialise(&memory, 2).unwrap();
        assert_eq!(opened.doc.sequence.sections[0].title, "kept");
        assert!(opened.read_only.unwrap().contains("newer"));
        let refused = memory.edit(vec![Op::RenameSection { id: section, title: "no".into() }], 0, None);
        assert!(matches!(refused, Err(Error::ReadOnly(_))));
    }

    #[test]
    fn many_revisions_read_at_once_read_as_each_alone() {
        for (seed, every) in [(1u64, SNAPSHOT_EVERY), (2, 5), (3, 2)] {
            let mut rng = SmallRng::seed_from_u64(seed);
            let mut memory = Memory::new(doc_with(&mut rng, 16, 3), every);
            for n in 0..260 {
                // Undo now and then, so the revisions branch.
                if rng.random_bool(0.15) {
                    memory.undo();
                    continue;
                }
                let ops = random_ops(&mut rng, &memory.doc());
                memory.edit(ops, n * 10_000, None).unwrap();
            }
            let last = memory.head.last;
            // Every revision; a sample across branches, unordered, with repeats; one alone.
            let all: Vec<Rev> = (0..=last).collect();
            let some: Vec<Rev> = (0..40).map(|_| rng.random_range(0..=last)).collect();
            for revs in [all, some, vec![last], Vec::new()] {
                let many = materialise_many(&memory, &revs).unwrap();
                assert_eq!(many.len(), revs.len());
                for (rev, read) in revs.iter().zip(&many) {
                    assert_eq!(read, &materialise(&memory, *rev).unwrap(), "seed {seed}, revision {rev}");
                }
            }
        }
    }

    #[test]
    fn many_revisions_read_at_once_stop_where_a_newer_build_starts() {
        let mut memory = Memory::new(Doc::new(SectionId::new()), 3);
        let section = memory.doc().sequence.sections[0].id;
        for n in 0..5 {
            memory.edit(vec![Op::RenameSection { id: section, title: format!("t{n}") }], n * 10_000, None).unwrap();
        }
        let newer: Vec<Op> = serde_json::from_str(r#"[{"op":"pin_spread","spread":"s"}]"#).unwrap();
        let depth = memory.revisions[&5].depth + 1;
        memory.revisions.insert(6, Revision { parent: Some(5), ops: newer, depth, ..Revision::default() });
        memory.head = Head { rev: 6, last: 6, redo: Vec::new() };
        memory.edit_unchecked(7, 6, "after");
        let revs = [2, 5, 6, 7];
        let many = materialise_many(&memory, &revs).unwrap();
        for (rev, read) in revs.iter().zip(&many) {
            assert_eq!(read, &materialise(&memory, *rev).unwrap(), "revision {rev}");
        }
        assert!(many[2].read_only.is_some() && many[3].read_only.is_some());
        assert_eq!(many[3].doc.sequence.sections[0].title, "t4");
    }

    #[test]
    fn a_restore_is_a_new_revision_that_reads_as_the_one_restored_and_is_undone() {
        let mut rng = SmallRng::seed_from_u64(17);
        let mut memory = Memory::new(doc_with(&mut rng, 20, 2), 4);
        for n in 0..9 {
            let ops = random_ops(&mut rng, &memory.doc());
            memory.edit(ops, n * 10_000, None).unwrap();
        }
        let before = memory.head.clone();
        let (was, target) = (memory.doc(), materialise(&memory, 3).unwrap().doc);
        let (write, head) = restored(&memory.head, target.clone(), 3, 1_000_000, "Restored to 3");
        assert_eq!((write.revision.parent, write.revision.depth, write.revision.ops.len()), (Some(before.rev), 0, 0));
        memory.keep(write);
        memory.head = head;
        assert_eq!((memory.head.rev, memory.head.last), (before.last + 1, before.last + 1));
        assert_eq!(memory.doc(), target);
        // Edits go on from it, and read back through its snapshot.
        let ops = random_ops(&mut rng, &memory.doc());
        let edited = memory.edit(ops, 2_000_000, None).unwrap();
        assert_eq!(memory.revisions[&memory.head.rev].depth, 1);
        assert_eq!(memory.doc(), edited);
        assert!(memory.undo() && memory.undo());
        assert_eq!(memory.doc(), was, "two undos: back to before the restore");
        assert!(memory.redo());
        assert_eq!(memory.doc(), target);
        // A build that knows no `restored` reads the revision from its snapshot all the same.
        let json = serde_json::to_value(&memory.revisions[&(before.last + 1)]).unwrap();
        assert_eq!(json["restored"], 3);
        let mut old = json.clone();
        old.as_object_mut().unwrap().remove("restored");
        let read: Revision = serde_json::from_value(old).unwrap();
        assert_eq!((read.restored, read.ops.len(), read.depth), (None, 0, 0));
        assert!(memory.snapshots.contains_key(&(before.last + 1)));
    }

    #[test]
    fn a_revision_reads_back_as_it_was_written() {
        let revision = Revision {
            parent: Some(3),
            at: 12,
            begun: 10,
            label: "Move 2 photos".into(),
            ops: vec![Op::RemoveSlots { ids: vec![SlotId::new()] }],
            name: Some("for the publisher".into()),
            coalesce: Some("drag".into()),
            depth: 4,
            restored: Some(2),
        };
        let json = serde_json::to_string(&revision).unwrap();
        assert_eq!(serde_json::from_str::<Revision>(&json).unwrap(), revision);
        assert_eq!(serde_json::from_str::<Revision>("{}").unwrap(), Revision::default());
    }
}
