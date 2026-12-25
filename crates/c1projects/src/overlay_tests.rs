//! Tests of an edition's changes to its story: its order, its slots left out, its pages and
//! breaks, applied to the story or dropped, and the story's blank pages and pauses moved
//! into its books.

use std::collections::{HashMap, HashSet};

use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};

use super::*;
use crate::book::{Action, BookLayout, Near, Pairs, layout, plan};
use crate::edition::{Book, Content, Template, apply};
use crate::testing::{doc_with, random_ops};
use crate::{ChapterStart, FirstPage, PhotoRef, Section, Slot, VersionId};

const LEFT: Pairs = Pairs { chapter_start: ChapterStart::NewSpread, first_page: FirstPage::Left };

/// A story of chapters named as given, each of so many photo slots (keys `c<i>p<j>`).
fn story(chapters: &[(&str, usize)]) -> Doc {
    let mut doc = Doc::default();
    for (c, (title, n)) in chapters.iter().enumerate() {
        let slots = (0..*n)
            .map(|j| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("c{c}p{j}")), note: String::new() })
            .collect();
        doc.sequence.sections.push(Section {
            id: SectionId::new(),
            title: (*title).into(),
            note: String::new(),
            slots,
        });
    }
    doc.pool = doc
        .sequence
        .slots()
        .flat_map(|s| s.kind.keys().map(str::to_owned).collect::<Vec<_>>())
        .map(|key| crate::PoolEntry { photo: PhotoRef { name: key.clone(), key }, note: String::new() })
        .collect();
    doc
}

fn ids(doc: &Doc) -> Vec<SlotId> {
    doc.sequence.slots().map(|s| s.id).collect()
}

fn act(edition: &mut Edition, doc: &Doc, action: Action) -> Vec<EditionOp> {
    let ops = plan(edition, doc, LEFT, std::slice::from_ref(&action)).unwrap();
    apply(edition, &ops).unwrap();
    ops
}

fn book(edition: &Edition) -> &Book {
    edition.as_book().unwrap()
}

/// The slots in the edition's order.
fn order(edition: &Edition, doc: &Doc) -> Vec<SlotId> {
    effective(edition, doc).into_iter().map(|p| p.0).collect()
}

/// The book's pages in order, as letters: `P` a photo page, `T` a title page, `B` a blank
/// page of the book's own, `X` a text page of its own, `a` a page left blank by the layout,
/// `-` an empty page of a template, `c` the inside cover.
fn pages(l: &BookLayout) -> String {
    let mut out = String::new();
    for s in &l.spreads {
        let sides = if s.template[0] == Template::Spread { 1 } else { 2 };
        for (n, p) in s.sides.iter().take(sides).enumerate() {
            out.push(if n == 0 && s.cover {
                'c'
            } else if p.chapter.is_some() {
                'T'
            } else if let Some(i) = p.insert {
                if s.frames.iter().any(|f| f.content == Content::Insert { insert: i }) { 'X' } else { 'B' }
            } else if !p.slots.is_empty() {
                'P'
            } else if p.auto {
                'a'
            } else {
                '-'
            });
        }
        out.push('|');
    }
    out
}

/// Every slot the book does not leave out laid out once, and every page of its own whose
/// anchor the story has laid out once (any other, held by a pinned spread, once at most).
/// A pinned spread may still show a slot gone from the story (marked for review).
fn whole(l: &BookLayout, doc: &Doc, edition: &Edition) {
    let story: HashSet<SlotId> = ids(doc).into_iter().collect();
    let mut laid: Vec<SlotId> =
        l.spreads.iter().flat_map(|s| s.slots.iter().copied()).filter(|s| story.contains(s)).collect();
    let mut live: Vec<SlotId> = ids(doc).into_iter().filter(|s| !edition.left_out.contains(s)).collect();
    laid.sort();
    live.sort();
    assert_eq!(laid, live, "every slot not left out laid out once");
    let mut count: HashMap<InsertId, usize> = HashMap::new();
    for i in l.spreads.iter().flat_map(|s| s.inserts.iter()) {
        *count.entry(*i).or_default() += 1;
    }
    let has: HashSet<SlotId> = ids(doc).into_iter().collect();
    for insert in &book(edition).inserts {
        let n = count.get(&insert.id).copied().unwrap_or(0);
        if insert.kind == InsertKind::Break {
            assert_eq!(n, 0, "a break is no page");
        } else if has.contains(&insert.anchor) {
            assert_eq!(n, 1, "a page of the book's own laid out once");
        } else {
            assert!(n <= 1, "a page laid out once at most");
        }
    }
}

