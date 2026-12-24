//! Tests of page layouts: a book's default layout, a page's own layout, several pages at
//! once, and books from before page layouts laid out as they were.

use std::collections::{HashMap, HashSet};

use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};
use uuid::Uuid;

use super::*;
use crate::edition::{Book, Layout, apply};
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
                    _ if old && r % 2 == 0 => {
                        SlotKind::Placeholder { kind: PlaceholderKind::BlankPage, label: String::new() }
                    }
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
        1 => {
            Action::SetFirstPage { page: if rng.random_range(0..2) == 0 { FirstPage::Left } else { FirstPage::Right } }
        }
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
    let section: HashMap<SectionId, usize> = doc.sequence.sections.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let insert: HashMap<InsertId, usize> =
        edition.as_book().unwrap().inserts.iter().enumerate().map(|(i, x)| (x.id, i)).collect();
    let s = |id: &SlotId| slot.get(id).map_or("?".to_owned(), |i| i.to_string());
    let x = |id: &InsertId| insert.get(id).map_or("?".to_owned(), |i| i.to_string());
    let mut out = format!("{:?} {:?} {:?}\n", l.first_page, l.chapter_start, l.pairing);
    for sp in &l.spreads {
        out += &format!(
            "{:?} pinned={} cover={} pages={:?} review={:?}\n",
            sp.template, sp.pinned, sp.cover, sp.pages, sp.review
        );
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
                Content::Text { text, .. } => format!("text {text:?}"),
                Content::Caption { slot } => format!("caption {}", s(slot)),
                Content::Insert { insert } => format!("insert {}", x(insert)),
                Content::Unknown => "unknown".to_owned(),
            };
            let r = f.rect;
            out += &format!("  {what} {:.6} {:.6} {:.6} {:.6} key={:?} n={:?}\n", r.x, r.y, r.w, r.h, f.key, f.number);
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
fn legacy_marks(room: bool) -> Vec<String> {
    NO_ROOM.set(!room);
    let mut out = Vec::new();
    for seed in 0..160u64 {
        let mut rng = SmallRng::seed_from_u64(seed);
        let doc = random_story(&mut rng, seed, seed % 4 == 0);
        let pairs = Pairs {
            chapter_start: if rng.random_range(0..2) == 0 { ChapterStart::NewSpread } else { ChapterStart::Continuous },
            first_page: if rng.random_range(0..2) == 0 { FirstPage::Left } else { FirstPage::Right },
        };
        let mut edition = legacy();
        edition.layout = Layout::Book(Book::default());
        let mut text = signature(&layout(&edition, &doc, pairs), &edition, &doc);
        for _ in 0..rng.random_range(0..10) {
            let Some(action) = random_action(&mut rng, &edition, &doc, pairs) else { continue };
            let Ok(ops) = plan(&edition, &doc, pairs, std::slice::from_ref(&action)) else { continue };
            apply(&mut edition, &ops).unwrap();
            text += &signature(&layout(&edition, &doc, pairs), &edition, &doc);
        }
        out.push(format!("{seed} {:016x}", fnv(&text)));
    }
    NO_ROOM.set(false);
    out
}

thread_local! {
    /// Lays templates out without the room they keep for captions (as before captions had any).
    pub(super) static NO_ROOM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Books made before page layouts keep looking as they did: the marks of their layouts as
/// the build before page layouts laid them out (`testdata/legacy_layouts.txt`, written with
/// `C1_WRITE_LEGACY=1` on that build), here with no room kept for captions: the file is the
/// one of that build, never to be regenerated.
#[test]
fn books_from_before_page_layouts_are_laid_out_as_they_were() {
    let marks = legacy_marks(false);
    let kept: Vec<&str> = include_str!("testdata/legacy_layouts.txt").lines().collect();
    assert_eq!(kept.len(), marks.len(), "a mark for each book");
    for (k, m) in kept.iter().zip(&marks) {
        assert_eq!(k, m, "the book of seed {} is laid out as before", m.split(' ').next().unwrap());
    }
}

/// The same books as they are laid out now: the multi-photo templates leave room for
/// captions, so their frames differ from the file above on purpose
/// (`testdata/legacy_layouts_captions.txt`, written with `C1_WRITE_LEGACY=1`).
#[test]
fn books_from_before_captions_are_laid_out_with_room_for_them() {
    let marks = legacy_marks(true);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/testdata/legacy_layouts_captions.txt");
    if std::env::var_os("C1_WRITE_LEGACY").is_some() {
        std::fs::write(path, marks.join("\n") + "\n").unwrap();
        return;
    }
    let kept: Vec<&str> = include_str!("testdata/legacy_layouts_captions.txt").lines().collect();
    assert_eq!(kept.len(), marks.len(), "a mark for each book");
    for (k, m) in kept.iter().zip(&marks) {
        assert_eq!(k, m, "the book of seed {} is laid out as before", m.split(' ').next().unwrap());
    }
}

const LEFT: Pairs = Pairs { chapter_start: ChapterStart::NewSpread, first_page: FirstPage::Left };
const RIGHT: Pairs = Pairs { chapter_start: ChapterStart::NewSpread, first_page: FirstPage::Right };

/// A story of chapters titled as given, each of so many photos.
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
    doc
}

/// A new book that runs its chapters on (no title pages), so its pages are photo pages only.
fn plain(doc: &Doc, pairs: Pairs) -> Edition {
    let mut e = Edition::book(VersionId::new());
    act(&mut e, doc, pairs, Action::SetChapterStart { start: ChapterOpening::Continue });
    e
}

fn act(edition: &mut Edition, doc: &Doc, pairs: Pairs, action: Action) -> Vec<EditionOp> {
    let ops = plan(edition, doc, pairs, std::slice::from_ref(&action)).unwrap();
    apply(edition, &ops).unwrap();
    ops
}

/// Every page of a layout, in order: its number, template and what it is.
fn pages(l: &BookLayout) -> Vec<(Option<u32>, Template, &PageInfo)> {
    let mut out = Vec::new();
    for s in &l.spreads {
        if s.template[0] == Template::Spread {
            out.push((s.pages[0], Template::Spread, &s.sides[0]));
            continue;
        }
        for side in 0..2 {
            if s.cover && side == 0 {
                continue;
            }
            out.push((s.pages[side], s.template[side], &s.sides[side]));
        }
    }
    out
}

/// The page laid out by the book's layouts whose layout is kept by `key`.
fn page(l: &BookLayout, key: u32) -> &PageInfo {
    l.spreads.iter().filter(|s| !s.pinned).flat_map(|s| s.sides.iter()).find(|p| p.key == Some(key)).unwrap()
}

fn template_of(l: &BookLayout, key: u32) -> Template {
    pages(l).into_iter().find(|(_, _, p)| p.key == Some(key)).unwrap().1
}

/// Every slot of the story the book keeps laid out exactly once (a pinned spread may hold
/// one gone from the story too, marked for review).
fn whole(l: &BookLayout, edition: &Edition, doc: &Doc) {
    let story: std::collections::HashSet<SlotId> = doc.sequence.slots().map(|s| s.id).collect();
    let mut laid: Vec<SlotId> = l.spreads.iter().flat_map(|s| s.slots.iter().copied()).collect();
    let n = laid.len();
    laid.sort();
    laid.dedup();
    assert_eq!(laid.len(), n, "no slot laid out twice");
    laid.retain(|s| story.contains(s));
    let mut all: Vec<SlotId> = story.iter().copied().filter(|s| !edition.left_out.contains(s)).collect();
    all.sort();
    assert_eq!(laid, all, "every slot laid out once");
}

