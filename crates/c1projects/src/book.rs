//! Books: an edition's sequence laid out as spreads ([`layout`]), and the changes the
//! window makes to them, turned into the edition's ops ([`plan`]).
//!
//! The layout follows the prototype the user chose. The book lays out its story (the
//! version's sequence) in its own order, without the slots it leaves out, with its own
//! pages and breaks among them (`overlay`). Each chapter (section) opens as the book's
//! *Chapter start* says: on a spread of its own, its title on the left page and its first
//! photo full on the right (a title spread), with its title on a page where it comes, or
//! with no title page; a chapter with no title, or whose title page the book took out,
//! runs on. Its photos are then laid out on the book's rhythm of templates, in turn; a
//! template with more frames than the photos left gives way to one that fits. A text of
//! the story takes a page, a page of the book's own a page, and a break ends the spread.
//! The first page is the right one (the inside cover facing it) unless the book says
//! otherwise. (A version written before books had pages of their own may still hold blank
//! pages and pauses: a blank page takes a page, a pause the rest of the spread and one more.)
//!
//! Spreads the user pinned are kept as they are, where their first slot is (`flow`), and
//! what the sequence did to them since is reported. Each photo frame has a caption frame,
//! linked to its slot, below the photo or in the bottom margin.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::cover::{self, Cover, LaidCover};
use crate::crop::Crop;
use crate::edition::{
    Book, CaptionMode, ChapterOpening, ChapterPages, Content, Edition, EditionOp, Fastening, Format, Frame, FrameId,
    Insert, InsertId, InsertKind, PageDefault, PageLayout, PageMargins, Pairing, Place, Rect, Spread, SpreadId,
    Template, VARIED, default_rhythm, varied_by_shape,
};
use crate::flow::{self, Step, Unit, Why};
use crate::overlay::{self, Change, Placed};
use crate::{ChapterStart, Doc, Error, FirstPage, PlaceholderKind, ProjectMeta, SectionId, Slot, SlotId, SlotKind};

/// How the project laid a sequence out in pairs of pages (its settings before each book
/// had its own): what a book that has not set its own *First page* and *Chapter start*
/// keeps showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pairs {
    pub chapter_start: ChapterStart,
    pub first_page: FirstPage,
}

impl Pairs {
    pub fn of(meta: &ProjectMeta) -> Self {
        Self { chapter_start: meta.chapter_start, first_page: meta.first_page }
    }
}

pub use crate::text::CAPTION_H;
use crate::text::{Align, CaptionBox, FolioSkip, Folios, Look, Looks, TextOf, TextStyles};
/// The gap between two photos of a template, in mm.
const GAP_MM: f64 = 5.0;
/// The smallest a photo frame can be resized to, in mm: the window keeps to it.
pub const MIN_FRAME_MM: f64 = 15.0;
/// The smallest any frame is kept at, a caption's too, in mm.
const MIN_KEPT_MM: f64 = 5.0;

/// Photos' shapes as shown (width by height), by key; one not known is taken as 3:2.
pub type Shapes = HashMap<String, (u32, u32)>;

/// The shape a photo is taken to have until its own is known.
pub(crate) const UNKNOWN_ASPECT: f64 = 1.5;

/// What a frame of a template holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Photo,
    Text,
}

/// The frames of `template` on the page `side` (0 left, 1 right) of `format`, in reading
/// order, in fractions of a page (`x` 0..2 across the spread). [`Template::Spread`] gives
/// the one frame across both pages, whatever the side.
///
/// With `captions` (their frame's height and gap), a template of more than one photo keeps
/// room under each photo frame for its caption ([`caption_rect`]), inside the margins: the
/// frames are that much lower. So do *Margin* and *Window* when the bottom margin is too
/// small for a caption (none with the usual margins). *Full* and *Spread* run to the edge:
/// their captions go over the photo. A text template's frame is the band of
/// [`crate::text::text_band`]: the book puts its words in their kind's box.
pub fn template_frames(
    template: Template,
    side: usize,
    format: &Format,
    captions: Option<CaptionBox>,
) -> Vec<(Kind, Rect)> {
    #[cfg(test)]
    let captions = captions.filter(|_| !page_tests::NO_ROOM.get());
    let m = format.page_margins(side);
    let (gx, gy) = (GAP_MM / format.width, GAP_MM / format.height);
    let (bw, bh) = (1.0 - m.left - m.right, 1.0 - m.top - m.bottom);
    let multi = match captions {
        Some(c) if photos_in(template) > 1 => c.h + c.gap,
        _ => 0.0,
    };
    // One photo inside the margins: only what a small bottom margin lacks ([`caption_below`]).
    let lacks = captions.map_or(0.0, |c| (1.0 - m.bottom - caption_below(&m, format, c)).max(0.0));
    let at = |x: f64, y: f64, w: f64, h: f64| Rect { x: x + side as f64, y, w, h };
    let photo = |r: Rect| (Kind::Photo, r);
    match template {
        Template::Blank | Template::Unknown => Vec::new(),
        Template::Full => vec![photo(at(0.0, 0.0, 1.0, 1.0))],
        // *Whole photo* and the columns give the cells their photos go in ([`fitted`]).
        Template::Margin | Template::Whole => vec![photo(at(m.left, m.top, bw, bh - lacks))],
        Template::ThreeWide | Template::FourColumn => {
            let n = photos_in(template);
            let row = (bh - gy * (n as f64 - 1.0)) / n as f64;
            (0..n).map(|i| photo(at(m.left, m.top + i as f64 * (row + gy), bw, row - multi))).collect()
        }
        Template::Window => {
            let (w, bh) = (bw * 0.84, bh - lacks);
            let h = (w * format.width / format.height / 1.5).min(bh);
            vec![photo(at(m.left + (bw - w) / 2.0, m.top + (bh - h) * 0.42, w, h))]
        }
        Template::TwoTall => {
            let w = (bw - gx) / 2.0;
            let h = bh - multi;
            vec![photo(at(m.left, m.top, w, h)), photo(at(m.left + w + gx, m.top, w, h))]
        }
        Template::TwoWide => {
            let row = (bh - gy) / 2.0;
            let h = row - multi;
            vec![photo(at(m.left, m.top, bw, h)), photo(at(m.left, m.top + row + gy, bw, h))]
        }
        Template::Four => {
            let (w, row) = ((bw - gx) / 2.0, (bh - gy) / 2.0);
            let h = row - multi;
            [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
                .into_iter()
                .map(|(a, b)| photo(at(m.left + a * (w + gx), m.top + b * (row + gy), w, h)))
                .collect()
        }
        Template::Text => vec![(Kind::Text, crate::text::text_band(format, side))],
        Template::Spread => vec![photo(Rect { x: 0.0, y: 0.0, w: 2.0, h: 1.0 })],
    }
}

/// How many photos `template` takes.
pub fn photos_in(template: Template) -> usize {
    match template {
        Template::Full | Template::Margin | Template::Whole | Template::Window | Template::Spread => 1,
        Template::TwoTall | Template::TwoWide => 2,
        Template::ThreeWide => 3,
        Template::Four | Template::FourColumn => 4,
        Template::Blank | Template::Text | Template::Unknown => 0,
    }
}

/// The frame of a photo of shape `aspect` (width / height) in the cell `cell` of `template`:
/// the cell itself, but for the layouts that show the whole photo the largest frame of the
/// photo's shape in it, across its middle. A photo alone on its page sits a little above the
/// middle, as in a *Window*.
pub(crate) fn fitted(template: Template, cell: Rect, aspect: f64, format: &Format) -> Rect {
    let up = match template {
        Template::Whole => 0.42,
        Template::ThreeWide | Template::FourColumn => 0.5,
        _ => return cell,
    };
    let (w, h) = (cell.w * format.width, cell.h * format.height);
    let fw = w.min(h * aspect);
    let (fw, fh) = (fw / format.width, fw / aspect / format.height);
    Rect { x: cell.x + (cell.w - fw) / 2.0, y: cell.y + (cell.h - fh) * up, w: fw, h: fh }
}

/// The shape of the photo `content` shows in `edition`; 3:2 for one not known, or none.
fn aspect_of(content: &Content, edition: &Edition, doc: &Doc, shapes: &Shapes) -> f64 {
    let Content::Slot { slot } = content else { return UNKNOWN_ASPECT };
    let key = doc.sequence.slot(*slot).and_then(|s| shown_key(edition, s));
    match key.and_then(|k| shapes.get(&k).copied()) {
        Some((w, h)) if w > 0 && h > 0 => f64::from(w) / f64::from(h),
        _ => UNKNOWN_ASPECT,
    }
}

/// How far in from the trim a text should keep (mm): the cut may wander this much.
pub const SAFE_MM: f64 = 5.0;

/// The lowest a caption below a photo may end: the margin box, or as far down as the cut
/// leaves it safe ([`SAFE_MM`]).
fn caption_limit(m: &PageMargins, format: &Format) -> f64 {
    // As the build before page layouts had it: a hair from the edge.
    #[cfg(test)]
    if page_tests::NO_ROOM.get() {
        return (1.0 - m.bottom).max(0.99);
    }
    (1.0 - m.bottom).max(1.0 - SAFE_MM / format.height.max(1.0))
}

/// The lowest a photo can end for its caption to go below it.
fn caption_below(m: &PageMargins, format: &Format, c: CaptionBox) -> f64 {
    caption_limit(m, format) - c.h - c.gap
}

/// Where the caption of the `number`th photo of a spread goes when the user has not moved
/// it: below the photo when there is room (inside the margins, or on the page up to a
/// hair from its edge), else in the bottom margin of its page. `c`: the caption frame's
/// height and its gap below the photo.
pub fn caption_rect(photo: &Rect, number: u32, format: &Format, c: CaptionBox) -> Rect {
    let side = photo.side();
    let m = format.page_margins(side);
    let below = photo.y + photo.h + c.gap;
    let limit = caption_limit(&m, format);
    if below + c.h <= limit + 1e-9 && photo.w <= 1.01 {
        return Rect { x: photo.x, y: below, w: photo.w.min(0.5), h: c.h };
    }
    let y = (1.0 - m.bottom + 0.01 + f64::from(number.saturating_sub(1)) * 0.03).min(0.94).min(limit - c.h);
    Rect { x: side as f64 + m.left, y, w: 0.45, h: c.h }
}

/// The least width of a whole photo's caption, in mm (as far as the page has room).
const MIN_CAPTION_MM: f64 = 60.0;

/// Whether `template` shows all of each photo ([`fitted`]).
fn shows_whole(template: Template) -> bool {
    matches!(template, Template::Whole | Template::ThreeWide | Template::FourColumn)
}

/// [`caption_rect`] on a page of `template` of a book set as `styles`. The frame of a whole
/// photo can be narrow (an upright photo in a column): its caption is then wider than it, as
/// far as the margins, so its words do not run down onto the next photo. It grows away from
/// the side its words stand at, so they stay in line with the photo.
fn caption_in(template: Template, photo: &Rect, number: u32, format: &Format, styles: &TextStyles) -> Rect {
    let rect = caption_rect(photo, number, format, styles.caption_box());
    let least = MIN_CAPTION_MM / format.width;
    if !shows_whole(template) || rect.w >= least {
        return rect;
    }
    let side = photo.side();
    let m = format.page_margins(side);
    let (left, right) = (rect.x - side as f64 - m.left, side as f64 + 1.0 - m.right - rect.x - rect.w);
    let more = least - rect.w;
    let (before, after) = match styles.caption.style.align {
        Some(Align::Centre) => {
            let each = (more / 2.0).min(left).min(right);
            (each, each)
        }
        Some(Align::End) => (more.min(left), 0.0),
        _ => (0.0, more.min(right)),
    };
    let (before, after) = (before.max(0.0), after.max(0.0));
    Rect { x: rect.x - before, w: rect.w + before + after, ..rect }
}

/// Where a text frame of a template goes on the page `side`: in its kind's box (a chapter's
/// title in the title box, other words in the text box).
fn text_frame(styles: &TextStyles, content: &Content, format: &Format, side: usize) -> Rect {
    match content {
        Content::Section { .. } => styles.title_box(format, side),
        _ => styles.text_box(format, side),
    }
}

/// Whether the page `side` of `spread` shows its number: as set by hand for its number
/// (`by_hand`), else as `folios` say. Never on the inside of the cover; with skips, not on
/// a page a photo covers to its edges, a chapter's title page, or a page with nothing on
/// it (an empty or hidden text is nothing).
pub fn folio_shown(folios: &Folios, by_hand: &BTreeMap<u32, bool>, spread: &Laid, side: usize) -> bool {
    let Some(number) = spread.pages[side] else { return false };
    if let Some(show) = by_hand.get(&number) {
        return *show;
    }
    if !folios.show {
        return false;
    }
    let s = side as f64;
    let on = |r: &Rect| r.x < s + 1.0 - 1e-6 && r.x + r.w > s + 1e-6;
    let frames: Vec<&LaidFrame> = spread.frames.iter().filter(|f| on(&f.rect)).collect();
    let skip = |k| folios.not_on.contains(&k);
    let page = if spread.template[0] == Template::Spread { &spread.sides[0] } else { &spread.sides[side] };
    if skip(FolioSkip::TitlePage) && page.chapter.is_some() {
        return false;
    }
    let full = |f: &&LaidFrame| {
        matches!(f.content, Content::Slot { .. } | Content::Empty)
            && f.rect.x <= s + 1e-3
            && f.rect.x + f.rect.w >= s + 1.0 - 1e-3
            && f.rect.y <= 1e-3
            && f.rect.y + f.rect.h >= 1.0 - 1e-3
    };
    if skip(FolioSkip::FullBleed) && frames.iter().any(full) {
        return false;
    }
    let something = frames.iter().any(|f| {
        !f.hidden
            && (!matches!(f.content, Content::Empty | Content::Text { .. })
                || matches!(&f.content, Content::Text { text, .. } if !text.trim().is_empty()))
    });
    !(skip(FolioSkip::Blank) && !something)
}

/// A spread as laid out, pinned or not: what the window draws.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Laid {
    pub id: SpreadId,
    pub template: [Template; 2],
    pub pinned: bool,
    /// Why it wants looking at; empty when it does not (always, unpinned).
    pub review: Vec<Why>,
    /// Its left page is the inside of the cover: the book's first spread, when it starts
    /// on the right.
    pub cover: bool,
    /// The numbers of its pages, left and right; none for the inside cover.
    pub pages: [Option<u32>; 2],
    /// Whether each page shows its number (the book's *Page numbers*).
    pub folios: [bool; 2],
    /// The slot laid out last before it.
    pub after: Option<SlotId>,
    /// The slots it holds: those its frames show, and the blank pages and pauses on it.
    pub slots: Vec<SlotId>,
    pub frames: Vec<LaidFrame>,
    /// The book's own pages on it.
    pub inserts: Vec<InsertId>,
    /// What each of its pages is, left and right (one across both: the left).
    pub sides: [PageInfo; 2],
}