#[test]
fn an_edition_moves_a_slot_next_to_another_and_holds_it_there_through_the_story() {
    let mut doc = story(&[("One", 4), ("Two", 3)]);
    let s = ids(&doc);
    let mut edition = Edition::book(VersionId::new());
    // The last of Two before the first of One: it goes into One there.
    act(&mut edition, &doc, Action::MoveLocal { slots: vec![s[6]], anchor: s[0], place: Place::Before });
    assert_eq!(order(&edition, &doc), [s[6], s[0], s[1], s[2], s[3], s[4], s[5]]);
    assert_eq!(effective(&edition, &doc)[0].1, 0, "in the chapter of its anchor");
    assert_eq!(changes(&edition, &doc, LEFT), [Change::Moved { slot: s[6], anchor: s[0], place: Place::Before }]);
    // The story moves the anchor to Two: the slot goes with it.
    let two = doc.sequence.sections[1].id;
    crate::apply(&mut doc, &[Op::MoveSlots { ids: vec![s[0]], section: two, after: Some(s[5]) }]).unwrap();
    assert_eq!(order(&edition, &doc), [s[1], s[2], s[3], s[4], s[5], s[6], s[0]]);
    // Two moved at once, after a slot: in the order given.
    act(&mut edition, &doc, Action::MoveLocal { slots: vec![s[3], s[1]], anchor: s[4], place: Place::After });
    assert_eq!(order(&edition, &doc), [s[2], s[4], s[3], s[1], s[5], s[6], s[0]]);
    // The anchor gone from the story: the move is passed over, and back with it.
    let before = doc.clone();
    crate::apply(&mut doc, &[Op::RemoveSlots { ids: vec![s[0]] }]).unwrap();
    assert!(order(&edition, &doc).contains(&s[6]));
    assert!(!changes(&edition, &doc, LEFT).iter().any(|c| matches!(c, Change::Moved { slot, .. } if *slot == s[6])));
    assert_eq!(order(&edition, &before), [s[2], s[4], s[3], s[1], s[5], s[6], s[0]]);
    // Not next to itself, nor of slots the story lacks.
    assert!(
        plan(&edition, &doc, LEFT, &[Action::MoveLocal { slots: vec![s[1]], anchor: s[1], place: Place::After }])
            .is_err()
    );
    assert!(
        plan(&edition, &doc, LEFT, &[Action::MoveLocal { slots: vec![s[0]], anchor: s[1], place: Place::After }])
            .is_err()
    );
}

#[test]
fn a_move_the_story_catches_up_with_is_no_change() {
    let doc = story(&[("", 5)]);
    let s = ids(&doc);
    let mut edition = Edition::book(VersionId::new());
    act(&mut edition, &doc, Action::MoveLocal { slots: vec![s[4]], anchor: s[0], place: Place::After });
    assert_eq!(changes(&edition, &doc, LEFT).len(), 1);
    // Put back where the story has it: the move is dropped with it.
    let ops = act(&mut edition, &doc, Action::MoveLocal { slots: vec![s[4]], anchor: s[3], place: Place::After });
    assert!(ops.contains(&EditionOp::FollowOrder { slot: s[4] }), "{ops:?}");
    assert!(edition.moves.is_empty() && changes(&edition, &doc, LEFT).is_empty());
}

#[test]
fn a_change_goes_to_the_story_or_is_dropped() {
    let doc = story(&[("One", 4), ("Two", 3)]);
    let s = ids(&doc);
    let mut edition = Edition::book(VersionId::new());
    act(&mut edition, &doc, Action::MoveLocal { slots: vec![s[5]], anchor: s[1], place: Place::Before });
    act(&mut edition, &doc, Action::LeaveOut { slots: vec![s[2]] });
    let seen = order(&edition, &doc);
    let moved = Change::Moved { slot: s[5], anchor: s[1], place: Place::Before };
    let out = Change::LeftOut { slot: s[2] };
    assert_eq!(changes(&edition, &doc, LEFT), [moved.clone(), out.clone()]);
    // The order to the story: the story has it so, the edition no longer differs.
    let (story_ops, edition_ops) = apply_to_story(&edition, &doc, &moved).unwrap();
    let mut applied = doc.clone();
    crate::apply(&mut applied, &story_ops).unwrap();
    let mut followed = edition.clone();
    apply(&mut followed, &edition_ops).unwrap();
    assert_eq!(ids(&applied), seen, "the story in the edition's order");
    assert_eq!(order(&followed, &applied), seen);
    assert_eq!(changes(&followed, &applied, LEFT), std::slice::from_ref(&out));
    // A slot left out, to the story: gone from it, and from the edition's changes.
    let (story_ops, edition_ops) = apply_to_story(&followed, &applied, &out).unwrap();
    assert_eq!(story_ops, [Op::RemoveSlots { ids: vec![s[2]] }]);
    crate::apply(&mut applied, &story_ops).unwrap();
    apply(&mut followed, &edition_ops).unwrap();
    assert!(changes(&followed, &applied, LEFT).is_empty() && followed.left_out.is_empty());
    // Dropped instead: the edition follows the story.
    let mut dropped = edition.clone();
    act(&mut dropped, &doc, Action::FollowStory { change: moved });
    act(&mut dropped, &doc, Action::FollowStory { change: out });
    assert_eq!(order(&dropped, &doc), ids(&doc));
    assert!(changes(&dropped, &doc, LEFT).is_empty());
    let l = layout(&dropped, &doc, LEFT);
    assert_eq!(l, layout(&Edition::book(VersionId::new()), &doc, LEFT), "as a book with no changes");
    // A page is the book's alone.
    let page = act(
        &mut dropped,
        &doc,
        Action::InsertPage {
            near: Near::Slot { slot: s[0] },
            place: Place::After,
            kind: InsertKind::Blank,
            text: String::new(),
        },
    );
    let EditionOp::Insert { insert, .. } = &page[0] else { panic!("{page:?}") };
    let change = changes(&dropped, &doc, LEFT).remove(0);
    assert!(!change.applies());
    assert!(apply_to_story(&dropped, &doc, &change).is_err());
    act(&mut dropped, &doc, Action::FollowStory { change });
    assert!(book(&dropped).insert(insert.id).is_none());
}

