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
use c1projects::crop::{Crop, Placement};
use c1projects::edition::{Content, Edition, Format, InsertKind, Rect};
use c1projects::{Doc, PlaceholderKind, SlotId, SlotKind};

use crate::{Align, Binding, ExportDoc, Item, MmRect, Page, Problem, SCHEMA, Side, SizeMm, Styles, TextRole, VAlign};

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
    /// The long edge, in pixels, of the pictures the writer will get (a preview's): photos
    /// that print soft at that size are reported. None: not checked.
    pub image_edge: Option<u32>,
    /// Whether pages show their numbers, as the book window does.
    pub folios: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { image_edge: None, folios: true }
    }
}

/// A book's pages, and what is wrong with them.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub doc: ExportDoc,
    pub problems: Vec<Problem>,
}

/// Below this many pixels per inch a photo prints soft (`SOFT_PPI` in the book window).
pub const SOFT_PPI: f64 = 200.0;

/// A frame's edge this close to the page's (mm) is on it: its photo goes on into the bleed.
const AT_EDGE_MM: f64 = 0.5;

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
    let format = &layout.format;
    let mut built = Built {
        doc: ExportDoc {
            schema: SCHEMA,
            title: title.to_owned(),
            binding: Binding::Left,
            styles: Styles::of_book(format.width),
            pages: Vec::new(),
        },
        problems: Vec::new(),
    };
    let words = Words { edition, doc, photos };
    for spread in &layout.spreads {
        for side in 0..2 {
            // The inside of the cover is no page of the book.
            let Some(number) = spread.pages[side] else { continue };
            let mut page = Page {
                trim: SizeMm { w: format.width, h: format.height },
                bleed: format.bleed,
                side: if side == 0 { Side::Left } else { Side::Right },
                number: Some(number),
                items: Vec::new(),
            };
            for frame in &spread.frames {
                place(frame, spread, side, format, &words, options, &mut page, &mut built.problems);
            }
            if options.folios {
                page.items.push(folio(number, side, format, &built.doc.styles));
            }
            built.doc.pages.push(page);
        }
    }
    built
}

