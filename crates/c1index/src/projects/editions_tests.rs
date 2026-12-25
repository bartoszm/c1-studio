//! Tests of editions kept in the project book.

use c1projects::book::{LaidFrame, Side};
use c1projects::crop::Crop;
use c1projects::edition::{Content, Format, Rect, SpreadId, Template};
use c1projects::{FirstPage, Op, PhotoRef, PlaceholderKind, Slot, SlotId, SlotKind};

use super::*;
use crate::db::OpenControl;
use crate::projects::{At, ProjectUpdate};

fn open(dir: &tempfile::TempDir) -> ProjectBook {
    ProjectBook::open(&dir.path().join("projects.redb"), &OpenControl::default()).unwrap()
}

fn add(book: &ProjectBook, version: VersionId, keys: &[String], at: i64) {
    let section = book.doc(version).unwrap().doc.sequence.sections[0].id;
    let photos = keys.iter().map(|k| PhotoRef { key: k.clone(), name: format!("{k}.raf") }).collect();
    let slots = keys.iter().map(|k| Slot { id: SlotId::new(), kind: SlotKind::photo(k.as_str()), note: String::new() });
    let ops = vec![Op::AddPhotos { photos }, Op::InsertSlots { section, after: None, slots: slots.collect() }];
    book.edit(version, Batch { ops, label: "fill".into(), coalesce: None, at }).unwrap();
}

/// A project whose current version has a slot for each of `n` photos.
fn project(book: &ProjectBook, n: usize) -> (ProjectId, VersionId) {
    let p = book.create("Book", 1).unwrap();
    let keys: Vec<String> = (0..n).map(|i| format!("p{i}")).collect();
    add(book, p.current, &keys, 2);
    (p.id, p.current)
}

fn first_photo(layout: &EditionLayout) -> (SpreadId, LaidFrame) {
    layout
        .book
        .spreads
        .iter()
        .find_map(|s| s.frames.iter().find(|f| matches!(f.content, Content::Slot { .. })).map(|f| (s.id, f.clone())))
        .unwrap()
}

#[test]
fn editions_are_made_renamed_listed_and_deleted_with_their_project() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 5);
    let made = book.create_edition(id, " Print ", None, 10).unwrap();
    assert_eq!((made.meta.name.as_str(), made.doc.version, made.can_undo), ("Print", version, false));
    let other = book.create_edition(id, "Proof", Some(version), 11).unwrap();
    assert!(book.create_edition(id, "Nowhere", Some(VersionId::new()), 12).is_err());
    book.rename_edition(other.edition, "Proof copy").unwrap();
    let listed = book.editions(id, None).unwrap();
    assert_eq!(listed.iter().map(|e| e.meta.name.as_str()).collect::<Vec<_>>(), ["Print", "Proof copy"]);
    book.delete_edition(other.edition, 13).unwrap();
    assert_eq!(book.editions(id, None).unwrap().len(), 1);
    assert!(book.edition(other.edition).is_err());
    // Read again from disk: as it was.
    drop(book);
    let book = open(&dir);
    assert_eq!(book.edition(made.edition).unwrap().meta.name, "Print");
    book.delete(id).unwrap();
    assert!(book.edition(made.edition).is_err());
    let tx = book.db.begin_read().unwrap();
    assert_eq!(tx.open_table(EDITION_REVS).unwrap().iter().unwrap().count(), 0);
    assert_eq!(tx.open_table(EDITION_SNAPS).unwrap().iter().unwrap().count(), 0);
    assert_eq!(tx.open_table(EDITIONS).unwrap().iter().unwrap().count(), 0);
}

#[test]
fn a_duplicated_edition_starts_where_the_other_is_and_goes_its_own_way() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 6);
    let ed = book.create_edition(id, "Zine", None, 10).unwrap().edition;
    let slot = book.doc(version).unwrap().doc.sequence.sections[0].slots[1].id;
    book.act(ed, &[Action::LeaveOut { slots: vec![slot] }], "Leave out".into(), 11).unwrap();
    let copy = book.duplicate_edition(ed, " Hardcover ", 12).unwrap();
    assert_eq!(copy.meta.name, "Hardcover");
    assert_eq!((copy.rev, copy.can_undo), (0, false), "a history of its own, from here");
    assert_eq!(copy.doc, book.edition(ed).unwrap().doc);
    assert_eq!(book.book_layout(copy.edition).unwrap().changes, book.book_layout(ed).unwrap().changes);
    let listed = book.editions(id, None).unwrap();
    assert_eq!(listed.iter().map(|e| e.meta.name.as_str()).collect::<Vec<_>>(), ["Zine", "Hardcover"]);
    // Each changes on its own.
    book.act(copy.edition, &[Action::BringBack { slots: vec![slot] }], "Bring back".into(), 13).unwrap();
    assert!(book.book_layout(copy.edition).unwrap().changes.is_empty());
    assert_eq!(book.book_layout(ed).unwrap().changes.len(), 1);
    assert!(book.duplicate_edition(EditionId::new(), "None", 14).is_err());
}

#[test]
fn the_changes_are_counted_for_the_version_asked_and_every_book_says_what_it_lays_out() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 4);
    let (_, fork) = book.fork(version, None, "Other", 9).unwrap();
    let here = book.create_edition(id, "Here", Some(version), 10).unwrap().edition;
    let there = book.create_edition(id, "There", Some(fork), 11).unwrap().edition;
    let slot = book.doc(fork).unwrap().doc.sequence.sections[0].slots[0].id;
    book.act(there, &[Action::LeaveOut { slots: vec![slot] }], "Leave out".into(), 12).unwrap();
    let counts = |count| -> Vec<(VersionId, usize)> {
        book.editions(id, count).unwrap().iter().map(|e| (e.lays_out, e.changes)).collect()
    };
    assert_eq!(counts(None), [(version, 0), (fork, 1)], "every book counted");
    assert_eq!(counts(Some(fork)), [(version, 0), (fork, 1)]);
    assert_eq!(counts(Some(version)), [(version, 0), (fork, 0)], "only the version asked is counted");
    // The version a book laid out deleted: it lays out the current one, and is counted there.
    book.delete_version(fork, 13).unwrap();
    let listed = book.editions(id, Some(version)).unwrap();
    assert_eq!(listed.iter().map(|e| e.lays_out).collect::<Vec<_>>(), [version, version]);
    assert_eq!(listed.iter().find(|e| e.id == there).unwrap().changes, 1, "left out of the current story too");
    assert_eq!(listed.iter().find(|e| e.id == here).unwrap().changes, 0);
}

