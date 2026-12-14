//! Publications: what is on each page of a book, in millimetres and with nothing of the
//! editor in it ([`from_book`]), and how its pages go on sheets ([`impose`]).
//!
//! A [`Publication`] is the one description every output reads: the online zine, the pages
//! for a printer, a stapled booklet. A photo across the gutter is split in two, each half
//! on its page; a text across it is on both pages, whole, and each page cuts it; a photo's crop is already applied, as the part of the photo each rectangle
//! shows ([`Window`]). Where the editor draws a page number, the page holds it as text.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::book::{BookLayout, Laid, LaidFrame};
use crate::crop::Crop;
use crate::edition::{Content, Edition};
use crate::{Doc, FirstPage, SlotKind};

/// A page's size in millimetres. The bleed is data only for now: nothing is drawn in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageSize {
    pub width: f64,
    pub height: f64,
    pub bleed: f64,
}

/// The side of a book its spine is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Binding {
    /// Pages turn from the left, as in a book read right to left.
    Right,
    /// The spine on the left, as most books have it. A binding a newer build wrote reads
    /// as this.
    #[default]
    #[serde(other)]
    Left,
}

/// Which page of a spread a page is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Right,
    /// A side a newer build wrote reads as this.
    #[default]
    #[serde(other)]
    Left,
}

/// A place on one page, in millimetres from the top left corner of its trim box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MmRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The part of a photo a rectangle shows, in fractions of the photo (0..1): its crop and
/// whatever of it lies off the page already taken out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Window {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// What words are on a page, which decides how they are set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The words of a photo.
    Caption,
    /// A chapter's title.
    Title,
    /// A page number.
    Folio,
    /// Words of a text page or a text slot. A role a newer build wrote reads as this.
    #[default]
    #[serde(other)]
    Body,
}

/// One thing on a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    /// A photo, by key: the part `window` of it fills `rect`. `aspect` is the shape (width
    /// over height) the window was worked out for; a picture of another shape is cut to it
    /// first, centrally.
    Photo {
        rect: MmRect,
        key: String,
        window: Window,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        aspect: Option<f64>,
    },
    /// Words in `rect`; a caption carries the number of its photo on the spread.
    Text {
        rect: MmRect,
        text: String,
        role: Role,
        #[serde(default)]
        number: Option<u32>,
    },
}

/// A page: its number (none for a page with no number, such as the inside cover) and what
/// is on it, photos first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub number: Option<u32>,
    pub items: Vec<Item>,
}

/// A book or any other run of pages, as the outputs read it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Publication {
    pub title: String,
    pub page: PageSize,
    pub binding: Binding,
    /// The side of its spread the first page is on: the right one for a book that opens
    /// with the inside cover facing it.
    pub starts: Side,
    pub pages: Vec<Page>,
    /// The file name of each photo the pages show, by key.
    pub names: BTreeMap<String, String>,
}

/// What the library knows of a photo a book shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// Width × height in pixels as shown; none when not known (a 3:2 shape is taken).
    pub size: Option<(u32, u32)>,
    /// Where its subject is, in fractions of the photo: a crop starts centred there.
    pub subject: Option<[f32; 2]>,
    /// Its caption in the catalog.
    pub caption: Option<String>,
}

/// A publication made from a book, and what was left out of it and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub publication: Publication,
    /// Plain sentences naming a page: "page 12: photo missing".
    pub warnings: Vec<String>,
}

/// A photo's shape when its size is not known: the editor draws it this way.
const UNKNOWN_SHAPE: f64 = 1.5;
/// A part of a page smaller than this, in mm, is not there.
const SLIVER_MM: f64 = 0.01;

/// A box in millimetres, by its edges.
#[derive(Clone, Copy)]
struct Edges {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Edges {
    fn of(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x0: x, y0: y, x1: x + w, y1: y + h }
    }