#[test]
fn a_new_book_lays_one_whole_photo_a_page() {
    let doc = story(&[("One", 5), ("Two", 4)]);
    let edition = Edition::book(VersionId::new());
    assert_eq!(edition.as_book().unwrap().default_layout, Some(PageDefault::Whole));
    let l = layout(&edition, &doc, LEFT);
    assert_eq!(l.default_layout, PageDefault::Whole);
    for (_, t, p) in pages(&l) {
        if !p.slots.is_empty() {
            assert_eq!((t, p.slots.len()), (Template::Whole, 1), "one photo a page, all of it");
            assert!(p.key.is_some() && !p.own);
        }
    }
    whole(&l, &edition, &doc);
    // A book from before page layouts has no default of its own: its rhythm.
    let old: Edition = serde_json::from_str(r#"{"layout":{"type":"book"}}"#).unwrap();
    assert_eq!(old.as_book().unwrap().default_layout, None);
    assert_eq!(old.as_book().unwrap().page_default(), PageDefault::Rhythm);
    assert!(old.as_book().unwrap().pages.is_empty());
    let back: Edition = serde_json::from_str(&serde_json::to_string(&edition).unwrap()).unwrap();
    assert_eq!(back, edition);
}

#[test]
fn the_photo_facing_a_chapters_title_takes_the_default_layout() {
    let doc = story(&[("One", 3), ("Two", 3)]);
    let e = Edition::book(VersionId::new());
    let l = layout(&e, &doc, LEFT);
    assert_eq!(l.chapter_start, ChapterOpening::TitleSpread);
    let two = doc.sequence.sections[1].id;
    let s = l.spreads.iter().find(|s| s.sides[0].chapter == Some(two)).unwrap();
    assert_eq!(s.template, [Template::Text, Template::Whole], "a new book: a whole photo facing the title");
    assert!(s.sides[1].key.is_some(), "a page that takes a layout");
    // A book from before page layouts keeps the first photo full facing it.
    let l = layout(&legacy(), &doc, LEFT);
    let s = l.spreads.iter().find(|s| s.sides[0].chapter == Some(two)).unwrap();
    assert_eq!(s.template, [Template::Text, Template::Full]);
}

#[test]
fn the_default_layout_gives_every_photo_page_the_same_or_varies_in_turn() {
    let doc = story(&[("", 9)]);
    for (default, want) in [
        (PageDefault::Margin, vec![Template::Margin; 9]),
        (PageDefault::Full, vec![Template::Full; 9]),
        (PageDefault::Window, vec![Template::Window; 9]),
        (PageDefault::Varied, (0..9).map(|i| VARIED[i % 4]).collect()),
    ] {
        let mut e = plain(&doc, LEFT);
        act(&mut e, &doc, LEFT, Action::SetDefaultLayout { layout: default });
        let l = layout(&e, &doc, LEFT);
        let got: Vec<Template> = pages(&l).into_iter().filter(|(_, _, p)| !p.slots.is_empty()).map(|x| x.1).collect();
        assert_eq!(got, want, "{default:?}");
        assert_eq!(l.default_layout, default);
    }
    let mut e = plain(&doc, LEFT);
    assert!(plan(&e, &doc, LEFT, &[Action::SetDefaultLayout { layout: PageDefault::Unknown }]).is_err());
    assert!(apply(&mut e, &[EditionOp::SetDefaultLayout { layout: PageDefault::Unknown }]).is_err());
    let newer: Edition = serde_json::from_str(r#"{"layout":{"type":"book","default_layout":"collage"}}"#).unwrap();
    assert!(crate::history::Document::unreadable(&newer).is_some());
    let newer: Edition =
        serde_json::from_str(r#"{"layout":{"type":"book","pages":{"3":{"template":"collage"}}}}"#).unwrap();
    assert!(crate::history::Document::unreadable(&newer).is_some());
}

#[test]
fn a_pages_own_layout_pulls_the_next_photos_or_sends_them_on() {
    let doc = story(&[("", 6), ("", 3)]);
    let mut e = plain(&doc, LEFT);
    let ids: Vec<SlotId> = doc.sequence.slots().map(|s| s.id).collect();
    let before = layout(&e, &doc, LEFT);
    assert_eq!(pages(&before).len(), 10, "nine photo pages, the last spread's right page blank");
    // 4 grid on page 2: photos 2–5 on it, the rest flow on.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![2], template: Some(Template::Four) });
    let l = layout(&e, &doc, LEFT);
    assert_eq!(page(&l, 2).slots, ids[1..5]);
    assert!(page(&l, 2).own);
    assert_eq!(page(&l, 3).slots, [ids[5]]);
    assert_eq!(e.as_book().unwrap().slots[&ids[1]], PageLayout { template: Template::Four, text: String::new() });
    assert!(e.as_book().unwrap().pages.is_empty(), "a photo page is kept by its slot");
    // 4 grid on page 3, the chapter's last photo: the next chapter's photos stay out.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![3], template: Some(Template::Four) });
    let l = layout(&e, &doc, LEFT);
    assert_eq!(page(&l, 3).slots, [ids[5]], "pulling stops at the chapter's end: frames left empty");
    let empty = l.spreads.iter().flat_map(|s| &s.frames).filter(|f| f.content == Content::Empty).count();
    assert_eq!(empty, 3);
    assert_eq!(page(&l, 4).slots, [ids[6]]);
    // Text on page 4: the photo is pushed on to page 5.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![4], template: Some(Template::Text) });
    let l = layout(&e, &doc, LEFT);
    assert!(page(&l, 4).slots.is_empty() && page(&l, 4).lead == Some(ids[6]));
    assert_eq!(template_of(&l, 4), Template::Text);
    assert_eq!(page(&l, 5).slots, [ids[6]]);
    whole(&l, &e, &doc);
    // Its words kept with the layout, the spread not pinned.
    let s = l.spreads.iter().find(|s| s.sides.iter().any(|p| p.key == Some(4))).unwrap();
    let f = s.frames.iter().find(|f| matches!(f.content, Content::Text { .. })).unwrap();
    let ops = act(&mut e, &doc, LEFT, Action::SetText { spread: s.id, frame: f.id, text: "Hello".into() });
    assert!(matches!(&ops[..], [EditionOp::SetPageLayout { page: 4, .. }]), "{ops:?}");
    assert_eq!(e.as_book().unwrap().pages[&4].template, Template::Text, "a page with no photo is kept by number");
    let l = layout(&e, &doc, LEFT);
    assert!(l.spreads.iter().all(|s| !s.pinned));
    assert!(
        l.spreads
            .iter()
            .flat_map(|s| &s.frames)
            .any(|f| f.content == Content::Text { text: "Hello".into(), added: false })
    );
    // Back to the book's default: the photo is on page 4 again.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![4], template: None });
    assert_eq!(page(&layout(&e, &doc, LEFT), 4).slots, [ids[6]]);
    // The book's default itself is no layout of its own.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![2], template: Some(Template::Whole) });
    assert!(!e.as_book().unwrap().slots.contains_key(&ids[1]));
    // Only photo pages laid out by the layouts take one.
    assert!(plan(&e, &doc, LEFT, &[Action::SetLayout { pages: vec![99], template: Some(Template::Full) }]).is_err());
    assert!(plan(&e, &doc, LEFT, &[Action::SetLayout { pages: vec![], template: Some(Template::Full) }]).is_err());
}

#[test]
fn a_spread_layout_starts_on_a_left_page() {
    let doc = story(&[("", 5)]);
    let mut e = plain(&doc, LEFT);
    // Page 2 is a right page: a blank keeps the spread on a left page.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![2], template: Some(Template::Spread) });
    let l = layout(&e, &doc, LEFT);
    let s = l.spreads.iter().find(|s| s.template == [Template::Spread; 2]).unwrap();
    assert_eq!(s.pages, [Some(3), Some(4)]);
    assert_eq!(s.sides[0].key, Some(2), "kept by the page it started on");
    assert!(l.spreads[0].sides[1].auto && l.spreads[0].sides[1].slots.is_empty());
    whole(&l, &e, &doc);
    assert!(stale_layouts(&e, &doc, LEFT).is_empty());
}

#[test]
fn a_text_pages_own_layout_is_kept_by_its_number_and_dropped_when_no_photo_page_is_there() {
    let mut doc = story(&[("", 4), ("Two", 4)]);
    let mut e = Edition::book(VersionId::new());
    act(&mut e, &doc, LEFT, Action::SetChapterStart { start: ChapterOpening::TitlePage });
    let l = layout(&e, &doc, LEFT);
    assert_eq!(pages(&l)[4].2.chapter, Some(doc.sequence.sections[1].id), "page 5 is Two's title");
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![3], template: Some(Template::Text) });
    let changes = overlay::changes(&e, &doc, LEFT);
    assert!(changes.contains(&Change::PageLayout { page: 3, template: Template::Text }), "{changes:?}");
    // A photo taken out before it: page 3 is still Text (kept by number).
    doc.sequence.sections[0].slots.remove(0);
    assert!(stale_layouts(&e, &doc, LEFT).is_empty());
    assert_eq!(template_of(&layout(&e, &doc, LEFT), 3), Template::Text);
    // One more out: page 3 is Two's title page, no text page: the layout goes.
    doc.sequence.sections[0].slots.remove(0);
    assert_eq!(stale_layouts(&e, &doc, LEFT), [3]);
    assert_eq!(drop_stale(&e, &doc, LEFT), [EditionOp::SetPageLayout { page: 3, layout: None }]);
    // Any change that moves pages drops it with it.
    let ops = act(&mut e, &doc, LEFT, Action::SetFirstPage { page: FirstPage::Left });
    assert!(ops.contains(&EditionOp::SetPageLayout { page: 3, layout: None }), "{ops:?}");
    assert!(e.as_book().unwrap().pages.is_empty());
}

/// The photo page of `slot`'s layout, as laid out.
fn lead_page(l: &BookLayout, slot: SlotId) -> (u32, Template, bool) {
    let (n, t, p) = pages(l).into_iter().find(|(_, _, p)| p.lead == Some(slot) && !p.slots.is_empty()).unwrap();
    (n.unwrap(), t, p.own)
}

/// A book of 12 photos in one chapter, the pages led by photos 1 and 5 laid out 2 wide and
/// 4 grid. And the slots.
fn laid_with_layouts() -> (Doc, Edition, Vec<SlotId>) {
    let doc = story(&[("", 12)]);
    let mut e = plain(&doc, LEFT);
    let ids: Vec<SlotId> = doc.sequence.slots().map(|s| s.id).collect();
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![1], template: Some(Template::TwoWide) });
    let key =
        pages(&layout(&e, &doc, LEFT)).into_iter().find(|(_, _, p)| p.lead == Some(ids[4])).unwrap().2.key.unwrap();
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![key], template: Some(Template::Four) });
    (doc, e, ids)
}