#[test]
fn the_book_follows_the_sequence_and_the_projects_settings() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 4);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let count = |l: &EditionLayout| l.book.spreads.iter().map(|s| s.slots.len()).sum::<usize>();
    let laid = book.book_layout(ed).unwrap();
    assert_eq!(count(&laid), 4);
    assert!(laid.book.spreads[0].cover, "a book starts on the right, by default");
    let left = ProjectUpdate { first_page: Some(FirstPage::Left), ..ProjectUpdate::default() };
    book.update(id, left, 11).unwrap();
    assert!(!book.book_layout(ed).unwrap().book.spreads[0].cover, "the project says: start on the left");
    add(&book, version, &["x".into()], 12);
    assert_eq!(count(&book.book_layout(ed).unwrap()), 5, "a slot added to the sequence is in the book at once");
    // Another version laid out, then deleted: the project's current one is laid out.
    let (_, fork) = book.fork(version, None, "Other", 13).unwrap();
    let moved = book.act(ed, &[Action::SetVersion { version: fork }], "Version".into(), 14).unwrap();
    assert_eq!(moved.doc.version, fork);
    assert!(book.act(ed, &[Action::SetVersion { version: VersionId::new() }], "Version".into(), 15).is_err());
    book.delete_version(fork, 16).unwrap();
    let fallen = book.book_layout(ed).unwrap();
    assert!(fallen.version_gone);
    assert_eq!(fallen.version, version);
}

#[test]
fn actions_pin_join_undo_and_redo_and_a_failed_one_keeps_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, _) = project(&book, 8);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let laid = book.book_layout(ed).unwrap();
    let (spread, frame) = first_photo(&laid);
    for n in 0..4 {
        let rect = Rect { x: frame.rect.x + 0.01 * f64::from(n + 1), ..frame.rect };
        let action = Action::MoveFrame { spread, frame: frame.id, rect };
        book.act(ed, &[action], "Move".into(), 1_000 + i64::from(n) * 200).unwrap();
    }
    assert_eq!(book.edition(ed).unwrap().rev, 1, "a drag and its pin: one revision");
    assert!(book.book_layout(ed).unwrap().book.spreads.iter().find(|s| s.id == spread).unwrap().pinned);
    // A crop: a revision of its own.
    let Content::Slot { slot } = frame.content else { unreachable!() };
    let crop = Action::SetCrop { slot, crop: Some(Crop { zoom: 2.0, cx: 0.5, cy: 0.5 }) };
    assert_eq!(book.act(ed, &[crop], "Crop".into(), 5_000).unwrap().rev, 2);
    // Two actions, the second failing: nothing kept.
    let ok = Action::SetCrop { slot, crop: None };
    let bad = Action::SetTemplate { spread: SpreadId::new(), side: Side::Left, template: Template::Full };
    assert!(book.act(ed, &[ok, bad], "Two".into(), 20_000).is_err());
    assert_eq!(book.edition(ed).unwrap().rev, 2);
    // Undo twice: unpinned; redo once: pinned again.
    book.undo_edition(ed).unwrap();
    let undone = book.undo_edition(ed).unwrap();
    assert!(!undone.can_undo && undone.can_redo);
    assert!(book.book_layout(ed).unwrap().book.spreads.iter().all(|s| !s.pinned));
    book.redo_edition(ed).unwrap();
    assert!(book.book_layout(ed).unwrap().book.spreads.iter().any(|s| s.pinned));
    // The format, and ops applied as they are.
    let format = Format { width: 200.0, ..Format::default() };
    let view = book.act(ed, &[Action::SetFormat { format }], "Format".into(), 30_000).unwrap();
    assert_eq!(view.doc.as_book().unwrap().format.width, 200.0);
    let caption = EditionOp::SetCaption { slot, text: Some("Here".into()) };
    let batch = Batch { ops: vec![caption], label: "Caption".into(), coalesce: None, at: 40_000 };
    assert_eq!(book.edit_edition(ed, batch).unwrap().doc.captions.get(&slot).map(String::as_str), Some("Here"));
    drop(book);
    let book = open(&dir);
    assert_eq!(book.edition(ed).unwrap().doc.captions.get(&slot).map(String::as_str), Some("Here"));
}

#[test]
fn an_edition_a_newer_build_wrote_is_read_and_not_changed() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, _) = project(&book, 2);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let newer = serde_json::json!({ "parent": 0, "at": 11, "label": "Wall", "ops": [{ "op": "add_hologram" }] });
    {
        let tx = book.db.begin_write().unwrap();
        {
            let e = ed.0.as_u128();
            tx.open_table(EDITION_REVS)
                .unwrap()
                .insert((e, 1), serde_json::to_vec(&newer).unwrap().as_slice())
                .unwrap();
            let mut eds = tx.open_table(EDITIONS).unwrap();
            let mut stored = read_edition(&eds, ed).unwrap();
            stored.head = Head { rev: 1, last: 1, redo: Vec::new() };
            write_edition(&mut eds, ed, &stored).unwrap();
        }
        tx.commit().unwrap();
    }
    assert!(book.edition(ed).unwrap().read_only.is_some());
    assert!(book.book_layout(ed).is_ok(), "laid out as far as it reads");
    let format = Format::default();
    assert!(book.act(ed, &[Action::SetFormat { format }], "Format".into(), 12).is_err());
}

