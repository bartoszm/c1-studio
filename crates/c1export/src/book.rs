//! A book as pages: what [`c1projects::book::layout`] laid out, with the words and the
//! photos' places the book window works out for itself, in millimetres.
//!
//! The book window draws a spread from its frames (places in fractions of a page), the
//! story (a slot's words, a chapter's title), the edition (its captions, its pages' words)
//! and the library (a photo's shape, caption and subject). [`build`] reads the same four
//! and must show the same: where the two differ, the export is wrong.
//!
//! What the window shows and a print does not is left out: the numbers on photos and
//! captions, empty frames, placeholders, the inside of the cover.

use std::collections::HashMap;

use c1projects::book::{BookLayout, Laid, LaidFrame};
use c1projects::cover::{CoverLayout, CoverSide, LaidCoverPage};
use c1projects::crop::Crop;
use c1projects::edition::{CaptionMode, Content, Edition, Format, InsertKind, Rect};
use c1projects::{Doc, PlaceholderKind, SlotId, SlotKind};

use crate::{
    Align, Binding, ExportDoc, Item, MmRect, Page, Problem, SCHEMA, Side, SizeMm, Styles, TextRole, TextStyle, VAlign,
};

/// A photo as the library has it: what a book needs to place it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhotoInfo {
    /// Width by height in pixels, as shown (turned and cropped in the source).
    pub shown: Option<(u32, u32)>,
    /// Its caption in the source.
    pub caption: Option<String>,
    /// Where its subject is: a frame with no crop of its own is centred there.
    pub subject: Option<[f32; 2]>,
    /// Whether its picture can be had.
    pub available: bool,
}

/// How a book is turned into pages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Whether the pages the book numbers show their numbers (its *Page numbers* say which);
    /// off, none does.
    pub folios: bool,
    /// Whether photos at a page's edge go on into the bleed. They are enlarged a little for
    /// it; without, they are cut just as the book window shows them.
    pub bleed: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { folios: true, bleed: true }
    }
}

/// A book's pages, and what is wrong with them.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub doc: ExportDoc,
    pub problems: Vec<Problem>,
}

/// A frame's edge this close to the page's (mm) is on it: its photo goes on into the bleed.
const AT_EDGE_MM: f64 = 0.5;

/// The shape photos are taken to have while theirs is not known (as the book window does).
const UNKNOWN_ASPECT: f64 = 1.5;

/// Where a page's number stands (`.folio`): this far in from the outer edge and up from
/// the bottom, in fractions of the page.
const FOLIO_IN: f64 = 0.056;
const FOLIO_UP: f64 = 0.026;

/// The pages of the book `layout`, laid out from `edition` and the story `doc`, with the
/// photos `photos` (by key), called `title`.
pub fn build(
    layout: &BookLayout,
    edition: &Edition,
    doc: &Doc,
    photos: &HashMap<String, PhotoInfo>,
    title: &str,
    options: Options,
) -> Built {
    let format = &Format { bleed: if options.bleed { layout.format.bleed } else { 0.0 }, ..layout.format };
    let mut built = Built {
        doc: ExportDoc {
            schema: SCHEMA,
            title: title.to_owned(),
            binding: Binding::Left,
            styles: Styles::of_looks(&layout.looks),
            pages: Vec::new(),
        },
        problems: Vec::new(),
    };
    let styles = built.doc.styles.clone();
    let words = Words { edition, doc, photos, captions: layout.captions, styles: &styles, name: title };
    let edition_folios = &layout.folios;
    let mut cover = layout.cover.iter().flat_map(|c| &c.pages).zip(CoverSide::ALL);
    for (laid, side) in cover.by_ref().take(2) {
        let page = cover_page(laid, side, format, &words, &mut built.problems);
        built.doc.pages.push(page);
    }
    for spread in &layout.spreads {
        for side in 0..2 {
            // The inside of the cover is no page of the book.
            let Some(number) = spread.pages[side] else { continue };
            // Nor is the empty page that fills the last spread: it would cost a sheet more.
            if number > layout.page_count {
                continue;
            }
            let mut page = Page {
                trim: SizeMm { w: format.width, h: format.height },
                bleed: format.bleed,
                side: if side == 0 { Side::Left } else { Side::Right },
                number: Some(number),
                cover: false,
                items: Vec::new(),
            };
            for frame in &spread.frames {
                place(frame, spread, side, format, &words, &mut page, &mut built.problems);
            }
            if options.folios && spread.folios[side] {
                page.items.push(folio(
                    edition_folios.number(number),
                    side,
                    format,
                    &built.doc.styles,
                    edition_folios.at_top(),
                ));
            }
            built.doc.pages.push(page);
        }
    }
    for (laid, side) in cover {
        let page = cover_page(laid, side, format, &words, &mut built.problems);
        built.doc.pages.push(page);
    }
    built
}