#[test]
fn a_slot_left_out_leaves_the_book_and_comes_back() {
    let doc = story(&[("One", 5)]);
    let s = ids(&doc);
    let mut edition = Edition::book(VersionId::new());
    act(&mut edition, &doc, Action::LeaveOut { slots: vec![s[1], s[3]] });
    let l = layout(&edition, &doc, LEFT);
    whole(&l, &doc, &edition);
    assert!(
        !l.spreads
            .iter()
            .any(|sp| sp.slots.contains(&s[1]) || sp.frames.iter().any(|f| f.key.as_deref() == Some("c0p1")))
    );
    assert!(plan(&edition, &doc, LEFT, &[Action::LeaveOut { slots: vec![s[1]] }]).is_err(), "twice");
    act(&mut edition, &doc, Action::BringBack { slots: vec![s[1], s[3]] });
    assert_eq!(layout(&edition, &doc, LEFT), layout(&Edition::book(VersionId::new()), &doc, LEFT));
    assert!(plan(&edition, &doc, LEFT, &[Action::BringBack { slots: vec![s[1]] }]).is_err(), "not left out");
}

#[test]
fn pages_and_breaks_of_the_books_own_go_where_they_are_put() {
    let doc = story(&[("One", 3), ("Two", 2)]);
    let s = ids(&doc);
    let two = doc.sequence.sections[1].id;
    let mut edition = Edition::book(VersionId::new());
    act(&mut edition, &doc, Action::SetChapterStart { start: crate::edition::ChapterOpening::TitlePage });
    let plain = pages(&layout(&edition, &doc, LEFT));
    // A blank page after the first photo; a text page before Two's title, another after it.
    act(
        &mut edition,
        &doc,
        Action::InsertPage {
            near: Near::Slot { slot: s[0] },
            place: Place::After,
            kind: InsertKind::Blank,
            text: String::new(),
        },
    );
    act(
        &mut edition,
        &doc,
        Action::InsertPage {
            near: Near::Chapter { section: two },
            place: Place::Before,
            kind: InsertKind::Text,
            text: "Interlude".into(),
        },
    );
    act(
        &mut edition,
        &doc,
        Action::InsertPage {
            near: Near::Chapter { section: two },
            place: Place::After,
            kind: InsertKind::Text,
            text: "Epigraph".into(),
        },
    );
    let l = layout(&edition, &doc, LEFT);
    whole(&l, &doc, &edition);
    let text = |id: InsertId| book(&edition).insert(id).unwrap().text.clone();
    let mine: Vec<String> = l.spreads.iter().flat_map(|sp| sp.inserts.iter().map(|i| text(*i))).collect();
    assert_eq!(mine, ["", "Interlude", "Epigraph"]);
    let seq = pages(&l);
    let compact: String = seq.chars().filter(|c| *c != '|').collect();
    assert!(compact.contains("XTX"), "{plain} → {seq}");
    // A blank page next to another of its own: right after it.
    let blank = book(&edition).inserts[0].id;
    act(
        &mut edition,
        &doc,
        Action::InsertPage {
            near: Near::Insert { insert: blank },
            place: Place::After,
            kind: InsertKind::Text,
            text: "After the blank".into(),
        },
    );
    assert_eq!(book(&edition).inserts[1].text, "After the blank");
    // A break: the next page starts on a new spread.
    let before_break = layout(&edition, &doc, LEFT);
    act(&mut edition, &doc, Action::BreakAfter { near: Near::Slot { slot: s[1] } });
    let broken = layout(&edition, &doc, LEFT);
    whole(&broken, &doc, &edition);
    let at = broken.spreads.iter().position(|sp| sp.slots.contains(&s[2])).unwrap();
    assert!(!broken.spreads[at].slots.contains(&s[1]), "after the break, a new spread");
    let brk = book(&edition).inserts.iter().find(|i| i.kind == InsertKind::Break).unwrap().id;
    assert!(broken.spreads.iter().any(|sp| sp.sides.iter().any(|p| p.breaks.contains(&brk))), "shown where it is");
    // Removed: as before. A page is not removed as a break, nor a break as a page.
    assert!(plan(&edition, &doc, LEFT, &[Action::DeletePage { insert: brk }]).is_err());
    assert!(plan(&edition, &doc, LEFT, &[Action::RemoveBreak { insert: blank }]).is_err());
    act(&mut edition, &doc, Action::RemoveBreak { insert: brk });
    assert_eq!(layout(&edition, &doc, LEFT), before_break);
    // Words typed on a text page of its own; not on a blank one.
    let epigraph = book(&edition).inserts.iter().find(|i| i.text == "Epigraph").unwrap().id;
    act(&mut edition, &doc, Action::SetPageText { insert: epigraph, text: "Epigraph, longer".into() });
    assert!(plan(&edition, &doc, LEFT, &[Action::SetPageText { insert: blank, text: "x".into() }]).is_err());
    // Deleted, each: as at first.
    for id in book(&edition).inserts.iter().map(|i| i.id).collect::<Vec<_>>() {
        act(&mut edition, &doc, Action::DeletePage { insert: id });
    }
    assert_eq!(pages(&layout(&edition, &doc, LEFT)), plain);
}