/// What a page of a laid out spread is: for the window to say, and to put pages next to.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PageInfo {
    /// The story's slots laid out on it.
    pub slots: Vec<SlotId>,
    /// The page of the book's own it is.
    pub insert: Option<InsertId>,
    /// The chapter whose title it shows.
    pub chapter: Option<SectionId>,
    /// Left blank by the layout, for the next page to start where it must (a new spread).
    pub auto: bool,
    /// The book's breaks right after it.
    pub breaks: Vec<InsertId>,
    /// A photo page laid out by the book's layouts (not on a pinned spread): the page
    /// number its layout is kept by (see `Book::pages`), which is its own number unless the
    /// layout put a blank before it.
    pub key: Option<u32>,
    /// Its layout is its own, not the book's default.
    pub own: bool,
    /// The photo it starts with: its first, or for a page of no photos (a text or blank
    /// layout), the one it pushed on.
    pub lead: Option<SlotId>,
}

/// A frame as laid out.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LaidFrame {
    pub id: FrameId,
    pub rect: Rect,
    pub content: Content,
    /// The photo a slot's frame (or its caption) shows: the edition's alternate, else the
    /// version's.
    pub key: Option<String>,
    /// The crop set for that photo in this edition; none: centred on its subject.
    pub crop: Option<Crop>,
    /// The photo's number on its spread, in reading order, which its caption shows too.
    pub number: Option<u32>,
    /// For a text, how it looks: its kind's look with its own over it.
    pub look: Option<Look>,
    /// A text the book hides: drawn faintly in the window, in no export.
    pub hidden: bool,
}

/// The whole book laid out.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BookLayout {
    pub format: Format,
    pub spreads: Vec<Laid>,
    /// How many pages it has: the number of the last one, without the empty right page the
    /// layout adds to fill the last spread.
    pub page_count: u32,
    /// How its leaves are held together (*Binding*), if it says.
    pub fastening: Option<Fastening>,
    /// Its cover, if it has one: none of `spreads`, and no pages of `page_count`.
    pub cover: Option<LaidCover>,
    /// The page the book starts on, its own or the project's.
    pub first_page: FirstPage,
    /// How its chapters open, its own setting or what it showed before it had one.
    pub chapter_start: ChapterOpening,
    /// How it lays its photos on spreads (*Pairs*), its own setting or facing pages.
    pub pairing: Pairing,
    /// Which captions it shows (*Captions*).
    pub captions: CaptionMode,
    /// The layout of its photo pages with none of their own: its own setting, or for a
    /// book from before page layouts, its rhythm.
    pub default_layout: PageDefault,
    /// Its *Text styles* as set.
    pub styles: TextStyles,
    /// How each kind of its texts looks, every value set (what the window and exports use).
    pub looks: Looks,
    /// Where each kind of its texts goes, every box set.
    pub boxes: crate::text::Boxes,
    /// Which pages show their numbers: its own setting, or every page for a book from
    /// before it.
    pub folios: Folios,
    /// Texts with a look of their own, or hidden.
    pub texts: Vec<crate::text::TextOwn>,
    /// Page numbers shown or hidden by hand, by page number.
    pub folio_pages: BTreeMap<u32, bool>,
}

/// What a slot is to the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// A photo, or room kept for one: a photo frame.
    Photo,
    /// Words: a text frame.
    Text,
    /// A blank page.
    Blank,
    /// The rest of the spread, and one more, left blank.
    Pause,
}

fn class(slot: &Slot) -> Class {
    match &slot.kind {
        SlotKind::Photo { .. } | SlotKind::Placeholder { kind: PlaceholderKind::Wanted, .. } => Class::Photo,
        SlotKind::Text { .. } => Class::Text,
        SlotKind::Placeholder { kind: PlaceholderKind::Pause, .. } => Class::Pause,
        SlotKind::Placeholder { .. } | SlotKind::Unknown => Class::Blank,
    }
}

/// A page about to be laid out: its template, what each of its frames holds (in the
/// template's order), and the slots it holds.
#[derive(Clone, Debug, Default)]
struct Page {
    template: Template,
    contents: Vec<Content>,
    slots: Vec<SlotId>,
    inserts: Vec<InsertId>,
    chapter: Option<SectionId>,
    auto: bool,
    breaks: Vec<InsertId>,
    key: Option<u32>,
    own: bool,
    lead: Option<SlotId>,
}

impl Page {
    fn blank() -> Self {
        Page { template: Template::Blank, ..Page::default() }
    }

    /// A page the layout leaves blank for the next to start where it must.
    fn filler() -> Self {
        Page { auto: true, ..Page::blank() }
    }

    /// A chapter's title page.
    fn chapter(section: SectionId) -> Self {
        Page { chapter: Some(section), ..Page::text(Content::Section { section }, Vec::new()) }
    }

    /// A page of the book's own: blank, or its words.
    fn insert(insert: &Insert) -> Self {
        let page = match insert.kind {
            InsertKind::Text => Page::text(Content::Insert { insert: insert.id }, Vec::new()),
            _ => Page::blank(),
        };
        Page { inserts: vec![insert.id], ..page }
    }

    fn info(&self) -> PageInfo {
        PageInfo {
            slots: self.slots.clone(),
            insert: self.inserts.first().copied(),
            chapter: self.chapter,
            auto: self.auto,
            breaks: self.breaks.clone(),
            key: self.key,
            own: self.own,
            lead: self.lead,
        }
    }

    /// A page of `template` with `photos` in its photo frames, in order, and nothing in the
    /// rest.
    fn photos(template: Template, photos: Vec<SlotId>, format: &Format) -> Self {
        let mut queue = photos.iter().copied();
        let contents = template_frames(template, 0, format, None)
            .iter()
            .map(|(kind, _)| match kind {
                Kind::Photo => queue.next().map_or(Content::Empty, |slot| Content::Slot { slot }),
                Kind::Text => Content::Text { text: String::new(), added: false },
            })
            .collect();
        Page { template, contents, slots: photos, ..Page::default() }
    }

    fn text(content: Content, slots: Vec<SlotId>) -> Self {
        Page { template: Template::Text, contents: vec![content], slots, ..Page::default() }
    }
}

/// The photo a slot shows in `edition`: its alternate chosen there, while still in the
/// slot's stack, else the version's choice.
pub fn shown_key(edition: &Edition, slot: &Slot) -> Option<String> {
    match &slot.kind {
        SlotKind::Photo { stack, chosen } => {
            let mine = edition.chosen.get(&slot.id).filter(|k| stack.contains(k));
            Some(mine.unwrap_or(chosen).clone())
        }
        _ => None,
    }
}

/// An id made from `seed` and `n`: the same two always give the same.
fn derive(seed: Uuid, n: u64) -> Uuid {
    let mix = |mut z: u64| {
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let (hi, lo) = seed.as_u64_pair();
    let n = n.wrapping_add(0x9e37_79b9_7f4a_7c15);
    Uuid::from_u64_pair(mix(hi ^ n), mix(lo.wrapping_add(n) ^ hi.rotate_left(17)))
}

/// Lays out the pages the rules give, around the pinned spreads.
struct Builder<'a> {
    edition: &'a Edition,
    book: &'a Book,
    /// How chapters open.
    opening: ChapterOpening,
    format: &'a Format,
    slots: &'a HashMap<SlotId, &'a Slot>,
    doc: &'a Doc,
    shapes: &'a Shapes,
    out: Vec<Laid>,
    /// A left page laid out whose right page is still to come; `true` for the inside cover.
    open: Option<(Page, bool)>,
    /// Ids given out, the pinned spreads' first.
    used: HashSet<SpreadId>,
    /// The slot laid out last.
    last: Option<SlotId>,
    first_page: FirstPage,
    /// The layout of photo pages with none of their own.
    default: PageDefault,
    /// The rhythm a book from before page layouts is laid out on, and its next beat.
    rhythm: Vec<[Template; 2]>,
    beat: usize,
    /// How many photo pages took the default so far (for [`PageDefault::Varied`] and
    /// [`PageDefault::VariedByShape`]).
    auto: usize,
    /// A layout being given to several pages at once.
    pick: Option<Pick>,
}

/// A layout given to several pages at once, as the layout goes: the first page that starts
/// with one of `anchors` (the photos the picked pages hold, or push on) takes `template`,
/// so each picked page follows the photo it started with and a photo pulled onto a page
/// before gets no page of its own. The picked pages' own layouts (`cleared`) are not read:
/// with no template, they are back on the book's default (and pages not picked keep
/// theirs). `done`: the pages that started with an anchor, by layout number.
struct Pick {
    anchors: HashSet<SlotId>,
    cleared: HashSet<u32>,
    /// The leads of the photo pages picked: their layout is cleared, not kept by number.
    cleared_slots: HashSet<SlotId>,
    template: Option<Template>,
    done: Vec<u32>,
}

/// The layout of its own the page `key` that starts with `lead` has in `book`, and whether
/// it is kept by the slot. A page that holds no photo is kept by its number. A photo page
/// by the slot that leads it, or (a book from before, not laid out since) by its number.
fn kept_layout(book: &Book, key: u32, lead: SlotId) -> Option<(&PageLayout, bool)> {
    let known = |l: &&PageLayout| l.template != Template::Unknown;
    let by_number = book.pages.get(&key).filter(known);
    match by_number {
        Some(l) if photos_in(l.template) == 0 => Some((l, false)),
        _ => book.slots.get(&lead).filter(known).map(|l| (l, true)).or(by_number.map(|l| (l, false))),
    }
}

