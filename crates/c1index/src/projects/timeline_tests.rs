//! Tests of the History timeline, glances, comparisons of any two states, version cards
//! and restores kept as revisions.

use c1projects::history::Batch;
use c1projects::{Op, PhotoRef, SectionId, Slot, SlotId, SlotKind};

use super::*;
use crate::db::OpenControl;

const MIN: i64 = 60_000;

fn open(dir: &tempfile::TempDir) -> ProjectBook {
    ProjectBook::open(&dir.path().join("projects.redb"), &OpenControl::default()).unwrap()
}

/// Local noon on 1 December 2026, epoch ms: far from midnight.
fn noon() -> i64 {
    Local.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).single().unwrap().timestamp_millis()
}

fn edit(book: &ProjectBook, version: VersionId, ops: Vec<Op>, at: i64) -> DocView {
    book.edit(version, Batch { ops, label: "edit".into(), coalesce: None, at }).unwrap()
}

/// A version of `n` photos in one chapter, filled at `at` (revision 1).
fn filled(book: &ProjectBook, n: usize, at: i64) -> (ProjectId, VersionId, Vec<SlotId>, SectionId) {
    let p = book.create("Story", at).unwrap();
    let section = book.doc(p.current).unwrap().doc.sequence.sections[0].id;
    let keys: Vec<String> = (0..n).map(|i| format!("p{i}")).collect();
    let photos = keys.iter().map(|k| PhotoRef { key: k.clone(), name: format!("{k}.raf") }).collect();
    let slots: Vec<Slot> = keys
        .iter()
        .map(|k| Slot { id: SlotId::new(), kind: SlotKind::photo(k.as_str()), note: String::new() })
        .collect();
    let ids = slots.iter().map(|s| s.id).collect();
    edit(book, p.current, vec![Op::AddPhotos { photos }, Op::InsertSlots { section, after: None, slots }], at);
    (p.id, p.current, ids, section)
}

fn note(id: SlotId, text: &str) -> Vec<Op> {
    vec![Op::NoteSlot { id, note: text.into() }]
}

fn mv(id: SlotId, section: SectionId, after: Option<SlotId>) -> Vec<Op> {
    vec![Op::MoveSlots { ids: vec![id], section, after }]
}

fn page(book: &ProjectBook, version: VersionId, gap: i64) -> Timeline {
    book.timeline(version, &TimelineQuery { gap_ms: gap, sessions: 1000, ..TimelineQuery::default() }).unwrap()
}

/// Every revision of a session, oldest first, as the History lists it once opened.
fn edits_of(book: &ProjectBook, version: VersionId, s: &Session) -> Vec<RevisionInfo> {
    let range = SessionRange { first: s.first, last: s.last, end: s.end, before: None };
    let mut read = book.session_revisions(version, &[range], 100_000).unwrap();
    assert!(read[0].more.is_none());
    read.remove(0).revisions
}

/// Puts a revision only a newer build knows on top of the version `version`'s head.
fn newer_on_top(book: &ProjectBook, version: VersionId, at: i64) -> Rev {
    let tx = book.db.begin_write().unwrap();
    let v = version.0.as_u128();
    let mut heads = tx.open_table(HEADS).unwrap();
    let mut stored = read_head(&heads, version).unwrap();
    let rev = stored.head.last + 1;
    let parent = stored.head.rev;
    let newer = serde_json::json!({ "parent": parent, "at": at, "label": "Pin", "ops": [{ "op": "pin_spread", "spread": "s" }], "depth": 1 + parent });
    tx.open_table(REVS).unwrap().insert((v, rev), serde_json::to_vec(&newer).unwrap().as_slice()).unwrap();
    stored.head = Head { rev, last: rev, redo: Vec::new() };
    write_head(&mut heads, version, &stored).unwrap();
    drop(heads);
    tx.commit().unwrap();
    rev
}