/// The page `at` of the cover, laid out as `laid`: with no number, and called by its name
/// in what is wrong with it.
fn cover_page(
    laid: &LaidCoverPage,
    at: CoverSide,
    format: &Format,
    words: &Words<'_>,
    problems: &mut Vec<Problem>,
) -> Page {
    let side = at.side();
    let mut page = Page {
        trim: SizeMm { w: format.width, h: format.height },
        bleed: format.bleed,
        side: if side == 0 { Side::Left } else { Side::Right },
        number: None,
        cover: true,
        items: Vec::new(),
    };
    if let Some(shown) = &laid.photo {
        // Alone on its side of the open book: it bleeds on all four edges.
        // Round the outside, the back and the front lie open side by side.
        let around = laid.layout == CoverLayout::Around;
        let alone = [(side == 0 || around).then_some(0), (side == 1 || around).then_some(0)];
        let mut wrong = Vec::new();
        let item = photo(&shown.rect, shown.key.as_deref(), shown.crop, alone, side, format, words, None, &mut wrong);
        page.items.extend(item);
        problems.extend(wrong.into_iter().map(|p| Problem { what: format!("{}: {}", at.name(), p.what), ..p }));
    }
    for shown in laid.text.iter().chain(&laid.more) {
        let text = shown.text.as_deref().unwrap_or(words.name).trim_end().to_owned();
        if !text.is_empty() {
            let style = TextStyle::of_look(&shown.look);
            page.items.push(Item::Text {
                text,
                role: TextRole::Title,
                at: on_page(&shown.rect, side, format),
                align: style.align,
                valign: style.valign,
                style: Some(Box::new(style)),
            });
        }
    }
    page
}

/// Where the words of a book come from.
struct Words<'a> {
    edition: &'a Edition,
    doc: &'a Doc,
    photos: &'a HashMap<String, PhotoInfo>,
    /// Which captions the book shows (*Captions*).
    captions: CaptionMode,
    /// How each kind of text is set.
    styles: &'a Styles,
    /// The book's name.
    name: &'a str,
}

impl Words<'_> {
    fn slot(&self, id: SlotId) -> Option<&SlotKind> {
        self.doc.sequence.slots().find(|s| s.id == id).map(|s| &s.kind)
    }

    /// A chapter's title as the book shows it: its own, or "Part 3" for one with none
    /// (`chapterName` in the book window).
    fn title(&self, section: c1projects::SectionId) -> String {
        let sections = &self.doc.sequence.sections;
        let Some(at) = sections.iter().position(|s| s.id == section) else { return String::new() };
        let title = sections[at].title.trim();
        if title.is_empty() { format!("Part {}", at + 1) } else { title.to_owned() }
    }

    /// A slot's caption: the edition's own, else the source's, unless the book shows only
    /// the captions typed in it (`captionText` in the book window).
    fn caption(&self, slot: SlotId, key: Option<&str>) -> String {
        match self.edition.captions.get(&slot) {
            Some(own) => own.clone(),
            None if self.captions == CaptionMode::Typed => String::new(),
            None => key.and_then(|k| self.photos.get(k)).and_then(|p| p.caption.clone()).unwrap_or_default(),
        }
    }
}

/// Puts what `frame` shows on `page`, the page `side` of `spread`, if any of it is there.
#[allow(clippy::too_many_arguments)]
fn place(
    frame: &LaidFrame,
    spread: &Laid,
    side: usize,
    format: &Format,
    words: &Words<'_>,
    page: &mut Page,
    problems: &mut Vec<Problem>,
) {
    // A text the book hides, or one with no words, prints nothing.
    let set = |text: String, role: TextRole| {
        let text = text.trim_end().to_owned();
        let mut own = frame.look.as_ref().map(TextStyle::of_look).filter(|s| s != words.styles.of(role));
        // A caption set on a photo gets a box behind its words, unless its style has one.
        let r = &frame.rect;
        let on_photo = spread.frames.iter().any(|g| {
            let q = &g.rect;
            matches!(g.content, Content::Slot { .. })
                && r.x < q.x + q.w
                && q.x < r.x + r.w
                && r.y < q.y + q.h
                && q.y < r.y + r.h
        });
        // (A box set to none, `#…00`, is a choice too: no box.)
        let set_back = frame.look.as_ref().is_some_and(|l| l.back.is_some());
        if role == TextRole::Caption && on_photo && !set_back {
            let base = own.clone().unwrap_or_else(|| words.styles.of(role).clone());
            own = Some(TextStyle { back: Some(crate::ON_PHOTO), ..base });
        }
        let style = own.as_ref().unwrap_or_else(|| words.styles.of(role));
        // A caption starts at its box's top and runs down as far as its words need (as the
        // book window draws it): it has no up-and-down place in its box.
        let valign = if role == TextRole::Caption { VAlign::Top } else { style.valign };
        let align = style.align;
        (frame.rect.side() == side && !text.is_empty() && !frame.hidden).then(|| Item::Text {
            text,
            role,
            at: on_page(&frame.rect, side, format),
            align,
            valign,
            style: own.map(Box::new),
        })
    };
    let item = match &frame.content {
        Content::Slot { slot } => match words.slot(*slot) {
            Some(SlotKind::Text { text }) => set(text.clone(), TextRole::Text),
            Some(SlotKind::Placeholder { kind: PlaceholderKind::Wanted, label }) => {
                if frame.rect.side() == side {
                    let what = if label.trim().is_empty() {
                        "a photo still wanted".into()
                    } else {
                        format!("“{}”", label.trim())
                    };
                    problems.push(Problem::warning(page.number, format!("An empty frame: {what}")));
                }
                None
            }
            Some(SlotKind::Photo { .. }) => photo(
                &frame.rect,
                frame.key.as_deref(),
                frame.crop,
                spread.pages,
                side,
                format,
                words,
                page.number,
                problems,
            ),
            _ => None,
        },
        Content::Section { section } => set(words.title(*section), TextRole::Title),
        Content::Text { text, added } => set(text.clone(), if *added { TextRole::Added } else { TextRole::Text }),
        Content::Insert { insert } => words
            .edition
            .inserts()
            .iter()
            .find(|i| i.id == *insert && i.kind == InsertKind::Text)
            .and_then(|i| set(i.text.clone(), TextRole::Text)),
        Content::Caption { slot } => set(words.caption(*slot, frame.key.as_deref()), TextRole::Caption),
        Content::Empty | Content::Unknown => None,
    };
    page.items.extend(item);
}