impl Builder<'_> {
    /// The caption frame's height and gap, where the book shows captions.
    fn captions(&self) -> Option<CaptionBox> {
        (self.book.captions != CaptionMode::None).then(|| self.book.styles.caption_box())
    }

    /// Whether the next page is a left one.
    fn at_left(&self) -> bool {
        self.open.is_none()
    }

    /// The number of the next page laid out.
    fn next_page(&self) -> u32 {
        let n = self.out.len() as u32;
        let right = u32::from(self.open.is_some());
        match self.first_page {
            FirstPage::Right => 2 * n + right,
            FirstPage::Left => 2 * n + 1 + right,
        }
    }

    /// The layout of its own the page `key` starting with `lead` takes: a pick's, else the
    /// book's (one being picked again is not read).
    fn own_layout(&mut self, key: u32, lead: SlotId) -> Option<PageLayout> {
        let (kept, by_slot) = kept_layout(self.book, key, lead).map_or((None, false), |(l, s)| (Some(l), s));
        let text = || kept.map(|l| l.text.clone()).unwrap_or_default();
        if let Some(pick) = &mut self.pick {
            if pick.anchors.remove(&lead) {
                pick.done.push(key);
                if let Some(template) = pick.template {
                    return Some(PageLayout { template, text: text() });
                }
            }
            // A picked page back on the default; a page not picked keeps its own, whatever
            // number it has by now: only a layout kept by number goes by the number.
            let slot_cleared = pick.cleared_slots.contains(&lead);
            if by_slot && slot_cleared {
                return None;
            }
            if !by_slot && pick.cleared.contains(&key) {
                // The one its photo has shows again.
                let own = self.book.slots.get(&lead).filter(|l| !slot_cleared && l.template != Template::Unknown);
                return own.cloned();
            }
        }
        kept.cloned()
    }

    /// The template the book's default gives the next photo page, which starts with `lead`,
    /// `left` photos of its run still to lay (this page's too). `facing`: the page faces its
    /// chapter's title. A book's rhythm lays a spread at a time: on a left page it says the
    /// right page's too, into `due`; on a right page it lays `was`, the one due, if any.
    fn auto_template(
        &mut self,
        lead: SlotId,
        left: usize,
        facing: bool,
        was: Option<Template>,
        due: &mut Option<Template>,
    ) -> Template {
        if self.default != PageDefault::Rhythm {
            let t = match self.default {
                PageDefault::VariedByShape => {
                    let photo = aspect_of(&Content::Slot { slot: lead }, self.edition, self.doc, self.shapes);
                    let page = self.format.width / self.format.height;
                    // Its shape is the same on both pages.
                    let window = template_frames(Template::Window, 0, self.format, self.captions())[0].1;
                    varied_by_shape(self.auto, photo, page, page * window.w / window.h)
                }
                d => d.template().unwrap_or(VARIED[self.auto % VARIED.len()]),
            };
            self.auto += 1;
            return t;
        }
        // As books were laid out before page layouts.
        if facing {
            return Template::Full;
        }
        if self.book.pairs() == Pairing::OnePerSpread {
            return Template::Margin;
        }
        if !self.at_left() {
            return was.unwrap_or(Template::Margin);
        }
        let mut t = self.rhythm[self.beat % self.rhythm.len()];
        self.beat += 1;
        if t[0] == Template::Spread || t[1] == Template::Spread {
            return Template::Spread;
        }
        let need = photos_in(t[0]) + photos_in(t[1]);
        if need == 0 || need > left {
            t = fitting(left);
        }
        *due = Some(t[1]);
        t[0]
    }

    fn page(&mut self, page: Page) {
        match self.open.take() {
            Some((left, _)) => self.finish([left, page]),
            None => self.open = Some((page, false)),
        }
    }

    /// One page across the spread: a right page still free is left blank.
    fn across(&mut self, page: Page) {
        self.close();
        if let Some((cover, _)) = self.open.take() {
            // The inside cover: its spread is laid out with a blank right page first.
            self.finish([cover, Page::filler()]);
        }
        let spread = Page { template: Template::Spread, ..page };
        self.finish([spread, Page::blank()]);
    }

    /// Ends the spread: a right page still free is left blank. The inside cover waits for
    /// the book's first page.
    fn close(&mut self) {
        if matches!(self.open, Some((_, false))) {
            self.page(Page::filler());
        }
    }

    /// Notes the book's break `id` on the page laid out last.
    fn mark_break(&mut self, id: InsertId) {
        if let Some((page, false)) = &mut self.open {
            page.breaks.push(id);
        } else if self.open.is_none()
            && let Some(last) = self.out.last_mut()
        {
            let side = usize::from(last.template[0] != Template::Spread);
            last.sides[side].breaks.push(id);
        }
    }

    /// Whether the title of the chapter `section` is shown in this book (where it has one).
    fn titles(&self, section: SectionId) -> bool {
        self.opening != ChapterOpening::Continue && !self.book.untitled.contains(&section)
    }

    /// Gives the next spread an id: from the first slot or section it shows, else from the
    /// slot laid out before it.
    fn id(&mut self, pages: &[Page]) -> SpreadId {
        let seed = pages
            .iter()
            .flat_map(|p| {
                p.slots.iter().map(|s| s.0).chain(p.contents.iter().filter_map(|c| match c {
                    Content::Section { section } => Some(section.0),
                    _ => None,
                }))
            })
            .next()
            .or(self.last.map(|s| s.0))
            .unwrap_or_default();
        let mut n = 0;
        loop {
            let id = SpreadId(derive(seed, n));
            if self.used.insert(id) {
                return id;
            }
            n += 1;
        }
    }

    fn finish(&mut self, pages: [Page; 2]) {
        let id = self.id(&pages);
        let across = pages[0].template == Template::Spread;
        let template = if across { [Template::Spread; 2] } else { [pages[0].template, pages[1].template] };
        let sides: &[usize] = if across { &[0] } else { &[0, 1] };
        let mut frames = Vec::new();
        for &side in sides {
            let page = &pages[side];
            for ((kind, rect), content) in
                template_frames(page.template, side, self.format, self.captions()).into_iter().zip(&page.contents)
            {
                let id = FrameId(derive(id.0, frames.len() as u64 + 1));
                let rect = match kind {
                    Kind::Text => text_frame(&self.book.styles, content, self.format, side),
                    Kind::Photo => {
                        let aspect = aspect_of(content, self.edition, self.doc, self.shapes);
                        fitted(page.template, rect, aspect, self.format)
                    }
                };
                frames.push(Frame { id, rect, content: content.clone() });
            }
        }
        let slots: Vec<SlotId> = pages.iter().flat_map(|p| p.slots.iter().copied()).collect();
        let n = frames.len() as u64;
        let mut laid = self.laid(id, template, false, Vec::new(), self.last, slots, frames);
        laid.inserts = pages.iter().flat_map(|p| p.inserts.iter().copied()).collect();
        laid.sides = if across { [pages[0].info(), PageInfo::default()] } else { [pages[0].info(), pages[1].info()] };
        // Each photo gets its caption frame, numbered as the photo.
        let shown = self.book.captions != CaptionMode::None;
        let captions: Vec<LaidFrame> = laid
            .frames
            .iter()
            .filter(|f| shown && f.number.is_some() && f.key.is_some())
            .enumerate()
            .map(|(i, f)| {
                let Content::Slot { slot } = f.content else { unreachable!("a numbered frame shows a slot") };
                LaidFrame {
                    id: FrameId(derive(id.0, n + 1 + i as u64)),
                    rect: caption_in(
                        template[f.rect.side()],
                        &f.rect,
                        f.number.unwrap_or(1),
                        self.format,
                        &self.book.styles,
                    ),
                    content: Content::Caption { slot },
                    key: f.key.clone(),
                    crop: None,
                    number: f.number,
                    look: None,
                    hidden: false,
                }
            })
            .collect();
        laid.frames.extend(captions);
        if let Some(slot) = laid.slots.last() {
            self.last = Some(*slot);
        }
        self.out.push(laid);
    }

    /// A pinned spread, laid out as kept.
    fn pinned(&mut self, spread: &Spread, review: Vec<Why>) {
        match self.open.take() {
            // The inside cover alone: a pinned spread with nothing on its left page takes
            // its place (it was pinned as the first spread). Any other is never drawn on
            // the cover: the cover gets a spread of its own, its right page left blank.
            Some((_, true)) if left_empty(spread) => {}
            Some((cover, true)) => self.finish([cover, Page::filler()]),
            Some((left, false)) => self.finish([left, Page::filler()]),
            None => {}
        }
        // A title taken out of the book is not shown on it either: its page is left blank.
        // A slot the book leaves out leaves its frame empty, with no caption.
        let out = |slot: &SlotId| self.edition.left_out.contains(slot);
        let frames: Vec<Frame> = spread
            .frames
            .iter()
            .filter(|f| match f.content {
                Content::Section { section } => self.titles(section),
                Content::Caption { slot } => !out(&slot) && self.book.captions != CaptionMode::None,
                _ => true,
            })
            .map(|f| match f.content {
                Content::Slot { slot } if out(&slot) => Frame { content: Content::Empty, ..f.clone() },
                _ => f.clone(),
            })
            .collect();
        let across = spread.template[0] == Template::Spread;
        let mut sides = [PageInfo::default(), PageInfo::default()];
        for f in &frames {
            let side = if across { 0 } else { f.rect.side() };
            match f.content {
                Content::Slot { slot } => sides[side].slots.push(slot),
                Content::Section { section } => sides[side].chapter = Some(section),
                Content::Insert { insert } => sides[side].insert = Some(insert),
                _ => {}
            }
        }
        // What it holds that no frame shows (a blank page) is on a page with nothing else.
        let bare = |p: &PageInfo| p.slots.is_empty() && p.insert.is_none() && p.chapter.is_none();
        let empty = if across || bare(&sides[0]) { 0 } else { 1 };
        let shown: HashSet<SlotId> = sides.iter().flat_map(|p| p.slots.iter().copied()).collect();
        for slot in spread.slots.iter().filter(|s| !out(s) && !shown.contains(s)) {
            sides[empty].slots.push(*slot);
        }
        for insert in &spread.inserts {
            if !sides.iter().any(|p| p.insert == Some(*insert)) && sides[empty].insert.is_none() {
                sides[empty].insert = Some(*insert);
            }
        }
        let slots = spread.slots.iter().copied().filter(|s| !out(s)).collect();
        let mut laid = self.laid(spread.id, spread.template, true, review, spread.after, slots, frames);
        laid.inserts = spread.inserts.clone();
        laid.sides = sides;
        if let Some(slot) = spread.held().last() {
            self.last = Some(*slot);
        }
        self.out.push(laid);
    }

    /// Whether the book so far ends with a pinned spread whose right page is empty: it
    /// only fills the spread, as [`Page::filler`] does on one that is not pinned.
    fn spare(&self) -> bool {
        let (None, Some(last)) = (&self.open, self.out.last()) else { return false };
        // A frame that reaches over the fold is on the right page too.
        let reaches = |r: &Rect| r.side() == 1 || r.x + r.w > 1.0 + 1e-6;
        let right = &last.sides[1];
        // The blank pages it holds are all noted on one page: with two, both pages are.
        let framed = |c: &dyn Fn(&Content) -> bool| last.frames.iter().any(|f| c(&f.content));
        let slots = last.slots.iter().filter(|s| !framed(&|c| matches!(c, Content::Slot { slot } if slot == *s)));
        let inserts =
            last.inserts.iter().filter(|i| !framed(&|c| matches!(c, Content::Insert { insert } if insert == *i)));
        let pause = slots.clone().any(|s| self.slots.get(s).is_some_and(|s| class(s) == Class::Pause));
        last.pinned
            && last.template[0] != Template::Spread
            && last.template[1] == Template::Blank
            && right.slots.is_empty()
            && right.insert.is_none()
            && right.chapter.is_none()
            && !last.frames.iter().any(|f| reaches(&f.rect))
            && !pause
            && slots.count() + inserts.count() < 2
    }

    /// Puts the blank page `insert`, which nothing but blank pages follow, on the empty
    /// right page of the pinned spread the book ends with. False: there is none.
    fn fill_spare(&mut self, insert: InsertId) -> bool {
        if !self.spare() {
            return false;
        }
        match self.out.last_mut() {
            Some(last) if last.sides.iter().all(|p| p.breaks.is_empty()) => {
                last.sides[1].insert = Some(insert);
                last.inserts.push(insert);
                true
            }
            _ => false,
        }
    }

    /// A spread of `frames`, with each frame's photo, crop and number found.
    #[allow(clippy::too_many_arguments)]
    fn laid(
        &self,
        id: SpreadId,
        template: [Template; 2],
        pinned: bool,
        review: Vec<Why>,
        after: Option<SlotId>,
        slots: Vec<SlotId>,
        frames: Vec<Frame>,
    ) -> Laid {
        let mut frames: Vec<LaidFrame> = frames
            .into_iter()
            .map(|f| {
                let slot = match f.content {
                    Content::Slot { slot } | Content::Caption { slot } => self.slots.get(&slot).copied(),
                    _ => None,
                };
                let key = slot.and_then(|s| shown_key(self.edition, s));
                let crop = match (&f.content, &key, slot) {
                    (Content::Slot { .. }, Some(key), Some(s)) => {
                        self.edition.crops.get(&s.id).filter(|c| c.key == *key).map(|c| c.crop)
                    }
                    _ => None,
                };
                LaidFrame {
                    id: f.id,
                    rect: f.rect,
                    content: f.content,
                    key,
                    crop,
                    number: None,
                    look: None,
                    hidden: false,
                }
            })
            .collect();
        number(&mut frames);
        let mut slots = slots;
        for f in &frames {
            if let Content::Slot { slot } = f.content
                && !slots.contains(&slot)
            {
                slots.push(slot);
            }
        }
        Laid {
            id,
            template,
            pinned,
            review,
            cover: false,
            pages: [None, None],
            folios: [false, false],
            after,
            slots,
            frames,
            inserts: Vec::new(),
            sides: Default::default(),
        }
    }
}

/// Whether a pinned spread has nothing on its left page: it can stand on the inside cover.
fn left_empty(spread: &Spread) -> bool {
    spread.template[0] == Template::Blank && spread.frames.iter().all(|f| f.rect.side() == 1)
}

/// Numbers the photo frames of a spread in reading order (page, then top to bottom, then
/// left to right), and each caption as its photo.
fn number(frames: &mut [LaidFrame]) {
    let mut photos: Vec<usize> = (0..frames.len())
        .filter(|&i| matches!(frames[i].content, Content::Slot { .. }) && frames[i].key.is_some())
        .collect();
    photos.sort_by(|&a, &b| reading(&frames[a].rect, &frames[b].rect));
    let mut of: HashMap<SlotId, u32> = HashMap::new();
    for (n, &i) in photos.iter().enumerate() {
        frames[i].number = Some(n as u32 + 1);
        if let Content::Slot { slot } = frames[i].content {
            of.insert(slot, n as u32 + 1);
        }
    }
    for f in frames.iter_mut() {
        if let Content::Caption { slot } = f.content {
            f.number = of.get(&slot).copied();
        }
    }
}

/// The order frames are read in: by page, then down, then across.
fn reading(a: &Rect, b: &Rect) -> std::cmp::Ordering {
    let page = |r: &Rect| (r.x + r.w / 2.0).floor();
    page(a).total_cmp(&page(b)).then(a.y.total_cmp(&b.y)).then(a.x.total_cmp(&b.x))
}

/// A spread of two templates for `n` photos, when the rhythm's next takes more than are
/// left (or none).
fn fitting(n: usize) -> [Template; 2] {
    use Template::*;
    match n {
        0 | 1 => [Blank, Window],
        2 => [Window, Window],
        3 => [TwoTall, Margin],
        4 => [TwoTall, TwoTall],
        5 => [Four, Margin],
        _ => [Four, TwoTall],
    }
}