#[test]
fn a_page_on_a_pinned_spread_stays_on_it_and_deleted_lets_it_go() {
    let doc = story(&[("", 6)]);
    let s = ids(&doc);
    let mut edition = Edition::book(VersionId::new());
    act(
        &mut edition,
        &doc,
        Action::InsertPage {
            near: Near::Slot { slot: s[0] },
            place: Place::After,
            kind: InsertKind::Text,
            text: "Words".into(),
        },
    );
    let id = book(&edition).inserts[0].id;
    let l = layout(&edition, &doc, LEFT);
    let on = l.spreads.iter().find(|sp| sp.inserts.contains(&id)).unwrap().clone();
    let frame = on.frames.iter().find(|f| f.content == Content::Insert { insert: id }).unwrap();
    act(&mut edition, &doc, Action::MoveFrame { spread: on.id, frame: frame.id, rect: frame.rect });
    let pinned = layout(&edition, &doc, LEFT);
    assert!(pinned.spreads.iter().find(|sp| sp.id == on.id).unwrap().pinned);
    whole(&pinned, &doc, &edition);
    // Another template on its page: the text page keeps its words in the new text frame.
    let side = if frame.rect.side() == 0 { crate::book::Side::Left } else { crate::book::Side::Right };
    act(&mut edition, &doc, Action::SetTemplate { spread: on.id, side, template: Template::Text });
    whole(&layout(&edition, &doc, LEFT), &doc, &edition);
    let ops = act(&mut edition, &doc, Action::DeletePage { insert: id });
    assert!(matches!(ops[0], EditionOp::ResetSpread { spread } if spread == on.id), "{ops:?}");
    assert!(book(&edition).spreads.is_empty() && book(&edition).inserts.is_empty());
}

#[test]
fn pages_whose_slot_leaves_the_story_go_to_its_neighbour() {
    let mut doc = story(&[("One", 4), ("Two", 2)]);
    let s = ids(&doc);
    let mut edition = Edition::book(VersionId::new());
    for (slot, place) in [(s[1], Place::After), (s[1], Place::Before), (s[4], Place::Before)] {
        act(
            &mut edition,
            &doc,
            Action::InsertPage { near: Near::Slot { slot }, place, kind: InsertKind::Blank, text: String::new() },
        );
    }
    act(&mut edition, &doc, Action::BreakAfter { near: Near::Slot { slot: s[1] } });
    let before = doc.clone();
    crate::apply(&mut doc, &[Op::RemoveSlots { ids: vec![s[1], s[4]] }]).unwrap();
    let ops = reanchor(&edition, &before, &doc);
    assert_eq!(ops.len(), 4);
    apply(&mut edition, &ops).unwrap();
    let anchors: Vec<(SlotId, Place)> = book(&edition).inserts.iter().map(|i| (i.anchor, i.place)).collect();
    // After s1: after s0; before s1: before s2; before s4 (first of Two): before s5.
    assert!(anchors.contains(&(s[0], Place::After)) && anchors.contains(&(s[2], Place::Before)));
    assert!(anchors.contains(&(s[5], Place::Before)));
    whole(&layout(&edition, &doc, LEFT), &doc, &edition);
    assert_eq!(changes(&edition, &doc, LEFT).len(), 4, "every page still shown as the book's own");
    assert!(reanchor(&edition, &doc, &doc).is_empty(), "nothing lost, nothing to do");
}