#[test]
fn a_pages_own_layout_stays_with_its_photo_when_a_blank_page_comes_before() {
    let (mut doc, mut e, ids) = laid_with_layouts();
    assert_eq!(e.as_book().unwrap().slots.keys().copied().collect::<HashSet<_>>(), HashSet::from([ids[0], ids[4]]));
    assert_eq!(lead_page(&layout(&e, &doc, LEFT), ids[4]), (4, Template::Four, true));
    // A blank page in the story before the second layout's photo: its page is one on.
    let blank = Slot {
        id: SlotId::new(),
        kind: SlotKind::Placeholder { kind: PlaceholderKind::BlankPage, label: String::new() },
        note: String::new(),
    };
    doc.sequence.sections[0].slots.insert(2, blank);
    let l = layout(&e, &doc, LEFT);
    assert_eq!(lead_page(&l, ids[0]), (1, Template::TwoWide, true));
    let (n, t, own) = lead_page(&l, ids[4]);
    assert!(own && t == Template::Four && n > 4, "the page moved on with its photo: p.{n}");
    assert!(stale_layouts(&e, &doc, LEFT).is_empty() && drop_stale(&e, &doc, LEFT).is_empty());
    // Any action that moves pages drops none.
    let ops = act(&mut e, &doc, LEFT, Action::SetFirstPage { page: FirstPage::Left });
    assert!(!ops.iter().any(|op| matches!(op, EditionOp::SetSlotLayout { .. })), "{ops:?}");
    assert_eq!(e.as_book().unwrap().slots.len(), 2);
    // Both are still listed against the story, by their photo.
    let changes = overlay::changes(&e, &doc, LEFT);
    assert!(changes.contains(&Change::SlotLayout { slot: ids[0], template: Template::TwoWide }));
    assert!(changes.contains(&Change::SlotLayout { slot: ids[4], template: Template::Four }));
}

#[test]
fn a_pages_own_layout_is_kept_not_used_while_its_photo_is_out_of_the_story() {
    let (mut doc, mut e, ids) = laid_with_layouts();
    let was = doc.clone();
    // A photo of the first page out of the story: the second layout stays with its photo.
    doc.sequence.sections[0].slots.retain(|s| s.id != ids[1]);
    let l = layout(&e, &doc, LEFT);
    assert_eq!(lead_page(&l, ids[4]).1, Template::Four);
    assert!(drop_stale(&e, &doc, LEFT).is_empty());
    // The photo of the layout itself out: the layout is kept, shown on no page, not listed.
    doc.sequence.sections[0].slots.retain(|s| s.id != ids[4]);
    assert!(drop_stale(&e, &doc, LEFT).is_empty(), "nothing dropped silently");
    let ops = act(&mut e, &doc, LEFT, Action::SetFirstPage { page: FirstPage::Left });
    assert!(!ops.iter().any(|op| matches!(op, EditionOp::SetSlotLayout { .. })), "{ops:?}");
    assert!(e.as_book().unwrap().slots.contains_key(&ids[4]));
    let changes = overlay::changes(&e, &doc, LEFT);
    assert!(!changes.iter().any(|c| matches!(c, Change::SlotLayout { slot, .. } if *slot == ids[4])));
    // The story's undo: the photo is back, and its layout with it.
    let l = layout(&e, &was, LEFT);
    assert_eq!(lead_page(&l, ids[4]), (4, Template::Four, true));
    assert_eq!(lead_page(&l, ids[0]), (1, Template::TwoWide, true));
}

#[test]
fn a_layout_of_a_photo_another_page_covers_is_kept_but_not_listed_until_it_leads_again() {
    let doc = story(&[("", 12)]);
    let mut e = plain(&doc, LEFT);
    let ids: Vec<SlotId> = doc.sequence.slots().map(|s| s.id).collect();
    let key_of = |e: &Edition, slot: SlotId| {
        pages(&layout(e, &doc, LEFT)).into_iter().find(|(_, _, p)| p.lead == Some(slot)).unwrap().2.key.unwrap()
    };
    let key = key_of(&e, ids[2]);
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![key], template: Some(Template::TwoWide) });
    assert_eq!(overlay::changes(&e, &doc, LEFT).len(), 1);
    // The first page 4 grid: it takes the photos 2 to 4, the third's page is no more.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![1], template: Some(Template::Four) });
    let changes = overlay::changes(&e, &doc, LEFT);
    assert_eq!(changes, [Change::SlotLayout { slot: ids[0], template: Template::Four }], "one change, one page");
    assert!(e.as_book().unwrap().slots.contains_key(&ids[2]), "the covered layout is kept");
    // The first page back to the default: the kept one leads its page again, and is listed.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![1], template: None });
    let changes = overlay::changes(&e, &doc, LEFT);
    assert_eq!(changes, [Change::SlotLayout { slot: ids[2], template: Template::TwoWide }]);
}

#[test]
fn a_book_with_layouts_kept_by_page_number_gets_them_by_photo() {
    let (doc, e, ids) = laid_with_layouts();
    // As such a book was saved: its layouts by the number of their pages, in JSON.
    let mut old = e.clone();
    let Layout::Book(book) = &mut old.layout else { unreachable!() };
    book.slots.clear();
    book.pages.insert(1, PageLayout { template: Template::TwoWide, text: String::new() });
    book.pages.insert(4, PageLayout { template: Template::Four, text: String::new() });
    let json = serde_json::to_string(&old).unwrap();
    assert!(!json.contains("slots"), "{json}");
    let mut old: Edition = serde_json::from_str(&json).unwrap();
    // Laid out as they were, before anything is moved.
    assert_eq!(layout(&old, &doc, LEFT), layout(&e, &doc, LEFT));
    assert!(stale_layouts(&old, &doc, LEFT).is_empty());
    let ops = migrate_layouts(&old, &doc, LEFT);
    apply(&mut old, &ops).unwrap();
    assert_eq!(old, e, "kept by the photos that lead the pages");
    assert!(migrate_layouts(&old, &doc, LEFT).is_empty());
    assert_eq!(old.as_book().unwrap().slots.keys().copied().collect::<HashSet<_>>(), HashSet::from([ids[0], ids[4]]));
    // The book as saved with layouts by photo reads back.
    let back: Edition = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
    assert_eq!(back, old);
    // Any change made to the old book moves them first.
    let mut old2 = e.clone();
    let Layout::Book(book) = &mut old2.layout else { unreachable!() };
    book.slots.clear();
    book.pages.insert(1, PageLayout { template: Template::TwoWide, text: String::new() });
    book.pages.insert(4, PageLayout { template: Template::Four, text: String::new() });
    act(&mut old2, &doc, LEFT, Action::SetFirstPage { page: FirstPage::Left });
    assert!(old2.as_book().unwrap().pages.is_empty() && old2.as_book().unwrap().slots.len() == 2);
}

#[test]
fn follow_story_drops_a_pages_own_layout() {
    let doc = story(&[("", 4)]);
    let mut e = plain(&doc, LEFT);
    let lead = doc.sequence.slots().next().unwrap().id;
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![1], template: Some(Template::TwoWide) });
    let change = Change::SlotLayout { slot: lead, template: Template::TwoWide };
    assert!(overlay::changes(&e, &doc, LEFT).contains(&change));
    assert!(!change.applies(), "a page's layout is the book's alone");
    assert!(overlay::apply_to_story(&e, &doc, &change).is_err());
    act(&mut e, &doc, LEFT, Action::FollowStory { change: change.clone() });
    assert!(e.as_book().unwrap().pages.is_empty());
    assert!(plan(&e, &doc, LEFT, &[Action::FollowStory { change }]).is_err());
}