/// What the layout lays out, in turn.
enum Item<'a> {
    /// A page or break of the book's own, in the section (its index) of its anchor.
    Insert(&'a Insert, usize),
    /// The slot at this index of the order, laid out by the rules.
    Free(usize),
    /// The pinned spread at this index, and why it wants looking at.
    Pinned(usize, Vec<Why>),
}

/// `edition`'s book laid out from the sequence of `doc` (the version it lays out), in the
/// edition's order and with its own pages, as the book's settings say (the project's
/// `pairs` for a book from before it had its own). An edition of a kind this build does not
/// know lays out as no spreads.
///
/// Every photo is taken as 3:2: which page a slot is on never depends on the photos' shapes,
/// but the frames of the layouts that show a whole photo do, and which layouts of one photo
/// [`PageDefault::VariedByShape`] gives. What is drawn, exported or pinned is laid out with
/// them ([`layout_shaped`]).
pub fn layout(edition: &Edition, doc: &Doc, pairs: Pairs) -> BookLayout {
    layout_shaped(edition, doc, pairs, &Shapes::new())
}

/// [`layout`], the photos `shapes` ([`photo_keys`]) giving the frames that show whole photos.
pub fn layout_shaped(edition: &Edition, doc: &Doc, pairs: Pairs, shapes: &Shapes) -> BookLayout {
    lay_out(edition, doc, pairs, shapes, None).0
}

/// The keys of the photos `edition` shows from the story of `doc`: what [`layout_shaped`]
/// wants the shapes of.
pub fn photo_keys(edition: &Edition, doc: &Doc) -> Vec<String> {
    let mut seen = HashSet::new();
    let cover = edition.as_book().and_then(|b| b.cover.as_ref());
    let on_cover = cover.iter().flat_map(|c| c.pages()).filter_map(|p| p.photo.clone());
    doc.sequence
        .slots()
        .filter(|s| !edition.left_out.contains(&s.id))
        .filter_map(|s| shown_key(edition, s))
        .chain(on_cover)
        .filter(|k| seen.insert(k.clone()))
        .collect()
}

/// [`layout`], giving `pick`'s layout to the pages it picks as it goes; and the pick, with
/// the pages that took it.
fn lay_out(
    edition: &Edition,
    doc: &Doc,
    pairs: Pairs,
    shapes: &Shapes,
    pick: Option<Pick>,
) -> (BookLayout, Option<Pick>) {
    let Some(book) = edition.as_book() else {
        let empty = BookLayout {
            format: crate::edition::Format::default(),
            spreads: Vec::new(),
            page_count: 0,
            fastening: None,
            cover: None,
            first_page: pairs.first_page,
            chapter_start: ChapterOpening::from_legacy(pairs.chapter_start, ChapterPages::default()),
            pairing: Pairing::default(),
            captions: CaptionMode::default(),
            default_layout: PageDefault::default(),
            styles: TextStyles::default(),
            looks: Looks::of_format(&crate::edition::Format::default()),
            boxes: TextStyles::default().boxes(&crate::edition::Format::default()),
            folios: Folios::default(),
            texts: Vec::new(),
            folio_pages: BTreeMap::new(),
        };
        return (empty, pick);
    };
    let first_page = book.first_page.unwrap_or(pairs.first_page);
    let opening = book.opening(pairs.chapter_start);
    let slots: HashMap<SlotId, &Slot> = doc.sequence.slots().map(|s| (s.id, s)).collect();
    let eff = overlay::effective(edition, doc);
    let order: Vec<(&Slot, usize)> =
        eff.iter().filter(|(id, _)| !edition.left_out.contains(id)).map(|(id, s)| (slots[id], *s)).collect();
    let ids: Vec<SlotId> = order.iter().map(|(slot, _)| slot.id).collect();
    let section_of: HashMap<SlotId, usize> = order.iter().map(|(slot, s)| (slot.id, *s)).collect();
    let live: HashSet<SlotId> = ids.iter().copied().collect();
    let units: Vec<Unit> = book.spreads.iter().map(|s| unit(s, doc, &live)).collect();
    let steps = flow::interleave(&ids, &units);
    let items = stream(book, &eff, &edition.left_out, &ids, &units, steps);
    let rhythm = if book.rhythm.is_empty() { default_rhythm() } else { book.rhythm.clone() };
    let mut b = Builder {
        edition,
        book,
        opening,
        format: &book.format,
        slots: &slots,
        doc,
        shapes,
        out: Vec::new(),
        open: (first_page == FirstPage::Right).then(|| (Page::blank(), true)),
        used: book.spreads.iter().map(|s| s.id).collect(),
        last: None,
        first_page,
        default: book.page_default(),
        rhythm,
        beat: 0,
        auto: 0,
        pick,
    };
    let mut opened: HashSet<usize> = HashSet::new();
    let mut i = 0;
    while i < items.len() {
        let k = match &items[i] {
            Item::Pinned(u, why) => {
                let spread = &book.spreads[*u];
                let titled: HashSet<usize> =
                    chapters(spread).into_iter().filter_map(|section| doc.sequence.section(section)).collect();
                // A chapter whose first slot laid out is on this spread opens before it, its
                // title on a page of its own, unless the spread shows the title itself or
                // opened the chapter when it was pinned (its title page since taken off).
                for s in spread.held().iter().filter_map(|s| section_of.get(s).copied()) {
                    if !titled.contains(&s) && opened.insert(s) {
                        open_title(&mut b, &doc.sequence.sections[s]);
                    }
                }
                opened.extend(titled);
                b.pinned(spread, why.clone());
                i += 1;
                continue;
            }
            Item::Insert(insert, s) => {
                let ends = items[i..].iter().all(|it| matches!(it, Item::Insert(n, _) if n.kind == InsertKind::Blank));
                i += 1;
                if insert.kind == InsertKind::Break {
                    b.mark_break(insert.id);
                    b.close();
                    continue;
                }
                if opened.insert(*s) {
                    open_chapter(&mut b, &doc.sequence.sections[*s], None);
                }
                if !(ends && b.fill_spare(insert.id)) {
                    b.page(Page::insert(insert));
                }
                continue;
            }
            Item::Free(k) => *k,
        };
        let (slot, s) = order[k];
        i += 1;
        let facing = opened.insert(s) && open_chapter(&mut b, &doc.sequence.sections[s], Some(slot));
        match class(slot) {
            Class::Photo => {
                let mut run = vec![slot.id];
                while let Some(Item::Free(next)) = items.get(i)
                    && order[*next].1 == s
                    && class(order[*next].0) == Class::Photo
                {
                    run.push(order[*next].0.id);
                    i += 1;
                }
                lay_run(&mut b, run, facing);
            }
            Class::Text => b.page(Page::text(Content::Slot { slot: slot.id }, vec![slot.id])),
            Class::Blank => b.page(Page { slots: vec![slot.id], ..Page::blank() }),
            Class::Pause => {
                b.close();
                b.page(Page { slots: vec![slot.id], ..Page::blank() });
                if !b.at_left() {
                    b.page(Page::blank());
                }
            }
        }
    }
    b.close();
    let spare = b.spare() || b.out.last().is_some_and(|s| s.sides[1].auto);
    let pick = b.pick.take();
    let mut spreads = b.out;
    for (n, spread) in spreads.iter_mut().enumerate() {
        let n = n as u32;
        spread.cover = n == 0 && first_page == FirstPage::Right;
        spread.pages = match first_page {
            FirstPage::Right => [(n > 0).then_some(2 * n), Some(2 * n + 1)],
            FirstPage::Left => [Some(2 * n + 1), Some(2 * n + 2)],
        };
    }
    let looks = Looks::of(&book.styles, &book.format);
    let owns: HashMap<TextOf, &crate::text::TextOwn> = book.texts.iter().map(|t| (t.of, t)).collect();
    let folios = book.folios.clone().unwrap_or_default();
    for spread in &mut spreads {
        for f in &mut spread.frames {
            let story_text = matches!(f.content, Content::Slot { slot } if doc.sequence.slot(slot).is_some_and(|s| class(s) == Class::Text));
            let Some(of) = TextOf::of(spread.id, f.id, &f.content, story_text) else { continue };
            let kind = match of {
                TextOf::Caption { .. } => &looks.caption,
                TextOf::Section { .. } => &looks.title,
                TextOf::Frame { .. } if matches!(f.content, Content::Text { added: true, .. }) => &looks.added,
                _ => &looks.text,
            };
            let own = owns.get(&of);
            f.look = Some(own.map_or_else(|| kind.clone(), |o| o.style.over(kind)));
            f.hidden = own.is_some_and(|o| o.hidden && of.hides());
        }
        spread.folios =
            [folio_shown(&folios, &book.folio_pages, spread, 0), folio_shown(&folios, &book.folio_pages, spread, 1)];
    }
    let page_count = spreads.last().map_or(0, |s| s.pages[1].unwrap_or(0) - u32::from(spare));
    let shown = |f: &&LaidFrame| matches!(f.content, Content::Slot { .. }) && f.key.is_some();
    let key = |f: &LaidFrame| f.key.clone();
    let ends = [
        spreads.iter().find_map(|s| s.frames.iter().find(shown).and_then(key)),
        spreads.iter().rev().find_map(|s| s.frames.iter().rev().find(shown).and_then(key)),
    ];
    let cover = book
        .cover
        .as_ref()
        .map(|c| cover::lay_out(c, &book.format, &looks, [ends[0].as_deref(), ends[1].as_deref()], shapes));
    let laid = BookLayout {
        format: book.format,
        spreads,
        page_count,
        fastening: book.fastening,
        cover,
        first_page,
        chapter_start: opening,
        pairing: book.pairs(),
        captions: book.captions,
        default_layout: book.page_default(),
        styles: (*book.styles).clone(),
        looks,
        boxes: book.styles.boxes(&book.format),
        folios,
        texts: book.texts.clone(),
        folio_pages: book.folio_pages.clone(),
    };
    (laid, pick)
}

/// What to lay out, in turn: the flow's steps (`order`'s slots, around the pinned
/// `units`), with the book's pages and breaks where their anchors are in the edition's
/// order `eff` (those of a slot left out too, where it would have been). The pages a pinned
/// spread holds are its own; one whose anchor a pinned spread holds goes before the spread
/// (before its first slot) or after it.
fn stream<'a>(
    book: &'a Book,
    eff: &[Placed],
    left_out: &std::collections::BTreeSet<SlotId>,
    order: &[SlotId],
    units: &[Unit],
    steps: Vec<Step>,
) -> Vec<Item<'a>> {
    let at: HashMap<SlotId, usize> = eff.iter().enumerate().map(|(i, p)| (p.0, i)).collect();
    let held: HashSet<InsertId> = book.spreads.iter().flat_map(|s| s.inserts.iter().copied()).collect();
    let mut before: HashMap<SlotId, Vec<&Insert>> = HashMap::new();
    let mut after: HashMap<SlotId, Vec<&Insert>> = HashMap::new();
    for insert in &book.inserts {
        if held.contains(&insert.id) || insert.kind == InsertKind::Unknown || !at.contains_key(&insert.anchor) {
            continue;
        }
        let side = if insert.place == Place::Before { &mut before } else { &mut after };
        side.entry(insert.anchor).or_default().push(insert);
    }
    if before.is_empty() && after.is_empty() {
        return steps
            .into_iter()
            .map(|step| match step {
                Step::Free(k) => Item::Free(k),
                Step::Pinned(u, why) => Item::Pinned(u, why),
            })
            .collect();
    }
    let live: HashSet<SlotId> = order.iter().copied().collect();
    let attach = |out: &mut Vec<Item<'a>>, side: &HashMap<SlotId, Vec<&'a Insert>>, slot: SlotId| {
        if let Some(list) = side.get(&slot) {
            let section = eff[at[&slot]].1;
            out.extend(list.iter().map(|insert| Item::Insert(insert, section)));
        }
    };
    let both = |out: &mut Vec<Item<'a>>, slot: SlotId| {
        attach(out, &before, slot);
        attach(out, &after, slot);
    };
    // Those of the slots left out up to `upto` in the edition's order, not yet laid out.
    let flush = |out: &mut Vec<Item<'a>>, done: &mut HashSet<SlotId>, cursor: &mut usize, upto: usize| {
        for p in &eff[(*cursor).min(upto)..upto] {
            if left_out.contains(&p.0) && done.insert(p.0) {
                both(out, p.0);
            }
        }
        *cursor = (*cursor).max(upto);
    };
    let mut out = Vec::with_capacity(steps.len() + book.inserts.len());
    let mut done: HashSet<SlotId> = HashSet::new();
    let mut cursor = 0;
    for step in steps {
        match step {
            Step::Free(k) => {
                let slot = order[k];
                let e = at[&slot];
                flush(&mut out, &mut done, &mut cursor, e);
                done.insert(slot);
                attach(&mut out, &before, slot);
                out.push(Item::Free(k));
                attach(&mut out, &after, slot);
                cursor = cursor.max(e + 1);
            }
            Step::Pinned(u, why) => {
                let mine: HashSet<SlotId> = units[u].slots.iter().copied().filter(|s| live.contains(s)).collect();
                let mut places: Vec<usize> = mine.iter().map(|s| at[s]).collect();
                places.sort_unstable();
                let (Some(&first), Some(&last)) = (places.first(), places.last()) else {
                    out.push(Item::Pinned(u, why));
                    continue;
                };
                flush(&mut out, &mut done, &mut cursor, first);
                let lead = eff[first].0;
                let new = done.insert(lead);
                if new {
                    attach(&mut out, &before, lead);
                }
                out.push(Item::Pinned(u, why));
                if new {
                    attach(&mut out, &after, lead);
                }
                for p in &eff[first + 1..=last] {
                    if (mine.contains(&p.0) || left_out.contains(&p.0)) && done.insert(p.0) {
                        both(&mut out, p.0);
                    }
                }
                cursor = cursor.max(last + 1);
            }
        }
    }
    flush(&mut out, &mut done, &mut cursor, eff.len());
    for p in eff {
        if done.insert(p.0) {
            both(&mut out, p.0);
        }
    }
    out
}