/// A story with blank pages and pauses in it, as 0.12 wrote them.
fn legacy_story() -> Doc {
    let mut doc = story(&[("One", 5), ("Two", 4), ("", 3)]);
    let place = |kind| Slot {
        id: SlotId::new(),
        kind: SlotKind::Placeholder { kind, label: "verso".into() },
        note: String::new(),
    };
    let sections = &mut doc.sequence.sections;
    sections[0].slots.insert(1, place(PlaceholderKind::BlankPage));
    sections[0].slots.insert(4, place(PlaceholderKind::Pause));
    sections[1].slots.insert(0, place(PlaceholderKind::BlankPage));
    sections[1].slots.push(place(PlaceholderKind::BlankPage));
    sections[2].slots.insert(2, place(PlaceholderKind::Pause));
    sections[2].slots.insert(2, place(PlaceholderKind::BlankPage));
    doc
}

#[test]
fn blank_pages_and_pauses_of_the_story_move_into_its_books_where_they_were() {
    let old = legacy_story();
    let gone = legacy_layout(&old);
    assert_eq!(gone.len(), 6);
    for pairs in [
        LEFT,
        Pairs { chapter_start: ChapterStart::Continuous, first_page: FirstPage::Right },
        Pairs { chapter_start: ChapterStart::NewSpread, first_page: FirstPage::Right },
    ] {
        let edition = Edition::book(VersionId::new());
        let was = layout(&edition, &old, pairs);
        let ops = layout_moved(&edition, &old).unwrap();
        let mut moved = edition.clone();
        apply(&mut moved, &ops).unwrap();
        let mut story = old.clone();
        crate::apply(&mut story, &[Op::RemoveSlots { ids: gone.clone() }]).unwrap();
        assert!(legacy_layout(&story).is_empty());
        let now = layout(&moved, &story, pairs);
        whole(&now, &story, &moved);
        assert_eq!(
            now.spreads.iter().map(|s| s.template).collect::<Vec<_>>(),
            was.spreads.iter().map(|s| s.template).collect::<Vec<_>>(),
            "{pairs:?}: the same pages: {} → {}",
            pages(&was),
            pages(&now)
        );
        // Each a page of the book's own, its label kept; each pause a break and a spread.
        let kinds: Vec<InsertKind> = book(&moved).inserts.iter().map(|i| i.kind).collect();
        assert_eq!(kinds.iter().filter(|k| **k == InsertKind::Break).count(), 2);
        assert_eq!(kinds.iter().filter(|k| **k == InsertKind::Blank).count(), 4 + 2 * 2);
        assert!(book(&moved).inserts.iter().any(|i| i.text == "verso"));
        // The edition reads back as written.
        let back: Edition = serde_json::from_str(&serde_json::to_string(&moved).unwrap()).unwrap();
        assert_eq!(back, moved);
    }
}

#[test]
fn a_pinned_spread_that_held_a_blank_page_holds_its_page_instead() {
    let old = legacy_story();
    let mut edition = Edition::book(VersionId::new());
    let was = layout(&edition, &old, LEFT);
    let blank = legacy_layout(&old)[0];
    let s = was.spreads.iter().find(|s| s.slots.contains(&blank)).unwrap().clone();
    let f = s.frames.iter().find(|f| matches!(f.content, Content::Slot { .. })).unwrap();
    act(&mut edition, &old, Action::MoveFrame { spread: s.id, frame: f.id, rect: f.rect });
    let pinned = layout(&edition, &old, LEFT);
    let ops = layout_moved(&edition, &old).unwrap();
    apply(&mut edition, &ops).unwrap();
    let mut story = old.clone();
    crate::apply(&mut story, &[Op::RemoveSlots { ids: legacy_layout(&old) }]).unwrap();
    let now = layout(&edition, &story, LEFT);
    let kept = now.spreads.iter().find(|x| x.id == s.id).unwrap();
    assert!(kept.pinned && kept.review.is_empty(), "nothing to review: {:?}", kept.review);
    assert!(!kept.inserts.is_empty() && !kept.slots.contains(&blank));
    assert_eq!(
        now.spreads.iter().map(|s| s.template).collect::<Vec<_>>(),
        pinned.spreads.iter().map(|s| s.template).collect::<Vec<_>>()
    );
    whole(&now, &story, &edition);
}

#[test]
fn a_document_of_0_12_with_blank_pages_and_pauses_reads_and_its_ops_still_apply() {
    let json = r#"{"schema":1,"pool":[{"photo":{"key":"a"}}],"sequence":{"sections":[{"id":"0c9e2b1a-1111-4a43-9a0c-7d1b2a3c4d5e","slots":[
        {"id":"5b0e1f1e-8d6c-4a43-9a0c-7d1b2a3c4d5e","kind":{"type":"photo","stack":["a"],"chosen":"a"}},
        {"id":"6b0e1f1e-8d6c-4a43-9a0c-7d1b2a3c4d5e","kind":{"type":"placeholder","kind":"blank_page","label":"verso"}},
        {"id":"7b0e1f1e-8d6c-4a43-9a0c-7d1b2a3c4d5e","kind":{"type":"placeholder","kind":"pause"}}]}]}}"#;
    let doc: Doc = serde_json::from_str(json).unwrap();
    assert!(doc.unreadable().is_none());
    assert_eq!(legacy_layout(&doc).len(), 2);
    let op: Op = serde_json::from_str(
        r#"{"op":"set_kind","id":"5b0e1f1e-8d6c-4a43-9a0c-7d1b2a3c4d5e","kind":{"type":"placeholder","kind":"pause"}}"#,
    )
    .unwrap();
    assert!(op.is_known(), "a history of 0.12 replays");
    let ops = layout_moved(&Edition::book(VersionId::new()), &doc).unwrap();
    assert_eq!(ops.len(), 5, "taken over, a blank page, a break and a blank spread");
    let back: Vec<EditionOp> = serde_json::from_str(&serde_json::to_string(&ops).unwrap()).unwrap();
    assert_eq!(back, ops);
}