#[test]
fn an_edition_whose_version_went_is_changed_on_the_current_one_and_can_be_moved_back() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 6);
    let (_, fork) = book.fork(version, None, "Other", 3).unwrap();
    let ed = book.create_edition(id, "Print", Some(fork), 10).unwrap().edition;
    book.delete_version(fork, 11).unwrap();
    // Laid out on the current version; a change goes on that layout.
    let laid = book.book_layout(ed).unwrap();
    assert!(laid.version_gone);
    let (spread, frame) = first_photo(&laid);
    let rect = Rect { x: frame.rect.x + 0.01, ..frame.rect };
    book.act(ed, &[Action::MoveFrame { spread, frame: frame.id, rect }], "Move".into(), 12).unwrap();
    let after = book.book_layout(ed).unwrap();
    assert!(after.version_gone, "still the version it was made of, gone");
    let moved = after.book.spreads.iter().find(|s| s.id == spread).unwrap();
    assert!(moved.pinned && moved.frames.iter().any(|f| f.id == frame.id && f.rect == rect));
    // Back to a version the project has: one it no longer has is refused.
    assert!(book.act(ed, &[Action::SetVersion { version: fork }], "Version".into(), 13).is_err());
    let back = book.act(ed, &[Action::SetVersion { version }], "Version".into(), 14).unwrap();
    assert_eq!(back.doc.version, version);
    assert!(!book.book_layout(ed).unwrap().version_gone);
}

#[test]
fn an_edition_that_does_not_read_is_left_out_of_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, _) = project(&book, 2);
    let good = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let bad = book.create_edition(id, "Proof", None, 11).unwrap().edition;
    // Its head names a revision that is not there.
    {
        let tx = book.db.begin_write().unwrap();
        {
            let mut eds = tx.open_table(EDITIONS).unwrap();
            let mut stored = read_edition(&eds, bad).unwrap();
            stored.head = Head { rev: 7, last: 7, redo: Vec::new() };
            write_edition(&mut eds, bad, &stored).unwrap();
        }
        tx.commit().unwrap();
    }
    assert!(book.edition(bad).is_err());
    let listed = book.editions(id, None).unwrap();
    assert_eq!(listed.iter().map(|e| e.id).collect::<Vec<_>>(), [good]);
}

/// The ids of the slots of the version's story, in order.
fn story(book: &ProjectBook, version: VersionId) -> Vec<SlotId> {
    book.doc(version).unwrap().doc.sequence.sections.iter().flat_map(|s| s.slots.iter().map(|x| x.id)).collect()
}

/// What a book's spreads show: their templates and the slots on them.
fn shape(layout: &EditionLayout) -> Vec<([Template; 2], Vec<SlotId>)> {
    layout.book.spreads.iter().map(|s| (s.template, s.slots.clone())).collect()
}

#[test]
fn blank_pages_and_pauses_move_into_the_books_once_on_open() {
    use c1projects::PlaceholderKind;
    use c1projects::edition::InsertKind;
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 8);
    let s = story(&book, version);
    let section = book.doc(version).unwrap().doc.sequence.sections[0].id;
    let held = |kind, label: &str| Slot {
        id: SlotId::new(),
        kind: SlotKind::Placeholder { kind, label: label.into() },
        note: String::new(),
    };
    let (blank, pause) = (held(PlaceholderKind::BlankPage, "Map here"), held(PlaceholderKind::Pause, ""));
    let ops = vec![
        Op::InsertSlots { section, after: Some(s[1]), slots: vec![blank.clone()] },
        Op::InsertSlots { section, after: Some(s[4]), slots: vec![pause.clone()] },
    ];
    book.edit(version, Batch { ops, label: "0.12 layout".into(), coalesce: None, at: 3 }).unwrap();
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let before = shape(&book.book_layout(ed).unwrap());
    let revs = (book.history(version).unwrap().revisions.len(), book.edition(ed).unwrap().rev);
    // As a 0.12 book was: the layout not moved yet.
    {
        let tx = book.db.begin_write().unwrap();
        tx.open_table(crate::projects::META).unwrap().remove(crate::projects::LAYOUT_MOVED).unwrap();
        tx.commit().unwrap();
    }
    drop(book);
    let book = open(&dir);
    assert_eq!(story(&book, version), s, "the story keeps its photos and no blank page or pause");
    let history = book.history(version).unwrap();
    assert_eq!(history.revisions.len(), revs.0 + 1);
    assert_eq!(history.revisions.last().unwrap().label, crate::projects::LAYOUT_MOVED_LABEL);
    let view = book.edition(ed).unwrap();
    assert_eq!(view.rev, revs.1 + 1, "one revision in the book");
    let kinds: Vec<InsertKind> = view.doc.as_book().unwrap().inserts.iter().map(|i| i.kind).collect();
    assert_eq!(kinds, [InsertKind::Blank, InsertKind::Break, InsertKind::Blank, InsertKind::Blank]);
    assert_eq!(view.doc.as_book().unwrap().inserts[0].text, "Map here", "the blank page's label kept");
    let after = shape(&book.book_layout(ed).unwrap());
    let legacy = [blank.id, pause.id];
    let photos = |v: &[([Template; 2], Vec<SlotId>)]| -> Vec<([Template; 2], Vec<SlotId>)> {
        v.iter().map(|(t, slots)| (*t, slots.iter().copied().filter(|x| !legacy.contains(x)).collect())).collect()
    };
    assert_eq!(photos(&after), photos(&before), "the same pages, the same photos on them");
    // Undone in the version: the blank page and pause are back in the story, but the book
    // that took them over does not show them twice.
    book.undo(version).unwrap();
    assert_eq!(story(&book, version).len(), s.len() + 2);
    assert_eq!(shape(&book.book_layout(ed).unwrap()), after, "the book as the migration left it");
    book.redo(version).unwrap();
    // Opened again: nothing moved twice.
    drop(book);
    let book = open(&dir);
    assert_eq!(book.history(version).unwrap().revisions.len(), revs.0 + 1);
    assert_eq!(book.edition(ed).unwrap().rev, revs.1 + 1);
}