    fn within(self, other: Self) -> Self {
        Self {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
    }

    fn is_there(self) -> bool {
        self.x1 - self.x0 >= SLIVER_MM && self.y1 - self.y0 >= SLIVER_MM
    }
}

/// The book `layout` of `edition`, laying out the story `doc`, as a publication called
/// `title`. `photos` says what the library knows of a photo by key; none means it no
/// longer has it. Spreads become pages in reading order, but for the inside cover (the
/// book's first left page, when it starts on the right).
///
/// A photo frame becomes the part of it that is on a page: cut to the frame, to the page
/// (a frame across the gutter gives two) and, zoomed out, to the photo itself. Empty
/// frames, placeholders, missing photos and empty texts give no item, and a warning but
/// for a caption left empty. A text across the gutter is whole on both pages, with a warning.
pub fn from_book(
    layout: &BookLayout,
    doc: &Doc,
    edition: &Edition,
    title: &str,
    photos: &dyn Fn(&str) -> Option<Shown>,
) -> Made {
    let format = &layout.format;
    let mut book = Dressing { doc, edition, photos, warnings: Vec::new(), names: BTreeMap::new() };
    let mut pages = Vec::new();
    for (at, laid) in layout.spreads.iter().enumerate() {
        for side in 0..2 {
            if laid.cover && side == 0 {
                continue;
            }
            let items = book.page(laid, at, side, format.width, format.height);
            pages.push(Page { number: laid.pages[side], items });
        }
    }
    let publication = Publication {
        title: title.to_owned(),
        page: PageSize { width: format.width, height: format.height, bleed: format.bleed },
        binding: Binding::Left,
        starts: if layout.first_page == FirstPage::Right { Side::Right } else { Side::Left },
        pages,
        names: book.names,
    };
    Made { publication, warnings: book.warnings }
}

/// What a page of a laid out book is made from.
struct Dressing<'a> {
    doc: &'a Doc,
    edition: &'a Edition,
    photos: &'a dyn Fn(&str) -> Option<Shown>,
    warnings: Vec<String>,
    names: BTreeMap<String, String>,
}