#[test]
fn every_new_op_reads_back_and_one_of_a_newer_build_does_not_apply() {
    let (slot, insert) = (SlotId::new(), InsertId::new());
    let ops = vec![
        EditionOp::LeaveOut { slots: vec![slot] },
        EditionOp::BringBack { slots: vec![slot] },
        EditionOp::MoveLocal { slot, anchor: SlotId::new(), place: Place::Before },
        EditionOp::FollowOrder { slot },
        EditionOp::Insert {
            insert: Insert { id: insert, kind: InsertKind::Text, anchor: slot, place: Place::After, text: "w".into() },
            before: None,
        },
        EditionOp::SetInsertText { insert, text: "x".into() },
        EditionOp::Reanchor { insert, anchor: SlotId::new(), place: Place::Before, before: None },
        EditionOp::RemoveInsert { insert },
        EditionOp::SetChapterStart { start: crate::edition::ChapterOpening::TitlePage },
        EditionOp::SetFirstPage { page: FirstPage::Left },
        EditionOp::SetFastening { fastening: crate::edition::Fastening::Stapled },
        EditionOp::SetCover { cover: Some(Box::default()) },
    ];
    let back: Vec<EditionOp> = serde_json::from_str(&serde_json::to_string(&ops).unwrap()).unwrap();
    assert_eq!(back, ops);
    let mut e = Edition::book(VersionId::new());
    apply(&mut e, &ops).unwrap();
    assert!(e.left_out.is_empty() && e.moves.is_empty() && book(&e).inserts.is_empty());
    let newer: EditionOp = serde_json::from_str(
        r#"{"op":"insert","insert":{"id":"5b0e1f1e-8d6c-4a43-9a0c-7d1b2a3c4d5e","kind":"fold_out"},"before":null}"#,
    )
    .unwrap();
    assert!(!newer.is_known());
    assert!(apply(&mut e, &[newer]).is_err());
}

/// A random change of the edition's own, as the window makes it; none when it has
/// nothing to act on.
fn random_action(rng: &mut SmallRng, edition: &Edition, doc: &Doc) -> Option<Action> {
    let all = ids(doc);
    let slot = |rng: &mut SmallRng| (!all.is_empty()).then(|| all[rng.random_range(0..all.len())]);
    let place = |rng: &mut SmallRng| if rng.random_bool(0.5) { Place::Before } else { Place::After };
    Some(match rng.random_range(0..9) {
        0 => Action::LeaveOut { slots: vec![slot(rng)?] },
        1 => Action::BringBack { slots: edition.left_out.iter().copied().take(2).collect() },
        2 | 3 => {
            let mut slots = vec![slot(rng)?];
            if rng.random_bool(0.3) {
                slots.push(slot(rng)?);
            }
            Action::MoveLocal { slots, anchor: slot(rng)?, place: place(rng) }
        }
        4 => {
            let kind = if rng.random_bool(0.5) { InsertKind::Blank } else { InsertKind::Text };
            let near = match book(edition).inserts.first() {
                Some(i) if rng.random_bool(0.3) => Near::Insert { insert: i.id },
                _ if rng.random_bool(0.2) && !doc.sequence.sections.is_empty() => {
                    let s = &doc.sequence.sections[rng.random_range(0..doc.sequence.sections.len())];
                    Near::Chapter { section: s.id }
                }
                _ => Near::Slot { slot: slot(rng)? },
            };
            Action::InsertPage { near, place: place(rng), kind, text: "w".into() }
        }
        5 => Action::BreakAfter { near: Near::Slot { slot: slot(rng)? } },
        6 => {
            let inserts = &book(edition).inserts;
            let i = inserts.get(rng.random_range(0..inserts.len().max(1)))?;
            if i.kind == InsertKind::Break {
                Action::RemoveBreak { insert: i.id }
            } else {
                Action::DeletePage { insert: i.id }
            }
        }
        7 => {
            let list = changes(edition, doc, LEFT);
            let change = list.get(rng.random_range(0..list.len().max(1)))?.clone();
            Action::FollowStory { change }
        }
        _ => {
            let l = layout(edition, doc, LEFT);
            let s = l.spreads.get(rng.random_range(0..l.spreads.len().max(1)))?;
            let t = [Template::Four, Template::Margin, Template::Text, Template::Blank][rng.random_range(0..4)];
            Action::SetTemplate { spread: s.id, side: crate::book::Side::Right, template: t }
        }
    })
}