/// The photo `key` in the frame `r`, cropped as `crop`, as the page `side` of an open book
/// of the pages `open` sees it (`number`: that page's); none where the frame is not on that
/// page, or the photo cannot be had.
#[allow(clippy::too_many_arguments)]
fn photo(
    r: &Rect,
    key: Option<&str>,
    crop: Option<Crop>,
    open: [Option<u32>; 2],
    side: usize,
    format: &Format,
    words: &Words<'_>,
    number: Option<u32>,
    problems: &mut Vec<Problem>,
) -> Option<Item> {
    // The frame on the spread, in mm from the left page's corner, let into the bleed
    // where it stands on an outer edge.
    let (w, h, bleed) = (format.width, format.height, format.bleed);
    let (mut x0, mut y0, mut x1, mut y1) = (r.x * w, r.y * h, (r.x + r.w) * w, (r.y + r.h) * h);
    // The spread's outer edges: its left one is no page's when the left is the cover's inside.
    let left_edge = if open[0].is_some() { 0.0 } else { w };
    let right_edge = if open[1].is_some() { 2.0 * w } else { w };
    if (x0 - left_edge).abs() <= AT_EDGE_MM {
        x0 = left_edge - bleed;
    }
    if (x1 - right_edge).abs() <= AT_EDGE_MM {
        x1 = right_edge + bleed;
    }
    if y0.abs() <= AT_EDGE_MM {
        y0 = -bleed;
    }
    if (y1 - h).abs() <= AT_EDGE_MM {
        y1 = h + bleed;
    }
    let on_spread = MmRect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
    // This page with its bleed, on the spread; at the spine the other page begins.
    let origin = side as f64 * w;
    let mut sheet = MmRect { x: origin - bleed, y: -bleed, w: w + 2.0 * bleed, h: h + 2.0 * bleed };
    let other = if side == 0 { open[1] } else { open[0] };
    if other.is_some() {
        sheet = if side == 0 { MmRect { w: w + bleed, ..sheet } } else { MmRect { x: origin, w: w + bleed, ..sheet } };
    }
    let clip = on_spread.within(&sheet)?;
    // The page that holds the frame's middle speaks for it.
    let speaks = r.side() == side;
    let Some(key) = key else {
        if speaks {
            problems.push(Problem::warning(number, "A frame whose photo is missing"));
        }
        return None;
    };
    let info = words.photos.get(key);
    if !info.is_some_and(|p| p.available) {
        if speaks {
            problems.push(Problem::warning(number, format!("The library no longer has the photo {key}")));
        }
        return None;
    }
    let aspect = info.and_then(|p| p.shown).map_or(UNKNOWN_ASPECT, |(pw, ph)| f64::from(pw) / f64::from(ph.max(1)));
    let shape = on_spread.w / on_spread.h;
    let crop = crop.unwrap_or_else(|| Crop::centred(info.and_then(|p| p.subject))).clamped(aspect, shape);
    let p = crop.placement(aspect, shape);
    let whole = MmRect {
        x: on_spread.x + p.left * on_spread.w,
        y: on_spread.y + p.top * on_spread.h,
        w: p.w * on_spread.w,
        h: p.h * on_spread.h,
    };
    Some(Item::Image { key: key.to_owned(), clip: clip.moved(-origin, 0.0), photo: whole.moved(-origin, 0.0) })
}

/// A place on a spread as the page `side` sees it, in mm.
fn on_page(r: &Rect, side: usize, format: &Format) -> MmRect {
    MmRect {
        x: (r.x - side as f64) * format.width,
        y: r.y * format.height,
        w: r.w * format.width,
        h: r.h * format.height,
    }
}

