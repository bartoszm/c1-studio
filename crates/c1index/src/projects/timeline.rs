//! A version's history as the History panel shows it: sessions of work rather than every
//! revision, each with what it changed in the end; a glance at the sequence at a few
//! revisions (its first photos), two revisions of any versions compared, the versions as
//! cards, and a restore that is itself a revision.
//!
//! A session is a run of revisions made one after another: it ends where the next one comes
//! more than a gap after it (20 minutes by default), on another day, or after a revision on
//! the head's path that has a name (a checkpoint closes its session). Revisions off the
//! head's path (undone, or a branch left behind) stay in the session they were made in,
//! counted apart. Revision 0, the version as it was made, is a row of its own.
//!
//! What a session changed is its net change: the sequence before its first revision on the
//! head's path compared with the sequence after its last one (`c1projects::diff`), so a
//! photo moved three times counts once, and one moved and moved back not at all. The
//! documents at those boundaries are read in one pass (`history::materialise_many`).
//!
//! The newest sessions are read first, from the newest revision down: a page of them costs
//! the page, not the history. Nothing is stored for it.

use std::collections::HashMap;

use anyhow::{anyhow, bail};
use c1projects::diff::{self, Change};
use c1projects::history::{self, Head, Rev, Revisions};
use c1projects::{Doc, ProjectId, SlotKind, Status, VersionId};
use chrono::{Datelike, Local, TimeZone};
use redb::ReadableDatabase;
use serde::{Deserialize, Serialize};

use super::{
    ComparedAt, Comparison, DocHead, DocView, HEADS, Listed, PROJECTS, ProjectBook, REVS, RevisionInfo, SNAPS, Stored,
    keep, read_head, read_project, touch, write_head,
};

/// A session ends where the next revision comes more than this after it: 20 minutes.
pub const SESSION_GAP_MS: i64 = 20 * 60 * 1000;
/// The sessions a page of the timeline holds.
pub const SESSIONS_PER_PAGE: usize = 30;
/// The most revisions one call of [`ProjectBook::glances`] reads.
pub const GLANCES_MAX: usize = 8;
/// The edits of a session [`ProjectBook::session_revisions`] reads at a time.
pub const SESSION_REVISIONS_PAGE: usize = 200;

/// Which sessions [`ProjectBook::timeline`] reads.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct TimelineQuery {
    /// Sessions of revisions before this one: the `more` of the page before (the newest
    /// sessions for none).
    pub before: Option<Rev>,
    /// The newest revision before `before` on the head's path, as `more` gave it: walked
    /// from the head for none.
    pub path: Option<Rev>,
    /// How many sessions.
    pub sessions: usize,
    /// A longer pause than this between two revisions ends a session, ms.
    pub gap_ms: i64,
}

impl Default for TimelineQuery {
    fn default() -> Self {
        Self { before: None, path: None, sessions: SESSIONS_PER_PAGE, gap_ms: SESSION_GAP_MS }
    }
}

/// A page of a version's timeline: its newest sessions, or older ones (`before`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Timeline {
    pub head: Head,
    /// The head revision itself: its name and when it was made (Now).
    pub now: Option<RevisionInfo>,
    /// Newest first.
    pub sessions: Vec<Session>,
    /// Revision 0, once the page reaches it.
    pub made: Option<Made>,
    /// Where the next page starts, when there are older sessions.
    pub more: Option<More>,
}

/// The query for the next page: `before` and `path` of [`TimelineQuery`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct More {
    pub before: Rev,
    pub path: Option<Rev>,
}

/// One session of work.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Session {
    /// Its oldest and newest revisions: it holds every revision between them.
    pub first: Rev,
    pub last: Rev,
    /// When its first revision on the head's path was begun and its last one made (of all
    /// its revisions when none is on the path), epoch ms.
    pub begun: i64,
    pub ended: i64,
    /// Its revisions on the head's path.
    pub edits: usize,
    /// The revision before its first one on the head's path: the sequence as the session
    /// found it. None when none of its revisions is on the path.
    pub start: Option<Rev>,
    /// Its last revision on the head's path: the sequence as the session left it.
    pub end: Option<Rev>,
    /// The name of `end`: the session closes on a checkpoint.
    pub name: Option<String>,
    /// What the session changed, net: `start` compared with `end`. None when no revision of
    /// it is on the head's path, or when it cannot be read here (`unreadable`).
    pub summary: Option<Summary>,
    /// Why what the session changed cannot be said here: `start` or `end` holds a change only
    /// a newer build knows, so this build reads it only up to that change.
    pub unreadable: Option<String>,
    /// Its revisions off the head's path: undone, or on a branch left behind.
    pub undone: usize,
    /// The label of its last restore on the head's path (`Restored to …`), if it has one.
    pub restored: Option<String>,
}