/// A pinned spread as the flow sees it. One that holds no slot of the sequence goes after
/// the slot it was pinned after; when that slot is gone too, a spread that opens a chapter
/// (showing its title, or having shown it) goes just before the chapter (it is where it
/// belongs, so nothing to review), and
/// any other goes to the end, marked as missing (there is nothing left to place it by).
fn unit(spread: &Spread, doc: &Doc, live: &HashSet<SlotId>) -> Unit {
    let slots = spread.held();
    let mut after = spread.after;
    let lost = !slots.iter().any(|s| live.contains(s)) && after.is_some_and(|a| !live.contains(&a));
    let chapter = chapters(spread).into_iter().find_map(|section| doc.sequence.section(section));
    if lost && let Some(chapter) = chapter {
        after = doc.sequence.sections[..chapter].iter().flat_map(|s| s.slots.iter()).last().map(|s| s.id);
    }
    Unit { slots, after, review: spread.review }
}

/// The chapters a pinned spread opens: those whose titles it shows, and the one it opened
/// when it was pinned.
fn chapters(spread: &Spread) -> Vec<SectionId> {
    let mut out: Vec<SectionId> = spread
        .frames
        .iter()
        .filter_map(|f| match f.content {
            Content::Section { section } => Some(section),
            _ => None,
        })
        .collect();
    if let Some(section) = spread.opens
        && !out.contains(&section)
    {
        out.push(section);
    }
    out
}

/// Whether the chapter `section` opens with a title page in this book: it has a title, and
/// the book shows chapter pages, this one's too.
fn has_title_page(b: &Builder<'_>, section: &crate::Section) -> bool {
    !section.title.trim().is_empty() && b.titles(section.id)
}

/// Opens the chapter `section` before the first of it laid out (`first`, when a slot), as
/// the book's *Chapter start* says: on a title spread, on a new spread with its title on
/// the left page and its first photo facing it; on a title page, its title on a page where
/// it comes. A chapter with no title page runs on. Whether `first`, a photo, faces the
/// title.
fn open_chapter(b: &mut Builder<'_>, section: &crate::Section, first: Option<&Slot>) -> bool {
    if !has_title_page(b, section) {
        return false;
    }
    let spread = b.opening == ChapterOpening::TitleSpread;
    if spread {
        b.close();
    }
    let at_left = b.at_left();
    b.page(Page::chapter(section.id));
    spread && at_left && first.is_some_and(|f| class(f) == Class::Photo)
}

/// Opens the chapter `section` before a pinned spread that holds its first slot: its title
/// on a page (on a new spread, on a title spread).
fn open_title(b: &mut Builder<'_>, section: &crate::Section) {
    if has_title_page(b, section) {
        if b.opening == ChapterOpening::TitleSpread {
            b.close();
        }
        b.page(Page::chapter(section.id));
    }
}

/// Lays a run of photo slots (of one chapter, with nothing of the book's own between them)
/// out a page at a time. Each page takes its layout of its own, else the book's default,
/// and as many photos as its layout has frames: fewer at the run's end, the frames left
/// empty. A layout of no photos (text, blank) pushes the photo on to the next page. A
/// layout across the spread starts on a left page, and in a book of one photo per spread a
/// page of one photo on a right page: a blank before it when needed. `facing`: the first
/// page faces its chapter's title.
fn lay_run(b: &mut Builder<'_>, run: Vec<SlotId>, facing: bool) {
    let mut queue: VecDeque<SlotId> = run.into();
    let mut facing = facing;
    let mut due: Option<Template> = None;
    while let Some(&lead) = queue.front() {
        let key = b.next_page();
        let was = due.take();
        let own = b.own_layout(key, lead);
        let template = match &own {
            Some(l) => l.template,
            None => b.auto_template(lead, queue.len(), facing, was, &mut due),
        };
        facing = false;
        let mark = |page: Page| Page { key: Some(key), own: own.is_some(), lead: Some(lead), ..page };
        let n = photos_in(template);
        if template == Template::Spread {
            let one = queue.pop_front().into_iter().collect();
            b.across(mark(Page::photos(Template::Spread, one, b.format)));
        } else if n == 0 {
            let page = match (&own, template) {
                (Some(l), Template::Text) => {
                    Page::text(Content::Text { text: l.text.clone(), added: false }, Vec::new())
                }
                _ => Page { template, ..Page::blank() },
            };
            b.page(mark(page));
        } else {
            if n == 1 && b.book.pairs() == Pairing::OnePerSpread && b.at_left() {
                b.page(Page::filler());
            }
            let photos: Vec<SlotId> = queue.drain(..n.min(queue.len())).collect();
            b.page(mark(Page::photos(template, photos, b.format)));
        }
    }
    // A rhythm's right page of no photos, its photos all laid out: blank, as before.
    if due.is_some() {
        b.page(Page::blank());
    }
}

/// A page of a spread: left or right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// A change the window makes to an edition, as the user made it. [`plan`] turns it into
/// ops; one to a spread laid out from the sequence pins it first, but a crop pins nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    /// A template on one page of a spread (or across it, for [`Template::Spread`]). Its
    /// photos and texts go into the new frames in reading order; those left over go back
    /// to the sequence (on the next spreads), and frames left empty take the photos laid
    /// out next, up to the next chapter or pinned spread.
    SetTemplate {
        spread: SpreadId,
        side: Side,
        template: Template,
    },
    /// A frame (or a caption) moved or resized: `rect` as the window snapped it.
    MoveFrame {
        spread: SpreadId,
        frame: FrameId,
        rect: Rect,
    },
    /// Two photo frames of a spread swap their photos (Alt + drag).
    SwapFrames {
        spread: SpreadId,
        a: FrameId,
        b: FrameId,
    },
    /// The words of a text frame.
    SetText {
        spread: SpreadId,
        frame: FrameId,
        text: String,
    },
    /// A text frame added on the page `side` of a spread (*Add text*), at `rect` or the
    /// Added kind's box; `frame` is its id, given by the window so it can pick it.
    AddText {
        spread: SpreadId,
        side: Side,
        frame: FrameId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rect: Option<Rect>,
    },
    /// A text frame added with *Add text* taken away.
    RemoveText {
        spread: SpreadId,
        frame: FrameId,
    },
    /// A slot's photo cropped in its frame (none: centred on its subject again).
    SetCrop {
        slot: SlotId,
        crop: Option<Crop>,
    },
    /// A slot's caption in this edition (none: the catalog's again).
    SetCaption {
        slot: SlotId,
        text: Option<String>,
    },
    /// The alternate a slot shows in this edition (none: the version's again).
    Choose {
        slot: SlotId,
        key: Option<String>,
    },
    /// Back to the template: the spread is laid out from the sequence again.
    ResetSpread {
        spread: SpreadId,
    },
    /// The spread's review mark taken off.
    Reviewed {
        spread: SpreadId,
    },
    SetFormat {
        format: Format,
    },
    /// Another version of the project laid out.
    SetVersion {
        version: crate::VersionId,
    },
    /// How the book's chapters opened before *Chapter start*: title and photo, title only,
    /// or with no title page. Read only while the book has not set its Chapter start.
    SetChapterPages {
        mode: ChapterPages,
    },
    /// A chapter's title page taken out of this book (its title shown nowhere in it).
    RemoveChapterPage {
        section: SectionId,
    },
    /// A chapter's title page put back: one taken out, and one gone with another template
    /// on a pinned spread (it comes back before that spread; *Reset to template* puts it
    /// back on it).
    RestoreChapterPage {
        section: SectionId,
    },
    /// Slots of the story left out of this book.
    LeaveOut {
        slots: Vec<SlotId>,
    },
    /// Slots left out brought back, where the book has them.
    BringBack {
        slots: Vec<SlotId>,
    },
    /// Slots put right before or after `anchor` in this book only, in the order given.
    MoveLocal {
        slots: Vec<SlotId>,
        anchor: SlotId,
        place: Place,
    },
    /// A blank or text page of the book's own, right before or after `near`.
    InsertPage {
        near: Near,
        place: Place,
        kind: InsertKind,
        #[serde(default)]
        text: String,
    },
    /// A page of the book's own taken out.
    DeletePage {
        insert: InsertId,
    },
    /// The page after `near` starts on a new spread.
    BreakAfter {
        near: Near,
    },
    RemoveBreak {
        insert: InsertId,
    },
    /// The words of a text page of the book's own.
    SetPageText {
        insert: InsertId,
        text: String,
    },
    /// How the book opens its chapters.
    SetChapterStart {
        start: ChapterOpening,
    },
    /// Which page of its first spread the book starts on.
    SetFirstPage {
        page: FirstPage,
    },
    /// How the book lays its photos on spreads (*Pairs*).
    SetPairing {
        pairing: Pairing,
    },
    /// How the book's leaves are held together (*Binding*).
    SetFastening {
        fastening: Fastening,
    },
    /// The book's cover (*Cover*), all of it; none: no cover.
    SetCover {
        cover: Option<Box<Cover>>,
    },
    /// Which captions the book shows (*Captions*).
    SetCaptions {
        mode: CaptionMode,
    },
    /// The book's *Text styles*: each kind of text's look and default box.
    SetTextStyles {
        styles: Box<TextStyles>,
    },
    /// Which of the book's pages show their numbers (*Page numbers*).
    SetFolios {
        folios: Folios,
    },
    /// One text's own look and whether it is hidden (the text bar, the eye).
    SetTextOwn {
        own: Box<crate::text::TextOwn>,
    },
    /// A page's number shown or hidden by hand; none: as the rules say.
    SetFolioPage {
        page: u32,
        show: Option<bool>,
    },
    /// A layout of their own for photo pages laid out by the book's layouts, given by the
    /// numbers their layouts are kept by ([`PageInfo::key`]): `template`, or none (or the
    /// book's default layout itself) for the book's default again. A layout of more photos
    /// pulls the photos laid out next onto the page, up to the chapter's end or a page of
    /// the book's own; one of fewer sends them on. Several pages are one change, made as
    /// the layout goes: each picked page follows the photo it started with, so a photo
    /// pulled onto a picked page before it gets no page of its own, and nothing spills into
    /// the next chapter.
    SetLayout {
        pages: Vec<u32>,
        #[serde(default)]
        template: Option<Template>,
    },
    /// The layout of the book's photo pages that have none of their own.
    SetDefaultLayout {
        layout: PageDefault,
    },
    /// A change dropped: the book follows the story there again.
    FollowStory {
        change: Change,
    },
}

/// What a page of the book's own (or a break) is put next to: a slot's page, another page
/// of the book's own, or a chapter's title page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Near {
    Slot { slot: SlotId },
    Insert { insert: InsertId },
    Chapter { section: SectionId },
}

impl Action {
    /// The kind of small change it is, for joining a run of them into one revision: a
    /// frame dragged, a crop adjusted, a caption typed.
    pub fn coalesce(&self) -> Option<&'static str> {
        match self {
            Action::MoveFrame { .. } => Some("frame"),
            Action::SetCrop { .. } => Some("crop"),
            Action::SetCaption { .. } => Some("caption"),
            Action::SetText { .. } => Some("text"),
            Action::AddText { .. } | Action::RemoveText { .. } => None,
            Action::SetPageText { .. } => Some("page text"),
            Action::SetTextStyles { .. } => Some("text styles"),
            Action::SetTextOwn { .. } => Some("text look"),
            _ => None,
        }
    }
}

/// The ops that make `actions` in `edition`, laid out from `doc` as `pairs` say: each
/// action read against the edition as the ones before it left it. An action that cannot
/// be made is an error, and none is. Every photo is taken as 3:2, as in [`layout`].
pub fn plan(edition: &Edition, doc: &Doc, pairs: Pairs, actions: &[Action]) -> Result<Vec<EditionOp>, Error> {
    plan_shaped(edition, doc, pairs, &Shapes::new(), actions)
}

/// [`plan`], with the photos' `shapes` ([`photo_keys`]): a spread an action pins keeps the
/// frames it was shown with.
pub fn plan_shaped(
    edition: &Edition,
    doc: &Doc,
    pairs: Pairs,
    shapes: &Shapes,
    actions: &[Action],
) -> Result<Vec<EditionOp>, Error> {
    let mut now = edition.clone();
    // A book from before layouts by photo gets them first, while its pages are where they were.
    let mut out = migrate_layouts(edition, doc, pairs);
    crate::edition::apply(&mut now, &out)?;
    let mut moves = false;
    for action in actions {
        let ops = plan_one(&now, doc, pairs, shapes, action)?;
        crate::edition::apply(&mut now, &ops)?;
        moves |= action.moves_pages(&ops);
        out.extend(ops);
    }
    // Layouts of pages that hold no photo, whose numbers no longer hold such a page, go.
    if moves {
        out.extend(drop_stale(&now, doc, pairs));
    }
    Ok(out)
}