#[test]
fn changes_go_to_the_story_or_the_book_follows_it_again() {
    use c1projects::book::Near;
    use c1projects::edition::{InsertKind, Place};
    use c1projects::overlay::Change;
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 6);
    let s = story(&book, version);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let other = book.create_edition(id, "Proof", None, 11).unwrap().edition;
    book.act(ed, &[Action::LeaveOut { slots: vec![s[2]] }], "Leave out".into(), 20).unwrap();
    let moving = Action::MoveLocal { slots: vec![s[5]], anchor: s[0], place: Place::After };
    book.act(ed, &[moving], "Move".into(), 21).unwrap();
    let changes = book.book_layout(ed).unwrap().changes;
    assert_eq!(
        changes,
        [Change::Moved { slot: s[5], anchor: s[0], place: Place::After }, Change::LeftOut { slot: s[2] }]
    );
    assert!(book.book_layout(other).unwrap().changes.is_empty(), "the other book follows the story");
    // The move to the story: every book follows it, this one has no change of it left.
    book.apply_to_story(ed, &changes[0], "Apply to story".into(), 30).unwrap();
    assert_eq!(story(&book, version), [s[0], s[5], s[1], s[2], s[3], s[4]]);
    assert_eq!(book.book_layout(ed).unwrap().changes, [Change::LeftOut { slot: s[2] }]);
    let proof = book.book_layout(other).unwrap();
    assert_eq!(proof.book.spreads.iter().flat_map(|x| x.slots.clone()).collect::<Vec<_>>(), story(&book, version));
    // Left out, then out of the story: gone from every book.
    book.apply_to_story(ed, &Change::LeftOut { slot: s[2] }, "Apply to story".into(), 31).unwrap();
    assert!(!story(&book, version).contains(&s[2]));
    assert!(book.book_layout(ed).unwrap().changes.is_empty());
    assert!(book.edition(ed).unwrap().doc.left_out.is_empty());
    // A change the story cannot take is refused, and nothing changes.
    let revs = book.history(version).unwrap().revisions.len();
    let page = Action::InsertPage {
        near: Near::Slot { slot: s[0] },
        place: Place::After,
        kind: InsertKind::Blank,
        text: String::new(),
    };
    book.act(ed, &[page], "Insert".into(), 32).unwrap();
    let insert = book.book_layout(ed).unwrap().changes[0].clone();
    assert!(book.apply_to_story(ed, &insert, "Apply to story".into(), 33).is_err());
    assert_eq!(book.history(version).unwrap().revisions.len(), revs);
    // Follow story: the page is gone from the book.
    book.act(ed, &[Action::FollowStory { change: insert }], "Follow story".into(), 34).unwrap();
    assert!(book.book_layout(ed).unwrap().changes.is_empty());
}

#[test]
fn a_slot_taken_out_of_the_story_keeps_the_books_pages_in_place() {
    use c1projects::book::Near;
    use c1projects::edition::{InsertKind, Place};
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 5);
    let s = story(&book, version);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let page = Action::InsertPage {
        near: Near::Slot { slot: s[2] },
        place: Place::After,
        kind: InsertKind::Text,
        text: "Interlude".into(),
    };
    book.act(ed, &[page], "Insert".into(), 20).unwrap();
    let rev = book.edition(ed).unwrap().rev;
    let out =
        Batch { ops: vec![Op::RemoveSlots { ids: vec![s[2]] }], label: "Take out".into(), coalesce: None, at: 30 };
    book.edit(version, out).unwrap();
    let view = book.edition(ed).unwrap();
    assert_eq!(view.rev, rev + 1, "one revision in the book");
    let insert = view.doc.as_book().unwrap().inserts[0].clone();
    let at = (insert.anchor, insert.place);
    assert!(at == (s[1], Place::After) || at == (s[3], Place::Before), "next to a neighbour: {insert:?}");
    // Still laid out: a page of its own.
    let laid = book.book_layout(ed).unwrap();
    assert!(laid.book.spreads.iter().any(|x| x.sides.iter().any(|p| p.insert == Some(insert.id))));
}

/// Whether the book lays out its own page `id`.
fn shows(book: &ProjectBook, ed: EditionId, id: c1projects::edition::InsertId) -> bool {
    book.book_layout(ed).unwrap().book.spreads.iter().any(|x| x.sides.iter().any(|p| p.insert == Some(id)))
}

#[test]
fn pages_stay_in_place_when_a_slot_leaves_by_a_change_brought_over_or_an_undo() {
    use c1projects::book::Near;
    use c1projects::edition::{InsertKind, Place};
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 5);
    let s = story(&book, version);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let page = Action::InsertPage {
        near: Near::Slot { slot: s[2] },
        place: Place::After,
        kind: InsertKind::Text,
        text: "A".into(),
    };
    book.act(ed, &[page], "Insert".into(), 11).unwrap();
    let first = book.edition(ed).unwrap().doc.as_book().unwrap().inserts[0].id;
    // Another version takes s2 out; that change, brought here from Compare.
    let (_, other) = book.fork(version, None, "B", 12).unwrap();
    let out = Batch { ops: vec![Op::RemoveSlots { ids: vec![s[2]] }], label: "Out".into(), coalesce: None, at: 13 };
    book.edit(other, out).unwrap();
    let compared = book.compare(version, other).unwrap();
    let keys: Vec<String> = compared.changes.iter().map(|e| e.key.clone()).collect();
    assert_eq!(keys.len(), 1, "{keys:?}");
    book.cherry_pick(version, other, &compared.heads, &keys, "Bring".into(), 14).unwrap();
    assert!(!story(&book, version).contains(&s[2]));
    let anchor = book.edition(ed).unwrap().doc.as_book().unwrap().inserts[0].anchor;
    assert!(anchor == s[1] || anchor == s[3], "next to a neighbour");
    assert!(shows(&book, ed, first), "still in the book");
    // A slot an undo takes out of the story: its page goes to a neighbour too.
    let section = book.doc(version).unwrap().doc.sequence.sections[0].id;
    let x = Slot { id: SlotId::new(), kind: SlotKind::photo("p0"), note: String::new() };
    let add = Batch {
        ops: vec![Op::InsertSlots { section, after: Some(s[4]), slots: vec![x.clone()] }],
        label: "Add".into(),
        coalesce: None,
        at: 20,
    };
    book.edit(version, add).unwrap();
    let page = Action::InsertPage {
        near: Near::Slot { slot: x.id },
        place: Place::Before,
        kind: InsertKind::Blank,
        text: String::new(),
    };
    book.act(ed, &[page], "Insert".into(), 21).unwrap();
    let second = book.edition(ed).unwrap().doc.as_book().unwrap().inserts.iter().find(|i| i.anchor == x.id).unwrap().id;
    book.undo(version).unwrap();
    assert!(!story(&book, version).contains(&x.id));
    let moved = book.edition(ed).unwrap().doc.as_book().unwrap().insert(second).unwrap().anchor;
    assert_eq!(moved, s[4], "after the slot before it");
    assert!(shows(&book, ed, second));
}