#[test]
fn pinning_a_page_with_its_own_layout_keeps_it_on_the_pinned_spread() {
    let doc = story(&[("", 6)]);
    let mut e = plain(&doc, LEFT);
    let lead = doc.sequence.slots().next().unwrap().id;
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![1], template: Some(Template::TwoTall) });
    let l = layout(&e, &doc, LEFT);
    let s = l.spreads[0].clone();
    let photos: Vec<&LaidFrame> = s.frames.iter().filter(|f| matches!(f.content, Content::Slot { .. })).collect();
    let ops = act(&mut e, &doc, LEFT, Action::SwapFrames { spread: s.id, a: photos[0].id, b: photos[1].id });
    assert!(ops.contains(&EditionOp::SetSlotLayout { slot: lead, layout: None }), "{ops:?}");
    let after = layout(&e, &doc, LEFT);
    assert!(after.spreads[0].pinned && after.spreads[0].template[0] == Template::TwoTall);
    assert!(e.as_book().unwrap().pages.is_empty() && e.as_book().unwrap().slots.is_empty());
    whole(&after, &e, &doc);
    // A crop or a caption pins nothing: the layout stays the page's own.
    let mut e = plain(&doc, LEFT);
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![3], template: Some(Template::Full) });
    let slot = page(&layout(&e, &doc, LEFT), 3).slots[0];
    act(&mut e, &doc, LEFT, Action::SetCaption { slot, text: Some("words".into()) });
    act(&mut e, &doc, LEFT, Action::SetCrop { slot, crop: Some(crate::crop::Crop { zoom: 1.5, cx: 0.4, cy: 0.5 }) });
    let l = layout(&e, &doc, LEFT);
    assert!(page(&l, 3).own && l.spreads.iter().all(|s| !s.pinned));
}

#[test]
fn one_photo_per_spread_puts_one_photo_layouts_on_right_pages() {
    let doc = story(&[("", 4)]);
    let mut e = plain(&doc, LEFT);
    act(&mut e, &doc, LEFT, Action::SetPairing { pairing: Pairing::OnePerSpread });
    let l = layout(&e, &doc, LEFT);
    for s in &l.spreads {
        assert!(s.sides[0].slots.is_empty() && s.sides[1].slots.len() == 1);
    }
    // A layout of more photos takes the page where it starts, left or right.
    let key = l.spreads[1].sides[1].key.unwrap();
    assert_eq!(key, 3, "kept by the left page, where it started");
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![key], template: Some(Template::Four) });
    let l = layout(&e, &doc, LEFT);
    assert_eq!(page(&l, 3).slots.len(), 3);
    assert_eq!(pages(&l).iter().position(|(_, _, p)| p.key == Some(3)), Some(2), "on page 3 itself now");
    whole(&l, &e, &doc);
}

#[test]
fn several_pages_take_a_layout_at_once_each_following_its_photo() {
    let doc = story(&[("", 6), ("", 2)]);
    let mut e = plain(&doc, LEFT);
    let ids: Vec<SlotId> = doc.sequence.slots().map(|s| s.id).collect();
    // Pages 1–6 (chapter one) 2 tall: three pages of two, none spilling into chapter two.
    let ops =
        act(&mut e, &doc, LEFT, Action::SetLayout { pages: (1..=6).collect(), template: Some(Template::TwoTall) });
    let l = layout(&e, &doc, LEFT);
    assert_eq!(page(&l, 1).slots, ids[0..2]);
    assert_eq!(page(&l, 2).slots, ids[2..4]);
    assert_eq!(page(&l, 3).slots, ids[4..6]);
    assert_eq!(page(&l, 4).slots, [ids[6]], "chapter two keeps its default");
    assert!(!page(&l, 4).own);
    assert_eq!(e.as_book().unwrap().slots.keys().copied().collect::<Vec<_>>().len(), 3);
    assert_eq!(ops.len(), 3, "one change: {ops:?}");
    let back: Edition = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(back, e, "kept by photo, read back");
    // All of them back to the book's default, at once.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![1, 2, 3], template: None });
    assert!(e.as_book().unwrap().pages.is_empty() && e.as_book().unwrap().slots.is_empty());
    assert_eq!(pages(&layout(&e, &doc, LEFT)).len(), 8);
}

#[test]
fn a_page_pushed_onto_a_picked_pages_number_keeps_its_own_layout() {
    let doc = story(&[("", 12)]);
    let mut e = plain(&doc, LEFT);
    let ids: Vec<SlotId> = doc.sequence.slots().map(|s| s.id).collect();
    // p.4 is 2 tall; Blank on p.1 and p.5 pushes it to p.5.
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![4], template: Some(Template::TwoTall) });
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![1, 5], template: Some(Template::Blank) });
    let l = layout(&e, &doc, LEFT);
    assert_eq!((template_of(&l, 5), &page(&l, 5).slots[..]), (Template::TwoTall, &ids[3..5]));
    // The photo p.5 held has its blank page before it.
    assert_eq!(e.as_book().unwrap().pages.keys().copied().collect::<Vec<_>>(), [1, 6]);
    assert_eq!((template_of(&l, 6), page(&l, 6).lead), (Template::Blank, Some(ids[5])));
}

/// [`Action::SetLayout`] made the long way: the picked pages' own layouts dropped, then for
/// each photo they held (or pushed on), in order, the layout set on the first page laid out
/// with it first, the book laid out again after each.
fn sequential(edition: &Edition, doc: &Doc, pairs: Pairs, keys: &[u32], template: Option<Template>) -> Edition {
    let book = edition.as_book().unwrap();
    let laid = |e: &Edition| -> Vec<PageInfo> {
        layout(e, doc, pairs)
            .spreads
            .iter()
            .filter(|s| !s.pinned)
            .flat_map(|s| s.sides.iter().cloned())
            .filter(|p| p.key.is_some())
            .collect()
    };
    let mut anchors = Vec::new();
    for p in laid(edition).iter().filter(|p| keys.contains(&p.key.unwrap())) {
        if p.slots.is_empty() {
            anchors.extend(p.lead);
        } else {
            anchors.extend(p.slots.iter().copied());
        }
    }
    let texts: HashMap<u32, String> = book.pages.iter().map(|(k, l)| (*k, l.text.clone())).collect();
    let mut e = edition.clone();
    let mut clear: Vec<EditionOp> = keys.iter().map(|k| EditionOp::SetPageLayout { page: *k, layout: None }).collect();
    clear.extend(
        laid(edition)
            .iter()
            .filter(|p| keys.contains(&p.key.unwrap()) && !p.slots.is_empty())
            .filter_map(|p| p.lead)
            .map(|slot| EditionOp::SetSlotLayout { slot, layout: None }),
    );
    apply(&mut e, &clear).unwrap();
    let template = template.filter(|t| Some(*t) != book.page_default().template());
    let mut done = Vec::new();
    for a in anchors {
        let Some(k) = laid(&e).iter().find(|p| p.lead == Some(a)).and_then(|p| p.key) else { continue };
        if done.contains(&k) {
            continue;
        }
        if let Some(t) = template {
            let layout = Some(PageLayout { template: t, text: texts.get(&k).cloned().unwrap_or_default() });
            let op = if photos_in(t) > 0 {
                EditionOp::SetSlotLayout { slot: a, layout }
            } else {
                EditionOp::SetPageLayout { page: k, layout }
            };
            apply(&mut e, &[op]).unwrap();
        }
        done.push(k);
    }
    e
}

/// A random layout for random pages of `edition`, one or several (none when it has no
/// page that takes one).
fn random_layout(rng: &mut SmallRng, edition: &Edition, doc: &Doc, pairs: Pairs) -> Option<Action> {
    let keys: Vec<u32> = layout(edition, doc, pairs)
        .spreads
        .iter()
        .filter(|s| !s.pinned)
        .flat_map(|s| s.sides.iter())
        .filter_map(|p| p.key)
        .collect();
    if keys.is_empty() {
        return None;
    }
    use Template::*;
    let all = [Blank, Full, Margin, Whole, Window, TwoTall, TwoWide, ThreeWide, FourColumn, Four, Text, Spread];
    let template = (rng.random_range(0..8) > 0).then(|| all[rng.random_range(0..all.len())]);
    let start = rng.random_range(0..keys.len());
    let n = if rng.random_range(0..2) == 0 { 1 } else { rng.random_range(1..=(keys.len() - start).min(6)) };
    let mut pages: Vec<u32> = keys[start..start + n].to_vec();
    if rng.random_range(0..3) == 0 {
        // Picked one by one: not one after another.
        pages = keys.iter().copied().filter(|_| rng.random_range(0..3) == 0).take(6).collect();
    }
    pages.sort_unstable();
    pages.dedup();
    (!pages.is_empty()).then_some(Action::SetLayout { pages, template })
}