/// Where the words of a book come from.
struct Words<'a> {
    edition: &'a Edition,
    doc: &'a Doc,
    photos: &'a HashMap<String, PhotoInfo>,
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

    /// A slot's caption: the edition's own, else the source's.
    fn caption(&self, slot: SlotId, key: Option<&str>) -> String {
        match self.edition.captions.get(&slot) {
            Some(own) => own.clone(),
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
    options: Options,
    page: &mut Page,
    problems: &mut Vec<Problem>,
) {
    let text = |text: String, role: TextRole, align: Align, valign: VAlign| {
        let text = text.trim_end().to_owned();
        (frame.rect.side() == side && !text.is_empty()).then(|| Item::Text {
            text,
            role,
            at: on_page(&frame.rect, side, format),
            align,
            valign,
        })
    };
    let centred = |words: String, role: TextRole| text(words, role, Align::Centre, VAlign::Middle);
    let item = match &frame.content {
        Content::Slot { slot } => match words.slot(*slot) {
            Some(SlotKind::Text { text }) => centred(text.clone(), TextRole::Text),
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
            Some(SlotKind::Photo { .. }) => photo(frame, spread, side, format, words, options, page, problems),
            _ => None,
        },
        Content::Section { section } => centred(words.title(*section), TextRole::Title),
        Content::Text { text } => centred(text.clone(), TextRole::Text),
        Content::Insert { insert } => words
            .edition
            .inserts()
            .iter()
            .find(|i| i.id == *insert && i.kind == InsertKind::Text)
            .and_then(|i| centred(i.text.clone(), TextRole::Text)),
        Content::Caption { slot } => {
            text(words.caption(*slot, frame.key.as_deref()), TextRole::Caption, Align::Start, VAlign::Top)
        }
        Content::Empty | Content::Unknown => None,
    };
    page.items.extend(item);
}

/// The photo `frame` shows, as the page `side` sees it; none where the frame is not on
/// that page, or the photo cannot be had.
#[allow(clippy::too_many_arguments)]
fn photo(
    frame: &LaidFrame,
    spread: &Laid,
    side: usize,
    format: &Format,
    words: &Words<'_>,
    options: Options,
    page: &Page,
    problems: &mut Vec<Problem>,
) -> Option<Item> {
    // The frame on the spread, in mm from the left page's corner, as the window shows it.
    let (w, h, bleed) = (format.width, format.height, format.bleed);
    let r = &frame.rect;
    let (mut x0, mut y0, mut x1, mut y1) = (r.x * w, r.y * h, (r.x + r.w) * w, (r.y + r.h) * h);
    let on_spread = MmRect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
    // A frame that only touches this page (it ends at the spine, on the other page) is not on it.
    let origin = side as f64 * w;
    if x1.min(origin + w) - x0.max(origin) <= AT_EDGE_MM {
        return None;
    }
    // Where it stands on an edge of this page it is let into the bleed: on the spread's
    // outer edges (its left one is no page's when the left is the cover's inside), and at
    // the spine when it ends there, so a page cut on all four sides has no white edge. A
    // frame across the spine goes on under the cut of each page, as the same picture.
    let left_edge = if spread.pages[0].is_some() { 0.0 } else { w };
    let right_edge = if spread.pages[1].is_some() { 2.0 * w } else { w };
    if (x0 - left_edge).abs() <= AT_EDGE_MM || (side == 1 && (x0 - w).abs() <= AT_EDGE_MM) {
        x0 -= bleed;
    }
    if (x1 - right_edge).abs() <= AT_EDGE_MM || (side == 0 && (x1 - w).abs() <= AT_EDGE_MM) {
        x1 += bleed;
    }
    if y0.abs() <= AT_EDGE_MM {
        y0 = -bleed;
    }
    if (y1 - h).abs() <= AT_EDGE_MM {
        y1 = h + bleed;
    }
    let reach = MmRect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
    // This page with its bleed all round, on the spread: what lies beside it on a sheet
    // is the imposition's to keep it off.
    let sheet = MmRect { x: origin - bleed, y: -bleed, w: w + 2.0 * bleed, h: h + 2.0 * bleed };
    let clip = reach.within(&sheet)?;
    // The page that holds the frame's middle speaks for it.
    let speaks = r.side() == side;
    let Some(key) = frame.key.as_deref() else {
        if speaks {
            problems.push(Problem::warning(page.number, "A frame whose photo is missing"));
        }
        return None;
    };
    let info = words.photos.get(key);
    if !info.is_some_and(|p| p.available) {
        if speaks {
            problems.push(Problem::warning(page.number, format!("The library no longer has the photo {key}")));
        }
        return None;
    }
    // The crop is fitted to the frame as the window shows it, so the cut page shows the
    // same; only a photo with nothing to spare past the frame is enlarged, about the
    // frame's middle, to fill the bleed. A photo of unknown shape is given its frame's:
    // the writer, which sees the picture, covers that with it (as the window does).
    let shape = on_spread.w / on_spread.h;
    let aspect = info.and_then(|p| p.shown).map_or(shape, |(pw, ph)| f64::from(pw) / f64::from(ph.max(1)));
    let crop = frame.crop.unwrap_or_else(|| Crop::centred(info.and_then(|p| p.subject))).clamped(aspect, shape);
    let p = covering(crop.placement(aspect, shape), &on_spread, &reach);
    let whole = MmRect {
        x: on_spread.x + p.left * on_spread.w,
        y: on_spread.y + p.top * on_spread.h,
        w: p.w * on_spread.w,
        h: p.h * on_spread.h,
    };
    if speaks && let (Some(edge), Some((pw, ph))) = (options.image_edge, info.and_then(|p| p.shown)) {
        let scale = (f64::from(edge) / f64::from(pw.max(ph).max(1))).min(1.0);
        let ppi = f64::from(pw) * scale / (whole.w / 25.4);
        if ppi < SOFT_PPI {
            problems.push(Problem::note(
                page.number,
                format!("A photo prints at {} ppi, which may look soft", ppi.round()),
            ));
        }
    }
    Some(Item::Image { key: key.to_owned(), clip: clip.moved(-origin, 0.0), photo: whole.moved(-origin, 0.0) })
}

/// `p`, a photo's place in the frame `on`, enlarged about the frame's middle by as little
/// as makes the photo cover `reach`, the frame let into the bleed.
fn covering(p: Placement, on: &MmRect, reach: &MmRect) -> Placement {
    // Each side, in parts of the frame from its middle: how far the photo goes, and how far it must.
    let sides = [
        (0.5 - p.left, 0.5 + (on.x - reach.x) / on.w),
        (p.left + p.w - 0.5, 0.5 + (reach.right() - on.right()) / on.w),
        (0.5 - p.top, 0.5 + (on.y - reach.y) / on.h),
        (p.top + p.h - 0.5, 0.5 + (reach.bottom() - on.bottom()) / on.h),
    ];
    let by = sides.iter().filter(|(has, _)| *has > 0.0).map(|(has, needs)| needs / has).fold(1.0, f64::max);
    Placement { w: p.w * by, h: p.h * by, left: 0.5 - (0.5 - p.left) * by, top: 0.5 - (0.5 - p.top) * by }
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

/// The number of the page `side`, at its outer bottom corner.
fn folio(number: u32, side: usize, format: &Format, styles: &Styles) -> Item {
    let (w, h) = (format.width, format.height);
    let line = styles.folio.size_pt * styles.folio.leading / crate::PT_PER_MM;
    let width = w * (1.0 - 2.0 * FOLIO_IN);
    Item::Text {
        text: number.to_string(),
        role: TextRole::Folio,
        at: MmRect { x: w * FOLIO_IN, y: h * (1.0 - FOLIO_UP) - line, w: width, h: line },
        align: if side == 0 { Align::Start } else { Align::End },
        valign: VAlign::Bottom,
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
        build(&layout, edition, doc, photos, "Zine", Options { image_edge: Some(2560), folios: true })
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
    fn a_full_page_photo_runs_into_the_bleed_on_all_four_sides() {
        let (doc, photos) = story(2, "");
        let edition = book_of(PageDefault::Full);
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let f = Format::default();
        let left = out.doc.pages.iter().find(|p| p.side == Side::Left && !images(p).is_empty()).unwrap();
        let (clip, _) = images(left)[0];
        assert_eq!((clip.x, clip.y), (-f.bleed, -f.bleed));
        // A page cut on all four sides has no white edge at the spine either; on a sheet
        // with its facing page, the imposition keeps it off that page.
        assert!((clip.right() - (f.width + f.bleed)).abs() < 1e-6, "into the bleed at the spine too");
        assert!((clip.bottom() - (f.height + f.bleed)).abs() < 1e-6);
        let right = out.doc.pages.iter().find(|p| p.side == Side::Right && !images(p).is_empty()).unwrap();
        assert_eq!(images(right).len(), 1, "nothing of the left page's photo is on the right page");
        let (clip, photo) = images(right)[0];
        assert!((clip.x + f.bleed).abs() < 1e-6 && (clip.right() - (f.width + f.bleed)).abs() < 1e-6);
        assert!((photo.w / photo.h - 1.5).abs() < 1e-6 && clip.within(photo) == Some(*clip), "it fills the bleed");
    }

    /// The part of a photo (0..1 across and down) that the cut page shows.
    fn seen(page: &Page, f: &Format) -> [f64; 4] {
        let (_, photo) = images(page)[0];
        [-photo.x / photo.w, -photo.y / photo.h, (f.width - photo.x) / photo.w, (f.height - photo.y) / photo.h]
    }

    #[test]
    fn a_crop_with_photo_to_spare_shows_on_the_cut_page_what_the_window_shows() {
        let (doc, photos) = story(1, "");
        let mut edition = book_of(PageDefault::Full);
        let f = Format::default();
        let slot = doc.sequence.slots().next().unwrap().id;
        let crop = Crop { zoom: 1.5, cx: 0.4, cy: 0.5 };
        edition.crops.insert(slot, c1projects::edition::PhotoCrop { key: "k0".into(), crop });
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let page = out.doc.pages.iter().find(|p| !images(p).is_empty()).unwrap();
        // The window fits the crop to the page as cut, not to the page with its bleed.
        let p = crop.clamped(1.5, f.width / f.height).placement(1.5, f.width / f.height);
        let window = [-p.left / p.w, -p.top / p.h, (1.0 - p.left) / p.w, (1.0 - p.top) / p.h];
        for (a, b) in seen(page, &f).iter().zip(window) {
            assert!((a - b).abs() < 1e-9, "{:?} is not {window:?}", seen(page, &f));
        }
        let (clip, photo) = images(page)[0];
        assert_eq!(clip.within(photo), Some(*clip), "and the photo it has to spare fills the bleed");
    }

    #[test]
    fn a_photo_of_unknown_shape_is_given_its_frame_for_the_writer_to_cover() {
        let (doc, mut photos) = story(1, "");
        photos.get_mut("k0").unwrap().shown = None;
        let edition = book_of(PageDefault::Margin);
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let page = out.doc.pages.iter().find(|p| !images(p).is_empty()).unwrap();
        let (clip, photo) = images(page)[0];
        for (a, b) in [(clip.x, photo.x), (clip.y, photo.y), (clip.w, photo.w), (clip.h, photo.h)] {
            assert!((a - b).abs() < 1e-9, "no shape is made up: {photo:?} is not {clip:?}");
        }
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
        // Each page shows its half, and the same picture goes on under its cut at the spine.
        assert!((lc.right() - (f.width + f.bleed)).abs() < 1e-6 && (rc.x + f.bleed).abs() < 1e-6);
        assert!((lp.x - rp.x - f.width).abs() < 1e-6, "the same picture, a page further left on the right page");
        assert_eq!((lp.w, lp.h), (rp.w, rp.h));
        assert!((lp.w - 2.0 * (f.width + f.bleed)).abs() < 1.0 || lp.h >= f.height + 2.0 * f.bleed - 1e-6);
    }

    #[test]
    fn titles_captions_and_folios_are_words_on_their_pages() {
        let (doc, mut photos) = story(2, "Harbour");
        photos.get_mut("k0").unwrap().caption = Some("Three boats \n".into());
        let mut edition = book_of(PageDefault::Margin);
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
    fn an_untitled_chapter_is_named_by_its_place() {
        let (doc, photos) = story(1, " ");
        let edition = book_of(PageDefault::Margin);
        let words = Words { edition: &edition, doc: &doc, photos: &photos };
        assert_eq!(words.title(doc.sequence.sections[0].id), "Part 1");
    }

    #[test]
    fn a_photo_the_library_lost_and_one_too_small_are_reported() {
        let (doc, mut photos) = story(2, "");
        photos.get_mut("k0").unwrap().available = false;
        photos.get_mut("k1").unwrap().shown = Some((900, 600));
        let edition = book_of(PageDefault::Margin);
        let out = built(&edition, &doc, &photos, FirstPage::Left);
        let shown: usize = out.doc.pages.iter().map(|p| images(p).len()).sum();
        assert_eq!(shown, 1, "a lost photo is left out");
        assert_eq!(out.problems.len(), 2, "{:?}", out.problems);
        assert!(
            out.problems.iter().any(|p| p.level == Level::Warning && p.what.contains("no longer has the photo k0"))
        );
        assert!(out.problems.iter().any(|p| p.level == Level::Note && p.what.contains("ppi")));
        assert!(out.problems.iter().all(|p| p.page.is_some()));
    }
}