#[test]
fn five_thousand_random_story_edits_never_lose_or_repeat_a_slot_or_page_of_an_edition() {
    let mut rng = SmallRng::seed_from_u64(84);
    let mut doc = doc_with(&mut rng, 40, 4);
    for section in doc.sequence.sections.iter_mut().step_by(2) {
        section.title = "Chapter".into();
    }
    let mut edition = Edition::book(VersionId::new());
    let mut acted = 0;
    for round in 0..5000 {
        // The story changes; the pages of slots it lost go to their neighbours.
        let before = doc.clone();
        let ops = random_ops(&mut rng, &doc);
        crate::apply(&mut doc, &ops).unwrap();
        let moved = reanchor(&edition, &before, &doc);
        apply(&mut edition, &moved).unwrap();
        if !ids(&doc).is_empty() {
            let has: HashSet<SlotId> = ids(&doc).into_iter().collect();
            let lost = book(&edition).inserts.iter().filter(|i| !has.contains(&i.anchor)).count();
            let had: HashSet<SlotId> = ids(&before).into_iter().collect();
            let lost_before = book(&edition).inserts.iter().filter(|i| !had.contains(&i.anchor)).count();
            assert!(lost <= lost_before || before.sequence.slots().next().is_none(), "round {round}: a page lost");
        }
        // The edition changes, now and then.
        if round % 3 == 0
            && let Some(action) = random_action(&mut rng, &edition, &doc)
            && let Ok(ops) = plan(&edition, &doc, LEFT, &[action])
        {
            apply(&mut edition, &ops).unwrap();
            acted += 1;
        }
        // The edition's order holds every slot of the story once.
        let mut eff = order(&edition, &doc);
        let mut all = ids(&doc);
        eff.sort();
        all.sort();
        assert_eq!(eff, all, "round {round}");
        if round % 10 == 0 {
            whole(&layout(&edition, &doc, LEFT), &doc, &edition);
        }
    }
    assert!(acted > 1000, "{acted}");
    assert!(!edition.moves.is_empty() || !edition.left_out.is_empty() || !book(&edition).inserts.is_empty());
}

#[test]
fn applying_a_move_another_depends_on_keeps_the_books_order() {
    // The review's case: story [A B C D]; the book moves B after D, then C after B.
    let doc = story(&[("One", 4)]);
    let s = ids(&doc);
    let (a, b, c, d) = (s[0], s[1], s[2], s[3]);
    let mut edition = Edition::book(VersionId::new());
    act(&mut edition, &doc, Action::MoveLocal { slots: vec![b], anchor: d, place: Place::After });
    act(&mut edition, &doc, Action::MoveLocal { slots: vec![c], anchor: b, place: Place::After });
    assert_eq!(order(&edition, &doc), [a, d, b, c]);
    for change in changes(&edition, &doc, LEFT).into_iter().filter(Change::applies) {
        let (story_ops, edition_ops) = apply_to_story(&edition, &doc, &change).unwrap();
        let mut applied = doc.clone();
        crate::apply(&mut applied, &story_ops).unwrap();
        let mut followed = edition.clone();
        apply(&mut followed, &edition_ops).unwrap();
        assert_eq!(order(&followed, &applied), [a, d, b, c], "{change:?}: the book as it was");
    }
}

#[test]
fn applying_changes_to_the_story_never_changes_the_books_order() {
    let mut rng = SmallRng::seed_from_u64(7);
    let (mut applied_some, mut refused) = (0, 0);
    for round in 0..400 {
        let doc = doc_with(&mut rng, 12, 3);
        let mut edition = Edition::book(VersionId::new());
        for _ in 0..rng.random_range(1..8) {
            let all = ids(&doc);
            if all.len() < 2 {
                break;
            }
            let pick = |rng: &mut SmallRng| all[rng.random_range(0..all.len())];
            let action = if rng.random_bool(0.2) {
                Action::LeaveOut { slots: vec![pick(&mut rng)] }
            } else {
                let place = if rng.random_bool(0.5) { Place::Before } else { Place::After };
                Action::MoveLocal { slots: vec![pick(&mut rng)], anchor: pick(&mut rng), place }
            };
            if let Ok(ops) = plan(&edition, &doc, LEFT, &[action]) {
                apply(&mut edition, &ops).unwrap();
            }
        }
        let seen = order(&edition, &doc);
        for change in changes(&edition, &doc, LEFT).into_iter().filter(Change::applies) {
            let Ok((story_ops, edition_ops)) = apply_to_story(&edition, &doc, &change) else {
                refused += 1;
                continue;
            };
            applied_some += 1;
            let mut applied = doc.clone();
            crate::apply(&mut applied, &story_ops).unwrap();
            let mut followed = edition.clone();
            apply(&mut followed, &edition_ops).unwrap();
            let gone = match change {
                Change::LeftOut { slot } => Some(slot),
                _ => None,
            };
            let want: Vec<SlotId> = seen.iter().copied().filter(|x| Some(*x) != gone).collect();
            assert_eq!(order(&followed, &applied), want, "round {round}, {change:?}");
            assert!(
                !changes(&followed, &applied, LEFT).contains(&change),
                "round {round}: {change:?} is the story's now"
            );
        }
    }
    // Refused: a move whose anchor the book moves too (the story cannot take it alone).
    assert!(applied_some > 300 && refused * 5 < applied_some, "{applied_some} applied, {refused} refused");
}