#[test]
fn several_pages_at_once_are_the_pages_one_at_a_time_in_order() {
    let mut tried = 0;
    // Few books have a page's own layout land on a picked page's number (#222: 6 of these).
    for seed in 0..1500u64 {
        let mut rng = SmallRng::seed_from_u64(1000 + seed);
        let doc = random_story(&mut rng, seed, false);
        let pairs = if seed % 2 == 0 { LEFT } else { RIGHT };
        let mut e = Edition::book(VersionId::new());
        for _ in 0..rng.random_range(0..6) {
            let action = if rng.random_range(0..3) == 0 {
                random_action(&mut rng, &e, &doc, pairs)
            } else {
                random_layout(&mut rng, &e, &doc, pairs)
            };
            if let Some(action) = action
                && let Ok(ops) = plan(&e, &doc, pairs, std::slice::from_ref(&action))
            {
                apply(&mut e, &ops).unwrap();
            }
        }
        let Some(Action::SetLayout { pages, template }) = random_layout(&mut rng, &e, &doc, pairs) else { continue };
        tried += 1;
        let ops = plan(&e, &doc, pairs, &[Action::SetLayout { pages: pages.clone(), template }]).unwrap();
        let mut at_once = e.clone();
        apply(&mut at_once, &ops).unwrap();
        let mut one_by_one = sequential(&e, &doc, pairs, &pages, template);
        let stale = drop_stale(&one_by_one, &doc, pairs);
        apply(&mut one_by_one, &stale).unwrap();
        let case = format!("seed {seed}: {pages:?} {template:?}");
        assert_eq!(layout(&at_once, &doc, pairs), layout(&one_by_one, &doc, pairs), "{case}");
        assert_eq!(at_once.as_book().unwrap().pages, one_by_one.as_book().unwrap().pages, "{case}");
        assert_eq!(at_once.as_book().unwrap().slots, one_by_one.as_book().unwrap().slots, "{case}");
    }
    assert!(tried > 1000, "{tried}");
}

#[test]
fn random_layouts_and_story_changes_never_lose_or_repeat_a_photo() {
    for seed in 0..150u64 {
        let mut rng = SmallRng::seed_from_u64(5000 + seed);
        let mut doc = random_story(&mut rng, seed, seed % 5 == 0);
        let pairs = if seed % 3 == 0 { RIGHT } else { LEFT };
        let mut e = if seed % 4 == 0 { legacy() } else { Edition::book(VersionId::new()) };
        for step in 0..12 {
            let mut last = String::from("a story change");
            match rng.random_range(0..10) {
                // The story changes: a slot out, moved, or a new one; the pages' own layouts
                // whose numbers hold no photo page go, as after any story change.
                0 | 1 => {
                    let n = doc.sequence.sections.len();
                    let s = rng.random_range(0..n);
                    let len = doc.sequence.sections[s].slots.len();
                    match rng.random_range(0..3) {
                        0 if len > 0 => {
                            doc.sequence.sections[s].slots.remove(rng.random_range(0..len));
                        }
                        1 if len > 0 => {
                            let slot = doc.sequence.sections[s].slots.remove(rng.random_range(0..len));
                            let t = rng.random_range(0..n);
                            let at = rng.random_range(0..=doc.sequence.sections[t].slots.len());
                            doc.sequence.sections[t].slots.insert(at, slot);
                        }
                        _ => {
                            let slot = Slot { id: SlotId::new(), kind: SlotKind::photo("new"), note: String::new() };
                            doc.sequence.sections[s].slots.insert(rng.random_range(0..=len), slot);
                        }
                    }
                    let stale = drop_stale(&e, &doc, pairs);
                    apply(&mut e, &stale).unwrap();
                }
                2..5 => {
                    if let Some(action) = random_action(&mut rng, &e, &doc, pairs)
                        && let Ok(ops) = plan(&e, &doc, pairs, std::slice::from_ref(&action))
                    {
                        last = format!("{action:?}");
                        apply(&mut e, &ops).unwrap();
                    }
                }
                5 => {
                    let d = [
                        PageDefault::Margin,
                        PageDefault::Full,
                        PageDefault::Window,
                        PageDefault::Varied,
                        PageDefault::Rhythm,
                    ][rng.random_range(0..5)];
                    act(&mut e, &doc, pairs, Action::SetDefaultLayout { layout: d });
                }
                _ => {
                    if let Some(action) = random_layout(&mut rng, &e, &doc, pairs) {
                        last = format!("{action:?}");
                        act(&mut e, &doc, pairs, action);
                    }
                }
            }
            let case = format!("seed {seed} step {step} after {last:?}");
            let l = layout(&e, &doc, pairs);
            whole(&l, &e, &doc);
            assert!(stale_layouts(&e, &doc, pairs).is_empty(), "{case}: no stale layout kept");
            // Every own layout kept by number is shown on its page, as kept.
            for (k, own) in &e.as_book().unwrap().pages {
                assert!(page(&l, *k).own, "{case}: page {k}");
                assert_eq!(template_of(&l, *k), own.template, "{case}: page {k}");
            }
            // Every one kept by a slot that leads a photo page is shown on it.
            for (slot, own) in &e.as_book().unwrap().slots {
                for (_, _, p) in
                    pages(&l).iter().filter(|(_, _, p)| p.lead == Some(*slot) && !p.slots.is_empty() && p.key.is_some())
                {
                    assert!(p.own, "{case}: slot {slot:?}");
                    assert_eq!(template_of(&l, p.key.unwrap()), own.template, "{case}: slot {slot:?}");
                }
            }
            // Photo frames show each photo once.
            for s in &l.spreads {
                let mut shown: Vec<SlotId> = s
                    .frames
                    .iter()
                    .filter_map(|f| match f.content {
                        Content::Slot { slot } => Some(slot),
                        _ => None,
                    })
                    .collect();
                let n = shown.len();
                shown.sort();
                shown.dedup();
                assert_eq!(shown.len(), n, "{case}");
            }
        }
    }
}

#[test]
fn a_drag_or_words_typed_look_for_stale_layouts_only_when_they_pin_a_spread() {
    let doc = story(&[("", 8)]);
    let mut e = plain(&doc, LEFT);
    act(&mut e, &doc, LEFT, Action::SetLayout { pages: vec![5], template: Some(Template::Text) });
    // A layout kept for a page the book has not: what a change that moves pages drops.
    let stale = || EditionOp::SetPageLayout {
        page: 999,
        layout: Some(PageLayout { template: Template::Full, text: String::new() }),
    };
    let dropped = |ops: &[EditionOp]| ops.contains(&EditionOp::SetPageLayout { page: 999, layout: None });
    apply(&mut e, &[stale()]).unwrap();
    // Words typed on the page's own Text layout: no pin, nothing moves, no look.
    let l = layout(&e, &doc, LEFT);
    let s = l.spreads.iter().find(|s| s.sides.iter().any(|p| p.key == Some(5))).unwrap();
    let words = s.frames.iter().find(|f| matches!(f.content, Content::Text { .. })).unwrap();
    let ops = act(&mut e, &doc, LEFT, Action::SetText { spread: s.id, frame: words.id, text: "Dawn".into() });
    assert!(!dropped(&ops) && !s.pinned, "{ops:?}");
    assert_eq!(e.as_book().unwrap().pages[&5].text, "Dawn");
    // The first drag step pins its spread: the default layout passes over it now, so look.
    let s = layout(&e, &doc, LEFT).spreads[0].clone();
    let f = s.frames.iter().find(|f| matches!(f.content, Content::Slot { .. })).unwrap().clone();
    let step = |x: f64| Action::MoveFrame { spread: s.id, frame: f.id, rect: Rect { x, ..f.rect } };
    let ops = act(&mut e, &doc, LEFT, step(f.rect.x + 0.01));
    assert!(ops.iter().any(|op| matches!(op, EditionOp::PinSpread { .. })) && dropped(&ops), "{ops:?}");
    // The next steps, on the pinned spread, move no page: no look (no second layout).
    apply(&mut e, &[stale()]).unwrap();
    for k in 2..5 {
        let ops = act(&mut e, &doc, LEFT, step(f.rect.x + 0.01 * k as f64));
        assert!(!dropped(&ops), "{ops:?}");
    }
    let photos: Vec<FrameId> =
        s.frames.iter().filter(|f| matches!(f.content, Content::Slot { .. })).map(|f| f.id).collect();
    if let [a, b, ..] = photos[..] {
        assert!(!dropped(&act(&mut e, &doc, LEFT, Action::SwapFrames { spread: s.id, a, b })));
    }
}