/// The number of the page `side`, at its bottom (`top`: its head): at its outer corner, its
/// inner one or its middle, as the page numbers' style says.
fn folio(number: u32, side: usize, format: &Format, styles: &Styles, top: bool) -> Item {
    let (w, h) = (format.width, format.height);
    let line = styles.folio.size_pt * styles.folio.leading / crate::PT_PER_MM;
    let width = w * (1.0 - 2.0 * FOLIO_IN);
    let (outer, inner) = if side == 0 { (Align::Start, Align::End) } else { (Align::End, Align::Start) };
    Item::Text {
        text: number.to_string(),
        role: TextRole::Folio,
        at: MmRect {
            x: w * FOLIO_IN,
            y: if top { h * FOLIO_UP } else { h * (1.0 - FOLIO_UP) - line },
            w: width,
            h: line,
        },
        align: match styles.folio.align {
            Align::Centre => Align::Centre,
            Align::End => inner,
            Align::Start | Align::Justify => outer,
        },
        valign: if top { VAlign::Top } else { VAlign::Bottom },
        style: None,
    }
}

#[cfg(test)]
mod tests {
    use c1projects::book::{self, Pairs};
    use c1projects::edition::{EditionOp, PageDefault};
    use c1projects::{FirstPage, Op, PhotoRef, SectionId, Slot, VersionId, apply};

    use super::*;
    use crate::Level;