impl Action {
    /// Whether it may move pages, made as `ops`: a crop, a caption, a page's words or an
    /// alternate moves none; a frame moved or swapped, or words typed in one, only when it
    /// pins its spread (the default layout then passes over it: a rhythm or Varied may lay
    /// the pages after it otherwise), not on every step of a drag or every key typed.
    fn moves_pages(&self, ops: &[EditionOp]) -> bool {
        match self {
            Action::SetCrop { .. }
            | Action::SetCaption { .. }
            | Action::SetPageText { .. }
            | Action::Choose { .. }
            | Action::Reviewed { .. } => false,
            Action::MoveFrame { .. }
            | Action::SwapFrames { .. }
            | Action::SetText { .. }
            | Action::AddText { .. }
            | Action::RemoveText { .. } => ops.iter().any(|op| matches!(op, EditionOp::PinSpread { .. })),
            _ => true,
        }
    }
}

/// The page numbers of `edition`'s own page layouts (those kept by number) that are on no
/// page laid out by the book's layouts now: what a change that moved pages makes them lose.
/// A layout kept by its slot is never stale: it is kept while the slot is out of the story
/// (or leads no page), so the story's undo brings it back.
pub fn stale_layouts(edition: &Edition, doc: &Doc, pairs: Pairs) -> Vec<u32> {
    let Some(book) = edition.as_book() else { return Vec::new() };
    if book.pages.is_empty() {
        return Vec::new();
    }
    // A photo page's layout kept by number (from before layouts by photo) is live on a page
    // with photos; one with no photo on a page with none.
    let laid = layout(edition, doc, pairs);
    let live: HashSet<(u32, bool)> = own_pages(&laid).filter_map(|p| Some((p.key?, by_slot(p)))).collect();
    let on = |k: &u32, l: &PageLayout| live.contains(&(*k, photos_in(l.template) > 0));
    book.pages.iter().filter(|(k, l)| !on(k, l)).map(|(k, _)| *k).collect()
}

/// The ops that drop `edition`'s stale page layouts ([`stale_layouts`]).
pub fn drop_stale(edition: &Edition, doc: &Doc, pairs: Pairs) -> Vec<EditionOp> {
    stale_layouts(edition, doc, pairs).into_iter().map(|page| EditionOp::SetPageLayout { page, layout: None }).collect()
}

/// The pages of `laid` with a layout of their own, on spreads that are not pinned.
fn own_pages(laid: &BookLayout) -> impl Iterator<Item = &PageInfo> {
    laid.spreads.iter().flat_map(|s| s.sides.iter()).filter(|p| p.own && p.key.is_some())
}

/// Whether a page's own layout is kept by the slot that leads it: a photo page.
fn by_slot(page: &PageInfo) -> bool {
    page.lead.is_some() && !page.slots.is_empty()
}

/// The slots that lead a photo page of `edition` laid out on `doc`.
pub fn leads(edition: &Edition, doc: &Doc, pairs: Pairs) -> HashSet<SlotId> {
    let laid = layout(edition, doc, pairs);
    laid.spreads.iter().flat_map(|s| s.sides.iter()).filter(|p| by_slot(p)).filter_map(|p| p.lead).collect()
}

/// The ops that move the photo pages' own layouts a book from before layouts by photo keeps
/// by page number to the slots that lead those pages now (so as pages move, they stay with
/// their photos). A page number that leads no page is left to [`drop_stale`].
pub fn migrate_layouts(edition: &Edition, doc: &Doc, pairs: Pairs) -> Vec<EditionOp> {
    let Some(book) = edition.as_book() else { return Vec::new() };
    if !book.pages.values().any(|l| photos_in(l.template) > 0) {
        return Vec::new();
    }
    let mut ops = Vec::new();
    for p in own_pages(&layout(edition, doc, pairs)).filter(|p| by_slot(p)) {
        let (Some(key), Some(lead)) = (p.key, p.lead) else { continue };
        let Some(own) = book.pages.get(&key).filter(|l| photos_in(l.template) > 0) else { continue };
        if !book.slots.contains_key(&lead) {
            ops.push(EditionOp::SetSlotLayout { slot: lead, layout: Some(own.clone()) });
        }
        ops.push(EditionOp::SetPageLayout { page: key, layout: None });
    }
    ops
}

/// The ops that give the pages `keys` of `edition` the layout `template` (none: the book's
/// default), as [`Action::SetLayout`] says.
fn set_layout(
    edition: &Edition,
    doc: &Doc,
    pairs: Pairs,
    keys: &[u32],
    template: Option<Template>,
) -> Result<Vec<EditionOp>, Error> {
    let book = edition.as_book().ok_or(Error::Unknown)?;
    if keys.is_empty() {
        return Err(Error::Invalid("no page picked"));
    }
    if template == Some(Template::Unknown) {
        return Err(Error::Unknown);
    }
    let picked: HashSet<u32> = keys.iter().copied().collect();
    let now = layout(edition, doc, pairs);
    let pages: Vec<&PageInfo> =
        now.spreads.iter().filter(|s| !s.pinned).flat_map(|s| s.sides.iter()).filter(|p| p.key.is_some()).collect();
    let mut anchors = Vec::new();
    let mut found = HashSet::new();
    for page in pages.iter().filter(|p| p.key.is_some_and(|k| picked.contains(&k))) {
        found.extend(page.key);
        if page.slots.is_empty() {
            anchors.extend(page.lead);
        } else {
            anchors.extend(page.slots.iter().copied());
        }
    }
    if found.len() != picked.len() {
        return Err(Error::Invalid("only a photo page laid out by the book's layouts takes a layout of its own"));
    }
    // The book's default itself: no layout of its own.
    let template = template.filter(|t| Some(*t) != book.page_default().template());
    // Photo pages are picked by their lead slot, as their layouts are kept.
    let cleared_slots = pages
        .iter()
        .filter(|p| p.key.is_some_and(|k| picked.contains(&k)) && by_slot(p))
        .filter_map(|p| p.lead)
        .collect();
    let pick = Pick {
        anchors: anchors.into_iter().collect(),
        cleared: picked.clone(),
        cleared_slots,
        template,
        done: Vec::new(),
    };
    let (after, pick) = lay_out(edition, doc, pairs, &Shapes::new(), Some(pick));
    let pick = pick.unwrap_or_else(|| unreachable!("a pick is given back"));
    // What the book keeps afterwards: the picked pages' layouts cleared, and those pages
    // that took the template given it, by their number (no photo) or by their lead slot.
    let (mut numbered, mut slotted) = (book.pages.clone(), book.slots.clone());
    for p in pages.iter().filter(|p| p.key.is_some_and(|k| picked.contains(&k))) {
        if let (true, Some(lead)) = (by_slot(p), p.lead) {
            slotted.remove(&lead);
        }
        numbered.remove(&p.key.unwrap_or_default());
    }
    if let Some(t) = template {
        for p in own_pages(&after).filter(|p| p.key.is_some_and(|k| pick.done.contains(&k))) {
            let key = p.key.unwrap_or_default();
            let text = kept_text(book, key, p.lead);
            let own = PageLayout { template: t, text };
            match p.lead {
                Some(lead) if photos_in(t) > 0 => slotted.insert(lead, own),
                _ => numbered.insert(key, own),
            };
        }
    }
    let mut ops = Vec::new();
    let keys: std::collections::BTreeSet<u32> = book.pages.keys().chain(numbered.keys()).copied().collect();
    ops.extend(
        keys.into_iter()
            .filter(|k| book.pages.get(k) != numbered.get(k))
            .map(|page| EditionOp::SetPageLayout { page, layout: numbered.get(&page).cloned() }),
    );
    let leads: std::collections::BTreeSet<SlotId> = book.slots.keys().chain(slotted.keys()).copied().collect();
    ops.extend(
        leads
            .into_iter()
            .filter(|s| book.slots.get(s) != slotted.get(s))
            .map(|slot| EditionOp::SetSlotLayout { slot, layout: slotted.get(&slot).cloned() }),
    );
    Ok(ops)
}

/// The words a page's layout of its own has now (kept when it takes another layout).
fn kept_text(book: &Book, key: u32, lead: Option<SlotId>) -> String {
    let by_number = book.pages.get(&key);
    let by_lead = lead.and_then(|l| book.slots.get(&l));
    by_number.or(by_lead).map(|l| l.text.clone()).unwrap_or_default()
}

const NOT_LEFT_OUT: &str = "that is not left out of this book";