impl Dressing<'_> {
    /// The items of the page `side` of the spread `laid` (the `at`th), `w` × `h` mm.
    fn page(&mut self, laid: &Laid, at: usize, side: usize, w: f64, h: f64) -> Vec<Item> {
        let name = laid.pages[side].map_or_else(|| format!("spread {}", at + 1), |n| format!("page {n}"));
        let trim = Edges::of(side as f64 * w, 0.0, w, h);
        let mut photos = Vec::new();
        let mut words = Vec::new();
        for frame in &laid.frames {
            let r = frame.rect;
            if ![r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) || r.w <= 0.0 || r.h <= 0.0 {
                continue;
            }
            let frame_box = Edges::of(r.x * w, r.y * h, r.w * w, r.h * h);
            let own = frame.rect.side() == side;
            if own
                && !matches!(frame.content, Content::Slot { .. } if frame.key.is_some())
                && r.x < 1.0
                && r.x + r.w > 1.0
            {
                self.warnings.push(format!("{name}: text runs across the gutter"));
            }
            match &frame.content {
                Content::Slot { .. } if frame.key.is_some() => {
                    photos.extend(self.photo(frame, frame_box, trim, &name, own));
                }
                _ if !frame_box.within(trim).is_there() => {}
                Content::Slot { slot } => {
                    if let Some(item) = self.slot_words(*slot, frame_box, trim, &name, own) {
                        words.push(item);
                    }
                }
                Content::Section { section } => {
                    let title = doc_title(self.doc, *section);
                    words.extend(self.words(&title, Role::Title, frame, frame_box, trim, &name, own));
                }
                Content::Text { text } => {
                    words.extend(self.words(text, Role::Body, frame, frame_box, trim, &name, own))
                }
                Content::Insert { insert } => {
                    let text = self.edition.as_book().and_then(|b| b.inserts.iter().find(|i| i.id == *insert));
                    let text = text.map_or("", |i| i.text.as_str());
                    words.extend(self.words(text, Role::Body, frame, frame_box, trim, &name, own));
                }
                Content::Caption { slot } => {
                    let text = match self.edition.captions.get(slot) {
                        Some(own) => own.clone(),
                        None => frame
                            .key
                            .as_deref()
                            .and_then(|k| (self.photos)(k))
                            .and_then(|p| p.caption)
                            .unwrap_or_default(),
                    };
                    if let Some(rect) = whole_on(frame_box, trim).filter(|_| !text.trim().is_empty()) {
                        words.push(Item::Text { rect, text, role: Role::Caption, number: frame.number });
                    }
                }
                Content::Empty if own => self.warnings.push(format!("{name}: an empty frame")),
                Content::Unknown if own => {
                    self.warnings.push(format!("{name}: something this version of C1 Studio does not know"));
                }
                Content::Empty | Content::Unknown => {}
            }
        }
        photos.append(&mut words);
        if let Some(n) = laid.pages[side] {
            let (x, bottom) = (0.056 * w, 0.026 * h);
            let (width, height) = (0.2 * w, 0.021 * w * 1.3);
            let x = if side == 0 { x } else { w - x - width };
            let rect = MmRect { x, y: h - bottom - height, w: width, h: height };
            photos.push(Item::Text { rect, text: n.to_string(), role: Role::Folio, number: None });
        }
        photos
    }

    /// The part of the photo of `frame` that is on the page `trim`, when it has any.
    fn photo(&mut self, frame: &LaidFrame, frame_box: Edges, trim: Edges, name: &str, own: bool) -> Option<Item> {
        let key = frame.key.as_deref()?;
        if !frame_box.within(trim).is_there() {
            return None;
        }
        let Some(shown) = (self.photos)(key) else {
            if own {
                self.warnings.push(format!("{name}: photo missing ({})", self.called(key)));
            }
            return None;
        };
        let called = self.called(key).to_owned();
        self.names.insert(key.to_owned(), called);
        let aspect =
            shown.size.filter(|(w, h)| *w > 0 && *h > 0).map_or(UNKNOWN_SHAPE, |(w, h)| f64::from(w) / f64::from(h));
        let (fw, fh) = (frame_box.x1 - frame_box.x0, frame_box.y1 - frame_box.y0);
        let crop = frame.crop.unwrap_or_else(|| Crop::centred(shown.subject)).clamped(aspect, fw / fh);
        let p = crop.placement(aspect, fw / fh);
        let whole = Edges::of(frame_box.x0 + p.left * fw, frame_box.y0 + p.top * fh, p.w * fw, p.h * fh);
        let shown_part = whole.within(frame_box).within(trim);
        if !shown_part.is_there() {
            return None;
        }
        let (pw, ph) = (whole.x1 - whole.x0, whole.y1 - whole.y0);
        let fraction = |v: f64| v.clamp(0.0, 1.0);
        let window = Window {
            x: fraction((shown_part.x0 - whole.x0) / pw),
            y: fraction((shown_part.y0 - whole.y0) / ph),
            w: fraction((shown_part.x1 - shown_part.x0) / pw),
            h: fraction((shown_part.y1 - shown_part.y0) / ph),
        };
        let rect = place(shown_part, trim)?;
        Some(Item::Photo { rect, key: key.to_owned(), window, aspect: Some(aspect) })
    }

    /// The file name of the photo `key`, or the key when the book does not say.
    fn called<'k>(&'k self, key: &'k str) -> &'k str {
        self.doc.pooled(key).map_or(key, |p| if p.photo.name.is_empty() { key } else { &p.photo.name })
    }

    /// The words of the slot `slot` shown in a frame with no photo: a text of the story, or
    /// room kept for a photo.
    fn slot_words(
        &mut self,
        slot: crate::SlotId,
        frame_box: Edges,
        trim: Edges,
        name: &str,
        own: bool,
    ) -> Option<Item> {
        match self.doc.sequence.slot(slot).map(|s| &s.kind) {
            Some(SlotKind::Text { text }) if !text.trim().is_empty() => Some(Item::Text {
                rect: whole_on(frame_box, trim)?,
                text: text.clone(),
                role: Role::Body,
                number: None,
            }),
            Some(SlotKind::Text { .. }) => {
                if own {
                    self.warnings.push(format!("{name}: an empty text"));
                }
                None
            }
            Some(SlotKind::Placeholder { label, .. }) => {
                let label = if label.is_empty() { String::new() } else { format!(" ({label})") };
                if own {
                    self.warnings.push(format!("{name}: a placeholder, no photo yet{label}"));
                }
                None
            }
            _ => {
                if own {
                    self.warnings.push(format!("{name}: nothing to show for a slot"));
                }
                None
            }
        }
    }

    /// A text frame's item; none, with a warning, when it has no words.
    #[allow(clippy::too_many_arguments)]
    fn words(
        &mut self,
        text: &str,
        role: Role,
        frame: &LaidFrame,
        at: Edges,
        trim: Edges,
        name: &str,
        own: bool,
    ) -> Option<Item> {
        if text.trim().is_empty() {
            if own {
                self.warnings.push(format!("{name}: an empty text"));
            }
            return None;
        }
        Some(Item::Text { rect: whole_on(at, trim)?, text: text.to_owned(), role, number: frame.number })
    }
}