#[test]
fn pages_stay_in_place_when_a_slot_leaves_by_a_change_brought_from_a_past_state() {
    use c1projects::book::Near;
    use c1projects::edition::{InsertKind, Place};
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 5);
    let s = story(&book, version);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let page = Action::InsertPage {
        near: Near::Slot { slot: s[2] },
        place: Place::After,
        kind: InsertKind::Text,
        text: "A".into(),
    };
    book.act(ed, &[page], "Insert".into(), 11).unwrap();
    let first = book.edition(ed).unwrap().doc.as_book().unwrap().inserts[0].id;
    // Another version took s2 out once, then put it back: that past state, brought here.
    let (_, other) = book.fork(version, None, "B", 12).unwrap();
    let out = Batch { ops: vec![Op::RemoveSlots { ids: vec![s[2]] }], label: "Out".into(), coalesce: None, at: 13 };
    let gone = book.edit(other, out).unwrap().rev;
    book.undo(other).unwrap();
    let then = At { version: other, rev: Some(gone) };
    let compared = book.compare_at(At { version, rev: None }, then).unwrap();
    let keys: Vec<String> = compared.changes.iter().map(|e| e.key.clone()).collect();
    assert_eq!(keys.len(), 1, "{keys:?}");
    book.cherry_pick_at(version, then, &compared.heads, &keys, "Bring".into(), 14).unwrap();
    assert!(!story(&book, version).contains(&s[2]));
    let anchor = book.edition(ed).unwrap().doc.as_book().unwrap().inserts[0].anchor;
    assert!(anchor == s[1] || anchor == s[3], "next to a neighbour");
    assert!(shows(&book, ed, first), "still in the book");
}

#[test]
fn a_book_this_build_cannot_change_keeps_the_storys_blank_pages_and_pauses() {
    use c1projects::PlaceholderKind;
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 4);
    let s = story(&book, version);
    let section = book.doc(version).unwrap().doc.sequence.sections[0].id;
    let pause = Slot {
        id: SlotId::new(),
        kind: SlotKind::Placeholder { kind: PlaceholderKind::Pause, label: String::new() },
        note: String::new(),
    };
    let ops = vec![Op::InsertSlots { section, after: Some(s[1]), slots: vec![pause.clone()] }];
    book.edit(version, Batch { ops, label: "0.12 layout".into(), coalesce: None, at: 3 }).unwrap();
    let good = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let newer = book.create_edition(id, "Wall", None, 11).unwrap().edition;
    let rev = book.edition(good).unwrap().rev;
    // "Wall" holds an op of a newer build, and the layout is not moved yet.
    let op = serde_json::json!({ "parent": 0, "at": 12, "label": "Wall", "ops": [{ "op": "add_hologram" }] });
    {
        let tx = book.db.begin_write().unwrap();
        {
            let e = newer.0.as_u128();
            tx.open_table(EDITION_REVS).unwrap().insert((e, 1), serde_json::to_vec(&op).unwrap().as_slice()).unwrap();
            let mut eds = tx.open_table(EDITIONS).unwrap();
            let mut stored = read_edition(&eds, newer).unwrap();
            stored.head = Head { rev: 1, last: 1, redo: Vec::new() };
            write_edition(&mut eds, newer, &stored).unwrap();
            tx.open_table(crate::projects::META).unwrap().remove(crate::projects::LAYOUT_MOVED).unwrap();
        }
        tx.commit().unwrap();
    }
    drop(book);
    let book = open(&dir);
    assert!(story(&book, version).contains(&pause.id), "the story keeps its pause: a book could not take it");
    assert_eq!(book.edition(good).unwrap().rev, rev, "nor did the other book");
    let tx = book.db.begin_read().unwrap();
    assert!(
        tx.open_table(crate::projects::META).unwrap().get(crate::projects::LAYOUT_MOVED).unwrap().is_none(),
        "tried again next time"
    );
}

#[test]
fn a_story_edit_drops_the_page_layouts_whose_page_holds_no_photo_page_then() {
    use c1projects::edition::PageDefault;
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 8);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let laid = book.book_layout(ed).unwrap();
    assert_eq!(laid.book.default_layout, PageDefault::Whole, "a new book: whole photos");
    let keys: Vec<u32> = laid.book.spreads.iter().flat_map(|s| s.sides.iter().filter_map(|p| p.key)).collect();
    let (first, last) = (keys[0], *keys.last().unwrap());
    let pages = vec![first, last];
    book.act(ed, &[Action::SetLayout { pages, template: Some(Template::Text) }], "Layout".into(), 20).unwrap();
    let own =
        |book: &ProjectBook| book.edition(ed).unwrap().doc.as_book().unwrap().pages.keys().copied().collect::<Vec<_>>();
    // The first page's Text pushes a photo on: the last page is numbered one on.
    let (first, last) = (own(&book)[0], own(&book)[1]);
    assert_eq!((first, own(&book).len()), (1, 2));
    // A note moves no page: the book stays as it is.
    let rev = book.edition(ed).unwrap().rev;
    let slots: Vec<SlotId> = book.doc(version).unwrap().doc.sequence.slots().map(|s| s.id).collect();
    let note = vec![Op::NoteSlot { id: slots[0], note: "dawn".into() }];
    book.edit(version, Batch { ops: note, label: "Note".into(), coalesce: None, at: 30 }).unwrap();
    assert_eq!(book.edition(ed).unwrap().rev, rev);
    // Two photos out of the story: the last page number holds no photo page now, and its
    // layout goes, in a revision of the book's own.
    let out = vec![Op::RemoveSlots { ids: slots[1..3].to_vec() }];
    book.edit(version, Batch { ops: out, label: "Remove".into(), coalesce: None, at: 40 }).unwrap();
    assert_eq!(own(&book), [first], "the first page's kept, the last one's dropped");
    assert_eq!(book.edition(ed).unwrap().rev, rev + 1);
    let laid = book.book_layout(ed).unwrap();
    assert!(laid.book.spreads.iter().all(|s| s.sides.iter().all(|p| p.key != Some(last))));
    // Undone in the story: the page is there again, its layout not (the book's step stays).
    book.undo(version).unwrap();
    assert_eq!(own(&book), [first]);
    book.undo_edition(ed).unwrap();
    assert_eq!(own(&book), [first, last], "the book's own undo brings it back");
}