/// The revisions of a session to list ([`ProjectBook::session_revisions`]): `first` to
/// `last`, of which `end` and the revisions undo reaches from it are on the head's path (as
/// the [`Session`] says), the newest below `before` (all for none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct SessionRange {
    pub first: Rev,
    pub last: Rev,
    pub end: Option<Rev>,
    #[serde(default)]
    pub before: Option<Rev>,
}

/// Edits of a session, oldest first; `more`: older ones are left, below this revision.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SessionRevisions {
    pub first: Rev,
    pub revisions: Vec<RevisionInfo>,
    pub more: Option<Rev>,
}

/// What changed between two states of a sequence, counted (`c1projects::diff`), and the
/// pool's photos added and taken out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub moved: usize,
    pub added: usize,
    pub removed: usize,
    /// Another photo of the same stack shown.
    pub chosen: usize,
    /// Other photos in the stack.
    pub alternates: usize,
    pub notes: usize,
    /// A text or placeholder changed.
    pub texts: usize,
    pub chapters_added: usize,
    pub chapters_removed: usize,
    pub chapters_moved: usize,
    pub chapters_renamed: usize,
    pub chapter_notes: usize,
    pub pool_added: usize,
    pub pool_removed: usize,
}

impl Summary {
    /// `b` against `a`.
    pub fn of(a: &Doc, b: &Doc) -> Self {
        let mut s = Summary::default();
        for change in diff::diff(a, b).changes {
            let n = match change {
                Change::Moved { .. } => &mut s.moved,
                Change::Added { .. } => &mut s.added,
                Change::Removed { .. } => &mut s.removed,
                Change::Chosen { .. } => &mut s.chosen,
                Change::Alternates { .. } => &mut s.alternates,
                Change::Note { .. } => &mut s.notes,
                Change::Content { .. } => &mut s.texts,
                Change::SectionAdded { .. } => &mut s.chapters_added,
                Change::SectionRemoved { .. } => &mut s.chapters_removed,
                Change::SectionMoved { .. } => &mut s.chapters_moved,
                Change::SectionRenamed { .. } => &mut s.chapters_renamed,
                Change::SectionNoted { .. } => &mut s.chapter_notes,
            };
            *n += 1;
        }
        let keys = |d: &Doc| d.pool.iter().map(|e| e.photo.key.clone()).collect::<std::collections::HashSet<_>>();
        let (ka, kb) = (keys(a), keys(b));
        s.pool_added = kb.difference(&ka).count();
        s.pool_removed = ka.difference(&kb).count();
        s
    }
}

/// Revision 0 of a version: when it was made, and from what.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Made {
    pub at: i64,
    pub label: String,
    pub name: Option<String>,
    /// The version it was forked from; none for a project's first version.
    pub from: Option<Origin>,
}

/// The version another was forked from, and the revision.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Origin {
    pub version: VersionId,
    pub rev: Rev,
    /// Its name, or the one kept when it was deleted ("" when none was).
    pub name: String,
    pub deleted: bool,
    /// When that revision was made; none once the version is deleted.
    pub at: Option<i64>,
}

/// The sequence at a revision, at a glance: its first photos and how many there are.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Glance {
    pub rev: Rev,
    pub slots: usize,
    /// Its photo slots.
    pub photos: usize,
    /// The photos its first photo slots show, in order: the first is its cover.
    pub keys: Vec<String>,
    /// Why this build reads it only in part (a change only a newer build knows, and all after
    /// it, left out), if it does.
    pub unreadable: Option<String>,
}