/// Shapes for the photos of `doc`, in turn: landscape, portrait, square, panorama.
fn mixed_shapes(doc: &Doc) -> Shapes {
    let kinds = [(6000, 4000), (4000, 6000), (3000, 3000), (8000, 2500), (2000, 7000)];
    let edition = Edition::book(VersionId::new());
    photo_keys(&edition, doc).into_iter().enumerate().map(|(i, k)| (k, kinds[i % kinds.len()])).collect()
}

/// The shape of a frame on paper: width by height, in mm.
fn shape_mm(r: &Rect, format: &Format) -> f64 {
    r.w * format.width / (r.h * format.height)
}

const WHOLE: [Template; 3] = [Template::Whole, Template::ThreeWide, Template::FourColumn];

#[test]
fn whole_photos_keep_their_shape_and_stay_with_their_captions_within_the_margins() {
    use crate::edition::Margins;
    let doc = story(&[("", 40)]);
    let shapes = mixed_shapes(&doc);
    let sizes = [(148.0, 210.0), (182.0, 257.0), (200.0, 250.0), (240.0, 300.0), (300.0, 300.0), (300.0, 210.0)];
    for (width, height) in sizes {
        for margins in [
            Margins { outer: 15.0, inner: 20.0, top: 18.0, bottom: 26.0 },
            Margins { outer: 8.0, inner: 8.0, top: 8.0, bottom: 3.0 },
        ] {
            let format = Format { width, height, bleed: 3.0, margins };
            for template in WHOLE {
                let mut e = Edition::book(VersionId::new());
                apply(&mut e, &[EditionOp::SetFormat { format }]).unwrap();
                let keys: Vec<u32> = pages(&layout(&e, &doc, LEFT)).iter().filter_map(|(_, _, p)| p.key).collect();
                let ops = plan(&e, &doc, LEFT, &[Action::SetLayout { pages: keys, template: Some(template) }]).unwrap();
                apply(&mut e, &ops).unwrap();
                let l = layout_shaped(&e, &doc, LEFT, &shapes);
                let mut seen = 0;
                for f in l.spreads.iter().flat_map(|s| &s.frames) {
                    let at = format!("{template:?} {width}x{height} {margins:?} {:?}", f.key);
                    let side = f.rect.side();
                    let m = format.page_margins(side);
                    let (x, r) = (f.rect.x - side as f64, f.rect);
                    let inside = x >= m.left - 1e-9
                        && x + r.w <= 1.0 - m.right + 1e-9
                        && r.y >= m.top - 1e-9
                        && r.y + r.h <= 1.0 + 1e-9;
                    match &f.content {
                        Content::Slot { .. } => {
                            seen += 1;
                            let (w, h) = shapes[f.key.as_ref().unwrap()];
                            let want = f64::from(w) / f64::from(h);
                            assert!((shape_mm(&r, &format) / want - 1.0).abs() < 1e-9, "{at}: nothing cut");
                            assert!(inside && r.y + r.h <= 1.0 - m.bottom + 1e-9, "{at}: in the margins {r:?}");
                        }
                        Content::Caption { .. } => {
                            assert!(inside, "{at}: caption {r:?}");
                            assert!(r.w * format.width > 45.0, "{at}: room for its words {r:?}");
                        }
                        _ => {}
                    }
                }
                assert_eq!(seen, 40);
                for s in &l.spreads {
                    for (i, a) in s.frames.iter().enumerate() {
                        for b in &s.frames[i + 1..] {
                            let (a, b) = (a.rect, b.rect);
                            let apart = a.x + a.w <= b.x + 1e-9
                                || b.x + b.w <= a.x + 1e-9
                                || a.y + a.h <= b.y + 1e-9
                                || b.y + b.h <= a.y + 1e-9;
                            assert!(apart, "{template:?} {width}x{height} {margins:?}: {a:?} over {b:?}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn photos_shapes_never_move_a_photo_to_another_page_nor_change_the_other_layouts() {
    for seed in 0..80u64 {
        let mut rng = SmallRng::seed_from_u64(7000 + seed);
        let doc = random_story(&mut rng, seed, false);
        let shapes = mixed_shapes(&doc);
        let mut e = Edition::book(VersionId::new());
        for _ in 0..4 {
            if let Some(action) = random_layout(&mut rng, &e, &doc, LEFT)
                && let Ok(ops) = plan(&e, &doc, LEFT, std::slice::from_ref(&action))
            {
                apply(&mut e, &ops).unwrap();
            }
        }
        let (plain, shaped) = (layout(&e, &doc, LEFT), layout_shaped(&e, &doc, LEFT, &shapes));
        assert_eq!(plain.spreads.len(), shaped.spreads.len());
        for (a, b) in plain.spreads.iter().zip(&shaped.spreads) {
            assert_eq!((a.id, a.template, &a.slots, &a.sides), (b.id, b.template, &b.slots, &b.sides), "seed {seed}");
            if !a.template.iter().any(|t| WHOLE.contains(t)) {
                assert_eq!(a, b, "seed {seed}: a layout that fills its frames");
            }
        }
        for default in [PageDefault::Margin, PageDefault::Varied, PageDefault::Full, PageDefault::Window] {
            let mut old = Edition::book(VersionId::new());
            apply(&mut old, &[EditionOp::SetDefaultLayout { layout: default }]).unwrap();
            assert_eq!(layout(&old, &doc, LEFT), layout_shaped(&old, &doc, LEFT, &shapes), "{default:?}");
        }
        assert_eq!(layout(&legacy(), &doc, LEFT), layout_shaped(&legacy(), &doc, LEFT, &shapes), "rhythm");
    }
}

#[test]
fn varied_by_shape_gives_window_and_full_only_to_photos_they_suit() {
    use Template::{Full, Whole, Window};
    // Turn by turn: a landscape, an upright, a square and a panorama, on an upright page, a
    // landscape one and a square one.
    let page = [240.0 / 300.0, 300.0 / 210.0, 1.0];
    let of = |photo: f64, page: f64| [0, 1, 2, 3, 4, 5].map(|turn| varied_by_shape(turn, photo, page, 1.5));
    assert_eq!(of(1.5, page[0]), [Whole, Window, Whole, Whole, Whole, Window], "Full would cut 47%");
    assert_eq!(of(2.0 / 3.0, page[0]), [Whole, Whole, Whole, Full, Whole, Whole], "no Window for an upright photo");
    assert_eq!(of(1.0, page[0]), [Whole, Whole, Whole, Full, Whole, Whole], "a square is no landscape; Full cuts 20%");
    assert_eq!(of(1.5, page[1]), [Whole, Window, Whole, Full, Whole, Window]);
    assert_eq!(of(3.2, page[1]), [Whole; 6], "a panorama: Window and Full would cut half");
    assert_eq!(of(1.1, page[0]), [Whole, Whole, Whole, Whole, Whole, Whole], "Window would cut 27%, Full 27%");
    assert_eq!(of(4.0 / 3.0, page[0])[1], Window);
    assert_eq!((varied_by_shape(1, 2.0, 0.8, 1.5), varied_by_shape(1, 2.01, 0.8, 1.5)), (Window, Whole));
    assert_eq!(varied_by_shape(3, 0.75, page[2], 1.5), Full, "a quarter cut is still fine");
    assert_eq!(varied_by_shape(3, 0.74, page[2], 1.5), Whole);

    // In a book: by each photo's own shape, one not known as 3:2.
    let doc = story(&[("", 8)]);
    let mut e = Edition::book(VersionId::new());
    apply(&mut e, &[EditionOp::SetDefaultLayout { layout: PageDefault::VariedByShape }]).unwrap();
    let keys = photo_keys(&e, &doc);
    let upright: Shapes = keys.iter().map(|k| (k.clone(), (4000, 6000))).collect();
    let mixed = Shapes::from([(keys[3].clone(), (4000, 6000)), (keys[5].clone(), (4000, 6000))]);
    let got = |shapes: &Shapes| -> Vec<Template> {
        let l = layout_shaped(&e, &doc, LEFT, shapes);
        pages(&l).into_iter().filter(|(_, _, p)| !p.slots.is_empty()).map(|x| x.1).collect()
    };
    let f = e.as_book().unwrap().format;
    for (shapes, photo) in [(&upright, 4.0 / 6.0), (&Shapes::new(), 1.5)] {
        let want: Vec<Template> = (0..8).map(|i| varied_by_shape(i, photo, f.width / f.height, 1.5)).collect();
        assert_eq!(got(shapes), want);
    }
    assert_eq!(
        got(&mixed)[..6],
        [Whole, Window, Whole, varied_by_shape(3, 4.0 / 6.0, f.width / f.height, 1.5), Whole, Whole]
    );

    // Saved under a name of its own: an older book's Varied reads back as it was.
    let name = |d: PageDefault| serde_json::to_string(&d).unwrap();
    assert_eq!(
        (name(PageDefault::Varied), name(PageDefault::VariedByShape)),
        ("\"varied\"".into(), "\"varied_by_shape\"".into())
    );
}

#[test]
fn varied_by_shape_never_moves_a_photo_to_another_page() {
    for seed in 0..80u64 {
        let mut rng = SmallRng::seed_from_u64(9000 + seed);
        let doc = random_story(&mut rng, seed, false);
        let shapes = mixed_shapes(&doc);
        let mut e = Edition::book(VersionId::new());
        apply(&mut e, &[EditionOp::SetDefaultLayout { layout: PageDefault::VariedByShape }]).unwrap();
        for _ in 0..4 {
            if let Some(action) = random_layout(&mut rng, &e, &doc, LEFT)
                && let Ok(ops) = plan_shaped(&e, &doc, LEFT, &shapes, std::slice::from_ref(&action))
            {
                apply(&mut e, &ops).unwrap();
            }
        }
        let (plain, shaped) = (layout(&e, &doc, LEFT), layout_shaped(&e, &doc, LEFT, &shapes));
        assert_eq!(plain.spreads.len(), shaped.spreads.len(), "seed {seed}");
        for (a, b) in plain.spreads.iter().zip(&shaped.spreads) {
            assert_eq!((a.id, &a.slots, &a.sides), (b.id, &b.slots, &b.sides), "seed {seed}");
        }
        whole(&shaped, &e, &doc);
    }
}

#[test]
fn varied_by_shape_never_cuts_more_than_a_quarter_of_a_photo() {
    use crate::edition::Margins;
    let doc = story(&[("", 40)]);
    let kinds = [(6500, 2400), (6000, 4000), (4400, 4000), (4000, 6000), (4000, 3000), (3000, 3000), (2000, 7000)];
    let margins = Margins { outer: 15.0, inner: 20.0, top: 18.0, bottom: 26.0 };
    // The last page is so low that its Window is wider than 3:2.
    for (width, height) in [(148.0, 210.0), (240.0, 300.0), (300.0, 300.0), (300.0, 210.0), (400.0, 160.0)] {
        for turned in 0..kinds.len() {
            let mut e = Edition::book(VersionId::new());
            let format = Format { width, height, bleed: 3.0, margins };
            let varied = EditionOp::SetDefaultLayout { layout: PageDefault::VariedByShape };
            apply(&mut e, &[EditionOp::SetFormat { format }, varied]).unwrap();
            let keys = photo_keys(&e, &doc).into_iter().enumerate();
            let shapes: Shapes = keys.map(|(i, k)| (k, kinds[(i + turned) % kinds.len()])).collect();
            let mut seen = 0;
            for s in &layout_shaped(&e, &doc, LEFT, &shapes).spreads {
                for f in s.frames.iter().filter(|f| matches!(f.content, Content::Slot { .. })) {
                    let (w, h) = shapes[f.key.as_ref().unwrap()];
                    let off = shape_mm(&f.rect, &format) / (f64::from(w) / f64::from(h));
                    let cut = 1.0 - off.min(1.0 / off);
                    assert!(cut <= 0.25 + 1e-6, "{width}x{height} {w}x{h} {:?}: cut {cut}", s.template);
                    seen += 1;
                }
            }
            assert_eq!(seen, 40);
        }
    }
}

fn book_of(e: &mut Edition) -> &mut Book {
    let Layout::Book(book) = &mut e.layout else { unreachable!() };
    book
}

/// Every photo of the first spread of `e` has its photo's shape; the spread.
fn all_whole(e: &Edition, doc: &Doc, shapes: &Shapes, what: &str) -> Laid {
    let l = layout_shaped(e, doc, LEFT, shapes);
    for f in l.spreads[0].frames.iter().filter(|f| f.key.is_some() && matches!(f.content, Content::Slot { .. })) {
        let (w, h) = shapes[f.key.as_ref().unwrap()];
        let off = shape_mm(&f.rect, &l.format) / (f64::from(w) / f64::from(h)) - 1.0;
        assert!(off.abs() < 1e-6, "{what}: cut by {off}: {f:?}");
        assert!(f.rect.y >= 0.0 && f.rect.y + f.rect.h <= 1.0, "{what}: on the page {f:?}");
    }
    l.spreads[0].clone()
}

/// The place of the photo frame showing `slot`, and of its caption.
fn with_caption(s: &Laid, slot: SlotId) -> (Rect, Rect) {
    let at = |c: Content| s.frames.iter().find(|f| f.content == c).unwrap().rect;
    (at(Content::Slot { slot }), at(Content::Caption { slot }))
}

#[test]
fn whole_photos_of_a_pinned_spread_stay_whole_whatever_photo_or_page_they_get() {
    use crate::text::Align;
    for template in WHOLE {
        // The first photo, a landscape, has an upright alternate; the next one is upright.
        let mut doc = story(&[("", 12)]);
        let first = doc.sequence.sections[0].slots[0].id;
        let key = shown_key(&Edition::book(VersionId::new()), &doc.sequence.sections[0].slots[0]).unwrap();
        doc.sequence.sections[0].slots[0].kind =
            SlotKind::Photo { stack: vec![key.clone(), "alt".into()], chosen: key };
        let mut shapes: Shapes = photo_keys(&Edition::book(VersionId::new()), &doc)
            .into_iter()
            .enumerate()
            .map(|(i, k)| (k, if i % 2 == 0 { (6000, 4000) } else { (4000, 6000) }))
            .collect();
        shapes.insert("alt".into(), (4000, 6000));
        let start = Edition::book(VersionId::new());
        let id = layout_shaped(&start, &doc, LEFT, &shapes).spreads[0].id;
        let act = |e: &mut Edition, a: Action| {
            let ops = plan_shaped(e, &doc, LEFT, &shapes, &[a]).unwrap();
            apply(e, &ops).unwrap();
        };
        let mut start = start;
        act(&mut start, Action::SetTemplate { spread: id, side: Side::Left, template });
        let laid = all_whole(&start, &doc, &shapes, "pinned");
        assert!(laid.pinned);
        let frame = |s: &Laid, n: u32| {
            s.frames
                .iter()
                .find(|f| f.number == Some(n) && f.key.is_some() && matches!(f.content, Content::Slot { .. }))
                .unwrap()
                .clone()
        };

        // The upright alternate, and back: as it was, the caption too.
        let mut e = start.clone();
        act(&mut e, Action::Choose { slot: first, key: Some("alt".into()) });
        let (photo, caption) = with_caption(&all_whole(&e, &doc, &shapes, "another alternate"), first);
        assert!((caption.y - photo.y - photo.h - e.as_book().unwrap().styles.caption_box().gap).abs() < 1e-9);
        act(&mut e, Action::Choose { slot: first, key: None });
        let (was, now) = (with_caption(&laid, first), with_caption(&all_whole(&e, &doc, &shapes, "and back"), first));
        assert!(same_place(&was.0, &now.0) && same_place(&was.1, &now.1), "{was:?} {now:?}");

        // Captions hidden or set higher since it was pinned, a frame moved, another page size:
        // photos that swap stay whole, and so do those of the new page.
        let (a, b) = (frame(&laid, 1), frame(&laid, 2));
        for what in ["captions hidden", "captions higher", "moved", "format"] {
            let mut e = start.clone();
            match what {
                "captions hidden" => book_of(&mut e).captions = CaptionMode::None,
                "captions higher" => book_of(&mut e).styles.caption.height = Some(0.08),
                "moved" => {
                    let rect = Rect { x: a.rect.x + 0.01, y: a.rect.y + 0.01, ..a.rect };
                    act(&mut e, Action::MoveFrame { spread: id, frame: a.id, rect });
                }
                _ => {
                    let format = Format { width: 300.0, height: 210.0, ..Format::default() };
                    act(&mut e, Action::SetFormat { format });
                }
            }
            all_whole(&e, &doc, &shapes, what);
            act(&mut e, Action::SwapFrames { spread: id, a: a.id, b: b.id });
            all_whole(&e, &doc, &shapes, &format!("{what}, then swapped"));
        }

        // An upright photo left out leaves its frame empty: a landscape swapped into it is whole.
        let mut e = start.clone();
        let Content::Slot { slot } = b.content else { unreachable!() };
        act(&mut e, Action::LeaveOut { slots: vec![slot] });
        act(&mut e, Action::SwapFrames { spread: id, a: a.id, b: b.id });
        all_whole(&e, &doc, &shapes, "into an empty frame");

        // A frame the user cut stays as they cut it.
        let mut e = start.clone();
        let cut = Rect { h: a.rect.h * 0.6, ..a.rect };
        act(&mut e, Action::MoveFrame { spread: id, frame: a.id, rect: cut });
        act(&mut e, Action::Choose { slot: first, key: Some("alt".into()) });
        assert_eq!(with_caption(&layout_shaped(&e, &doc, LEFT, &shapes).spreads[0], first).0, cut);

        // Another layout: a caption not moved goes with its photo, one moved stays.
        let mut e = start.clone();
        act(&mut e, Action::SetTemplate { spread: id, side: Side::Left, template: Template::TwoWide });
        let (photo, caption) = with_caption(&layout_shaped(&e, &doc, LEFT, &shapes).spreads[0], first);
        assert!(caption.y >= photo.y + photo.h && caption.y < photo.y + photo.h + 0.03, "{photo:?} {caption:?}");
        let mut e = start.clone();
        let c = laid.frames.iter().find(|f| f.content == Content::Caption { slot: first }).unwrap();
        let moved = Rect { y: 0.9, ..c.rect };
        act(&mut e, Action::MoveFrame { spread: id, frame: c.id, rect: moved });
        act(&mut e, Action::SetTemplate { spread: id, side: Side::Left, template: Template::TwoWide });
        assert_eq!(with_caption(&layout_shaped(&e, &doc, LEFT, &shapes).spreads[0], first).1, moved);

        // Captions set centred or to the right stay in line with a narrow photo.
        let Content::Slot { slot: upright } = b.content else { unreachable!() };
        for align in [Align::Centre, Align::End] {
            let mut e = Edition::book(VersionId::new());
            book_of(&mut e).styles.caption.style.align = Some(align);
            act(&mut e, Action::SetTemplate { spread: id, side: Side::Left, template });
            let (p, c) = with_caption(&layout_shaped(&e, &doc, LEFT, &shapes).spreads[0], upright);
            if template != Template::FourColumn {
                continue; // Its photos are wide enough for their captions, or nearly.
            }
            assert!(c.w > p.w);
            match align {
                Align::Centre => assert!((c.x + c.w / 2.0 - p.x - p.w / 2.0).abs() < 1e-9, "{p:?} {c:?}"),
                _ => assert!((c.x + c.w - p.x - p.w).abs() < 1e-9, "{p:?} {c:?}"),
            }
        }
    }
}

#[test]
fn a_pinned_spread_keeps_its_whole_photos_and_photos_that_swap_stay_whole() {
    let doc = story(&[("", 6)]);
    let shapes = mixed_shapes(&doc);
    let mut e = Edition::book(VersionId::new());
    let before = layout_shaped(&e, &doc, LEFT, &shapes).spreads[0].clone();
    let photos: Vec<&LaidFrame> = before.frames.iter().filter(|f| f.number.is_some() && f.key.is_some()).collect();
    let (a, b) = (photos[0], photos[1]);
    // Moved a little and back: pinned, every frame as it was shown.
    let moved = Action::MoveFrame { spread: before.id, frame: a.id, rect: a.rect };
    let ops = plan_shaped(&e, &doc, LEFT, &shapes, &[moved]).unwrap();
    apply(&mut e, &ops).unwrap();
    let pinned = layout_shaped(&e, &doc, LEFT, &shapes).spreads[0].clone();
    assert!(pinned.pinned);
    for f in &before.frames {
        assert_eq!(pinned.frames.iter().find(|x| x.id == f.id).unwrap().rect, f.rect);
    }
    // A landscape and a portrait photo trade places: each frame takes its new photo's shape.
    let swap = Action::SwapFrames { spread: before.id, a: a.id, b: b.id };
    let ops = plan_shaped(&e, &doc, LEFT, &shapes, &[swap]).unwrap();
    apply(&mut e, &ops).unwrap();
    let l = layout_shaped(&e, &doc, LEFT, &shapes);
    let after = &l.spreads[0];
    for f in after.frames.iter().filter(|f| matches!(f.content, Content::Slot { .. })) {
        let (w, h) = shapes[f.key.as_ref().unwrap()];
        assert!((shape_mm(&f.rect, &l.format) / (f64::from(w) / f64::from(h)) - 1.0).abs() < 1e-6, "{f:?}");
    }
    assert_eq!(after.frames.iter().find(|f| f.id == a.id).unwrap().key, b.key);
}

#[test]
fn a_book_counts_its_pages_without_the_empty_one_that_fills_the_last_spread() {
    let mut e = Edition::book(VersionId::new());
    let story = |n: usize| {
        let slots = (0..n)
            .map(|i| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("k{i}")), note: String::new() })
            .collect();
        let mut doc = Doc::default();
        doc.sequence.sections =
            vec![Section { id: SectionId::new(), title: String::new(), note: String::new(), slots }];
        doc
    };
    let count = |e: &Edition, doc: &Doc| layout(e, doc, Pairs::default()).page_count;
    assert_eq!([0, 1, 2, 3, 4].map(|n| count(&e, &story(n))), [0, 1, 2, 3, 4]);
    // Blank pages put at the end are pages of the book.
    let doc = story(2);
    let last = doc.sequence.slots().last().unwrap().id;
    let blank = || Action::InsertPage {
        near: Near::Slot { slot: last },
        place: Place::After,
        kind: InsertKind::Blank,
        text: String::new(),
    };
    act(&mut e, &doc, Pairs::default(), blank());
    assert_eq!(count(&e, &doc), 3);
    act(&mut e, &doc, Pairs::default(), blank());
    assert_eq!(count(&e, &doc), 4);
}

#[test]
fn a_last_spread_changed_by_hand_counts_the_same_pages() {
    let slots: Vec<Slot> = (0..4)
        .map(|i| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("k{i}")), note: String::new() })
        .collect();
    let last = slots[3].id;
    let mut doc = Doc::default();
    doc.sequence.sections = vec![Section { id: SectionId::new(), title: String::new(), note: String::new(), slots }];
    let pairs = Pairs::default();
    let laid = |e: &Edition| layout(e, &doc, pairs);
    let blank =
        |near: Near| Action::InsertPage { near, place: Place::After, kind: InsertKind::Blank, text: String::new() };
    let nudge = |e: &mut Edition, w: f64| {
        let s = laid(e).spreads.last().unwrap().clone();
        let f = s.frames.iter().find(|f| matches!(f.content, Content::Slot { .. })).unwrap();
        let rect = Rect { x: f.rect.x + 0.01, w: f.rect.w + w, ..f.rect };
        act(e, &doc, pairs, Action::MoveFrame { spread: s.id, frame: f.id, rect });
        assert!(laid(e).spreads.last().unwrap().pinned);
    };

    // Page 4 is a left page: the empty one facing it is still none of the book's.
    let mut e = Edition::book(VersionId::new());
    nudge(&mut e, 0.0);
    assert_eq!(laid(&e).page_count, 4);
    // Blank pages added at the end start on it, and come out again.
    for n in 5..8 {
        act(&mut e, &doc, pairs, blank(Near::Slot { slot: last }));
        assert_eq!(laid(&e).page_count, n);
    }
    assert_eq!(laid(&e).spreads.len(), 4);
    let ids: Vec<InsertId> = e.inserts().iter().map(|i| i.id).collect();
    assert_eq!(laid(&e).spreads[2].sides[1].insert, Some(ids[0]));
    for (k, insert) in ids.into_iter().rev().enumerate() {
        act(&mut e, &doc, pairs, Action::DeletePage { insert });
        assert_eq!(laid(&e).page_count, 6 - k as u32);
    }

    // A photo reaching over the fold is on both pages.
    let mut e = Edition::book(VersionId::new());
    nudge(&mut e, 0.5);
    assert_eq!(laid(&e).page_count, 5);

    // A blank page of the book's own facing the photo stays one when the spread is changed.
    let mut e = Edition::book(VersionId::new());
    act(&mut e, &doc, pairs, blank(Near::Slot { slot: last }));
    nudge(&mut e, 0.0);
    assert_eq!(laid(&e).page_count, 5);
}