/// The slots whose own layouts the book keeps, with their templates.
fn slot_layouts(book: &ProjectBook, ed: EditionId) -> Vec<(SlotId, Template)> {
    let view = book.edition(ed).unwrap();
    let mut own: Vec<_> = view.doc.as_book().unwrap().slots.iter().map(|(s, l)| (*s, l.template)).collect();
    own.sort_by_key(|(s, _)| *s);
    own
}

/// The template of the page each photo leads, in the book as laid out now.
fn shown(book: &ProjectBook, ed: EditionId) -> HashMap<SlotId, (Template, bool)> {
    let laid = book.book_layout(ed).unwrap();
    laid.book
        .spreads
        .iter()
        .flat_map(|s| s.sides.iter().enumerate().map(move |(i, p)| (p, s.template[i])))
        .filter(|(p, _)| !p.slots.is_empty())
        .filter_map(|(p, t)| Some((p.lead?, (t, p.own))))
        .collect()
}

#[test]
fn a_pages_own_layout_stays_with_its_photo_as_the_story_changes_and_comes_back_with_an_undo() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 12);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let slots: Vec<SlotId> = book.doc(version).unwrap().doc.sequence.slots().map(|s| s.id).collect();
    // Two layouts, on the pages led by the 2nd photo and the 9th.
    let key_of = |lead: SlotId| {
        let laid = book.book_layout(ed).unwrap();
        laid.book
            .spreads
            .iter()
            .flat_map(|s| s.sides.iter())
            .find(|p| p.lead == Some(lead))
            .and_then(|p| p.key)
            .unwrap()
    };
    for (slot, template) in [(slots[1], Template::TwoWide), (slots[8], Template::Four)] {
        let pages = vec![key_of(slot)];
        book.act(ed, &[Action::SetLayout { pages, template: Some(template) }], "Layout".into(), 20).unwrap();
    }
    let own = slot_layouts(&book, ed);
    assert_eq!(own.len(), 2);
    let changes = |ed: EditionId| book.book_layout(ed).unwrap().changes.len();
    let before = changes(ed);
    assert_eq!(before, 2, "two layouts differ from the story");
    // A blank page comes into the story early: both layouts stay with their photos.
    let section = book.doc(version).unwrap().doc.sequence.sections[0].id;
    let blank = Slot {
        id: SlotId::new(),
        kind: SlotKind::Placeholder { kind: PlaceholderKind::BlankPage, label: String::new() },
        note: String::new(),
    };
    let ops = vec![Op::InsertSlots { section, after: None, slots: vec![blank] }];
    book.edit(version, Batch { ops, label: "Blank".into(), coalesce: None, at: 30 }).unwrap();
    assert_eq!(slot_layouts(&book, ed), own, "none dropped");
    let laid = shown(&book, ed);
    assert_eq!(laid[&slots[1]], (Template::TwoWide, true));
    assert_eq!(laid[&slots[8]], (Template::Four, true));
    // A photo out of the story: the layouts of the others stay, the count of changes too.
    let ops = vec![Op::RemoveSlots { ids: vec![slots[3]] }];
    book.edit(version, Batch { ops, label: "Remove".into(), coalesce: None, at: 40 }).unwrap();
    assert_eq!(slot_layouts(&book, ed), own, "none dropped");
    assert_eq!(changes(ed), before);
    assert_eq!(shown(&book, ed)[&slots[8]], (Template::Four, true));
    // The photo that leads a layout out of the story: the layout is kept, not shown...
    let ops = vec![Op::RemoveSlots { ids: vec![slots[8]] }];
    book.edit(version, Batch { ops, label: "Remove".into(), coalesce: None, at: 50 }).unwrap();
    assert_eq!(slot_layouts(&book, ed), own, "kept, not used");
    assert!(!shown(&book, ed).contains_key(&slots[8]));
    assert_eq!(changes(ed), before - 1, "not listed while its photo is out");
    // ...and the story's undo brings it back.
    book.undo(version).unwrap();
    assert_eq!(shown(&book, ed)[&slots[8]], (Template::Four, true));
    assert_eq!(changes(ed), before);
    book.undo(version).unwrap();
    book.undo(version).unwrap();
    assert_eq!(slot_layouts(&book, ed), own);
    assert_eq!(shown(&book, ed)[&slots[1]], (Template::TwoWide, true));
}