    /// A story of `n` photos in one chapter called `title`, and the photos' details.
    fn story(n: usize, title: &str) -> (Doc, HashMap<String, PhotoInfo>) {
        let section = SectionId::new();
        let mut doc = Doc::new(section);
        let photos = (0..n).map(|i| PhotoRef { key: format!("k{i}"), name: format!("P{i}.jpg") }).collect();
        let slots =
            (0..n).map(|i| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("k{i}")), note: String::new() });
        let ops = vec![
            Op::AddPhotos { photos },
            Op::RenameSection { id: section, title: title.to_owned() },
            Op::InsertSlots { section, after: None, slots: slots.collect() },
        ];
        apply(&mut doc, &ops).unwrap();
        let info = (0..n)
            .map(|i| {
                let info = PhotoInfo { shown: Some((6000, 4000)), available: true, ..PhotoInfo::default() };
                (format!("k{i}"), info)
            })
            .collect();
        (doc, info)
    }

    fn book_of(default: PageDefault) -> Edition {
        let mut edition = Edition::book(VersionId::new());
        c1projects::edition::apply(&mut edition, &[EditionOp::SetDefaultLayout { layout: default }]).unwrap();
        edition
    }

    fn built(edition: &Edition, doc: &Doc, photos: &HashMap<String, PhotoInfo>, first: FirstPage) -> Built {
        let pairs = Pairs { first_page: first, ..Pairs::default() };
        let layout = book::layout(edition, doc, pairs);
        build(&layout, edition, doc, photos, "Zine", Options::default())
    }

    fn images(page: &Page) -> Vec<(&MmRect, &MmRect)> {
        page.items
            .iter()
            .filter_map(|i| match i {
                Item::Image { clip, photo, .. } => Some((clip, photo)),
                Item::Text { .. } => None,
            })
            .collect()
    }

    fn texts(page: &Page, role: TextRole) -> Vec<&str> {
        page.items
            .iter()
            .filter_map(|i| match i {
                Item::Text { text, role: r, .. } if *r == role => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_cover_goes_round_the_pages_with_no_numbers() {
        use c1projects::cover::{Cover, CoverPage};
        let (doc, mut photos) = story(4, "");
        let mut edition = book_of(PageDefault::Margin);
        let page = |layout| CoverPage { layout, ..CoverPage::default() };
        let cover = Cover {
            inside_back: CoverPage { text: Some("Thanks".into()), ..page(CoverLayout::Title) },
            back: page(CoverLayout::Full),
            ..Cover::default()
        };
        let op = EditionOp::SetCover { cover: Some(Box::new(cover)) };
        c1projects::edition::apply(&mut edition, &[op]).unwrap();
        let out = built(&edition, &doc, &photos, FirstPage::Right).doc.pages;
        assert_eq!(out.len(), 8);
        let numbers: Vec<Option<u32>> = out.iter().map(|p| p.number).collect();
        assert_eq!(numbers, [None, None, Some(1), Some(2), Some(3), Some(4), None, None]);
        assert!(
            out.iter()
                .all(|p| p.cover == p.number.is_none() && (p.number.is_some() || texts(p, TextRole::Folio).is_empty()))
        );
        // The photo goes into the bleed on all four edges, the words on it are the book's name.
        let whole = MmRect { x: -3.0, y: -3.0, w: 246.0, h: 306.0 };
        assert_eq!(images(&out[0])[0].0, &whole);
        assert_eq!(images(&out[7])[0].0, &whole);
        assert_eq!((texts(&out[0], TextRole::Title), texts(&out[6], TextRole::Title)), (vec!["Zine"], vec!["Thanks"]));
        assert!(out[1].items.is_empty());
        assert_eq!(
            (out[0].side, out[1].side, out[6].side, out[7].side),
            (Side::Right, Side::Left, Side::Right, Side::Left)
        );
        // What is wrong with it is said by the page's name.
        photos.get_mut("k3").unwrap().available = false;
        let wrong = built(&edition, &doc, &photos, FirstPage::Right).problems;
        assert!(wrong.iter().any(|p| p.page.is_none() && p.what.starts_with("Back cover: ")), "{wrong:?}");
    }

    #[test]
    fn a_photo_round_the_cover_meets_at_the_fold() {
        use c1projects::cover::{Cover, CoverPage};
        let (doc, photos) = story(4, "");
        let mut edition = book_of(PageDefault::Margin);
        let front = CoverPage { layout: CoverLayout::Around, ..CoverPage::default() };
        let op = EditionOp::SetCover { cover: Some(Box::new(Cover { front, ..Cover::default() })) };
        c1projects::edition::apply(&mut edition, &[op]).unwrap();
        let out = built(&edition, &doc, &photos, FirstPage::Right).doc.pages;
        let (front, back) = (images(&out[0])[0], images(&out[7])[0]);
        // Into the bleed on the outside, to the fold and no further at it.
        assert_eq!(front.0, &MmRect { x: 0.0, y: -3.0, w: 243.0, h: 306.0 });
        assert_eq!(back.0, &MmRect { x: -3.0, y: -3.0, w: 243.0, h: 306.0 });
        // The same photo, a page's width further on.
        assert!((back.1.x - front.1.x - 240.0).abs() < 1e-6 && (back.1.w - front.1.w).abs() < 1e-6);
        assert_eq!((texts(&out[0], TextRole::Title), texts(&out[7], TextRole::Title)), (vec!["Zine"], vec![]));
    }

    #[test]
    fn pages_come_in_reading_order_without_the_inside_of_the_cover() {
        let (doc, photos) = story(5, "");
        let edition = book_of(PageDefault::Margin);
        let out = built(&edition, &doc, &photos, FirstPage::Right);
        let numbers: Vec<u32> = out.doc.pages.iter().filter_map(|p| p.number).collect();
        assert_eq!(numbers, (1..=numbers.len() as u32).collect::<Vec<_>>());
        assert_eq!(out.doc.pages[0].side, Side::Right, "a book that starts on the right has no left page first");
        assert_eq!(out.doc.pages[1].side, Side::Left);
        let shown: usize = out.doc.pages.iter().map(|p| images(p).len()).sum();
        assert_eq!(shown, 5);
        assert!(out.problems.iter().all(|p| p.level == Level::Note), "{:?}", out.problems);
    }

    #[test]
    fn the_empty_page_that_fills_the_last_spread_is_not_exported() {
        for (photos_of, pages) in [(3, 3), (4, 4)] {
            let (doc, photos) = story(photos_of, "");
            let out = built(&book_of(PageDefault::Margin), &doc, &photos, FirstPage::Right);
            assert_eq!(out.doc.pages.len(), pages);
        }
        // Four pages are one sheet, folded once.
        let (doc, photos) = story(4, "");
        let out = built(&book_of(PageDefault::Margin), &doc, &photos, FirstPage::Right);
        let run = crate::impose::print_run(&out.doc, crate::impose::Imposition::Booklet).unwrap();
        assert_eq!((run.papers, run.blanks_last), (1, 0));
    }

    #[test]
    fn a_photo_within_the_margins_is_cut_to_its_frame_and_keeps_its_shape() {
        let (doc, photos) = story(1, "");
        let edition = book_of(PageDefault::Margin);
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let page = out.doc.pages.iter().find(|p| !images(p).is_empty()).unwrap();
        let (clip, photo) = images(page)[0];
        let f = Format::default();
        // The left page: outer margin at the left, inner at the right.
        assert!((clip.x - f.margins.outer).abs() < 1e-6 && (clip.y - f.margins.top).abs() < 1e-6);
        assert!((clip.w - (f.width - f.margins.outer - f.margins.inner)).abs() < 1e-6);
        assert!((photo.w / photo.h - 1.5).abs() < 1e-6, "the photo is never stretched");
        // It covers its frame: the frame is upright, so the photo is as high and wider.
        assert!((photo.h - clip.h).abs() < 1e-6 && photo.w > clip.w);
        assert!(photo.x <= clip.x + 1e-6 && photo.right() >= clip.right() - 1e-6);
    }

    #[test]
    fn a_full_page_photo_runs_into_the_bleed_but_not_over_the_spine() {
        let (doc, photos) = story(2, "");
        let edition = book_of(PageDefault::Full);
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let f = Format::default();
        let left = out.doc.pages.iter().find(|p| p.side == Side::Left && !images(p).is_empty()).unwrap();
        let (clip, _) = images(left)[0];
        assert_eq!((clip.x, clip.y), (-f.bleed, -f.bleed));
        assert!((clip.right() - f.width).abs() < 1e-6, "the facing page starts at the spine");
        assert!((clip.bottom() - (f.height + f.bleed)).abs() < 1e-6);
        let right = out.doc.pages.iter().find(|p| p.side == Side::Right && !images(p).is_empty()).unwrap();
        let (clip, _) = images(right)[0];
        assert!(clip.x.abs() < 1e-6 && (clip.right() - (f.width + f.bleed)).abs() < 1e-6);
    }

    #[test]
    fn without_bleed_a_full_page_photo_is_cut_as_the_window_shows_it() {
        let (doc, photos) = story(1, "");
        let edition = book_of(PageDefault::Full);
        let pairs = Pairs { first_page: FirstPage::Left, ..Pairs::default() };
        let layout = book::layout(&edition, &doc, pairs);
        let out = build(&layout, &edition, &doc, &photos, "Zine", Options { bleed: false, ..Options::default() });
        let page = out.doc.pages.iter().find(|p| !images(p).is_empty()).unwrap();
        let (clip, photo) = images(page)[0];
        let f = Format::default();
        assert!(f.bleed > 0.0 && page.bleed == 0.0);
        assert!(clip.x.abs() < 1e-6 && clip.y.abs() < 1e-6);
        assert!((clip.w - f.width).abs() < 1e-6 && (clip.h - f.height).abs() < 1e-6);
        assert!((photo.h - f.height).abs() < 1e-6, "as high as the page, not as the page and its bleed");
    }

    #[test]
    fn a_photo_across_the_spread_is_one_picture_on_two_pages() {
        let (doc, photos) = story(1, "");
        let mut edition = book_of(PageDefault::Margin);
        let pairs = Pairs { first_page: FirstPage::Left, ..Pairs::default() };
        let laid = book::layout(&edition, &doc, pairs);
        let spread = laid.spreads.iter().find(|s| !s.frames.is_empty()).unwrap();
        let ops = book::plan(
            &edition,
            &doc,
            pairs,
            &[book::Action::SetTemplate {
                spread: spread.id,
                side: book::Side::Left,
                template: c1projects::edition::Template::Spread,
            }],
        )
        .unwrap();
        c1projects::edition::apply(&mut edition, &ops).unwrap();
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let f = Format::default();
        let (left, right) = (&out.doc.pages[0], &out.doc.pages[1]);
        let ((lc, lp), (rc, rp)) = (images(left)[0], images(right)[0]);
        assert!((lc.right() - f.width).abs() < 1e-6 && rc.x.abs() < 1e-6, "each page shows its half");
        assert!((lp.x - rp.x - f.width).abs() < 1e-6, "the same picture, a page further left on the right page");
        assert_eq!((lp.w, lp.h), (rp.w, rp.h));
        assert!((lp.w - 2.0 * (f.width + f.bleed)).abs() < 1.0 || lp.h >= f.height + 2.0 * f.bleed - 1e-6);
    }

    #[test]
    fn titles_captions_and_folios_are_words_on_their_pages() {
        let (doc, mut photos) = story(2, "Harbour");
        photos.get_mut("k0").unwrap().caption = Some("Three boats \n".into());
        let mut edition = book_of(PageDefault::Margin);
        let every = c1projects::text::Folios::default();
        c1projects::edition::apply(&mut edition, &[EditionOp::SetFolios { folios: every }]).unwrap();
        let second = doc.sequence.slots().nth(1).unwrap().id;
        edition.captions.insert(second, "Kept in this book".into());
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let all = |role| out.doc.pages.iter().flat_map(|p| texts(p, role)).collect::<Vec<_>>();
        assert_eq!(all(TextRole::Title), ["Harbour"]);
        assert_eq!(all(TextRole::Caption), ["Three boats", "Kept in this book"]);
        let folios = all(TextRole::Folio);
        assert_eq!(folios.len(), out.doc.pages.len());
        assert_eq!(folios[0], "1");
        // A page number stands at the outer edge.
        for page in &out.doc.pages {
            let folio = page.items.iter().find_map(|i| match i {
                Item::Text { role: TextRole::Folio, align, .. } => Some(*align),
                _ => None,
            });
            assert_eq!(folio, Some(if page.side == Side::Left { Align::Start } else { Align::End }));
        }
    }

    #[test]
    fn page_numbers_count_on_from_the_start_set_and_stand_at_the_head_when_asked() {
        use c1projects::text::{FolioAt, Folios};
        let (doc, photos) = story(2, "Harbour");
        let mut edition = book_of(PageDefault::Margin);
        let folios = Folios { start: Some(11), at: Some(FolioAt::Top), ..Folios::default() };
        c1projects::edition::apply(&mut edition, &[EditionOp::SetFolios { folios }]).unwrap();
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        for page in &out.doc.pages {
            let Some((text, at, valign)) = page.items.iter().find_map(|i| match i {
                Item::Text { role: TextRole::Folio, text, at, valign, .. } => Some((text.clone(), *at, *valign)),
                _ => None,
            }) else {
                continue;
            };
            assert_eq!(text, (page.number.unwrap() + 10).to_string());
            assert!(at.y < page.trim.h / 4.0 && valign == VAlign::Top, "{at:?}");
        }
        assert!(out.doc.pages.iter().any(|p| !texts(p, TextRole::Folio).is_empty()));
    }

    #[test]
    fn pages_show_the_numbers_the_book_shows_and_its_styles() {
        use c1projects::text::{Align as A, Folios, TextSize, TextStyle, TextStyles};
        let (doc, photos) = story(2, "Harbour");
        let mut edition = book_of(PageDefault::Margin);
        // A new book leaves the title page unnumbered.
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let numbered = |out: &Built| out.doc.pages.iter().filter(|p| !texts(p, TextRole::Folio).is_empty()).count();
        let titled = out.doc.pages.iter().filter(|p| !texts(p, TextRole::Title).is_empty()).count();
        assert_eq!(titled, 1);
        assert!(
            out.doc.pages.iter().all(|p| texts(p, TextRole::Title).is_empty() || texts(p, TextRole::Folio).is_empty())
        );
        assert!(numbered(&out) > 0);
        let styles = TextStyles {
            caption: c1projects::text::CaptionKind {
                style: TextStyle {
                    font: Some("Inter".into()),
                    size: Some(TextSize::Pt(7.5)),
                    colour: Some("#102030".into()),
                    align: Some(A::Justify),
                    ..TextStyle::default()
                },
                ..Default::default()
            },
            folio: TextStyle { align: Some(A::Centre), ..TextStyle::default() },
            ..TextStyles::default()
        };
        let off = Folios { show: false, ..Folios::default() };
        c1projects::edition::apply(&mut edition, &[EditionOp::SetTextStyles { styles: Box::new(styles) }]).unwrap();
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let caption = &out.doc.styles.caption;
        assert_eq!((caption.families[0].as_str(), caption.size_pt, caption.colour), ("Inter", 7.5, [0x10, 0x20, 0x30]));
        assert_eq!(caption.families[1], "Georgia", "then the book window's fonts");
        assert!(out.doc.pages.iter().flat_map(|p| &p.items).all(|i| match i {
            Item::Text { role: TextRole::Caption, align, .. } => *align == Align::Justify,
            Item::Text { role: TextRole::Folio, align, .. } => *align == Align::Centre,
            _ => true,
        }));
        c1projects::edition::apply(&mut edition, &[EditionOp::SetFolios { folios: off }]).unwrap();
        assert_eq!(numbered(&built(&edition, &doc, &photos, FirstPage::Left)), 0);
    }

    #[test]
    fn a_text_of_its_own_look_prints_so_and_a_hidden_one_not_at_all() {
        use c1projects::text::{TextOf, TextOwn, TextSize, TextStyle as Own};
        let (doc, mut photos) = story(2, "Harbour");
        photos.get_mut("k0").unwrap().caption = Some("Boats".into());
        photos.get_mut("k1").unwrap().caption = Some("Taxis".into());
        let mut edition = book_of(PageDefault::Margin);
        let slots: Vec<_> = doc.sequence.slots().map(|s| s.id).collect();
        let own = |slot, size: f64, hidden| {
            let style = Own { size: Some(TextSize::Pt(size)), colour: Some("#aa0000".into()), ..Own::default() };
            EditionOp::SetTextOwn { own: Box::new(TextOwn { of: TextOf::Caption { slot }, style, hidden }) }
        };
        c1projects::edition::apply(&mut edition, &[own(slots[0], 11.0, false), own(slots[1], 9.0, true)]).unwrap();
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let captions: Vec<_> = out
            .doc
            .pages
            .iter()
            .flat_map(|p| &p.items)
            .filter_map(|i| match i {
                Item::Text { text, role: TextRole::Caption, style, .. } => Some((text.as_str(), style.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(captions.len(), 1, "the hidden one is left out");
        let style = captions[0].1.as_ref().expect("a style of its own");
        assert_eq!((captions[0].0, style.size_pt, style.colour), ("Boats", 11.0, [0xaa, 0, 0]));
        assert!(
            out.doc.pages.iter().flat_map(|p| &p.items).all(|i| match i {
                Item::Text { role: TextRole::Title, style, .. } => style.is_none(),
                _ => true,
            }),
            "the others keep their role's"
        );
    }

    #[test]
    fn an_untitled_chapter_is_named_by_its_place() {
        let (doc, photos) = story(1, " ");
        let edition = book_of(PageDefault::Margin);
        let styles = Styles::of_book(240.0, 300.0);
        let words = Words {
            edition: &edition,
            doc: &doc,
            photos: &photos,
            captions: CaptionMode::FromC1,
            styles: &styles,
            name: "",
        };
        assert_eq!(words.title(doc.sequence.sections[0].id), "Part 1");
    }

    #[test]
    fn a_book_of_typed_captions_prints_only_those_typed_in_it() {
        let (doc, mut photos) = story(2, "Harbour");
        photos.get_mut("k0").unwrap().caption = Some("From Capture One".into());
        photos.get_mut("k1").unwrap().caption = Some("Also from Capture One".into());
        let mut edition = book_of(PageDefault::Margin);
        let second = doc.sequence.slots().nth(1).unwrap().id;
        edition.captions.insert(second, "Typed here".into());
        let captions = |edition: &Edition| {
            let out = built(edition, &doc, &photos, FirstPage::Left);
            out.doc.pages.iter().flat_map(|p| texts(p, TextRole::Caption)).map(str::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(captions(&edition), ["From Capture One", "Typed here"]);
        c1projects::edition::apply(&mut edition, &[EditionOp::SetCaptionMode { mode: CaptionMode::Typed }]).unwrap();
        assert_eq!(captions(&edition), ["Typed here"], "as the book window shows it");
        c1projects::edition::apply(&mut edition, &[EditionOp::SetCaptionMode { mode: CaptionMode::None }]).unwrap();
        assert!(captions(&edition).is_empty());
    }

    #[test]
    fn a_caption_on_a_photo_gets_a_light_box_behind_it_and_one_below_none() {
        let (doc, mut photos) = story(2, "Harbour");
        for p in photos.values_mut() {
            p.caption = Some("Red taxis".into());
        }
        let backs = |default: PageDefault| {
            let out = built(&book_of(default), &doc, &photos, FirstPage::Left);
            let styles = out.doc.styles.clone();
            out.doc
                .pages
                .iter()
                .flat_map(|p| p.items.clone())
                .filter_map(|i| match i {
                    Item::Text { role: TextRole::Caption, style, .. } => {
                        Some(styles.of_text(TextRole::Caption, &style).back)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let on = backs(PageDefault::Full);
        assert!(!on.is_empty() && on.iter().all(|b| *b == Some(crate::ON_PHOTO)), "{on:?}");
        let below = backs(PageDefault::Margin);
        assert!(!below.is_empty() && below.iter().all(Option::is_none), "{below:?}");
        // One caption's box turned off (#…00): none in the export either.
        let mut edition = book_of(PageDefault::Full);
        let slot = doc.sequence.slots().next().unwrap().id;
        let own = c1projects::text::TextStyle { back: Some("#ffffff00".into()), ..Default::default() };
        let op = EditionOp::SetTextOwn {
            own: Box::new(c1projects::text::TextOwn {
                of: c1projects::text::TextOf::Caption { slot },
                style: own,
                hidden: false,
            }),
        };
        c1projects::edition::apply(&mut edition, &[op]).unwrap();
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let styles = out.doc.styles.clone();
        let backs: Vec<_> = out
            .doc
            .pages
            .iter()
            .flat_map(|p| p.items.clone())
            .filter_map(|i| match i {
                Item::Text { role: TextRole::Caption, style, .. } => {
                    Some(styles.of_text(TextRole::Caption, &style).back)
                }
                _ => None,
            })
            .collect();
        assert_eq!(backs.iter().filter(|b| b.is_none()).count(), 1, "{backs:?}");
    }

    #[test]
    fn captions_are_as_large_as_the_book_window_shows_them() {
        // `captionFont` in BookEditor.svelte, worked out for each format: 1.2 cqw at most,
        // smaller on low pages; a cqw is a hundredth of the spread (two pages) wide.
        for (w, h, cqw) in [
            (240.0, 300.0, 0.731),
            (148.0, 210.0, 0.861),
            (182.0, 257.0, 0.855),
            (300.0, 210.0, 0.308),
            (100.0, 300.0, 1.2),
            // A strip far wider than high: still a size a caption can be set in.
            (600.0, 150.0, 0.1),
        ] {
            let styles = Styles::of_book(w, h);
            let pt = cqw / 100.0 * 2.0 * w * crate::PT_PER_MM;
            assert!(
                (styles.caption.size_pt - pt).abs() < 1e-9,
                "{w}x{h}: {} pt, the window {pt} pt",
                styles.caption.size_pt
            );
        }
        let (doc, photos) = story(1, "");
        let edition = book_of(PageDefault::Margin);
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let f = Format::default();
        assert_eq!(out.doc.styles, Styles::of_book(f.width, f.height), "a book's export takes its page's height too");
    }

    #[test]
    fn a_photo_the_library_lost_is_reported() {
        let (doc, mut photos) = story(2, "");
        photos.get_mut("k0").unwrap().available = false;
        let edition = book_of(PageDefault::Margin);
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let shown: usize = out.doc.pages.iter().map(|p| images(p).len()).sum();
        assert_eq!(shown, 1, "a lost photo is left out");
        assert_eq!(out.problems.len(), 1, "{:?}", out.problems);
        assert!(
            out.problems.iter().any(|p| p.level == Level::Warning && p.what.contains("no longer has the photo k0"))
        );
        assert!(out.problems.iter().all(|p| p.page.is_some()));
    }
}