#[test]
fn pages_of_a_slot_the_book_moved_stay_where_the_book_had_them() {
    // The book moves X (end of One) to the end of Two, with a text page after it; the
    // story then loses X: the page stays at the end of Two.
    let mut doc = story(&[("One", 3), ("Two", 3)]);
    let s = ids(&doc);
    let x = s[1];
    let mut edition = Edition::book(VersionId::new());
    act(&mut edition, &doc, Action::MoveLocal { slots: vec![x], anchor: s[5], place: Place::After });
    let page = Action::InsertPage {
        near: Near::Slot { slot: x },
        place: Place::After,
        kind: InsertKind::Text,
        text: "End".into(),
    };
    act(&mut edition, &doc, page);
    let before = doc.clone();
    crate::apply(&mut doc, &[Op::RemoveSlots { ids: vec![x] }]).unwrap();
    let ops = reanchor(&edition, &before, &doc);
    apply(&mut edition, &ops).unwrap();
    let insert = &book(&edition).inserts[0];
    assert_eq!((insert.anchor, insert.place), (s[5], Place::After), "after the last of Two, where the book had it");
}

#[test]
fn a_book_that_took_the_blank_pages_over_never_shows_them_twice() {
    let old = legacy_story();
    let mut edition = Edition::book(VersionId::new());
    let ops = layout_moved(&edition, &old).unwrap();
    apply(&mut edition, &ops).unwrap();
    assert!(book(&edition).layout_taken);
    let mut story = old.clone();
    crate::apply(&mut story, &[Op::RemoveSlots { ids: legacy_layout(&old) }]).unwrap();
    let now = layout(&edition, &story, LEFT);
    // An undo in the version brings them back to the story: the book is as it was.
    let undone = layout(&edition, &old, LEFT);
    assert_eq!(pages(&undone), pages(&now));
    assert_eq!(
        undone.spreads.iter().map(|s| (s.template, s.slots.clone())).collect::<Vec<_>>(),
        now.spreads.iter().map(|s| (s.template, s.slots.clone())).collect::<Vec<_>>()
    );
    assert_eq!(order(&edition, &old), ids(&story));
    // A book that did not take them over lays them out.
    assert_ne!(
        pages(&layout(&Edition::book(VersionId::new()), &old, LEFT)),
        pages(&layout(&Edition::book(VersionId::new()), &story, LEFT))
    );
}

#[test]
fn a_story_of_nothing_but_blank_pages_keeps_them() {
    let mut doc = legacy_story();
    for section in &mut doc.sequence.sections {
        section.slots.retain(|s| legacy(&s.kind));
    }
    assert!(layout_moved(&Edition::book(VersionId::new()), &doc).is_none(), "nothing to anchor to: not moved");
}

#[test]
fn a_pinned_spread_laid_after_a_pause_follows_the_slot_before_it() {
    let old = legacy_story();
    let mut edition = Edition::book(VersionId::new());
    let pause = old.sequence.sections[0].slots[4].id;
    let previous = old.sequence.sections[0].slots[3].id;
    assert!(matches!(
        old.sequence.sections[0].slots[4].kind,
        SlotKind::Placeholder { kind: PlaceholderKind::Pause, .. }
    ));
    // A spread of text alone, pinned after the pause.
    let spread = Spread {
        id: crate::edition::SpreadId::new(),
        template: [Template::Text, Template::Text],
        review: false,
        after: Some(pause),
        slots: Vec::new(),
        frames: Vec::new(),
        opens: None,
        inserts: Vec::new(),
    };
    apply(&mut edition, &[EditionOp::PinSpread { spread: spread.clone() }]).unwrap();
    let ops = layout_moved(&edition, &old).unwrap();
    apply(&mut edition, &ops).unwrap();
    let kept = book(&edition).spreads.iter().find(|s| s.id == spread.id).unwrap();
    assert_eq!(kept.after, Some(previous), "after the photo before the pause");
    let mut story = old.clone();
    crate::apply(&mut story, &[Op::RemoveSlots { ids: legacy_layout(&old) }]).unwrap();
    let laid = layout(&edition, &story, LEFT);
    let at = laid.spreads.iter().position(|s| s.id == spread.id).unwrap();
    assert!(laid.spreads[at].review.is_empty(), "nothing missing: {:?}", laid.spreads[at].review);
    assert!(at + 1 < laid.spreads.len(), "not sent to the end of the book");
}
