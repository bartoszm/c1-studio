//! Tests of editions kept in the project book.

use c1projects::book::{LaidFrame, Side};
use c1projects::crop::Crop;
use c1projects::edition::{Content, Format, Rect, SpreadId, Template};
use c1projects::{FirstPage, Op, PhotoRef, Slot, SlotId, SlotKind};

use super::*;
use crate::db::OpenControl;
use crate::projects::ProjectUpdate;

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
    let listed = book.editions(id).unwrap();
    assert_eq!(listed.iter().map(|e| e.meta.name.as_str()).collect::<Vec<_>>(), ["Print", "Proof copy"]);
    book.delete_edition(other.edition, 13).unwrap();
    assert_eq!(book.editions(id).unwrap().len(), 1);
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
    let newer = serde_json::json!({ "parent": 0, "at": 11, "label": "Wall", "ops": [{ "op": "hang_on_wall" }] });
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
    let listed = book.editions(id).unwrap();
    assert_eq!(listed.iter().map(|e| e.id).collect::<Vec<_>>(), [good]);
}