#[test]
fn sessions_break_on_a_pause_and_say_what_changed_net() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (_, v, ids, section) = filled(&book, 4, t);
    // One sitting: a photo moved to the end and back (no net change), a note.
    edit(&book, v, mv(ids[0], section, Some(ids[3])), t + MIN);
    edit(&book, v, mv(ids[0], section, None), t + 2 * MIN);
    edit(&book, v, note(ids[1], "print larger"), t + 3 * MIN);
    // Half an hour later: another, moving one photo.
    edit(&book, v, mv(ids[2], section, None), t + 40 * MIN);
    let tl = page(&book, v, 20 * MIN);
    assert_eq!(tl.sessions.len(), 2, "{tl:#?}");
    assert!(tl.made.is_some() && tl.more.is_none());
    let (newest, older) = (&tl.sessions[0], &tl.sessions[1]);
    assert_eq!((newest.first, newest.last, newest.edits), (5, 5, 1));
    assert_eq!(newest.summary.as_ref().unwrap().moved, 1);
    assert_eq!((older.first, older.last, older.edits, older.start, older.end), (1, 4, 4, Some(0), Some(4)));
    let s = older.summary.as_ref().unwrap();
    // A note on a photo added in the same session is part of adding it.
    assert_eq!((s.added, s.moved, s.notes, s.pool_added), (4, 0, 0, 4), "the move and its move back cancel out");
    assert_eq!((older.begun, older.ended), (t, t + 3 * MIN));
    assert_eq!(edits_of(&book, v, older).iter().map(|r| r.rev).collect::<Vec<_>>(), [1, 2, 3, 4], "oldest first");
    // The head itself, for Now.
    assert_eq!(tl.now.as_ref().map(|r| (r.rev, r.at, r.on_path)), Some((5, t + 40 * MIN, true)));
    // A smaller gap: every revision a session of its own.
    assert_eq!(page(&book, v, 30_000).sessions.len(), 5);
}

#[test]
fn sessions_break_on_another_day_and_after_a_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let evening = Local.with_ymd_and_hms(2026, 12, 1, 23, 50, 0).single().unwrap().timestamp_millis();
    let (_, v, ids, _) = filled(&book, 3, evening);
    edit(&book, v, note(ids[0], "a"), evening + 2 * MIN);
    // Past midnight, minutes later: a new day, a new session.
    edit(&book, v, note(ids[0], "b"), evening + 15 * MIN);
    edit(&book, v, note(ids[1], "c"), evening + 16 * MIN);
    // A checkpoint on revision 4 closes its session; the edit a minute later starts one.
    book.name_revision(v, 4, Some("Sent to Ania".into())).unwrap();
    edit(&book, v, note(ids[2], "d"), evening + 17 * MIN);
    let tl = page(&book, v, 20 * MIN);
    let ranges: Vec<(Rev, Rev)> = tl.sessions.iter().map(|s| (s.first, s.last)).collect();
    assert_eq!(ranges, [(5, 5), (3, 4), (1, 2)], "{tl:#?}");
    assert_eq!(tl.sessions[1].name.as_deref(), Some("Sent to Ania"));
    assert_eq!(tl.sessions[0].name, None);
}

#[test]
fn undone_edits_stay_in_their_session_apart_from_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (_, v, ids, _) = filled(&book, 3, t - 60 * MIN);
    for (n, text) in ["a", "b", "c"].into_iter().enumerate() {
        edit(&book, v, note(ids[0], text), t + (n as i64 + 1) * MIN);
    }
    book.undo(v).unwrap();
    book.undo(v).unwrap();
    // Revisions 3 and 4 undone, then a branch from 2.
    edit(&book, v, note(ids[1], "x"), t + 5 * MIN);
    let tl = page(&book, v, 20 * MIN);
    assert_eq!(tl.sessions.len(), 2);
    let s = &tl.sessions[0];
    assert_eq!((s.first, s.last, s.edits, s.undone, s.start, s.end), (2, 5, 2, 2, Some(1), Some(5)));
    let off: Vec<Rev> = edits_of(&book, v, s).iter().filter(|r| !r.on_path).map(|r| r.rev).collect();
    assert_eq!(off, [3, 4]);
    let sum = s.summary.as_ref().unwrap();
    assert_eq!((sum.notes, sum.added), (2, 0), "notes on slots 0 and 1: what the branch kept");
    // Undone back to the fill: the session holds undone edits only, and changed nothing.
    book.undo(v).unwrap();
    book.undo(v).unwrap();
    let tl = page(&book, v, 20 * MIN);
    let s = &tl.sessions[0];
    assert_eq!((s.edits, s.undone, s.start, s.end, s.summary.clone()), (0, 4, None, None, None));
    assert_eq!((s.begun, s.ended), (t + MIN, t + 5 * MIN), "the times of all its revisions");
    assert_eq!((tl.sessions[1].edits, tl.sessions[1].end), (1, Some(1)));
}