#[test]
fn a_book_with_layouts_by_page_number_gets_them_by_photo_on_the_first_story_edit_that_moves_pages() {
    use c1projects::edition::{EditionOp, PageLayout};
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 12);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let plain = book.create_edition(id, "Plain", None, 11).unwrap().edition;
    let slots: Vec<SlotId> = book.doc(version).unwrap().doc.sequence.slots().map(|s| s.id).collect();
    let key = book
        .book_layout(ed)
        .unwrap()
        .book
        .spreads
        .iter()
        .flat_map(|s| s.sides.iter())
        .find(|p| p.lead == Some(slots[4]))
        .and_then(|p| p.key)
        .unwrap();
    // As an older build kept it: by the number of the page.
    let own = PageLayout { template: Template::Four, text: String::new() };
    let ops = vec![EditionOp::SetPageLayout { page: key, layout: Some(own) }];
    book.edit_edition(ed, Batch { ops, label: "Old".into(), coalesce: None, at: 20 }).unwrap();
    assert!(slot_layouts(&book, ed).is_empty());
    assert_eq!(shown(&book, ed)[&slots[4]], (Template::Four, true));
    let (rev, plain_rev) = (book.edition(ed).unwrap().rev, book.edition(plain).unwrap().rev);
    // A note moves no page: nothing is migrated yet.
    let note = vec![Op::NoteSlot { id: slots[0], note: "dawn".into() }];
    book.edit(version, Batch { ops: note, label: "Note".into(), coalesce: None, at: 25 }).unwrap();
    assert_eq!(book.edition(ed).unwrap().rev, rev);
    // A blank page in front: the layout goes to its photo in a revision of the book's own, and
    // the book with no layouts keeps none.
    let section = book.doc(version).unwrap().doc.sequence.sections[0].id;
    let blank = Slot {
        id: SlotId::new(),
        kind: SlotKind::Placeholder { kind: PlaceholderKind::BlankPage, label: String::new() },
        note: String::new(),
    };
    let ops = vec![Op::InsertSlots { section, after: None, slots: vec![blank] }];
    book.edit(version, Batch { ops, label: "Blank".into(), coalesce: None, at: 30 }).unwrap();
    assert_eq!(slot_layouts(&book, ed), [(slots[4], Template::Four)]);
    assert!(book.edition(ed).unwrap().doc.as_book().unwrap().pages.is_empty());
    assert_eq!(shown(&book, ed)[&slots[4]], (Template::Four, true), "with its photo, a page on");
    assert_eq!(book.edition(ed).unwrap().rev, rev + 1);
    assert_eq!(book.edition(plain).unwrap().rev, plain_rev);
    // The story's undo: the layout stays with the photo.
    book.undo(version).unwrap();
    assert_eq!(shown(&book, ed)[&slots[4]], (Template::Four, true));
    assert_eq!(slot_layouts(&book, ed), [(slots[4], Template::Four)]);
    // The book's own undo of the step: back by number, laid out as it was, migrated again later.
    book.undo_edition(ed).unwrap();
    assert!(slot_layouts(&book, ed).is_empty());
    assert_eq!(shown(&book, ed)[&slots[4]], (Template::Four, true));
}

#[test]
fn a_story_edit_passes_over_books_with_no_page_layouts_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 8);
    let plain = book.create_edition(id, "Plain", None, 10).unwrap().edition;
    let laid = book.create_edition(id, "Laid", None, 11).unwrap().edition;
    let noted = |ed: EditionId| {
        let tx = book.begin_write().unwrap();
        read_edition(&tx.open_table(EDITIONS).unwrap(), ed).unwrap().own_layouts
    };
    assert_eq!((noted(plain), noted(laid)), (Some(false), Some(false)));
    let key = book
        .book_layout(laid)
        .unwrap()
        .book
        .spreads
        .iter()
        .flat_map(|s| s.sides.iter().filter_map(|p| p.key))
        .last()
        .unwrap();
    book.act(laid, &[Action::SetLayout { pages: vec![key], template: Some(Template::Text) }], "Layout".into(), 20)
        .unwrap();
    assert_eq!(noted(laid), Some(true));
    let copy = book.duplicate_edition(laid, "Copy", 21).unwrap().edition;
    assert_eq!(noted(copy), Some(true));
    book.undo_edition(laid).unwrap();
    assert_eq!(noted(laid), Some(false), "undone: none again");
    book.redo_edition(laid).unwrap();
    assert_eq!(noted(laid), Some(true));
    // A head kept before the note: read, as one that may have some.
    {
        let tx = book.begin_write().unwrap();
        {
            let mut eds = tx.open_table(EDITIONS).unwrap();
            let mut stored = read_edition(&eds, copy).unwrap();
            stored.own_layouts = None;
            write_edition(&mut eds, copy, &stored).unwrap();
        }
        tx.commit().unwrap();
    }
    let revs = (book.edition(plain).unwrap().rev, book.edition(laid).unwrap().rev, book.edition(copy).unwrap().rev);
    let slots: Vec<SlotId> = book.doc(version).unwrap().doc.sequence.slots().map(|s| s.id).collect();
    let section = book.doc(version).unwrap().doc.sequence.sections[0].id;
    // A move loses no slot and changes no page count: nothing dropped, nothing kept.
    let ops = vec![Op::MoveSlots { ids: vec![slots[0]], section, after: Some(slots[1]) }];
    book.edit(version, Batch { ops, label: "Move".into(), coalesce: None, at: 30 }).unwrap();
    assert_eq!(
        (book.edition(plain).unwrap().rev, book.edition(laid).unwrap().rev, book.edition(copy).unwrap().rev),
        revs
    );
    // Two photos out: the layouts at the last page go in both books that have them; the
    // plain book keeps no revision.
    let ops = vec![Op::RemoveSlots { ids: slots[2..4].to_vec() }];
    book.edit(version, Batch { ops, label: "Remove".into(), coalesce: None, at: 40 }).unwrap();
    assert_eq!(book.edition(plain).unwrap().rev, revs.0);
    assert_eq!((book.edition(laid).unwrap().rev, book.edition(copy).unwrap().rev), (revs.1 + 1, revs.2 + 1));
    assert_eq!((noted(laid), noted(copy)), (Some(false), Some(false)));
}

/// Every photo 3:2 wide, as the library would say.
fn wide(keys: &[String]) -> anyhow::Result<HashMap<String, (u32, u32)>> {
    Ok(keys.iter().map(|k| (k.clone(), (3000, 2000))).collect())
}