/// A chapter's title, as the book shows it.
fn doc_title(doc: &Doc, section: crate::SectionId) -> String {
    doc.sequence.sections.iter().find(|s| s.id == section).map_or_else(String::new, |s| s.title.trim().to_owned())
}

/// `edges` cut to the page `trim`, as a rectangle on that page; none when nothing is left.
fn place(edges: Edges, trim: Edges) -> Option<MmRect> {
    let kept = edges.within(trim);
    kept.is_there().then_some(MmRect {
        x: kept.x0 - trim.x0,
        y: kept.y0 - trim.y0,
        w: kept.x1 - kept.x0,
        h: kept.y1 - kept.y0,
    })
}

/// `edges` as a rectangle on the page `trim`, whole: it may start before the page or end
/// past it, and the page cuts it. None when it is not on the page at all.
fn whole_on(edges: Edges, trim: Edges) -> Option<MmRect> {
    edges.within(trim).is_there().then_some(MmRect {
        x: edges.x0 - trim.x0,
        y: edges.y0 - trim.y0,
        w: edges.x1 - edges.x0,
        h: edges.y1 - edges.y0,
    })
}

/// How pages go on sheets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Imposition {
    /// One page on each sheet: what a print shop takes.
    Pages,
    /// Two facing pages on each sheet: for the screen.
    Spreads,
    /// Saddle stitch: sheets folded and stapled in the middle.
    Booklet,
}

/// One side of a sheet, as the pages (by index into [`Publication::pages`]) on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    One(usize),
    /// Left and right as seen, none for a blank.
    Two([Option<usize>; 2]),
}

/// A sheet: a front, and a back for a sheet printed on both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub front: Face,
    pub back: Option<Face>,
}

/// The sheets `publication`'s pages go on. A spread has the earlier page on the left (a
/// book bound on the right: on the right), and the first spread of a book that starts on
/// the right pairs a blank with page 1. A booklet is a blank first, when the book
/// starts on the left page, and padded with blanks at the end to a multiple of four pages.
pub fn impose(publication: &Publication, how: Imposition) -> Vec<Sheet> {
    let n = publication.pages.len();
    let facing = |pair: [Option<usize>; 2]| match publication.binding {
        Binding::Left => Face::Two(pair),
        Binding::Right => Face::Two([pair[1], pair[0]]),
    };
    let there = |i: usize| (i < n).then_some(i);
    match how {
        Imposition::Pages => (0..n).map(|i| Sheet { front: Face::One(i), back: None }).collect(),
        Imposition::Spreads => {
            let lead = usize::from(publication.starts == Side::Right);
            // Page numbers shifted by the blank, so pairs are (0,1), (2,3).. of the shifted run.
            let spreads = if n == 0 { 0 } else { (n + lead).div_ceil(2) };
            (0..spreads)
                .map(|s| {
                    let at = |slot: usize| (2 * s + slot).checked_sub(lead).and_then(there);
                    Sheet { front: facing([at(0), at(1)]), back: None }
                })
                .collect()
        }
        Imposition::Booklet => {
            // A book that starts on the left page has a blank before its first page, so the
            // spreads of the editor stay spreads once folded.
            let lead = usize::from(publication.starts == Side::Left);
            let total = (n + lead).div_ceil(4) * 4;
            let at = |i: usize| i.checked_sub(lead).and_then(there);
            (0..total / 4)
                .map(|k| Sheet {
                    front: facing([at(total - 1 - 2 * k), at(2 * k)]),
                    back: Some(facing([at(2 * k + 1), at(total - 2 - 2 * k)])),
                })
                .collect()
        }
    }
}

#[cfg(test)]
#[path = "publish_tests.rs"]
mod tests;
