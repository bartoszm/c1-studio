//! Tests of page layouts: a book's default layout, a page's own layout, several pages at
//! once, and books from before page layouts laid out as they were.

use std::collections::HashMap;

use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};
use uuid::Uuid;

use super::*;
use crate::edition::{Layout, apply};
use crate::{Section, VersionId};

/// A book as made before page layouts: laid out on the rhythm of templates.
fn legacy() -> Edition {
    Edition { version: VersionId::new(), layout: Layout::Book(Book::default()), ..Edition::default() }
}

/// A random story (seeded: the same seed, the same ids): chapters, some untitled, of
/// photos with now and then a text, a missing photo, and (`old`) a blank page or a pause.
fn random_story(rng: &mut SmallRng, seed: u64, old: bool) -> Doc {
    let mut doc = Doc::default();
    let mut n = 0u64;
    let mut id = |hi: u64| {
        n += 1;
        Uuid::from_u64_pair(hi ^ (seed << 8), n)
    };
    for c in 0..rng.random_range(1..5) {
        let title = if rng.random_range(0..10) < 7 { format!("Chapter {c}") } else { String::new() };
        let slots = (0..rng.random_range(0..14))
            .map(|_| {
                let r = rng.random_range(0..100);
                let id = SlotId(id(1));
                let kind = match r {
                    0..82 => SlotKind::photo(format!("k{}", id.0.as_u64_pair().1)),
                    82..90 => SlotKind::Text { text: "words".into() },
                    90..95 => SlotKind::Placeholder { kind: PlaceholderKind::Wanted, label: String::new() },
                    _ if old && r % 2 == 0 => SlotKind::Placeholder { kind: PlaceholderKind::BlankPage, label: String::new() },
                    _ if old => SlotKind::Placeholder { kind: PlaceholderKind::Pause, label: String::new() },
                    _ => SlotKind::photo(format!("k{}", id.0.as_u64_pair().1)),
                };
                Slot { id, kind, note: String::new() }
            })
            .collect();
        doc.sequence.sections.push(Section { id: SectionId(id(2)), title, note: String::new(), slots });
    }
    doc
}

/// A random change the window could make to `edition` (none when there is nothing to make
/// it to).
fn random_action(rng: &mut SmallRng, edition: &Edition, doc: &Doc, pairs: Pairs) -> Option<Action> {
    let all: Vec<SlotId> = doc.sequence.slots().map(|s| s.id).collect();
    let l = layout(edition, doc, pairs);
    let any_slot = |rng: &mut SmallRng| (!all.is_empty()).then(|| all[rng.random_range(0..all.len())]);
    let place = |rng: &mut SmallRng| if rng.random_range(0..2) == 0 { Place::Before } else { Place::After };
    Some(match rng.random_range(0..12) {
        0 => Action::SetChapterStart {
            start: [ChapterOpening::Continue, ChapterOpening::TitlePage, ChapterOpening::TitleSpread]
                [rng.random_range(0..3)],
        },
        1 => Action::SetFirstPage { page: if rng.random_range(0..2) == 0 { FirstPage::Left } else { FirstPage::Right } },
        2 => Action::SetPairing {
            pairing: if rng.random_range(0..3) == 0 { Pairing::OnePerSpread } else { Pairing::Facing },
        },
        3 | 4 => Action::InsertPage {
            near: Near::Slot { slot: any_slot(rng)? },
            place: place(rng),
            kind: if rng.random_range(0..2) == 0 { InsertKind::Blank } else { InsertKind::Text },
            text: String::new(),
        },
        5 => Action::BreakAfter { near: Near::Slot { slot: any_slot(rng)? } },
        6 => Action::LeaveOut { slots: vec![any_slot(rng)?] },
        7 => {
            let (a, b) = (any_slot(rng)?, any_slot(rng)?);
            Action::MoveLocal { slots: vec![a], anchor: b, place: place(rng) }
        }
        8 | 9 => {
            let s = l.spreads.get(rng.random_range(0..l.spreads.len().max(1)))?;
            use Template::*;
            let t = [Blank, Full, Margin, Window, TwoTall, TwoWide, Four, Text, Spread][rng.random_range(0..9)];
            let side = if rng.random_range(0..2) == 0 { Side::Left } else { Side::Right };
            Action::SetTemplate { spread: s.id, side, template: t }
        }
        10 => {
            let s = l.spreads.get(rng.random_range(0..l.spreads.len().max(1)))?;
            let f = s.frames.first()?;
            Action::MoveFrame { spread: s.id, frame: f.id, rect: f.rect }
        }
        _ => {
            let s = &doc.sequence.sections[rng.random_range(0..doc.sequence.sections.len())];
            Action::RemoveChapterPage { section: s.id }
        }
    })
}