#[test]
fn walls_are_made_hung_changed_undone_and_listed_as_walls() {
    use c1projects::walls::{self, NoWall};
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, version) = project(&book, 12);
    let s = story(&book, version);
    let ed =
        book.create_edition_of(id, "Show", None, EditionKind::Walls, &walls::NewWall::default(), 10).unwrap().edition;
    assert_eq!(book.edition_kind(ed).unwrap(), EditionKind::Walls);
    let listed = book.editions(id, None).unwrap();
    assert_eq!(listed[0].kind, EditionKind::Walls);
    // Two 5 m walls take five 50×70 frames each; the rest have no room.
    let laid = book.edition_layout(ed, &wide).unwrap();
    let hung = laid.walls.as_ref().unwrap();
    assert_eq!(hung.walls.iter().map(|w| w.prints.len()).collect::<Vec<_>>(), [5, 5]);
    assert!(hung.unplaced.iter().all(|u| u.why == NoWall::NoRoom));
    assert!(laid.book.spreads.is_empty());
    // A book's action is refused, and an exhibition's on a book.
    assert!(book.act(ed, &[Action::LeaveOut { slots: vec![s[0]] }], "x".into(), 11).is_err());
    let other = book.create_edition(id, "Print", None, 12).unwrap().edition;
    assert_eq!(book.edition_kind(other).unwrap(), EditionKind::Book);
    let leave = walls::Action::LeaveOut { slots: vec![s[0]] };
    assert!(book.act_walls(other, std::slice::from_ref(&leave), "x".into(), 13, &wide).is_err());
    // A print dragged, then nudged twice: one revision, undone at once.
    let wall = hung.walls[0].id;
    let rev = book.edition(ed).unwrap().rev;
    for (i, x) in [100, 110, 120].into_iter().enumerate() {
        let drag = walls::Action::MovePrint { wall, slot: s[1], offset: [x, 0] };
        book.act_walls(ed, &[drag], "Move print".into(), 20 + i as i64, &wide).unwrap();
    }
    assert_eq!(book.edition(ed).unwrap().rev, rev + 1);
    let laid = book.edition_layout(ed, &wide).unwrap();
    assert_eq!(laid.walls.as_ref().unwrap().walls[0].prints[1].offset, [120, 0]);
    book.undo_edition(ed).unwrap();
    let laid = book.edition_layout(ed, &wide).unwrap();
    assert!(!laid.walls.as_ref().unwrap().walls[0].pinned);
    // A break kept in place when its slot leaves the story.
    book.act_walls(ed, &[walls::Action::BreakAfter { slot: s[2] }], "Break".into(), 30, &wide).unwrap();
    let out =
        Batch { ops: vec![Op::RemoveSlots { ids: vec![s[2]] }], label: "Take out".into(), coalesce: None, at: 40 };
    book.edit(version, out).unwrap();
    let view = book.edition(ed).unwrap();
    let anchor = view.doc.inserts()[0].anchor;
    assert!(anchor == s[1] || anchor == s[3]);
    let laid = book.edition_layout(ed, &wide).unwrap();
    assert_eq!(laid.walls.unwrap().walls[0].prints.len(), 2);
    // Copied as walls; read again from disk, as it was.
    let copy = book.duplicate_edition(ed, "Show 2", 50).unwrap().edition;
    assert_eq!(book.edition_kind(copy).unwrap(), EditionKind::Walls);
    drop(book);
    let book = open(&dir);
    assert_eq!(book.edition(ed).unwrap().doc, view.doc);
}

#[test]
fn a_book_of_typed_captions_never_follows_the_source() {
    use c1projects::edition::CaptionMode;
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, _) = project(&book, 2);
    let ed = book.create_edition(id, "Print", None, 10).unwrap().edition;
    let (_, frame) = first_photo(&book.book_layout(ed).unwrap());
    let (Content::Slot { slot }, Some(key)) = (frame.content, frame.key) else { unreachable!() };
    let text = "Typed here".to_owned();
    let set = EditionOp::SetCaption { slot, text: Some(text.clone()) };
    book.edit_edition(ed, Batch { ops: vec![set], label: "Caption".into(), coalesce: None, at: 20 }).unwrap();
    let written = HashMap::from([(key, text.clone())]);
    let own = |book: &ProjectBook| book.edition(ed).unwrap().doc.captions.get(&slot).cloned();
    // Typed: the caption stays, the source is not shown in the book.
    book.act(ed, &[Action::SetCaptions { mode: CaptionMode::Typed }], "Captions".into(), 30).unwrap();
    assert_eq!(book.follow_captions(&written, 40).unwrap(), 0);
    assert_eq!(own(&book), Some(text));
    // From Capture One: the book follows the source again.
    book.act(ed, &[Action::SetCaptions { mode: CaptionMode::FromC1 }], "Captions".into(), 50).unwrap();
    assert_eq!(book.follow_captions(&written, 60).unwrap(), 1);
    assert_eq!(own(&book), None);
    // The setting is undone and redone like any other change.
    for _ in 0..3 {
        book.undo_edition(ed).unwrap();
    }
    assert_eq!(book.book_layout(ed).unwrap().book.captions, CaptionMode::FromC1);
    book.redo_edition(ed).unwrap();
    assert_eq!(book.book_layout(ed).unwrap().book.captions, CaptionMode::Typed);
}

#[test]
fn a_book_starts_in_the_format_and_binding_asked_for() {
    use c1projects::edition::{Fastening, Format, Margins, NewBook};
    let dir = tempfile::tempdir().unwrap();
    let book = open(&dir);
    let (id, _) = project(&book, 2);
    let margins = Margins { outer: 10.0, inner: 13.0, top: 10.0, bottom: 15.0 };
    let a5 = NewBook {
        format: Format { width: 148.0, height: 210.0, bleed: 3.0, margins },
        fastening: Fastening::Stapled,
        cover: true,
    };
    let ed = book.create_book(id, "Zine", None, &a5, 10).unwrap().edition;
    let laid = book.book_layout(ed).unwrap().book;
    assert_eq!((laid.format, laid.fastening), (a5.format, Some(Fastening::Stapled)));
    // One made without asking says nothing of its binding.
    let plain = book.create_edition(id, "Print", None, 11).unwrap().edition;
    assert_eq!(book.book_layout(plain).unwrap().book.fastening, None);
    assert!(laid.cover.is_some() && book.book_layout(plain).unwrap().book.cover.is_none());
    // Changed, and undone.
    book.act(ed, &[Action::SetFastening { fastening: Fastening::Glued }], "Binding".into(), 20).unwrap();
    assert_eq!(book.book_layout(ed).unwrap().book.fastening, Some(Fastening::Glued));
    book.undo_edition(ed).unwrap();
    assert_eq!(book.book_layout(ed).unwrap().book.fastening, Some(Fastening::Stapled));
    // No book is made of what cannot be one.
    let tiny = NewBook { format: Format { width: 10.0, ..a5.format }, ..a5 };
    assert!(book.create_book(id, "Tiny", None, &tiny, 30).is_err());
    let newer = NewBook { fastening: Fastening::Unknown, ..a5 };
    assert!(book.create_book(id, "Newer", None, &newer, 31).is_err());
    assert_eq!(book.editions(id, None).unwrap().len(), 2);
}