impl Glance {
    fn of(rev: Rev, doc: &Doc, tiles: usize, unreadable: Option<String>) -> Self {
        let mut photos = 0;
        let mut keys = Vec::new();
        for slot in doc.sequence.slots() {
            if let SlotKind::Photo { chosen, .. } = &slot.kind {
                photos += 1;
                if keys.len() < tiles {
                    keys.push(chosen.clone());
                }
            }
        }
        Glance { rev, slots: doc.sequence.slots().count(), photos, keys, unreadable }
    }
}

/// A version as the versions popover shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VersionCard {
    pub id: VersionId,
    pub name: String,
    pub status: Status,
    pub receives_pool_updates: bool,
    pub from: Option<Origin>,
    /// When it was made (its revision 0), and when its head (the state it shows) was made,
    /// epoch ms.
    pub made: i64,
    pub edited: i64,
    pub head: Rev,
    pub revisions: u64,
    /// Why this build cannot change it, if it cannot.
    pub read_only: Option<String>,
    /// Its head at a glance.
    pub glance: Glance,
}

/// A revision of a version, for [`ProjectBook::compare_at`]: its head for none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct At {
    pub version: VersionId,
    #[serde(default)]
    pub rev: Option<Rev>,
}

/// The local day of a time, as a number.
fn day(at: i64) -> i64 {
    Local.timestamp_millis_opt(at).single().map_or(at.div_euclid(86_400_000), |d| i64::from(d.num_days_from_ce()))
}

/// When a revision was begun: `begun`, or `at` for one kept before it was.
fn begun(r: &Listed) -> i64 {
    if r.begun > 0 { r.begun.min(r.at) } else { r.at }
}

/// A session being read, from its newest revision down.
struct Building {
    revs: Vec<RevisionInfo>,
}

impl Building {
    fn finish(mut self) -> Session {
        self.revs.reverse();
        let on: Vec<&RevisionInfo> = self.revs.iter().filter(|r| r.on_path).collect();
        let times: Vec<&RevisionInfo> = if on.is_empty() { self.revs.iter().collect() } else { on.clone() };
        let begun = times.iter().map(|r| r.begun).min().unwrap_or(0);
        let ended = times.iter().map(|r| r.at).max().unwrap_or(0);
        let end = on.last().map(|r| r.rev);
        Session {
            first: self.revs[0].rev,
            last: self.revs[self.revs.len() - 1].rev,
            begun,
            ended,
            edits: on.len(),
            start: on.first().and_then(|r| r.parent),
            end,
            name: on.last().and_then(|r| r.name.clone()),
            summary: None,
            unreadable: None,
            undone: self.revs.len() - on.len(),
            restored: on.iter().rev().find(|r| r.restored.is_some()).map(|r| r.label.clone()),
        }
    }
}