#[test]
fn pages_of_sessions_have_no_gap_and_no_repeat() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (_, v, ids, _) = filled(&book, 6, t);
    let mut at = t;
    let mut n = 0;
    // 75 sessions of 1 to 5 edits, a few with undone edits and checkpoints.
    for s in 0..75 {
        at += 30 * MIN;
        for e in 0..(1 + s % 5) {
            at += MIN;
            n += 1;
            edit(&book, v, note(ids[e % 6], &format!("{n}")), at);
        }
        if s % 7 == 3 {
            book.undo(v).unwrap();
        }
        if s % 11 == 5 {
            let head = book.doc(v).unwrap().rev;
            book.name_revision(v, head, Some(format!("cp {s}"))).unwrap();
        }
        if s % 9 == 0 {
            at += 24 * 60 * MIN;
        }
    }
    let whole = page(&book, v, 20 * MIN);
    for with_path in [true, false] {
        let mut paged: Vec<Session> = Vec::new();
        let mut query = TimelineQuery { gap_ms: 20 * MIN, ..TimelineQuery::default() };
        let mut pages = 0;
        loop {
            let p = book.timeline(v, &query).unwrap();
            pages += 1;
            assert!(p.sessions.len() <= SESSIONS_PER_PAGE);
            paged.extend(p.sessions);
            match p.more {
                Some(more) => {
                    query.before = Some(more.before);
                    query.path = if with_path { more.path } else { None };
                }
                None => {
                    assert!(p.made.is_some(), "the last page reaches revision 0");
                    break;
                }
            }
        }
        assert!(pages >= 3, "{pages} pages");
        assert_eq!(paged, whole.sessions, "paged as read whole (path given: {with_path})");
    }
    // Every revision but 0 once, in order, newest first.
    let edits: Vec<Vec<RevisionInfo>> = whole.sessions.iter().map(|s| edits_of(&book, v, s)).collect();
    let revs: Vec<Rev> = edits.iter().flat_map(|e| e.iter().rev().map(|r| r.rev)).collect();
    let last = book.history(v).unwrap().head.last;
    assert_eq!(revs, (1..=last).rev().collect::<Vec<_>>());
    // On the path as the history says.
    let listed = book.history(v).unwrap().revisions;
    for r in edits.iter().flatten() {
        assert_eq!(r, &listed[r.rev as usize], "revision {}", r.rev);
    }
}

#[test]
fn a_sessions_edits_are_read_when_opened_a_page_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (_, v, ids, _) = filled(&book, 3, t);
    // One long sitting: 9 edits a minute apart, the last two undone, then one more.
    for n in 0..9 {
        edit(&book, v, note(ids[n % 3], &format!("{n}")), t + (n as i64 + 1) * MIN);
    }
    book.undo(v).unwrap();
    book.undo(v).unwrap();
    edit(&book, v, note(ids[0], "x"), t + 10 * MIN);
    let tl = page(&book, v, 20 * MIN);
    assert_eq!(tl.sessions.len(), 1);
    let s = &tl.sessions[0];
    assert_eq!((s.first, s.last, s.edits, s.undone), (1, 11, 9, 2));
    // Pages of 4, newest first, each oldest first within.
    let mut range = SessionRange { first: s.first, last: s.last, end: s.end, before: None };
    let mut pages: Vec<Vec<Rev>> = Vec::new();
    loop {
        let read = book.session_revisions(v, &[range], 4).unwrap().remove(0);
        pages.push(read.revisions.iter().map(|r| r.rev).collect());
        match read.more {
            Some(before) => range.before = Some(before),
            None => break,
        }
    }
    assert_eq!(pages, [vec![8, 9, 10, 11], vec![4, 5, 6, 7], vec![1, 2, 3]]);
    let all = edits_of(&book, v, s);
    let off: Vec<Rev> = all.iter().filter(|r| !r.on_path).map(|r| r.rev).collect();
    assert_eq!(off, [9, 10], "the two undone");
    // Several sessions at once; a range past the last revision is refused.
    let both = [range, SessionRange { first: 1, last: 2, end: Some(2), before: None }];
    assert_eq!(book.session_revisions(v, &both, 100).unwrap().len(), 2);
    assert!(book.session_revisions(v, &[SessionRange { first: 1, last: 99, end: None, before: None }], 10).is_err());
}