fn plan_one(
    edition: &Edition,
    doc: &Doc,
    pairs: Pairs,
    shapes: &Shapes,
    action: &Action,
) -> Result<Vec<EditionOp>, Error> {
    let book = edition.as_book().ok_or(Error::Unknown)?;
    let laid = || layout_shaped(edition, doc, pairs, shapes).spreads;
    let aspect = |c: &Content| aspect_of(c, edition, doc, shapes);
    let find = |spreads: &[Laid], id: SpreadId| -> Result<usize, Error> {
        spreads.iter().position(|s| s.id == id).ok_or(Error::Invalid("no such spread"))
    };
    Ok(match action {
        Action::SetTemplate { spread, side, template } => {
            let spreads = laid();
            let at = find(&spreads, *spread)?;
            let mut rebuilt = rebuild(&spreads, at, *side, *template, book, doc, &aspect)?;
            // Texts added anywhere stay where they were.
            rebuilt.frames.extend(
                spreads[at]
                    .frames
                    .iter()
                    .filter(|f| matches!(f.content, Content::Text { added: true, .. }))
                    .map(|f| Frame { id: f.id, rect: f.rect, content: f.content.clone() }),
            );
            if spreads[at].pinned {
                // The chapter it opened stays opened, its title page taken off or not.
                rebuilt.opens =
                    rebuilt.opens.or_else(|| book.spread(*spread).and_then(|s| chapters(s).first().copied()));
                vec![EditionOp::SetSpread { spread: rebuilt }]
            } else {
                let mut ops = vec![EditionOp::PinSpread { spread: rebuilt }];
                ops.extend(absorb(&spreads[at]));
                ops
            }
        }
        Action::MoveFrame { spread, frame, rect } => {
            let spreads = laid();
            let s = &spreads[find(&spreads, *spread)?];
            if !s.frames.iter().any(|f| f.id == *frame) {
                return Err(Error::Invalid("the spread has no such frame"));
            }
            let mut ops = pin(s, book);
            ops.push(EditionOp::SetFrame { spread: *spread, frame: *frame, rect: within(rect, &book.format)? });
            ops
        }
        Action::SwapFrames { spread, a, b } => {
            let spreads = laid();
            let s = &spreads[find(&spreads, *spread)?];
            let frame = |id: FrameId| s.frames.iter().find(|f| f.id == id).ok_or(Error::Invalid("no such frame"));
            let (fa, fb) = (frame(*a)?, frame(*b)?);
            let photo = |f: &LaidFrame| match f.content {
                Content::Empty => true,
                Content::Slot { slot } => doc.sequence.slot(slot).is_some_and(|s| class(s) == Class::Photo),
                _ => false,
            };
            if a == b || !photo(fa) || !photo(fb) {
                return Err(Error::Invalid("only two photo frames swap their photos"));
            }
            let mut ops = pin(s, book);
            ops.push(EditionOp::SwapFrames { spread: *spread, a: *a, b: *b });
            // Each caption goes with its photo, to where a caption of the frame goes. A frame
            // that shows a whole photo takes the shape of the photo it gets.
            for (from, to) in [(fa, fb), (fb, fa)] {
                let to_rect = match from.content {
                    // A frame left empty keeps its place.
                    Content::Empty => to.rect,
                    _ => refitted(s, to, aspect(&to.content), aspect(&from.content), book, &book.format),
                };
                if to_rect != to.rect {
                    ops.push(EditionOp::SetFrame { spread: *spread, frame: to.id, rect: to_rect });
                }
                let Content::Slot { slot } = from.content else { continue };
                if let Some(caption) = s.frames.iter().find(|f| f.content == Content::Caption { slot }) {
                    let rect = caption_in(
                        s.template[to.rect.side()],
                        &to_rect,
                        to.number.or(from.number).unwrap_or(1),
                        &book.format,
                        &book.styles,
                    );
                    ops.push(EditionOp::SetFrame { spread: *spread, frame: caption.id, rect });
                }
            }
            ops
        }
        Action::SetText { spread, frame, text } => {
            let spreads = laid();
            let s = &spreads[find(&spreads, *spread)?];
            let f = s.frames.iter().find(|f| f.id == *frame).ok_or(Error::Invalid("no such frame"))?;
            if !matches!(f.content, Content::Text { .. }) {
                return Err(Error::Invalid("only a text frame takes words (a chapter's title is the sequence's)"));
            }
            // The words of a page with a text layout of its own: kept with its layout.
            let page = &s.sides[if s.template[0] == Template::Spread { 0 } else { f.rect.side() }];
            if !s.pinned
                && page.own
                && let Some(key) = page.key
                && let Some(own) = book.pages.get(&key).filter(|l| l.template == Template::Text)
            {
                let layout = Some(PageLayout { text: text.clone(), ..own.clone() });
                return Ok(vec![EditionOp::SetPageLayout { page: key, layout }]);
            }
            let mut ops = pin(s, book);
            ops.push(EditionOp::SetText { spread: *spread, frame: *frame, text: text.clone() });
            ops
        }
        Action::AddText { spread, side, frame, rect } => {
            let spreads = laid();
            let s = &spreads[find(&spreads, *spread)?];
            if frame.0.is_nil() || s.frames.iter().any(|f| f.id == *frame) {
                return Err(Error::Invalid("a new frame needs an id of its own"));
            }
            let side = if s.template[0] == Template::Spread { 0 } else { *side as usize };
            let rect = match rect {
                Some(r) => within(r, &book.format)?,
                None => book.styles.added_box(&book.format, side),
            };
            let new = Frame { id: *frame, rect, content: Content::Text { text: String::new(), added: true } };
            with_spread(s, book, |sp| sp.frames.push(new))
        }
        Action::RemoveText { spread, frame } => {
            let spreads = laid();
            let s = &spreads[find(&spreads, *spread)?];
            if !s.frames.iter().any(|f| f.id == *frame && matches!(f.content, Content::Text { added: true, .. })) {
                return Err(Error::Invalid("only a text added to the page is taken away"));
            }
            with_spread(s, book, |sp| sp.frames.retain(|f| f.id != *frame))
        }
        Action::SetCrop { slot, crop } => {
            let key = doc
                .sequence
                .slot(*slot)
                .and_then(|s| shown_key(edition, s))
                .ok_or(Error::Invalid("that slot shows no photo"))?;
            vec![EditionOp::SetCrop { slot: *slot, key, crop: *crop }]
        }
        Action::SetCaption { slot, text } => vec![EditionOp::SetCaption { slot: *slot, text: text.clone() }],
        Action::Choose { slot, key } => {
            if let Some(key) = key {
                let s = doc.sequence.slot(*slot).ok_or(Error::NoSlot(*slot))?;
                if !s.kind.keys().any(|k| k == key) {
                    return Err(Error::Invalid("that photo is not in the stack"));
                }
            }
            let mut ops = vec![EditionOp::Choose { slot: *slot, key: key.clone() }];
            // On a pinned spread too, a frame that shows a whole photo shows all of this one.
            if book.spreads.iter().any(|s| s.slots.contains(slot) && s.template.iter().any(|t| shows_whole(*t))) {
                let mut then = edition.clone();
                crate::edition::apply(&mut then, &ops)?;
                let new = |c: &Content| aspect_of(c, &then, doc, shapes);
                for s in laid().iter().filter(|s| s.pinned) {
                    ops.extend(refit(s, book, &book.format, &aspect, &new, |c| *c == Content::Slot { slot: *slot }));
                }
            }
            ops
        }
        Action::ResetSpread { spread } => vec![EditionOp::ResetSpread { spread: *spread }],
        Action::Reviewed { spread } => vec![EditionOp::Reviewed { spread: *spread }],
        Action::SetFormat { format } => {
            // The whole photos of pinned spreads stay whole on the new page.
            let mut ops = vec![EditionOp::SetFormat { format: *format }];
            if book.spreads.iter().any(|s| s.template.iter().any(|t| shows_whole(*t))) {
                for s in laid().iter().filter(|s| s.pinned) {
                    ops.extend(refit(s, book, format, &aspect, &aspect, |_| true));
                }
            }
            ops
        }
        Action::SetChapterPages { mode } => {
            if *mode == ChapterPages::Unknown {
                return Err(Error::Unknown);
            }
            vec![EditionOp::SetChapterPages { pages: *mode }]
        }
        Action::RemoveChapterPage { section } => {
            if doc.sequence.section(*section).is_none() {
                return Err(Error::Invalid("the version has no such chapter"));
            }
            if book.untitled.contains(section) {
                return Err(Error::Invalid("that chapter's page is out of the book already"));
            }
            vec![EditionOp::RemoveChapterPage { section: *section }]
        }
        Action::RestoreChapterPage { section } => {
            let mut ops = Vec::new();
            if book.untitled.contains(section) {
                ops.push(EditionOp::RestoreChapterPage { section: *section });
            }
            // A pinned spread that opened the chapter and no longer shows its title (another
            // template on its title page) lets it go: the title page comes back before it.
            let shows = |s: &Spread| s.frames.iter().any(|f| f.content == Content::Section { section: *section });
            for s in book.spreads.iter().filter(|s| s.opens == Some(*section) && !shows(s)) {
                ops.push(EditionOp::SetSpread { spread: Spread { opens: None, ..s.clone() } });
            }
            if ops.is_empty() {
                return Err(Error::Invalid("that chapter's page is in the book"));
            }
            ops
        }
        Action::SetVersion { version } => vec![EditionOp::SetVersion { version: *version }],
        Action::LeaveOut { slots } => overlay::leave_out(edition, doc, slots, "that is left out of this book already")?,
        Action::BringBack { slots } => overlay::bring_back(edition, slots, NOT_LEFT_OUT)?,
        Action::MoveLocal { slots, anchor, place } => overlay::move_local(edition, doc, slots, *anchor, *place)?,
        Action::InsertPage { near, place, kind, text } => {
            if !matches!(kind, InsertKind::Blank | InsertKind::Text) {
                return Err(Error::Invalid("a page of the book's own is blank or of words"));
            }
            let (anchor, place, before) = next_to(edition, doc, *near, *place)?;
            let text = if *kind == InsertKind::Text { text.clone() } else { String::new() };
            let insert = Insert { id: InsertId::new(), kind: *kind, anchor, place, text };
            vec![EditionOp::Insert { insert, before }]
        }
        Action::BreakAfter { near } => {
            let (anchor, place, before) = next_to(edition, doc, *near, Place::After)?;
            let insert = Insert { id: InsertId::new(), kind: InsertKind::Break, anchor, place, text: String::new() };
            vec![EditionOp::Insert { insert, before }]
        }
        Action::DeletePage { insert } => take_insert(book, *insert, Some(false))?,
        Action::RemoveBreak { insert } => take_insert(book, *insert, Some(true))?,
        Action::SetPageText { insert, text } => vec![EditionOp::SetInsertText { insert: *insert, text: text.clone() }],
        Action::SetChapterStart { start } => {
            if *start == ChapterOpening::Unknown {
                return Err(Error::Unknown);
            }
            vec![EditionOp::SetChapterStart { start: *start }]
        }
        Action::SetFirstPage { page } => vec![EditionOp::SetFirstPage { page: *page }],
        Action::SetPairing { pairing } => {
            if *pairing == Pairing::Unknown {
                return Err(Error::Unknown);
            }
            vec![EditionOp::SetPairing { pairing: *pairing }]
        }
        Action::SetFastening { fastening } => {
            if *fastening == Fastening::Unknown {
                return Err(Error::Unknown);
            }
            vec![EditionOp::SetFastening { fastening: *fastening }]
        }
        Action::SetCover { cover } => vec![EditionOp::SetCover { cover: cover.clone() }],
        Action::SetTextStyles { styles } => vec![EditionOp::SetTextStyles { styles: styles.clone() }],
        Action::SetFolios { folios } => vec![EditionOp::SetFolios { folios: folios.clone() }],
        Action::SetTextOwn { own } => vec![EditionOp::SetTextOwn { own: own.clone() }],
        Action::SetFolioPage { page, show } => vec![EditionOp::SetFolioPage { page: *page, show: *show }],
        Action::SetCaptions { mode } => {
            if *mode == CaptionMode::Unknown {
                return Err(Error::Unknown);
            }
            vec![EditionOp::SetCaptionMode { mode: *mode }]
        }
        Action::SetLayout { pages, template } => set_layout(edition, doc, pairs, pages, *template)?,
        Action::SetDefaultLayout { layout } => {
            if *layout == PageDefault::Unknown {
                return Err(Error::Unknown);
            }
            vec![EditionOp::SetDefaultLayout { layout: *layout }]
        }
        Action::FollowStory { change } => match change {
            Change::Moved { slot, .. } => {
                overlay::follow_order(edition, *slot, "this book does not put that slot elsewhere")?
            }
            Change::LeftOut { slot } => overlay::bring_back(edition, &[*slot], NOT_LEFT_OUT)?,
            Change::Insert { insert, .. } => take_insert(book, *insert, None)?,
            Change::ChapterPage { section } => {
                plan_one(edition, doc, pairs, shapes, &Action::RestoreChapterPage { section: *section })?
            }
            Change::PageLayout { page, .. } => {
                if !book.pages.contains_key(page) {
                    return Err(Error::Invalid("that page has no layout of its own"));
                }
                vec![EditionOp::SetPageLayout { page: *page, layout: None }]
            }
            Change::SlotLayout { slot, .. } => {
                if !book.slots.contains_key(slot) {
                    return Err(Error::Invalid("that page has no layout of its own"));
                }
                vec![EditionOp::SetSlotLayout { slot: *slot, layout: None }]
            }
        },
    })
}

/// Where a page of the book's own put `place` `near` goes: its anchor, its side of it, and
/// the insert it goes before among the book's (none: at their end). Next to a slot's page
/// it is nearest the slot; next to another page of the book's own, nearest that; after a
/// chapter's title page, before the chapter's first slot (in the book's order), and before
/// it, after the last slot of the chapter before.
fn next_to(edition: &Edition, doc: &Doc, near: Near, place: Place) -> Result<(SlotId, Place, Option<InsertId>), Error> {
    let book = edition.as_book().ok_or(Error::Unknown)?;
    let first_before =
        |slot: SlotId| book.inserts.iter().find(|i| i.anchor == slot && i.place == Place::Before).map(|i| i.id);
    match near {
        Near::Slot { slot } => {
            doc.sequence.find(slot).ok_or(Error::NoSlot(slot))?;
            let before = match place {
                Place::Before => None,
                Place::After => book.inserts.iter().find(|i| i.anchor == slot && i.place == Place::After).map(|i| i.id),
            };
            Ok((slot, place, before))
        }
        Near::Insert { insert } => {
            let at = book
                .inserts
                .iter()
                .position(|i| i.id == insert)
                .ok_or(Error::Invalid("no such page of the book's own"))?;
            let it = &book.inserts[at];
            let before = match place {
                Place::Before => Some(it.id),
                Place::After => book.inserts.get(at + 1).map(|i| i.id),
            };
            Ok((it.anchor, it.place, before))
        }
        Near::Chapter { section } => {
            let s = doc.sequence.section(section).ok_or(Error::NoSection(section))?;
            let order = overlay::effective(edition, doc);
            match place {
                Place::After => {
                    let first = order.iter().find(|p| p.1 == s).ok_or(Error::Invalid("the chapter is empty"))?.0;
                    Ok((first, Place::Before, first_before(first)))
                }
                Place::Before => {
                    let last = order
                        .iter()
                        .rev()
                        .find(|p| p.1 < s)
                        .ok_or(Error::Invalid("nothing comes before the first chapter"))?
                        .0;
                    Ok((last, Place::After, None))
                }
            }
        }
    }
}

/// The ops that take the page or break `id` out of `book` (`breaks`: whether it must be a
/// break, or a page; none: either). A pinned spread that holds it is laid out again.
fn take_insert(book: &Book, id: InsertId, breaks: Option<bool>) -> Result<Vec<EditionOp>, Error> {
    let insert = book.insert(id).ok_or(Error::Invalid("no such page of the book's own"))?;
    match breaks {
        Some(true) if insert.kind != InsertKind::Break => return Err(Error::Invalid("that is a page, not a break")),
        Some(false) if insert.kind == InsertKind::Break => return Err(Error::Invalid("that is a break, not a page")),
        _ => {}
    }
    let mut ops: Vec<EditionOp> = book
        .spreads
        .iter()
        .filter(|s| s.inserts.contains(&id))
        .map(|s| EditionOp::ResetSpread { spread: s.id })
        .collect();
    ops.push(EditionOp::RemoveInsert { insert: id });
    Ok(ops)
}

/// The ops that pin a spread laid out from the sequence, with what it shows; none for one
/// pinned already.
/// The ops that change a spread's frames by `change`: on the spread as pinned now, or as
/// it is pinned by them.
fn with_spread(laid: &Laid, book: &Book, change: impl FnOnce(&mut Spread)) -> Vec<EditionOp> {
    let mut ops = pin(laid, book);
    match ops.first_mut() {
        Some(EditionOp::PinSpread { spread }) => change(spread),
        _ => {
            let Some(mut spread) = book.spread(laid.id).cloned() else { return ops };
            change(&mut spread);
            ops.push(EditionOp::SetSpread { spread });
        }
    }
    ops
}

fn pin(laid: &Laid, book: &Book) -> Vec<EditionOp> {
    if laid.pinned {
        return Vec::new();
    }
    let mut spread = kept(laid);
    if book.captions == CaptionMode::None {
        // No caption frames are laid out, but the pinned spread keeps them for when they are
        // shown again.
        let photos = laid.frames.iter().filter(|f| f.key.is_some() && f.number.is_some());
        for f in photos {
            if let Content::Slot { slot } = f.content {
                let t = laid.template[f.rect.side()];
                let rect = caption_in(t, &f.rect, f.number.unwrap_or(1), &book.format, &book.styles);
                spread.frames.push(Frame { id: FrameId::new(), rect, content: Content::Caption { slot } });
            }
        }
    }
    let mut ops = vec![EditionOp::PinSpread { spread }];
    ops.extend(absorb(laid));
    ops
}