impl ProjectBook {
    /// A page of the version `version`'s sessions (see the module's notes), newest first,
    /// each with what it changed.
    pub fn timeline(&self, version: VersionId, query: &TimelineQuery) -> anyhow::Result<Timeline> {
        let tx = self.db.begin_read()?;
        let stored = read_head(&tx.open_table(HEADS)?, version)?;
        let v = version.0.as_u128();
        let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        let revisions = Stored { version: v, revs: &revs, snaps: &snaps };
        let wanted = query.sessions.max(1);
        let gap = query.gap_ms.max(0);
        let hi = query.before.unwrap_or(stored.head.last + 1).min(stored.head.last + 1);
        // The revision on the head's path the scan meets next: a revision is on the path
        // when it is that one (parents are older than their children).
        let mut expect = match (query.before, query.path) {
            (None, _) => Some(stored.head.rev),
            (Some(_), Some(path)) => Some(path),
            (Some(_), None) => {
                let mut at = Some(stored.head.rev);
                while let Some(rev) = at.filter(|r| *r >= hi) {
                    at = revisions.parent(rev)?;
                }
                at
            }
        };
        let mut sessions: Vec<Session> = Vec::new();
        let mut building: Option<Building> = None;
        // The revision read last (the one after this, as the scan goes down): its start.
        let mut newer: Option<(i64, i64)> = None;
        let mut made = None;
        let mut more = None;
        for entry in revs.range((v, 0)..(v, hi))?.rev() {
            let (k, bytes) = entry?;
            let rev = k.value().1;
            let listed: Listed =
                serde_json::from_slice(bytes.value()).map_err(|e| anyhow!("reading revision {rev}: {e}"))?;
            let on = expect == Some(rev);
            if rev == 0 {
                if let Some(b) = building.take() {
                    sessions.push(b.finish());
                }
                made = Some(self.made(&tx, &stored, version, listed)?);
                break;
            }
            // Where a session ends, going down: a pause, another day, or a checkpoint (this
            // revision, on the path and named, is the last of its session).
            let breaks = match newer {
                None => true,
                Some((start, _)) => {
                    start - listed.at > gap || day(listed.at) != day(start) || (on && listed.name.is_some())
                }
            };
            if breaks && let Some(b) = building.take() {
                sessions.push(b.finish());
                if sessions.len() >= wanted {
                    more = Some(More { before: rev + 1, path: expect });
                    break;
                }
            }
            if on {
                expect = listed.parent;
            }
            newer = Some((begun(&listed), listed.at));
            let info = RevisionInfo::of(rev, listed, on);
            building.get_or_insert_with(|| Building { revs: Vec::new() }).revs.push(info);
        }
        if let Some(b) = building.take() {
            sessions.push(b.finish());
        }
        // What each session changed: the documents where they start and end, in one pass.
        let mut bounds: Vec<Rev> = Vec::new();
        for s in &sessions {
            if let (Some(a), Some(b)) = (s.start, s.end) {
                bounds.push(a);
                bounds.push(b);
            }
        }
        let docs = history::materialise_many(&revisions, &bounds)?;
        let at: HashMap<Rev, &history::Opened<Doc>> = bounds.iter().copied().zip(docs.iter()).collect();
        for s in &mut sessions {
            if let (Some(a), Some(b)) = (s.start, s.end) {
                let (a, b) = (at[&a], at[&b]);
                // Read only up to a change a newer build made: what it changed is not known.
                match a.read_only.as_ref().or(b.read_only.as_ref()) {
                    Some(why) => s.unreadable = Some(why.clone()),
                    None => s.summary = Some(Summary::of(&a.doc, &b.doc)),
                }
            }
        }
        let now = match revs.get((v, stored.head.rev))? {
            Some(bytes) => {
                let listed: Listed = serde_json::from_slice(bytes.value())?;
                Some(RevisionInfo::of(stored.head.rev, listed, true))
            }
            None => None,
        };
        Ok(Timeline { head: stored.head, now, sessions, made, more })
    }

    /// Revision 0 of the version `version`, with where it came from.
    fn made(
        &self,
        tx: &redb::ReadTransaction,
        stored: &DocHead,
        version: VersionId,
        listed: Listed,
    ) -> anyhow::Result<Made> {
        let project = read_project(&tx.open_table(PROJECTS)?, stored.project)?;
        let meta = project.versions.iter().find(|v| v.id == version).map(|v| (v.meta.from, v.meta.from_name.clone()));
        let from = match meta {
            Some((Some((id, rev)), kept)) => Some(origin(tx, &project, id, rev, kept)?),
            _ => None,
        };
        Ok(Made { at: listed.at, label: listed.label, name: listed.name, from })
    }

