//! Tests of publications made from books, and of imposition.

use super::*;
use crate::book::{self, Laid, LaidFrame, PageInfo, Pairs};
use crate::edition::{Format, FrameId, Rect, SpreadId, Template};
use crate::{ChapterStart, PhotoRef, PlaceholderKind, PoolEntry, Section, SectionId, Slot, SlotId, VersionId};

/// A page 100 × 200 mm.
fn format() -> Format {
    Format { width: 100.0, height: 200.0, bleed: 3.0, ..Format::default() }
}

fn frame(rect: Rect, content: Content, key: Option<&str>) -> LaidFrame {
    LaidFrame { id: FrameId::new(), rect, content, key: key.map(str::to_owned), crop: None, number: None }
}

fn spread(cover: bool, pages: [Option<u32>; 2], frames: Vec<LaidFrame>) -> Laid {
    Laid {
        id: SpreadId::new(),
        template: [Template::Blank; 2],
        pinned: false,
        review: Vec::new(),
        cover,
        pages,
        after: None,
        slots: Vec::new(),
        frames,
        inserts: Vec::new(),
        sides: [PageInfo::default(), PageInfo::default()],
    }
}

fn layout_of(spreads: Vec<Laid>, first_page: FirstPage) -> BookLayout {
    BookLayout {
        format: format(),
        spreads,
        first_page,
        chapter_start: Default::default(),
        pairing: Default::default(),
        default_layout: Default::default(),
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

/// Every photo is there, `size` pixels, no subject, no caption.
fn all_there(size: (u32, u32)) -> impl Fn(&str) -> Option<Shown> {
    move |_| Some(Shown { size: Some(size), ..Shown::default() })
}

fn make(layout: &BookLayout, doc: &Doc, edition: &Edition, photos: &dyn Fn(&str) -> Option<Shown>) -> Made {
    from_book(layout, doc, edition, "Test", photos)
}

fn photos_on(page: &Page) -> Vec<(MmRect, Window)> {
    page.items
        .iter()
        .filter_map(|i| match i {
            Item::Photo { rect, window, .. } => Some((*rect, *window)),
            Item::Text { .. } => None,
        })
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_photo_across_the_gutter_is_split_and_the_halves_join() {
    // A frame 100 × 150 mm across the gutter, in a photo of the frame's shape.
    let across = frame(rect(0.5, 0.0, 1.0, 0.75), Content::Slot { slot: SlotId::new() }, Some("k"));
    let layout = layout_of(vec![spread(false, [Some(1), Some(2)], vec![across])], FirstPage::Left);
    let made = make(&layout, &Doc::default(), &Edition::default(), &all_there((200, 300)));
    let [left, right] = [&made.publication.pages[0], &made.publication.pages[1]];
    let (l, r) = (photos_on(left), photos_on(right));
    assert_eq!((l.len(), r.len()), (1, 1));
    let ((lr, lw), (rr, rw)) = (l[0], r[0]);
    // The left half ends at the trim edge, the right starts at the other: 50 mm each.
    assert!(close(lr.x, 50.0) && close(lr.w, 50.0), "{lr:?}");
    assert!(close(rr.x, 0.0) && close(rr.w, 50.0), "{rr:?}");
    assert!(close(lr.y, 0.0) && close(lr.h, 150.0) && close(rr.h, 150.0));
    // And they show the two halves of the photo, meeting at its middle.
    assert!(close(lw.x, 0.0) && close(lw.w, 0.5), "{lw:?}");
    assert!(close(rw.x, 0.5) && close(rw.w, 0.5), "{rw:?}");
    assert!(close(lw.x + lw.w, rw.x));
}

#[test]
fn a_photo_is_cut_to_its_frame_and_to_the_page() {
    // A wide photo in a tall frame covers it: the middle third shows. A frame running 10 mm
    // past the left trim edge loses that much of the left of the window.
    let tall = frame(rect(-0.1, 0.0, 0.6, 1.0), Content::Slot { slot: SlotId::new() }, Some("k"));
    let layout = layout_of(vec![spread(false, [Some(1), Some(2)], vec![tall])], FirstPage::Left);
    let made = make(&layout, &Doc::default(), &Edition::default(), &all_there((300, 100)));
    let items = photos_on(&made.publication.pages[0]);
    let (r, w) = items[0];
    assert!(close(r.x, 0.0) && close(r.w, 50.0), "{r:?}");
    // The frame is 60 × 200 mm: shape 0.3, so the photo (3:1) is 10 frames wide at zoom 1,
    // and the frame shows 0.1 of its width, the page 5/6 of that.
    let frame_part = 0.3 / 3.0;
    assert!(close(w.w, frame_part * 50.0 / 60.0), "{w:?}");
    assert!(close(w.x, 0.5 - frame_part / 2.0 + frame_part * 10.0 / 60.0), "{w:?}");
    assert!(close(w.h, 1.0) && close(w.y, 0.0));
}

#[test]
fn a_photo_zoomed_out_is_smaller_than_its_frame() {
    let mut fit = frame(rect(0.1, 0.1, 0.8, 0.4), Content::Slot { slot: SlotId::new() }, Some("k"));
    // A frame 80 × 80 mm; a 2:1 photo fitting it whole is 80 × 40 mm.
    fit.rect = rect(0.1, 0.1, 0.8, 0.4);
    fit.crop = Some(Crop { zoom: 0.0, cx: 0.5, cy: 0.5 });
    let layout = layout_of(vec![spread(false, [Some(1), Some(2)], vec![fit])], FirstPage::Left);
    let made = make(&layout, &Doc::default(), &Edition::default(), &all_there((200, 100)));
    let (r, w) = photos_on(&made.publication.pages[0])[0];
    assert!(close(r.x, 10.0) && close(r.w, 80.0), "{r:?}");
    assert!(close(r.h, 40.0) && close(r.y, 20.0 + 20.0), "{r:?}");
    assert_eq!(w, Window { x: 0.0, y: 0.0, w: 1.0, h: 1.0 });
}

#[test]
fn the_crop_set_decides_which_part_shows() {
    let mut zoomed = frame(rect(0.0, 0.0, 1.0, 1.0), Content::Slot { slot: SlotId::new() }, Some("k"));
    // A 1:2 photo in a 1:2 frame, zoomed in twice towards the top left.
    zoomed.crop = Some(Crop { zoom: 2.0, cx: 0.0, cy: 0.0 });
    let layout = layout_of(vec![spread(false, [Some(1), Some(2)], vec![zoomed])], FirstPage::Left);
    let made = make(&layout, &Doc::default(), &Edition::default(), &all_there((100, 200)));
    let (r, w) = photos_on(&made.publication.pages[0])[0];
    assert!(close(r.w, 100.0) && close(r.h, 200.0));
    assert_eq!(w, Window { x: 0.0, y: 0.0, w: 0.5, h: 0.5 });
}

#[test]
fn with_no_crop_the_photo_is_centred_on_its_subject() {
    let wide = frame(rect(0.0, 0.0, 1.0, 1.0), Content::Slot { slot: SlotId::new() }, Some("k"));
    let layout = layout_of(vec![spread(false, [Some(1), Some(2)], vec![wide])], FirstPage::Left);
    // A 2:1 photo in a 1:2 frame shows a quarter of its width.
    let at_right = |_: &str| Some(Shown { size: Some((400, 200)), subject: Some([0.9, 0.5]), caption: None });
    let made = make(&layout, &Doc::default(), &Edition::default(), &at_right);
    let (_, w) = photos_on(&made.publication.pages[0])[0];
    assert!(close(w.w, 0.25) && close(w.x, 0.75), "kept inside the photo: {w:?}");
}

#[test]
fn what_is_left_out_is_reported() {
    let section = SectionId::new();
    let (text, label, missing, plain) = (SlotId::new(), SlotId::new(), SlotId::new(), SlotId::new());
    let mut doc = Doc::default();
    doc.sequence.sections.push(Section {
        id: section,
        title: "  ".into(),
        note: String::new(),
        slots: vec![
            Slot { id: text, kind: SlotKind::Text { text: "  ".into() }, note: String::new() },
            Slot {
                id: label,
                kind: SlotKind::Placeholder { kind: PlaceholderKind::Wanted, label: "the pier".into() },
                note: String::new(),
            },
            Slot { id: missing, kind: SlotKind::photo("gone"), note: String::new() },
            Slot { id: plain, kind: SlotKind::photo("here"), note: String::new() },
        ],
    });
    doc.pool
        .push(PoolEntry { photo: PhotoRef { key: "gone".into(), name: "DSC0001.RAF".into() }, note: String::new() });
    let at = rect(0.1, 0.1, 0.5, 0.2);
    let frames = vec![
        frame(at, Content::Slot { slot: text }, None),
        frame(at, Content::Slot { slot: label }, None),
        frame(at, Content::Slot { slot: missing }, Some("gone")),
        frame(at, Content::Section { section }, None),
        frame(at, Content::Text { text: String::new() }, None),
        frame(at, Content::Empty, None),
        frame(at, Content::Unknown, None),
        frame(at, Content::Caption { slot: plain }, Some("here")),
        frame(at, Content::Slot { slot: plain }, Some("here")),
    ];
    let layout = layout_of(vec![spread(false, [Some(11), Some(12)], frames)], FirstPage::Left);
    let there = |key: &str| (key == "here").then(|| Shown { size: Some((200, 100)), ..Shown::default() });
    let made = make(&layout, &doc, &Edition::default(), &there);
    assert_eq!(
        made.warnings,
        [
            "page 11: an empty text",
            "page 11: a placeholder, no photo yet (the pier)",
            "page 11: photo missing (DSC0001.RAF)",
            "page 11: an empty text",
            "page 11: an empty text",
            "page 11: an empty frame",
            "page 11: something this version of C1 Studio does not know",
        ]
    );
    // Only the photo that is there, and the page number: no empty caption either.
    let items = &made.publication.pages[0].items;
    assert!(matches!(items[0], Item::Photo { .. }));
    assert!(matches!(items[1], Item::Text { role: Role::Folio, .. }));
    assert_eq!(items.len(), 2);
    assert!(made.publication.pages[1].items.iter().all(|i| matches!(i, Item::Text { role: Role::Folio, .. })));
}

#[test]
fn a_caption_is_the_books_own_or_the_catalogs() {
    let (slot, other) = (SlotId::new(), SlotId::new());
    let mut numbered = frame(rect(0.1, 0.8, 0.4, 0.04), Content::Caption { slot }, Some("a"));
    numbered.number = Some(2);
    let plain = frame(rect(1.1, 0.8, 0.4, 0.04), Content::Caption { slot: other }, Some("b"));
    let layout = layout_of(vec![spread(false, [Some(1), Some(2)], vec![numbered, plain])], FirstPage::Left);
    let mut edition = Edition::default();
    edition.captions.insert(slot, "In the book".into());
    let caption = |key: &str| Some(Shown { caption: Some(format!("{key} in the catalog")), ..Shown::default() });
    let made = make(&layout, &Doc::default(), &edition, &caption);
    let words = |page: usize| match &made.publication.pages[page].items[0] {
        Item::Text { text, role, number, rect } => (text.clone(), *role, *number, *rect),
        other => panic!("{other:?}"),
    };
    let (text, role, number, rect) = words(0);
    assert_eq!((text.as_str(), role, number), ("In the book", Role::Caption, Some(2)));
    assert!(close(rect.x, 10.0) && close(rect.y, 160.0) && close(rect.w, 40.0), "{rect:?}");
    // On the right page, its position is on that page.
    let (text, _, _, rect) = words(1);
    assert_eq!(text, "b in the catalog");
    assert!(close(rect.x, 10.0), "{rect:?}");
}

#[test]
fn a_book_starting_on_the_right_has_no_inside_cover_page_and_numbers_its_pages() {
    let mut doc = Doc::default();
    let slots: Vec<Slot> = (0..3)
        .map(|n| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("k{n}")), note: String::new() })
        .collect();
    doc.sequence.sections.push(Section { id: SectionId::new(), title: "One".into(), note: String::new(), slots });
    let edition = Edition::book(VersionId::new());
    let laid =
        book::layout(&edition, &doc, Pairs { chapter_start: ChapterStart::NewSpread, first_page: FirstPage::Right });
    let made = make(&laid, &doc, &edition, &all_there((300, 200)));
    let p = &made.publication;
    assert_eq!(p.starts, Side::Right);
    assert_eq!(p.binding, Binding::Left);
    assert_eq!((p.page.width, p.page.height, p.page.bleed), (240.0, 300.0, 3.0));
    assert_eq!(p.pages.len(), 2 * laid.spreads.len() - 1);
    let numbers: Vec<Option<u32>> = p.pages.iter().map(|page| page.number).collect();
    assert_eq!(numbers, (1..=p.pages.len() as u32).map(Some).collect::<Vec<_>>());
    // The title page has its title and its number; every page that has a number shows it.
    assert!(matches!(&p.pages[0].items[0], Item::Text { role: Role::Title, text, .. } if text == "One"));
    for (page, n) in p.pages.iter().zip(1..) {
        let folio = page.items.iter().filter(|i| matches!(i, Item::Text { role: Role::Folio, .. })).count();
        assert_eq!(folio, 1, "page {n}");
    }
    let left =
        book::layout(&edition, &doc, Pairs { chapter_start: ChapterStart::NewSpread, first_page: FirstPage::Left });
    let made = make(&left, &doc, &edition, &all_there((300, 200)));
    assert_eq!(made.publication.starts, Side::Left);
    assert_eq!(made.publication.pages.len(), 2 * left.spreads.len());
}

#[test]
fn a_publication_reads_what_a_newer_build_wrote() {
    let json = r#"{"title":"t","binding":"top","starts":"middle","pages":[{"items":[{"type":"text","rect":{},"text":"x","role":"poem"}]}]}"#;
    let p: Publication = serde_json::from_str(json).unwrap();
    assert_eq!((p.binding, p.starts), (Binding::Left, Side::Left));
    assert!(matches!(&p.pages[0].items[0], Item::Text { role: Role::Body, .. }));
    let back: Publication = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(back, p);
}

fn pages_of(n: usize, starts: Side, binding: Binding) -> Publication {
    Publication { pages: vec![Page::default(); n], starts, binding, ..Publication::default() }
}

/// The sheets of a booklet as page numbers (1-based), blanks as 0.
fn numbers(sheets: &[Sheet]) -> Vec<[[usize; 2]; 2]> {
    let n = |p: Option<usize>| p.map_or(0, |i| i + 1);
    let face = |f: Face| match f {
        Face::Two([a, b]) => [n(a), n(b)],
        Face::One(_) => panic!("a booklet has two on a side"),
    };
    sheets.iter().map(|s| [face(s.front), face(s.back.unwrap())]).collect()
}

#[test]
fn a_booklet_of_four_pages_is_one_sheet() {
    let sheets = impose(&pages_of(4, Side::Right, Binding::Left), Imposition::Booklet);
    assert_eq!(numbers(&sheets), [[[4, 1], [2, 3]]]);
}

#[test]
fn a_booklet_of_eight_pages_nests_two_sheets() {
    let sheets = impose(&pages_of(8, Side::Right, Binding::Left), Imposition::Booklet);
    assert_eq!(numbers(&sheets), [[[8, 1], [2, 7]], [[6, 3], [4, 5]]]);
}

#[test]
fn a_booklet_is_padded_with_blanks_at_the_end() {
    let sheets = impose(&pages_of(6, Side::Right, Binding::Left), Imposition::Booklet);
    assert_eq!(numbers(&sheets), [[[0, 1], [2, 0]], [[6, 3], [4, 5]]]);
    assert!(impose(&pages_of(0, Side::Right, Binding::Left), Imposition::Booklet).is_empty());
}

#[test]
fn a_booklet_bound_on_the_right_is_mirrored() {
    let left = numbers(&impose(&pages_of(8, Side::Right, Binding::Left), Imposition::Booklet));
    let right = numbers(&impose(&pages_of(8, Side::Right, Binding::Right), Imposition::Booklet));
    let swapped: Vec<[[usize; 2]; 2]> = left.iter().map(|[f, b]| [[f[1], f[0]], [b[1], b[0]]]).collect();
    assert_eq!(right, swapped);
    assert_eq!(right[0], [[1, 8], [7, 2]]);
}

#[test]
fn spreads_pair_the_pages_as_the_editor_does() {
    let face = |f: Face| match f {
        Face::Two([a, b]) => [a.map_or(0, |i| i + 1), b.map_or(0, |i| i + 1)],
        Face::One(_) => panic!("two"),
    };
    let spreads = |p: &Publication| impose(p, Imposition::Spreads).iter().map(|s| face(s.front)).collect::<Vec<_>>();
    // Starting on the right: the first spread is a blank and page 1.
    assert_eq!(spreads(&pages_of(5, Side::Right, Binding::Left)), [[0, 1], [2, 3], [4, 5]]);
    assert_eq!(spreads(&pages_of(4, Side::Right, Binding::Left)), [[0, 1], [2, 3], [4, 0]]);
    assert_eq!(spreads(&pages_of(5, Side::Left, Binding::Left)), [[1, 2], [3, 4], [5, 0]]);
    assert_eq!(spreads(&pages_of(5, Side::Left, Binding::Right)), [[2, 1], [4, 3], [0, 5]]);
    assert!(spreads(&pages_of(0, Side::Right, Binding::Left)).is_empty());
    assert!(impose(&pages_of(3, Side::Left, Binding::Left), Imposition::Spreads).iter().all(|s| s.back.is_none()));
}

#[test]
fn pages_go_one_to_a_sheet() {
    let sheets = impose(&pages_of(3, Side::Right, Binding::Left), Imposition::Pages);
    assert_eq!(sheets.iter().map(|s| s.front).collect::<Vec<_>>(), [Face::One(0), Face::One(1), Face::One(2)]);
    assert!(sheets.iter().all(|s| s.back.is_none()));
}

/// The pairs of facing pages (left, right as numbered) of a folded booklet; a blank is 0.
fn folded(p: &Publication) -> Vec<[usize; 2]> {
    let sheets = numbers(&impose(p, Imposition::Booklet));
    // Seen from the spine on the left: a book bound on the right is the same one mirrored.
    let seen = |f: [usize; 2]| if p.binding == Binding::Right { [f[1], f[0]] } else { f };
    let mut order = Vec::new();
    for [front, back] in &sheets {
        let (front, back) = (seen(*front), seen(*back));
        order.push(front[1]);
        order.push(back[0]);
    }
    for [front, back] in sheets.iter().rev() {
        let (front, back) = (seen(*front), seen(*back));
        order.push(back[1]);
        order.push(front[0]);
    }
    order[1..order.len() - 1].chunks(2).map(|c| [c[0], c[1]]).collect()
}

#[test]
fn a_folded_booklet_keeps_the_spreads_of_the_book() {
    for starts in [Side::Left, Side::Right] {
        for binding in [Binding::Left, Binding::Right] {
            for n in [3, 4, 7, 8, 9] {
                let p = pages_of(n, starts, binding);
                let lead = usize::from(starts == Side::Right);
                // The spreads of the editor, as page numbers.
                let editor: Vec<[usize; 2]> = (0..(n + lead).div_ceil(2))
                    .map(|s| {
                        let page = |slot: usize| (2 * s + slot + 1).checked_sub(lead).filter(|i| (1..=n).contains(i));
                        [page(0).unwrap_or(0), page(1).unwrap_or(0)]
                    })
                    .collect();
                for pair in folded(&p).into_iter().filter(|[a, b]| *a != 0 && *b != 0) {
                    assert!(editor.contains(&pair), "{starts:?} {binding:?} {n} pages: {pair:?} is not a spread");
                }
            }
        }
    }
}

#[test]
fn a_booklet_of_a_book_that_starts_on_the_left_has_a_blank_cover() {
    let sheets = impose(&pages_of(4, Side::Left, Binding::Left), Imposition::Booklet);
    assert_eq!(numbers(&sheets), [[[0, 0], [1, 0]], [[0, 2], [3, 4]]]);
    assert_eq!(folded(&pages_of(4, Side::Left, Binding::Left)), [[1, 2], [3, 4], [0, 0]]);
}

#[test]
fn a_text_across_the_gutter_is_whole_on_both_pages_and_warned_once() {
    let across = frame(rect(0.75, 0.1, 0.5, 0.2), Content::Text { text: "Across".into() }, None);
    let layout = layout_of(vec![spread(false, [Some(1), Some(2)], vec![across])], FirstPage::Left);
    let made = make(&layout, &Doc::default(), &Edition::default(), &all_there((200, 100)));
    let rects: Vec<MmRect> = made
        .publication
        .pages
        .iter()
        .map(|p| match &p.items[0] {
            Item::Text { rect, .. } => *rect,
            Item::Photo { .. } => panic!("a text"),
        })
        .collect();
    // 50 mm wide from 75 mm: it starts on the left page and, for the right page, 25 mm before it.
    assert!(close(rects[0].x, 75.0) && close(rects[0].w, 50.0), "{:?}", rects[0]);
    assert!(close(rects[1].x, -25.0) && close(rects[1].w, 50.0), "{:?}", rects[1]);
    assert_eq!(made.warnings, ["page 2: text runs across the gutter"]);
}

#[test]
fn a_missing_photo_across_the_gutter_is_warned_once_by_its_file_name() {
    let mut doc = Doc::default();
    doc.pool.push(PoolEntry { photo: PhotoRef { key: "k".into(), name: "DSC9.RAF".into() }, note: String::new() });
    let across = frame(rect(0.5, 0.0, 1.0, 0.5), Content::Slot { slot: SlotId::new() }, Some("k"));
    let layout = layout_of(vec![spread(false, [Some(1), Some(2)], vec![across])], FirstPage::Left);
    let made = make(&layout, &doc, &Edition::default(), &|_: &str| None);
    assert_eq!(made.warnings, ["page 2: photo missing (DSC9.RAF)"]);
}

#[test]
fn the_publication_names_the_photos_it_shows_by_file_name() {
    let mut doc = Doc::default();
    doc.pool.push(PoolEntry { photo: PhotoRef { key: "k".into(), name: "DSC1.RAF".into() }, note: String::new() });
    let whole = frame(rect(0.0, 0.0, 0.5, 0.5), Content::Slot { slot: SlotId::new() }, Some("k"));
    let layout = layout_of(vec![spread(false, [Some(1), Some(2)], vec![whole])], FirstPage::Left);
    let made = make(&layout, &doc, &Edition::default(), &all_there((100, 100)));
    assert_eq!(made.publication.names.get("k").map(String::as_str), Some("DSC1.RAF"));
    assert!(matches!(made.publication.pages[0].items[0], Item::Photo { aspect: Some(a), .. } if close(a, 1.0)));
}