/// The ops that drop the page layouts of its own a spread being pinned shows: the pinned
/// spread keeps them as they are.
fn absorb(laid: &Laid) -> Vec<EditionOp> {
    laid.sides
        .iter()
        .filter(|p| p.own)
        .filter_map(|p| match (p.key, p.lead) {
            (_, Some(slot)) if by_slot(p) => Some(EditionOp::SetSlotLayout { slot, layout: None }),
            (Some(page), _) => Some(EditionOp::SetPageLayout { page, layout: None }),
            _ => None,
        })
        .collect()
}

/// A laid-out spread, as it is kept pinned.
fn kept(laid: &Laid) -> Spread {
    Spread {
        id: laid.id,
        template: laid.template,
        review: false,
        after: laid.after,
        slots: laid.slots.clone(),
        frames: laid.frames.iter().map(|f| Frame { id: f.id, rect: f.rect, content: f.content.clone() }).collect(),
        opens: opens(laid),
        inserts: laid.inserts.clone(),
    }
}

/// `rect` kept on the spread (a little into the bleed at most) and no smaller than a frame
/// can be; an error for one that is not a place at all.
fn within(rect: &Rect, format: &Format) -> Result<Rect, Error> {
    if ![rect.x, rect.y, rect.w, rect.h].iter().all(|v| v.is_finite()) {
        return Err(Error::Invalid("a frame's place is numbers"));
    }
    let w = rect.w.clamp(MIN_KEPT_MM / format.width, 2.04);
    let h = rect.h.clamp(MIN_KEPT_MM / format.height, 1.04);
    Ok(Rect { x: rect.x.clamp(-0.02, 2.02 - w), y: rect.y.clamp(-0.02, 1.02 - h), w, h })
}

/// The place of the frame `f` of `s` when it gets a photo of shape `new` for one of shape
/// `old`, on a page of `format`: where its layout shows whole photos and it shows all of its
/// photo now, a place that shows all of the new one; else (a frame the user cut) as it is. In
/// its cell when it is where the layout put it, else around where it was moved to.
fn refitted(s: &Laid, f: &LaidFrame, old: f64, new: f64, book: &Book, format: &Format) -> Rect {
    let side = f.rect.side();
    let (template, was) = (s.template[side], &book.format);
    if !shows_whole(template) {
        return f.rect;
    }
    let shape = f.rect.w * was.width / (f.rect.h * was.height);
    // An empty frame has the shape of the photo that was in it.
    let old = if f.key.is_some() { old } else { shape };
    if (shape / old - 1.0).abs() > 0.005 || (was == format && (new / old - 1.0).abs() < 1e-9) {
        return f.rect;
    }
    let captions = book.styles.caption_box();
    let now = (book.captions != CaptionMode::None).then_some(captions);
    // Captions may have been shown or hidden since it was pinned.
    for shown in [now, if now.is_some() { None } else { Some(captions) }] {
        let at = template_frames(template, side, was, shown)
            .iter()
            .position(|(_, cell)| same_place(&fitted(template, *cell, old, was), &f.rect));
        if let Some((_, cell)) = at.and_then(|i| template_frames(template, side, format, now).into_iter().nth(i)) {
            return fitted(template, cell, new, format);
        }
    }
    // Around its middle, in the margins: as long as it was, in a column as high as it was (the
    // photos above and below are near).
    let (x, y) = (f.rect.x + f.rect.w / 2.0, f.rect.y + f.rect.h / 2.0);
    let (w, h) = (f.rect.w * format.width, f.rect.h * format.height);
    let m = format.page_margins(side);
    let s = side as f64;
    let room = |from: f64, to: f64, size: f64| if from.min(to) > 0.0 { from.min(to) * 2.0 * size } else { f64::MAX };
    let long = if template == Template::Whole { w.max(h) } else { f64::MAX };
    let high = if template == Template::Whole { long } else { h };
    let wide = long.min(room(x - s - m.left, s + 1.0 - m.right - x, format.width).max(w));
    let high = high.min(room(y - m.top, 1.0 - m.bottom - y, format.height).max(h));
    let w = wide.min(high * new);
    let (w, h) = (w / format.width, w / new / format.height);
    Rect { x: x - w / 2.0, y: y - h / 2.0, w, h }
}

fn same_place(a: &Rect, b: &Rect) -> bool {
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|d| d.abs() < 1e-6)
}

/// The ops that keep the photos of the pinned spread `s` whole ([`refitted`]) as their shapes
/// go from `old` to `new` and the page to `format`; only the frames whose content `which`
/// takes. A caption the user has not moved goes with its photo.
fn refit(
    s: &Laid,
    book: &Book,
    format: &Format,
    old: &dyn Fn(&Content) -> f64,
    new: &dyn Fn(&Content) -> f64,
    which: impl Fn(&Content) -> bool,
) -> Vec<EditionOp> {
    let mut ops = Vec::new();
    let mut set = |frame: FrameId, rect: Rect| ops.push(EditionOp::SetFrame { spread: s.id, frame, rect });
    for f in s.frames.iter().filter(|f| f.key.is_some() && which(&f.content)) {
        let Content::Slot { slot } = f.content else { continue };
        let rect = refitted(s, f, old(&f.content), new(&f.content), book, format);
        if rect == f.rect {
            continue;
        }
        set(f.id, rect);
        // The stored spread has its captions when the book hides them too.
        let caption = book.spread(s.id).and_then(|p| p.frames.iter().find(|c| c.content == Content::Caption { slot }));
        let (template, n) = (s.template[f.rect.side()], f.number.unwrap_or(1));
        if let Some(c) = caption
            && same_place(&c.rect, &caption_in(template, &f.rect, n, &book.format, &book.styles))
        {
            set(c.id, caption_in(template, &rect, n, format, &book.styles));
        }
    }
    ops
}

/// The spread at `at` of `spreads` with `template` on its page `side` (across it, for a
/// spread template): its contents in reading order put into the new frames, the photos
/// laid out next pulled into frames left empty, and its captions kept where moved.
fn rebuild(
    spreads: &[Laid],
    at: usize,
    side: Side,
    template: Template,
    book: &Book,
    doc: &Doc,
    aspect: &dyn Fn(&Content) -> f64,
) -> Result<Spread, Error> {
    let format = &book.format;
    let cap = book.styles.caption_box();
    let with_captions = (book.captions != CaptionMode::None).then_some(cap);
    let s = &spreads[at];
    if template == Template::Unknown {
        return Err(Error::Unknown);
    }
    if s.cover && (side == Side::Left || template == Template::Spread) {
        return Err(Error::Invalid("the inside of the cover takes no template"));
    }
    let i = usize::from(side == Side::Right);
    let pages = if template == Template::Spread {
        [Template::Spread; 2]
    } else if s.template[0] == Template::Spread {
        let mut both = [Template::Blank; 2];
        both[i] = template;
        both
    } else {
        let mut both = s.template;
        both[i] = template;
        both
    };
    let is_photo = |c: &Content| match c {
        Content::Slot { slot } => doc.sequence.slot(*slot).is_none_or(|s| class(s) == Class::Photo),
        _ => false,
    };
    // Captions go with their photos; texts added anywhere stay where they are (not flowed
    // into the new layout's text frames).
    let mut frames: Vec<&LaidFrame> = s
        .frames
        .iter()
        .filter(|f| !matches!(f.content, Content::Caption { .. } | Content::Text { added: true, .. }))
        .collect();
    frames.sort_by(|a, b| reading(&a.rect, &b.rect));
    let mut photos: VecDeque<Content> =
        frames.iter().filter(|f| is_photo(&f.content)).map(|f| f.content.clone()).collect();
    let mut texts: VecDeque<Content> = frames
        .iter()
        .filter(|f| {
            matches!(f.content, Content::Text { .. } | Content::Section { .. } | Content::Insert { .. })
                || (matches!(f.content, Content::Slot { .. }) && !is_photo(&f.content))
        })
        .map(|f| f.content.clone())
        .collect();
    // The photos laid out next, up to the next chapter or pinned spread.
    let section = |slot: SlotId| doc.sequence.find(slot).map(|(s, _)| s);
    let mut chapter = photos.iter().rev().find_map(|c| match c {
        Content::Slot { slot } => section(*slot),
        _ => None,
    });
    let mut next: VecDeque<SlotId> = VecDeque::new();
    for f in spreads[at + 1..].iter().take_while(|n| !n.pinned && opens(n).is_none()).flat_map(|n| n.frames.iter()) {
        let Content::Slot { slot } = f.content else { continue };
        if !is_photo(&f.content) {
            continue;
        }
        let of = section(slot);
        if chapter.is_some_and(|c| Some(c) != of) {
            break;
        }
        chapter = of;
        next.push_back(slot);
    }
    let sides: &[usize] = if pages[0] == Template::Spread { &[0] } else { &[0, 1] };
    let mut out: Vec<Frame> = Vec::new();
    for &side in sides {
        for (kind, rect) in template_frames(pages[side], side, format, with_captions) {
            let content = match kind {
                Kind::Photo => photos
                    .pop_front()
                    .or_else(|| next.pop_front().map(|slot| Content::Slot { slot }))
                    .unwrap_or(Content::Empty),
                Kind::Text => texts.pop_front().unwrap_or(Content::Text { text: String::new(), added: false }),
            };
            let rect = match kind {
                Kind::Text => text_frame(&book.styles, &content, format, side),
                Kind::Photo => fitted(pages[side], rect, aspect(&content), format),
            };
            out.push(Frame { id: FrameId::new(), rect, content });
        }
    }
    // The slots it holds: those its frames show, and the blank pages and pauses it held.
    let shown: HashSet<SlotId> = s
        .frames
        .iter()
        .filter_map(|f| match f.content {
            Content::Slot { slot } => Some(slot),
            _ => None,
        })
        .collect();
    let mut slots: Vec<SlotId> = s.slots.iter().copied().filter(|slot| !shown.contains(slot)).collect();
    // Captions: where the user moved them, else where they go by default.
    let mut photos_now: Vec<(usize, Rect)> =
        out.iter().enumerate().filter(|(_, f)| is_photo(&f.content)).map(|(i, f)| (i, f.rect)).collect();
    photos_now.sort_by(|a, b| reading(&a.1, &b.1));
    let whole = s.template.iter().chain(&pages).any(|t| shows_whole(*t));
    let mut captions = Vec::new();
    for (n, (i, rect)) in photos_now.iter().enumerate() {
        let Content::Slot { slot } = out[*i].content else { continue };
        if doc.sequence.slot(slot).is_some_and(|s| !matches!(s.kind, SlotKind::Photo { .. })) {
            continue;
        }
        let kept = s.frames.iter().find(|f| f.content == Content::Caption { slot });
        // Where it goes by its photo's frame as it was: there, the user has not moved it. (The
        // layouts that do not show whole photos keep it all the same, as they always did.)
        let by_default = |c: &LaidFrame| {
            s.frames.iter().find(|f| f.content == Content::Slot { slot }).is_some_and(|f| {
                let was = caption_in(s.template[f.rect.side()], &f.rect, f.number.unwrap_or(1), format, &book.styles);
                same_place(&c.rect, &was)
            })
        };
        let rect = match kept {
            Some(f) if s.pinned && !(whole && by_default(f)) => f.rect,
            _ => caption_in(pages[rect.side()], rect, n as u32 + 1, format, &book.styles),
        };
        captions.push(Frame { id: kept.map_or_else(FrameId::new, |f| f.id), rect, content: Content::Caption { slot } });
    }
    for f in &out {
        if let Content::Slot { slot } = f.content {
            slots.push(slot);
        }
    }
    // The book's own pages: a text page its frames no longer show goes back to the flow.
    let words = |frames: &[Frame]| -> Vec<InsertId> {
        frames
            .iter()
            .filter_map(|f| match f.content {
                Content::Insert { insert } => Some(insert),
                _ => None,
            })
            .collect()
    };
    let was: Vec<Frame> =
        s.frames.iter().map(|f| Frame { id: f.id, rect: f.rect, content: f.content.clone() }).collect();
    let shown_before = words(&was);
    let mut inserts: Vec<InsertId> = s.inserts.iter().copied().filter(|i| !shown_before.contains(i)).collect();
    inserts.extend(words(&out));
    out.extend(captions);
    Ok(Spread {
        id: s.id,
        template: pages,
        review: false,
        after: s.after,
        slots,
        frames: out,
        opens: opens(s),
        inserts,
    })
}

/// Every photo key a layout shows, once, in the order first shown.
pub fn keys(layout: &BookLayout) -> Vec<String> {
    let mut seen = HashSet::new();
    let on_cover =
        layout.cover.iter().flat_map(|c| &c.pages).filter_map(|p| p.photo.as_ref().and_then(|p| p.key.clone()));
    layout
        .spreads
        .iter()
        .flat_map(|s| s.frames.iter())
        .filter_map(|f| f.key.clone())
        .chain(on_cover)
        .filter(|k| seen.insert(k.clone()))
        .collect()
}

/// The section a laid out spread opens, if it shows a chapter's title.
pub fn opens(laid: &Laid) -> Option<SectionId> {
    laid.frames.iter().find_map(|f| match f.content {
        Content::Section { section } => Some(section),
        _ => None,
    })
}

impl Book {
    /// The pinned spread `id`.
    pub fn spread(&self, id: SpreadId) -> Option<&Spread> {
        self.spreads.iter().find(|s| s.id == id)
    }
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "page_tests.rs"]
mod page_tests;