    /// The sequence of the version `version` at each of `revs` (at most [`GLANCES_MAX`]), at
    /// a glance: its first `tiles` photos and how many there are, read in one pass.
    pub fn glances(&self, version: VersionId, revs: &[Rev], tiles: usize) -> anyhow::Result<Vec<Glance>> {
        if revs.len() > GLANCES_MAX {
            bail!("at most {GLANCES_MAX} revisions at a time, not {}", revs.len());
        }
        let tx = self.db.begin_read()?;
        let stored = read_head(&tx.open_table(HEADS)?, version)?;
        if let Some(rev) = revs.iter().find(|r| **r > stored.head.last) {
            bail!("version {version} has no revision {rev}");
        }
        let (revs_t, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        let read =
            history::materialise_many(&Stored { version: version.0.as_u128(), revs: &revs_t, snaps: &snaps }, revs)?;
        Ok(revs.iter().zip(read).map(|(rev, o)| Glance::of(*rev, &o.doc, tiles, o.read_only)).collect())
    }

    /// The edits of sessions of the version `version`, oldest first, at most `limit` of each
    /// (the newest below its `before`): what a session opened in the History lists.
    pub fn session_revisions(
        &self,
        version: VersionId,
        ranges: &[SessionRange],
        limit: usize,
    ) -> anyhow::Result<Vec<SessionRevisions>> {
        let tx = self.db.begin_read()?;
        let stored = read_head(&tx.open_table(HEADS)?, version)?;
        let v = version.0.as_u128();
        let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        let revisions = Stored { version: v, revs: &revs, snaps: &snaps };
        let limit = limit.max(1);
        let mut out = Vec::with_capacity(ranges.len());
        for range in ranges {
            if range.first > range.last || range.last > stored.head.last {
                bail!("version {version} has no revisions {}..={}", range.first, range.last);
            }
            // On the head's path: `end` and what undo reaches from it within the session.
            let mut path = std::collections::HashSet::new();
            let mut at = range.end;
            while let Some(rev) = at.filter(|r| *r >= range.first) {
                path.insert(rev);
                at = revisions.parent(rev)?;
            }
            let hi = range.before.unwrap_or(range.last + 1).min(range.last + 1);
            let mut list = Vec::new();
            let mut more = None;
            for entry in revs.range((v, range.first)..(v, hi))?.rev() {
                let (k, bytes) = entry?;
                let rev = k.value().1;
                if list.len() == limit {
                    more = list.last().map(|r: &RevisionInfo| r.rev);
                    break;
                }
                let listed: Listed =
                    serde_json::from_slice(bytes.value()).map_err(|e| anyhow!("reading revision {rev}: {e}"))?;
                list.push(RevisionInfo::of(rev, listed, path.contains(&rev)));
            }
            list.reverse();
            out.push(SessionRevisions { first: range.first, revisions: list, more });
        }
        Ok(out)
    }

    /// Two versions, each at a revision (its head for none), and what `b` has that `a` has
    /// not: [`ProjectBook::compare`] of any two states. The same version twice compares two
    /// of its revisions (a past state with now, or with where its session began).
    pub fn compare_at(&self, a: At, b: At) -> anyhow::Result<Comparison> {
        let tx = self.db.begin_read()?;
        let heads = tx.open_table(HEADS)?;
        let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        let mut views: Vec<DocView> = Vec::new();
        // Both of one version: read in one pass.
        let read = |list: &[At]| -> anyhow::Result<Vec<DocView>> {
            let stored = read_head(&heads, list[0].version)?;
            let wanted: Vec<Rev> = list.iter().map(|x| x.rev.unwrap_or(stored.head.rev)).collect();
            if let Some(rev) = wanted.iter().find(|r| **r > stored.head.last) {
                bail!("version {} has no revision {rev}", list[0].version);
            }
            let revisions = Stored { version: list[0].version.0.as_u128(), revs: &revs, snaps: &snaps };
            let read = history::materialise_many(&revisions, &wanted)?;
            Ok(list
                .iter()
                .zip(wanted)
                .zip(read)
                .map(|((x, rev), o)| {
                    let mut view = DocView::new(&stored, x.version, o.doc, o.read_only);
                    if x.rev.is_some() {
                        view.rev = rev;
                        (view.can_undo, view.can_redo) = (false, false);
                    }
                    view
                })
                .collect())
        };
        if a.version == b.version {
            views.extend(read(&[a, b])?);
        } else {
            views.extend(read(&[a])?);
            views.extend(read(&[b])?);
        }
        let b = views.pop().expect("two read");
        let a = views.pop().expect("two read");
        if a.project != b.project {
            bail!("the two versions are of different projects");
        }
        let d = diff::diff(&a.doc, &b.doc);
        let heads = (ComparedAt::of(a.version, a.rev, &a.doc)?, ComparedAt::of(b.version, b.rev, &b.doc)?);
        Ok(Comparison { heads, matching: d.matching, changes: d.entries(), a, b })
    }

    /// Every version of the project `id` as a card: its name, status and origin, when it
    /// was made and last changed, and its head at a glance (its first `tiles` photos).
    pub fn version_cards(&self, id: ProjectId, tiles: usize) -> anyhow::Result<Vec<VersionCard>> {
        let tx = self.db.begin_read()?;
        let project = read_project(&tx.open_table(PROJECTS)?, id)?;
        let heads = tx.open_table(HEADS)?;
        let (revs, snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
        let mut out = Vec::with_capacity(project.versions.len());
        for version in &project.versions {
            let stored = read_head(&heads, version.id)?;
            let revisions = Stored { version: version.id.0.as_u128(), revs: &revs, snaps: &snaps };
            let opened = history::materialise(&revisions, stored.head.rev)?;
            let time = |rev: Rev| -> anyhow::Result<i64> {
                let bytes =
                    revs.get((version.id.0.as_u128(), rev))?.ok_or_else(|| anyhow!("revision {rev} is missing"))?;
                Ok(serde_json::from_slice::<Listed>(bytes.value())?.at)
            };
            let from = match version.meta.from {
                Some((v, rev)) => Some(origin(&tx, &project, v, rev, version.meta.from_name.clone())?),
                None => None,
            };
            out.push(VersionCard {
                id: version.id,
                name: version.meta.name.clone(),
                status: version.meta.status,
                receives_pool_updates: version.meta.receives_pool_updates,
                from,
                made: time(0)?,
                // The version as shown: its head, not a newer revision undone.
                edited: time(stored.head.rev)?,
                head: stored.head.rev,
                revisions: stored.head.last + 1,
                glance: Glance::of(stored.head.rev, &opened.doc, tiles, opened.read_only.clone()),
                read_only: opened.read_only,
            });
        }
        Ok(out)
    }

    /// Makes the version `version` as it was at the revision `rev` the one shown, as a new
    /// revision called `label` on its head (`history::restored`): nothing is taken out, and
    /// one undo goes back to how it was. The books laying it out follow as after an edit.
    /// Nothing is made when it is like that already. A version this build cannot change, or
    /// a revision it cannot read whole, is an error.
    pub fn restore_to(&self, version: VersionId, rev: Rev, label: &str, at: i64) -> anyhow::Result<DocView> {
        let tx = self.begin_write()?;
        let view = {
            let mut heads = tx.open_table(HEADS)?;
            let (mut revs, mut snaps) = (tx.open_table(REVS)?, tx.open_table(SNAPS)?);
            let mut stored = read_head(&heads, version)?;
            if rev > stored.head.last {
                bail!("version {version} has no revision {rev}");
            }
            let v = version.0.as_u128();
            let mut read =
                history::materialise_many(&Stored { version: v, revs: &revs, snaps: &snaps }, &[stored.head.rev, rev])?;
            let target = read.pop().expect("two read");
            let now = read.pop().expect("two read");
            if let Some(why) = now.read_only {
                bail!("this version cannot be changed here: it {why}");
            }
            if let Some(why) = target.read_only {
                bail!("that state cannot be restored here: it {why}");
            }
            if rev == stored.head.rev || target.doc == now.doc {
                return Ok(DocView::new(&stored, version, now.doc, None));
            }
            let (write, head) = history::restored(&stored.head, target.doc.clone(), rev, at, label);
            keep(&mut revs, &mut snaps, v, &write)?;
            stored.head = head;
            write_head(&mut heads, version, &stored)?;
            touch(&mut tx.open_table(PROJECTS)?, stored.project, at)?;
            (DocView::new(&stored, version, target.doc, None), now.doc)
        };
        let (view, before) = view;
        super::editions::reanchor_in(&tx, view.project, version, Some(&before), &view.doc, label, at, None, true)?;
        tx.commit()?;
        Ok(view)
    }
}

/// Where a version of `project` came from: the version `id` at `rev`, with its name (or
/// `kept`, the name kept once it was deleted) and when that revision was made.
fn origin(
    tx: &redb::ReadTransaction,
    project: &c1projects::Project,
    id: VersionId,
    rev: Rev,
    kept: Option<String>,
) -> anyhow::Result<Origin> {
    match project.versions.iter().find(|v| v.id == id) {
        Some(v) => {
            let bytes = tx.open_table(REVS)?.get((id.0.as_u128(), rev))?.map(|b| b.value().to_vec());
            let at = match bytes {
                Some(b) => Some(serde_json::from_slice::<Listed>(&b)?.at),
                None => None,
            };
            Ok(Origin { version: id, rev, name: v.meta.name.clone(), deleted: false, at })
        }
        None => Ok(Origin { version: id, rev, name: kept.unwrap_or_default(), deleted: true, at: None }),
    }
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
mod tests;