#[test]
fn what_a_newer_build_changed_is_not_summed_up_and_its_glance_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (_, v, ids, _) = filled(&book, 3, t);
    edit(&book, v, note(ids[0], "a"), t + MIN);
    // Later, a change this build does not know.
    let rev = newer_on_top(&book, v, t + 40 * MIN);
    let tl = page(&book, v, 20 * MIN);
    assert_eq!(tl.sessions.len(), 2, "{tl:#?}");
    let (newest, older) = (&tl.sessions[0], &tl.sessions[1]);
    assert_eq!((newest.first, newest.end), (rev, Some(rev)));
    assert!(newest.summary.is_none() && newest.unreadable.is_some(), "not 'no net change': unknown");
    assert!(older.summary.is_some() && older.unreadable.is_none());
    let g = book.glances(v, &[rev, 2], 2).unwrap();
    assert!(g[0].unreadable.is_some() && g[1].unreadable.is_none());
}

#[test]
fn a_session_says_the_restore_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (_, v, ids, _) = filled(&book, 3, t);
    edit(&book, v, note(ids[0], "a"), t + MIN);
    book.restore_to(v, 1, "Restored to 1 Dec 12:00", t + 2 * MIN).unwrap();
    let s = &page(&book, v, 20 * MIN).sessions[0];
    assert_eq!(s.restored.as_deref(), Some("Restored to 1 Dec 12:00"));
    // Undone, the restore is not the session's any more.
    book.undo(v).unwrap();
    assert_eq!(page(&book, v, 20 * MIN).sessions[0].restored, None);
}

#[test]
fn a_fork_starts_with_where_it_came_from_and_keeps_it_once_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (_, main, ids, _) = filled(&book, 3, t);
    edit(&book, main, note(ids[0], "a"), t + MIN);
    let (_, fork) = book.fork(main, Some(1), "Short edit", t + 5 * MIN).unwrap();
    let made = page(&book, fork, 20 * MIN).made.unwrap();
    assert_eq!(made.at, t + 5 * MIN);
    let from = made.from.unwrap();
    assert_eq!(
        (from.version, from.rev, from.name.as_str(), from.deleted, from.at),
        (main, 1, "Version 1", false, Some(t))
    );
    assert!(page(&book, main, 20 * MIN).made.unwrap().from.is_none());
    book.delete_version(main, t + 6 * MIN).unwrap();
    let from = page(&book, fork, 20 * MIN).made.unwrap().from.unwrap();
    assert_eq!((from.name.as_str(), from.deleted, from.at), ("Version 1", true, None));
}

#[test]
fn glances_show_the_first_photos_at_each_revision() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (_, v, ids, section) = filled(&book, 5, t);
    edit(&book, v, mv(ids[4], section, None), t + MIN);
    let g = book.glances(v, &[2, 1, 0], 3).unwrap();
    assert_eq!(g.iter().map(|g| g.rev).collect::<Vec<_>>(), [2, 1, 0]);
    assert_eq!(g[0].keys, ["p4", "p0", "p1"]);
    assert_eq!(g[1].keys, ["p0", "p1", "p2"]);
    assert_eq!((g[1].photos, g[1].slots, g[2].photos, g[2].keys.len()), (5, 5, 0, 0));
    assert!(book.glances(v, &[0; 9], 3).is_err(), "at most 8 at a time");
    assert!(book.glances(v, &[3], 3).is_err(), "no revision 3");
}

#[test]
fn comparing_heads_at_is_comparing_versions_and_any_two_states_compare() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (_, a, ids, section) = filled(&book, 6, t);
    let (_, b) = book.fork(a, None, "B", t + MIN).unwrap();
    edit(&book, b, mv(ids[5], section, None), t + 2 * MIN);
    edit(&book, b, vec![Op::RemoveSlots { ids: vec![ids[2]] }], t + 3 * MIN);
    edit(&book, a, note(ids[1], "n"), t + 4 * MIN);
    let at = |version, rev| At { version, rev };
    assert_eq!(book.compare_at(at(a, None), at(b, None)).unwrap(), book.compare(a, b).unwrap());
    // B as it was made (revision 0) against B now: what B's edits did.
    let then = book.compare_at(at(b, Some(0)), at(b, None)).unwrap();
    assert_eq!((then.a.rev, then.b.rev), (0, 2));
    let kinds: Vec<&str> = then.changes.iter().map(|c| c.key.split(':').next().unwrap()).collect();
    assert_eq!(kinds, ["moved", "removed"]);
    assert!(!then.a.can_undo && then.b.can_undo, "a past state is only looked at");
    assert!(book.compare_at(at(b, Some(9)), at(b, None)).is_err());
}