/// A layout in words, with no ids in it (slots, chapters and pages of the book's own by
/// their places): what it shows, page by page and frame by frame.
fn signature(l: &BookLayout, edition: &Edition, doc: &Doc) -> String {
    let slot: HashMap<SlotId, usize> = doc.sequence.slots().enumerate().map(|(i, s)| (s.id, i)).collect();
    let section: HashMap<SectionId, usize> =
        doc.sequence.sections.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let insert: HashMap<InsertId, usize> =
        edition.as_book().unwrap().inserts.iter().enumerate().map(|(i, x)| (x.id, i)).collect();
    let s = |id: &SlotId| slot.get(id).map_or("?".to_owned(), |i| i.to_string());
    let x = |id: &InsertId| insert.get(id).map_or("?".to_owned(), |i| i.to_string());
    let mut out = format!("{:?} {:?} {:?}\n", l.first_page, l.chapter_start, l.pairing);
    for sp in &l.spreads {
        out += &format!("{:?} pinned={} cover={} pages={:?} review={:?}\n", sp.template, sp.pinned, sp.cover, sp.pages, sp.review);
        for p in &sp.sides {
            out += &format!(
                "  side slots={:?} insert={:?} chapter={:?} auto={} breaks={:?}\n",
                p.slots.iter().map(s).collect::<Vec<_>>(),
                p.insert.as_ref().map(x),
                p.chapter.map(|c| section[&c]),
                p.auto,
                p.breaks.iter().map(x).collect::<Vec<_>>(),
            );
        }
        for f in &sp.frames {
            let what = match &f.content {
                Content::Empty => "empty".to_owned(),
                Content::Slot { slot } => format!("slot {}", s(slot)),
                Content::Section { section: c } => format!("section {}", section[c]),
                Content::Text { text } => format!("text {text:?}"),
                Content::Caption { slot } => format!("caption {}", s(slot)),
                Content::Insert { insert } => format!("insert {}", x(insert)),
                Content::Unknown => "unknown".to_owned(),
            };
            let r = f.rect;
            out += &format!(
                "  {what} {:.6} {:.6} {:.6} {:.6} key={:?} n={:?}\n",
                r.x, r.y, r.w, r.h, f.key, f.number
            );
        }
    }
    out
}

/// FNV-1a: a short mark of a long text.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// The marks of the layouts of random books made before page layouts, each after every
/// change of a run of random changes: one line a book.
fn legacy_marks() -> Vec<String> {
    let mut out = Vec::new();
    for seed in 0..160u64 {
        let mut rng = SmallRng::seed_from_u64(seed);
        let doc = random_story(&mut rng, seed, seed % 4 == 0);
        let pairs = Pairs {
            chapter_start: if rng.random_range(0..2) == 0 { ChapterStart::NewSpread } else { ChapterStart::Continuous },
            first_page: if rng.random_range(0..2) == 0 { FirstPage::Left } else { FirstPage::Right },
        };
        let mut edition = legacy();
        let mut text = signature(&layout(&edition, &doc, pairs), &edition, &doc);
        for _ in 0..rng.random_range(0..10) {
            let Some(action) = random_action(&mut rng, &edition, &doc, pairs) else { continue };
            let Ok(ops) = plan(&edition, &doc, pairs, std::slice::from_ref(&action)) else { continue };
            apply(&mut edition, &ops).unwrap();
            text += &signature(&layout(&edition, &doc, pairs), &edition, &doc);
        }
        out.push(format!("{seed} {:016x}", fnv(&text)));
    }
    out
}

/// Books made before page layouts keep looking as they did: the marks of their layouts as
/// the build before page layouts laid them out (`testdata/legacy_layouts.txt`, written with
/// `C1_WRITE_LEGACY=1` on that build).
#[test]
fn books_from_before_page_layouts_are_laid_out_as_they_were() {
    let marks = legacy_marks();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/testdata/legacy_layouts.txt");
    if std::env::var_os("C1_WRITE_LEGACY").is_some() {
        std::fs::write(path, marks.join("\n") + "\n").unwrap();
        return;
    }
    let kept: Vec<&str> = include_str!("testdata/legacy_layouts.txt").lines().collect();
    assert_eq!(kept.len(), marks.len(), "a mark for each book");
    for (k, m) in kept.iter().zip(&marks) {
        assert_eq!(k, m, "the book of seed {} is laid out as before", m.split(' ').next().unwrap());
    }
}