#[test]
fn a_restore_is_a_revision_on_top_that_undo_takes_back() {
    let dir = tempfile::tempdir().unwrap();
    let t = noon();
    let (v, ids, before, target) = {
        let book = open(&dir);
        let (_, v, ids, section) = filled(&book, 4, t);
        let target = edit(&book, v, note(ids[0], "kept"), t + MIN).doc;
        edit(&book, v, mv(ids[3], section, None), t + 2 * MIN);
        let before = edit(&book, v, vec![Op::RemoveSlots { ids: vec![ids[1]] }], t + 3 * MIN).doc;
        let restored = book.restore_to(v, 2, "Restored to 12:01", t + 4 * MIN).unwrap();
        assert_eq!((restored.rev, restored.doc.clone()), (5, target.clone()));
        assert!(restored.can_undo && !restored.can_redo);
        let listed = book.history(v).unwrap();
        let r = &listed.revisions[5];
        assert_eq!((r.parent, r.restored, r.ops, r.label.as_str()), (Some(4), Some(2), 0, "Restored to 12:01"));
        // The timeline says what the restore did, as the net change of its session.
        let tl = page(&book, v, 20 * MIN);
        assert_eq!(tl.sessions[0].summary.as_ref().unwrap().removed, 0);
        // Restoring the state shown again makes nothing.
        assert_eq!(book.restore_to(v, 5, "again", t + 5 * MIN).unwrap().rev, 5);
        assert_eq!(book.restore_to(v, 2, "same doc", t + 5 * MIN).unwrap().rev, 5);
        assert!(book.restore_to(v, 9, "none", t + 5 * MIN).is_err());
        (v, ids, before, target)
    };
    // Opened again: it reads from its snapshot; undo goes back to before the restore.
    let book = open(&dir);
    assert_eq!(book.doc(v).unwrap().doc, target);
    let undone = book.undo(v).unwrap();
    assert_eq!((undone.rev, undone.doc), (4, before));
    assert_eq!(book.redo(v).unwrap().doc, target);
    assert_eq!(book.doc(v).unwrap().doc.sequence.slot(ids[0]).unwrap().note, "kept");
}

#[test]
fn version_cards_say_what_each_version_is() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let t = noon();
    let (p, a, ids, _) = filled(&book, 4, t);
    edit(&book, a, vec![Op::RemoveSlots { ids: vec![ids[0]] }], t + 10 * MIN);
    let (_, b) = book.fork(a, Some(1), "Long cut", t + 20 * MIN).unwrap();
    let (_, c) = book.fork(b, None, "Short cut", t + 30 * MIN).unwrap();
    let cards = book.version_cards(p, 2).unwrap();
    assert_eq!(cards.iter().map(|c| c.id).collect::<Vec<_>>(), [a, b, c]);
    let first = &cards[0];
    assert_eq!((first.made, first.edited, first.revisions, first.head), (t, t + 10 * MIN, 3, 2));
    assert_eq!((first.glance.photos, first.glance.keys.clone()), (3, vec!["p1".to_owned(), "p2".to_owned()]));
    assert!(first.from.is_none() && first.read_only.is_none());
    assert_eq!(cards[1].glance.photos, 4, "made from revision 1");
    let from = cards[2].from.as_ref().unwrap();
    assert_eq!((from.version, from.name.as_str(), from.at), (b, "Long cut", Some(t + 20 * MIN)));
    book.delete_version(b, t + 40 * MIN).unwrap();
    let cards = book.version_cards(p, 2).unwrap();
    let from = cards[1].from.as_ref().unwrap();
    assert_eq!((from.name.as_str(), from.deleted), ("Long cut", true));
    // Its last edit undone: edited when the state it shows was made, not the edit undone.
    edit(&book, a, note(ids[1], "late"), t + 50 * MIN);
    book.undo(a).unwrap();
    let card = book.version_cards(p, 2).unwrap().into_iter().find(|x| x.id == a).unwrap();
    assert_eq!((card.head, card.edited), (2, t + 10 * MIN));
}
